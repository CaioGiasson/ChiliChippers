//! Exportação do log binário para CSV.

use std::io::{self, Write};
use std::ops::RangeInclusive;

use cc_logfmt::{Channel, LogFile, EVENT_CHANNEL};

use crate::sensor::{SensorKind, Unit};

/// Bit de `kind` no catálogo que marca um canal de alerta daquele sensor.
pub const ALERT_KIND_FLAG: u16 = 0x8000;
/// Códigos de `method` dos canais de alerta.
pub const METHOD_ALERT_RAISED: u8 = 10;
pub const METHOD_ALERT_CLEARED: u8 = 11;

pub const CSV_HEADER: &str = "timestamp_utc,unix_s,record,sensor,instance,summary,interval_s,unit,value";

/// `AAAA-MM-DDTHH:MM:SSZ` a partir de segundos desde 1970 (calendário gregoriano).
pub fn iso_utc(unix_s: u64) -> String {
    let (days, rest) = (unix_s / 86_400, unix_s % 86_400);
    // Algoritmo de Howard Hinnant: dias desde 1970-01-01 para ano, mês e dia.
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 { month_index + 3 } else { month_index - 9 };
    let year = year_of_era + era * 400 + (month <= 2) as i64;
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z", rest / 3600, rest % 3600 / 60, rest % 60)
}

fn event_name(code: f32) -> &'static str {
    match code as u32 {
        1 => "start",
        2 => "clean_stop",
        3 => "gap",
        4 => "clock_jump",
        _ => "unknown",
    }
}

fn summary_name(method: u8) -> &'static str {
    match method {
        0 => "avg",
        1 => "min",
        2 => "max",
        METHOD_ALERT_RAISED => "alert_raised",
        METHOD_ALERT_CLEARED => "alert_cleared",
        _ => "unknown",
    }
}

fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('"', "\"\""))
}

/// O histórico inteiro, para quem não quer limitar a exportação.
pub const WHOLE_HISTORY: RangeInclusive<u32> = 0..=u32::MAX;

/// Escreve os registros válidos cujo horário (segundos Unix) cai em `period`, do mais antigo ao
/// mais novo. Devolve quantos.
pub fn write_csv(log: &mut LogFile, mut out: impl Write, period: RangeInclusive<u32>) -> io::Result<usize> {
    let channels: Vec<Channel> = log.channels().to_vec();
    let mut records = log.records().map_err(|e| io::Error::other(e.to_string()))?;
    records.retain(|r| period.contains(&r.ts_unix_s));
    writeln!(out, "{CSV_HEADER}")?;
    for r in &records {
        let time = iso_utc(r.ts_unix_s as u64);
        if r.channel_id == EVENT_CHANNEL {
            writeln!(out, "{time},{},event,{},,,,,", r.ts_unix_s, event_name(r.value))?;
            continue;
        }
        let Some(channel) = channels.get(r.channel_id as usize - 1) else { continue };
        let spec = &channel.spec;
        let sensor = SensorKind::from_code(spec.kind & !ALERT_KIND_FLAG).map_or("unknown", SensorKind::name);
        let record = if spec.kind & ALERT_KIND_FLAG != 0 { "alert" } else { "sample" };
        let unit = Unit::from_code(spec.unit).map_or("", Unit::symbol);
        let value = if r.value.is_nan() { String::new() } else { r.value.to_string() };
        writeln!(
            out,
            "{time},{},{record},{sensor},{},{},{},{unit},{value}",
            r.ts_unix_s,
            quoted(&spec.label),
            summary_name(spec.method),
            spec.log_interval_s
        )?;
    }
    Ok(records.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use cc_logfmt::ChannelSpec;

    #[test]
    fn iso_dates() {
        assert_eq!(iso_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso_utc(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(iso_utc(1_797_287_541), "2026-12-14T22:32:21Z");
        assert_eq!(iso_utc(4_102_444_799), "2099-12-31T23:59:59Z");
    }

    #[test]
    fn csv_covers_samples_events_alerts_and_gaps() {
        let path = std::env::temp_dir().join(format!("cc-export-{}.cclog", std::process::id()));
        let mut log = LogFile::create(&path, 1024 * 1024, 16, 0).unwrap();
        let spec = |kind: u16, method: u8, interval: u32, label: &str| ChannelSpec {
            kind,
            unit: Unit::Percent as u8,
            method,
            log_interval_s: interval,
            instance_key: [0; 16],
            label: label.into(),
        };
        let cpu = log.register_channel(spec(1, 0, 60, "CPU \"total\""), 0).unwrap();
        let alert = log.register_channel(spec(1 | ALERT_KIND_FLAG, METHOD_ALERT_RAISED, 0, "CPU > 90"), 0).unwrap();
        log.append(&[(0, EVENT_CHANNEL, 1.0), (60, cpu, 12.5), (120, cpu, f32::NAN), (130, alert, 95.0)]).unwrap();

        let mut csv = Vec::new();
        assert_eq!(write_csv(&mut log, &mut csv, WHOLE_HISTORY).unwrap(), 4);
        let mut part = Vec::new();
        assert_eq!(write_csv(&mut log, &mut part, 60..=120).unwrap(), 2);
        let mut none = Vec::new();
        assert_eq!(write_csv(&mut log, &mut none, 131..=u32::MAX).unwrap(), 0);
        drop(log);
        let _ = std::fs::remove_file(&path);
        let lines: Vec<&str> = std::str::from_utf8(&csv).unwrap().lines().collect();
        assert_eq!(
            lines,
            [
                CSV_HEADER,
                "1970-01-01T00:00:00Z,0,event,start,,,,,",
                "1970-01-01T00:01:00Z,60,sample,cpu_total,\"CPU \"\"total\"\"\",avg,60,%,12.5",
                "1970-01-01T00:02:00Z,120,sample,cpu_total,\"CPU \"\"total\"\"\",avg,60,%,",
                "1970-01-01T00:02:10Z,130,alert,cpu_total,\"CPU > 90\",alert_raised,0,%,95",
            ]
        );
        let part: Vec<&str> = std::str::from_utf8(&part).unwrap().lines().collect();
        assert_eq!(part, [lines[0], lines[2], lines[3]]);
        assert_eq!(std::str::from_utf8(&none).unwrap().lines().collect::<Vec<_>>(), [CSV_HEADER]);
    }
}

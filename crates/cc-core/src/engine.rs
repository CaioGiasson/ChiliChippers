use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};

use crate::sensor::{Method, Sample, SensorKind, Source, Unit};

/// Amostragem efetiva de um tipo de sensor ativo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KindSettings {
    pub inspect_s: u32,
    /// Múltiplo de `inspect_s`.
    pub log_s: u32,
    pub method: Method,
    /// alse: o sensor é lido (alerta, espiadinha) mas não vai para o log.
    pub record: bool,
}

/// Um valor sumarizado pronto para gravar.
#[derive(Debug, Clone, PartialEq)]
pub struct LogItem {
    pub kind: SensorKind,
    pub instance: [u8; 16],
    pub unit: Unit,
    pub label: Cow<'static, str>,
    pub method: Method,
    pub log_s: u32,
    /// `NaN` quando o intervalo terminou sem nenhuma leitura.
    pub value: f32,
}

#[derive(Default)]
struct Accumulator {
    sum: f64,
    count: u32,
    min: f32,
    max: f32,
}

impl Accumulator {
    fn add(&mut self, value: f32) {
        if self.count == 0 {
            self.min = value;
            self.max = value;
        } else {
            self.min = self.min.min(value);
            self.max = self.max.max(value);
        }
        self.sum += value as f64;
        self.count += 1;
    }

    fn take(&mut self, method: Method) -> f32 {
        let value = match (self.count, method) {
            (0, _) => f32::NAN,
            (n, Method::Avg) => (self.sum / n as f64) as f32,
            (_, Method::Min) => self.min,
            (_, Method::Max) => self.max,
        };
        *self = Accumulator::default();
        value
    }
}

struct Channel {
    unit: Unit,
    label: Cow<'static, str>,
    acc: Accumulator,
}

/// Decide quando ler cada fonte e quando emitir cada registro.
///
/// O tempo é injetado em segundos monotônicos; os vencimentos caem numa grade
/// fixa (múltiplos do intervalo), então atraso num despertar não vira deriva.
pub struct Engine {
    sources: Vec<Box<dyn Source>>,
    settings: HashMap<SensorKind, KindSettings>,
    channels: BTreeMap<(SensorKind, [u8; 16]), Channel>,
    last_tick: Option<u64>,
    scratch: Vec<Sample>,
    seen: Vec<Sample>,
}

impl Engine {
    /// `settings` traz só os tipos ativos; fonte sem tipo ativo nunca é lida.
    pub fn new(settings: HashMap<SensorKind, KindSettings>, mut sources: Vec<Box<dyn Source>>) -> Engine {
        for source in &mut sources {
            let active: Vec<SensorKind> =
                source.kinds().iter().copied().filter(|kind| settings.contains_key(kind)).collect();
            source.set_active(&active);
        }
        Engine { sources, settings, channels: BTreeMap::new(), last_tick: None, scratch: Vec::new(), seen: Vec::new() }
    }

    /// Próximo instante em que alguma leitura vence, ou `None` sem sensor ativo.
    pub fn next_due(&self, now_s: u64) -> Option<u64> {
        self.settings.values().map(|s| (now_s / s.inspect_s as u64 + 1) * s.inspect_s as u64).min()
    }

    /// Lê as fontes vencidas e devolve os registros cujo intervalo de log fechou.
    /// As leituras do primeiro despertar não entram no log (ele arma as fontes de taxa e
    /// alinha os intervalos), mas já valem para alertas e espiadinha.
    pub fn tick(&mut self, now_s: u64) -> Vec<LogItem> {
        let prev = self.last_tick.replace(now_s);
        self.seen.clear();
        let crossed = |interval: u32| match prev {
            None => true,
            Some(p) => now_s / interval as u64 > p / interval as u64,
        };

        for source in &mut self.sources {
            let due = source.kinds().iter().any(|k| self.settings.get(k).is_some_and(|s| crossed(s.inspect_s)));
            if !due {
                continue;
            }
            self.scratch.clear();
            source.sample(&mut self.scratch);
            for sample in self.scratch.drain(..) {
                let Some(settings) = self.settings.get(&sample.kind) else { continue };
                if !crossed(settings.inspect_s) || !sample.value.is_finite() {
                    continue;
                }
                if settings.record && prev.is_some() {
                    self.channels
                        .entry((sample.kind, sample.instance))
                        .or_insert_with(|| Channel {
                            unit: sample.unit,
                            label: sample.label.clone(),
                            acc: Accumulator::default(),
                        })
                        .acc
                        .add(sample.value);
                }
                self.seen.push(sample);
            }
        }

        if prev.is_none() {
            return Vec::new();
        }
        self.emit(|settings| crossed(settings.log_s), true)
    }

    /// Leituras aceitas no último `tick`, para alertas e espiadinha.
    pub fn seen(&self) -> &[Sample] {
        &self.seen
    }

    /// Sumariza o intervalo em curso com as leituras que houver (encerramento do app).
    pub fn flush_partial(&mut self) -> Vec<LogItem> {
        self.emit(|_| true, false)
    }

    /// Após suspensão ou lacuna: descarta o intervalo em curso e rearma as fontes de taxa.
    pub fn reset(&mut self) {
        self.channels.clear();
        self.seen.clear();
        self.last_tick = None;
        for source in &mut self.sources {
            source.reset();
        }
    }

    fn emit(&mut self, due: impl Fn(&KindSettings) -> bool, include_empty: bool) -> Vec<LogItem> {
        let mut out = Vec::new();
        self.channels.retain(|&(kind, instance), channel| {
            let settings = self.settings[&kind];
            if !due(&settings) {
                return true;
            }
            let had_data = channel.acc.count > 0;
            if had_data || include_empty {
                out.push(LogItem {
                    kind,
                    instance,
                    unit: channel.unit,
                    label: channel.label.clone(),
                    method: settings.method,
                    log_s: settings.log_s,
                    value: channel.acc.take(settings.method),
                });
            }
            // Canal que passou um intervalo inteiro sem leitura grava um NaN e sai.
            had_data
        });
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Arc;

    /// Devolve 1, 2, 3... a cada leitura; `mute` simula sensor indisponível.
    struct Counter {
        kinds: &'static [SensorKind],
        calls: Arc<AtomicU32>,
        resets: Arc<AtomicU32>,
        mute_after: u32,
    }

    impl Source for Counter {
        fn kinds(&self) -> &'static [SensorKind] {
            self.kinds
        }

        fn sample(&mut self, out: &mut Vec<Sample>) {
            let n = self.calls.fetch_add(1, Ordering::Relaxed);
            if n >= self.mute_after {
                return;
            }
            for &kind in self.kinds {
                out.push(Sample { kind, instance: [0; 16], unit: Unit::Percent, label: "x".into(), value: n as f32 });
            }
        }

        fn reset(&mut self) {
            self.resets.fetch_add(1, Ordering::Relaxed);
        }
    }

    struct Rig {
        engine: Engine,
        calls: Arc<AtomicU32>,
        resets: Arc<AtomicU32>,
    }

    fn rig(kinds: &'static [SensorKind], settings: &[(SensorKind, u32, u32, Method)], mute_after: u32) -> Rig {
        let calls = Arc::new(AtomicU32::new(0));
        let resets = Arc::new(AtomicU32::new(0));
        let source = Counter { kinds, calls: calls.clone(), resets: resets.clone(), mute_after };
        let settings =
            settings.iter().map(|&(k, inspect_s, log_s, method)| (k, KindSettings { inspect_s, log_s, method, record: true })).collect();
        Rig { engine: Engine::new(settings, vec![Box::new(source)]), calls, resets }
    }

    /// Avança de `next_due` em `next_due` até `until`, juntando o que foi emitido.
    fn run(engine: &mut Engine, until: u64) -> Vec<(u64, LogItem)> {
        let mut out = Vec::new();
        let mut now = 0;
        loop {
            out.extend(engine.tick(now).into_iter().map(|item| (now, item)));
            match engine.next_due(now) {
                Some(next) if next <= until => now = next,
                _ => return out,
            }
        }
    }

    const CPU: &[SensorKind] = &[SensorKind::CpuTotal];

    #[test]
    fn first_tick_is_visible_but_not_logged() {
        let mut r = rig(CPU, &[(SensorKind::CpuTotal, 5, 5, Method::Avg)], u32::MAX);
        assert!(r.engine.tick(0).is_empty());
        assert_eq!(r.engine.seen().len(), 1);
        let first = r.engine.seen()[0].value;
        // O valor gravado no fim do intervalo vem só da leitura seguinte.
        let logged = r.engine.tick(5);
        assert_eq!(logged.len(), 1);
        assert_ne!(logged[0].value, first);
    }
    #[test]
    fn twelve_readings_one_record_per_minute() {
        for (method, expected) in [(Method::Avg, 6.5), (Method::Min, 1.0), (Method::Max, 12.0)] {
            let mut r = rig(CPU, &[(SensorKind::CpuTotal, 5, 60, method)], u32::MAX);
            let out = run(&mut r.engine, 60);
            // 1 leitura de armação em t=0 mais 12 leituras em 5..=60.
            assert_eq!(r.calls.load(Ordering::Relaxed), 13);
            assert_eq!(out.len(), 1);
            assert_eq!(out[0].0, 60);
            assert_eq!(out[0].1.value, expected);
            assert_eq!(out[0].1.log_s, 60);
        }
    }

    #[test]
    fn ten_minutes_ten_records() {
        let mut r = rig(CPU, &[(SensorKind::CpuTotal, 5, 60, Method::Avg)], u32::MAX);
        let out = run(&mut r.engine, 600);
        assert_eq!(out.len(), 10);
        assert_eq!(out[1].1.value, 18.5);
    }

    #[test]
    fn inactive_kind_is_never_sampled() {
        let mut r = rig(CPU, &[], u32::MAX);
        assert_eq!(r.engine.next_due(0), None);
        assert!(r.engine.tick(0).is_empty());
        assert!(r.engine.tick(60).is_empty());
        assert_eq!(r.calls.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn kinds_of_one_source_keep_their_own_intervals() {
        const MEM: &[SensorKind] = &[SensorKind::RamUsed, SensorKind::Commit];
        let mut r = rig(
            MEM,
            &[(SensorKind::RamUsed, 1, 2, Method::Max), (SensorKind::Commit, 2, 4, Method::Max)],
            u32::MAX,
        );
        let out = run(&mut r.engine, 4);
        let seen: Vec<_> = out.iter().map(|(t, i)| (*t, i.kind, i.value)).collect();
        assert_eq!(
            seen,
            [(2, SensorKind::RamUsed, 2.0), (4, SensorKind::RamUsed, 4.0), (4, SensorKind::Commit, 4.0)]
        );
    }

    #[test]
    fn late_wakeup_does_not_drift_or_burst() {
        let mut r = rig(CPU, &[(SensorKind::CpuTotal, 5, 10, Method::Avg)], u32::MAX);
        r.engine.tick(0);
        // Despertar atrasado pula 5, 10 e 15: uma leitura só, um registro só.
        let out = r.engine.tick(17);
        assert_eq!(out.len(), 1);
        assert_eq!(r.calls.load(Ordering::Relaxed), 2);
        assert_eq!(r.engine.next_due(17), Some(20));
    }

    #[test]
    fn silent_interval_writes_one_nan_then_stops() {
        let mut r = rig(CPU, &[(SensorKind::CpuTotal, 1, 2, Method::Avg)], 3);
        let out = run(&mut r.engine, 8);
        let values: Vec<f32> = out.iter().map(|(_, i)| i.value).collect();
        assert_eq!(values.len(), 2);
        assert_eq!(values[0], 1.5);
        assert!(values[1].is_nan());
    }

    #[test]
    fn reset_discards_interval_and_rearms_sources() {
        let mut r = rig(CPU, &[(SensorKind::CpuTotal, 1, 4, Method::Avg)], u32::MAX);
        r.engine.tick(0);
        r.engine.tick(1);
        r.engine.reset();
        assert_eq!(r.resets.load(Ordering::Relaxed), 1);
        assert!(r.engine.flush_partial().is_empty());
        // Depois do reset o primeiro despertar volta a ser só armação.
        assert!(r.engine.tick(100).is_empty());
        assert!(r.engine.flush_partial().is_empty());
    }

    #[test]
    fn flush_partial_uses_available_readings() {
        let mut r = rig(CPU, &[(SensorKind::CpuTotal, 1, 60, Method::Avg)], u32::MAX);
        r.engine.tick(0);
        r.engine.tick(1);
        r.engine.tick(2);
        let out = r.engine.flush_partial();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].value, 1.5);
        assert!(r.engine.flush_partial().is_empty());
    }
}

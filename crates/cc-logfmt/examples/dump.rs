//! Mostra o catálogo e os últimos registros de um log.
//! Uso: cargo run -p cc-logfmt --example dump -- <history.cclog> [quantidade]

use cc_logfmt::{LogFile, EVENT_CHANNEL};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let path = args.next().ok_or("usage: dump <file> [count]")?;
    let count: usize = args.next().map(|n| n.parse()).transpose()?.unwrap_or(20);

    let mut log = LogFile::open(path.as_ref())?;
    println!("capacity: {} records", log.record_capacity());
    for c in log.channels() {
        println!(
            "channel {}: kind={} unit={} method={} every {} s  \"{}\"",
            c.id, c.spec.kind, c.spec.unit, c.spec.method, c.spec.log_interval_s, c.spec.label
        );
    }
    let records = log.records()?;
    println!("{} valid records; last {}:", records.len(), count.min(records.len()));
    for r in &records[records.len().saturating_sub(count)..] {
        if r.channel_id == EVENT_CHANNEL {
            println!("seq={} ts={} EVENT code={}", r.seq, r.ts_unix_s, r.value);
        } else {
            println!("seq={} ts={} ch={} value={}", r.seq, r.ts_unix_s, r.channel_id, r.value);
        }
    }
    Ok(())
}

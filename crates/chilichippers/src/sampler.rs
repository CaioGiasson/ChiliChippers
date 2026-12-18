//! Thread de amostragem: dorme até o próximo vencimento, lê os sensores,
//! avalia os alertas e grava o log.

use std::path::Path;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use cc_core::export::{ALERT_KIND_FLAG, METHOD_ALERT_CLEARED, METHOD_ALERT_RAISED};
use cc_core::{event, AlertEngine, AlertEvent, Config, Direction, Engine, LogItem, Sample};
use cc_logfmt::{ChannelSpec, LogFile, DEFAULT_CATALOG_CAPACITY, EVENT_CHANNEL};

pub enum Control {
    Shutdown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Não foi possível criar ou abrir o log; nada está sendo gravado.
    LogUnavailable,
    /// Uma gravação no log falhou; as leituras daquele lote foram perdidas.
    LogWriteFailed,
    /// A gravação voltou a funcionar depois de `LogWriteFailed`.
    LogRecovered,
    /// O arquivo de configuração é inválido; rodando com os padrões.
    ConfigInvalid,
}

/// O que a thread de amostragem conta para a interface.
pub enum Notice {
    Status(Status),
    /// Leituras recém-feitas, para a espiadinha.
    Live(Vec<Sample>),
    Alert(AlertEvent),
}

/// Folga, em segundos, antes de tratar um despertar atrasado como lacuna.
const GAP_SLACK_S: u64 = 5;
/// Diferença entre relógio de parede e monotônico que conta como salto de relógio.
const CLOCK_JUMP_S: i64 = 2;
const IDLE_WAIT: Duration = Duration::from_secs(3600);

/// Conta à interface quando a gravação passa a falhar e quando volta, uma vez por mudança.
#[derive(Default)]
struct WriteHealth {
    failing: bool,
}

impl WriteHealth {
    /// `outcome`: `None` quando nada foi gravado, senão se a gravação deu certo.
    fn note(&mut self, outcome: Option<bool>, report: &impl Fn(Notice)) {
        let Some(ok) = outcome else { return };
        if ok == self.failing {
            self.failing = !ok;
            report(Notice::Status(if ok { Status::LogRecovered } else { Status::LogWriteFailed }));
        }
    }
}

pub struct Sampler {
    control: Sender<Control>,
    thread: JoinHandle<()>,
}

impl Sampler {
    pub fn spawn(report: impl Fn(Notice) + Send + 'static) -> Sampler {
        let (control, inbox) = mpsc::channel();
        let thread = thread::spawn(move || run(inbox, report));
        Sampler { control, thread }
    }

    /// Grava o intervalo em curso, sincroniza o log e espera a thread terminar.
    pub fn shutdown(self) {
        let _ = self.control.send(Control::Shutdown);
        let _ = self.thread.join();
    }
}

fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn run(inbox: Receiver<Control>, report: impl Fn(Notice)) {
    let dir = cc_platform::data_dir();
    let _ = std::fs::create_dir_all(&dir);
    let config = load_config(&dir.join(cc_platform::CONFIG_FILE), &report);

    // Sem log, a leitura continua: alertas e espiadinha não dependem dele.
    let mut log = open_log(&dir.join(cc_platform::LOG_FILE), config.log_max_bytes());
    if log.is_none() {
        report(Notice::Status(Status::LogUnavailable));
    }

    let mut engine = Engine::new(config.kind_settings(), cc_platform::sources());
    let mut alerts = AlertEngine::new(&config.alerts);
    let mut alert_events = Vec::new();
    let flush_every = Duration::from_secs(config.log.flush_interval_s.max(1) as u64);
    let start = Instant::now();
    let mut last_flush = start;
    let mut previous: Option<(u64, u64)> = None;
    let mut expected_s = 0u64;
    let mut health = WriteHealth::default();

    health.note(write_event(&mut log, event::START), &report);
    sync(&mut log);

    loop {
        let mono_s = start.elapsed().as_secs();
        let wall_s = unix_now();
        if let Some((prev_mono, prev_wall)) = previous {
            let mono_delta = mono_s - prev_mono;
            let wall_delta = wall_s as i64 - prev_wall as i64;
            if mono_delta > expected_s + GAP_SLACK_S || wall_delta - mono_delta as i64 > GAP_SLACK_S as i64 {
                // Suspensão: o intervalo em curso não mistura leituras de antes e depois.
                engine.reset();
                alerts.reset_streaks();
                health.note(write_event(&mut log, event::GAP), &report);
            } else if (wall_delta - mono_delta as i64).abs() > CLOCK_JUMP_S {
                health.note(write_event(&mut log, event::CLOCK_JUMP), &report);
            }
        }
        previous = Some((mono_s, wall_s));

        // Um só resultado por rodada: uma gravação que dá certo logo depois de outra que falhou não
        // faz o aviso piscar.
        let items = engine.tick(mono_s);
        let mut written = write_items(&mut log, &items, wall_s);
        let seen = engine.seen();
        if !seen.is_empty() {
            for sample in seen {
                alerts.observe(sample, &mut alert_events);
            }
            for alert in alert_events.drain(..) {
                written = all_written(written, write_alert(&mut log, &alert, wall_s));
                report(Notice::Alert(alert));
            }
            report(Notice::Live(seen.to_vec()));
        }
        health.note(written, &report);
        if last_flush.elapsed() >= flush_every {
            sync(&mut log);
            last_flush = Instant::now();
        }

        let wait = match engine.next_due(mono_s) {
            Some(due_s) => {
                expected_s = due_s - mono_s;
                (start + Duration::from_secs(due_s)).saturating_duration_since(Instant::now())
            }
            None => {
                expected_s = IDLE_WAIT.as_secs();
                IDLE_WAIT
            }
        };
        match inbox.recv_timeout(wait) {
            Err(RecvTimeoutError::Timeout) => {}
            Ok(Control::Shutdown) | Err(RecvTimeoutError::Disconnected) => break,
        }
    }

    let _ = write_items(&mut log, &engine.flush_partial(), unix_now());
    let _ = write_event(&mut log, event::CLEAN_STOP);
    sync(&mut log);
}

/// Arquivo ausente: grava os padrões. Arquivo inválido: usa os padrões sem tocar no arquivo.
fn load_config(path: &Path, report: &impl Fn(Notice)) -> Config {
    match std::fs::read_to_string(path) {
        Ok(text) => Config::from_toml(&text).unwrap_or_else(|_| {
            report(Notice::Status(Status::ConfigInvalid));
            Config::default()
        }),
        Err(_) => {
            let config = Config::default();
            let _ = std::fs::write(path, config.to_toml());
            config
        }
    }
}

/// `None` quando não havia o que gravar; falha em qualquer uma das duas é falha.
fn all_written(a: Option<bool>, b: Option<bool>) -> Option<bool> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a && b),
        (a, None) => a,
        (None, b) => b,
    }
}

/// Log existente é mantido como está, mesmo que o tamanho configurado tenha mudado.
/// Log ilegível é preservado com outro nome e um novo é criado. Log que não pôde ser aberto
/// (preso por outro programa, sem permissão) não é tocado: o programa segue sem histórico.
fn open_log(path: &Path, max_bytes: u64) -> Option<LogFile> {
    if path.exists() {
        match LogFile::open(path) {
            Ok(log) => return Some(log),
            Err(cc_logfmt::Error::Io(_)) => return None,
            Err(_) => {
                let _ = std::fs::rename(path, path.with_extension(format!("bad-{}", unix_now())));
            }
        }
    }
    LogFile::create(path, max_bytes, DEFAULT_CATALOG_CAPACITY, unix_now()).ok()
}

/// Falha de escrita (unidade removida, por exemplo) não derruba a coleta: o lote é perdido e o
/// seguinte tenta de novo. Devolve `None` quando não havia o que gravar, senão se tudo foi gravado.
fn write_items(log: &mut Option<LogFile>, items: &[LogItem], wall_s: u64) -> Option<bool> {
    let log = log.as_mut()?;
    if items.is_empty() {
        return None;
    }
    let ts = wall_s as u32;
    // Catálogo cheio não é falha de gravação: o canal novo fica de fora e os demais seguem gravando.
    let mut registered = true;
    let records: Vec<(u32, u16, f32)> = items
        .iter()
        .filter_map(|item| {
            let spec = ChannelSpec {
                kind: item.kind as u16,
                unit: item.unit as u8,
                method: item.method.code(),
                log_interval_s: item.log_s,
                instance_key: item.instance,
                label: item.label.to_string(),
            };
            let id = log.register_channel(spec, ts);
            registered &= !matches!(id, Err(cc_logfmt::Error::Io(_)));
            id.ok().map(|id| (ts, id, item.value))
        })
        .collect();
    Some(log.append(&records).is_ok() && registered)
}

/// Alerta vira registro num canal próprio: o tipo do sensor com o bit de alerta,
/// "disparou" ou "desfez" no lugar do método, e o valor lido naquele momento.
fn write_alert(log: &mut Option<LogFile>, alert: &AlertEvent, wall_s: u64) -> Option<bool> {
    let log = log.as_mut()?;
    // O limite entra na identidade do canal: mudar o limite gera um canal novo,
    // e o rótulo de um canal antigo continua dizendo a verdade.
    let mut instance_key = alert.instance;
    for (slot, byte) in instance_key[12..].iter_mut().zip(alert.trigger.to_bits().to_le_bytes()) {
        *slot ^= byte;
    }
    let sign = match alert.direction {
        Direction::Above => '>',
        Direction::Below => '<',
    };
    let spec = ChannelSpec {
        kind: alert.kind as u16 | ALERT_KIND_FLAG,
        unit: alert.unit as u8,
        method: if alert.raised { METHOD_ALERT_RAISED } else { METHOD_ALERT_CLEARED },
        log_interval_s: 0,
        instance_key,
        label: format!("{} {sign} {}", alert.label, alert.trigger),
    };
    let ts = wall_s as u32;
    match log.register_channel(spec, ts) {
        Ok(id) => Some(log.append(&[(ts, id, alert.value)]).is_ok()),
        Err(cc_logfmt::Error::Io(_)) => Some(false),
        Err(_) => None,
    }
}

fn write_event(log: &mut Option<LogFile>, code: f32) -> Option<bool> {
    let log = log.as_mut()?;
    Some(log.append(&[(unix_now() as u32, EVENT_CHANNEL, code)]).is_ok())
}

fn sync(log: &mut Option<LogFile>) {
    if let Some(log) = log {
        let _ = log.sync();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn write_failure_is_reported_once_per_change() {
        let seen = RefCell::new(Vec::new());
        let report = |notice: Notice| {
            if let Notice::Status(status) = notice {
                seen.borrow_mut().push(status);
            }
        };
        let mut health = WriteHealth::default();
        for outcome in [Some(true), None, Some(false), Some(false), None, Some(true), Some(true), Some(false)] {
            health.note(outcome, &report);
        }
        assert_eq!(*seen.borrow(), [Status::LogWriteFailed, Status::LogRecovered, Status::LogWriteFailed]);
    }

    #[test]
    fn nothing_to_write_is_not_an_outcome() {
        let mut none = None;
        assert_eq!(write_items(&mut none, &[], 0), None);
        assert_eq!(write_event(&mut none, event::START), None);

        let path = std::env::temp_dir().join(format!("chilichippers-test-{}-sampler.cclog", std::process::id()));
        let mut log = LogFile::create(&path, 1024 * 1024, DEFAULT_CATALOG_CAPACITY, 0).ok();
        assert_eq!(write_items(&mut log, &[], 0), None);
        assert_eq!(write_event(&mut log, event::START), Some(true));
        drop(log);
        let _ = std::fs::remove_file(&path);
    }
}

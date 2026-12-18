//! Núcleo independente de sistema operacional: o que é um sensor, como as
//! leituras viram registros de log e como a configuração é lida.

mod alerts;
mod config;
mod engine;
pub mod export;
mod sensor;

pub use alerts::{AlertEngine, AlertEvent, AlertRule, Direction};
pub use config::{Config, ConfigError, Corner, Defaults, LogConfig, PeekConfig, SensorConfig};
pub use engine::{Engine, KindSettings, LogItem};
pub use sensor::{Method, Sample, SensorKind, Source, Unit};

/// Códigos gravados em `value` nos registros de evento (`channel_id = 0`).
pub mod event {
    pub const START: f32 = 1.0;
    pub const CLEAN_STOP: f32 = 2.0;
    /// Suspensão, hibernação ou outra lacuna na amostragem.
    pub const GAP: f32 = 3.0;
    pub const CLOCK_JUMP: f32 = 4.0;
}

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

use crate::alerts::AlertRule;
use crate::engine::KindSettings;
use crate::sensor::{Method, SensorKind};

pub const SCHEMA_VERSION: u32 = 1;
const MIN_LOG_MB: u32 = 1;
const MAX_LOG_MB: u32 = 16 * 1024;

/// Por que um arquivo de configuração não pôde ser usado.
#[derive(Debug)]
pub enum ConfigError {
    Invalid(toml::de::Error),
    /// Escrito por uma versão mais nova do programa, com um esquema que esta não conhece.
    NewerSchema(u32),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub schema_version: u32,
    /// "en" ou "pt-BR".
    pub language: String,
    pub defaults: Defaults,
    pub log: LogConfig,
    pub peek: PeekConfig,
    /// Chave: `SensorKind::name()`. Chave desconhecida é ignorada.
    pub sensors: BTreeMap<String, SensorConfig>,
    pub alerts: Vec<AlertRule>,
}

/// A espiadinha: janela com os valores atuais, aberta e fechada por atalho.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PeekConfig {
    /// Modificadores do atalho: 1 Shift, 2 Ctrl, 4 Alt (somados). Com `hotkey_key = 0` não há atalho.
    pub hotkey_modifiers: u32,
    /// Código de tecla virtual do Windows.
    pub hotkey_key: u32,
    pub corner: Corner,
    /// 0 = monitor principal; 1, 2... = na ordem em que o Windows os enumera.
    pub monitor: u32,
    pub font_size: u32,
    /// Ordem das linhas que o usuário arrastou: `sensor`, ou `sensor:instância` nos sensores que
    /// identificam instâncias (núcleo, disco, GPU). As linhas fora desta lista vêm depois, em
    /// ordem alfabética.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub order: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    #[default]
    BottomRight,
}

impl Default for PeekConfig {
    fn default() -> PeekConfig {
        PeekConfig { hotkey_modifiers: 0, hotkey_key: 0, corner: Corner::BottomRight, monitor: 0, font_size: 14, order: Vec::new() }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Defaults {
    pub inspect_interval_s: u32,
    pub log_interval_s: u32,
    pub method: Method,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LogConfig {
    pub max_size_mb: u32,
    pub flush_interval_s: u32,
}

/// Campos ausentes herdam de `[defaults]`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SensorConfig {
    pub enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inspect_interval_s: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub log_interval_s: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub method: Option<Method>,
    /// Aparece na espiadinha. Ausente: `SensorKind::peek_by_default()`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub peek: Option<bool>,
}

impl Default for Config {
    fn default() -> Config {
        Config {
            schema_version: SCHEMA_VERSION,
            language: "en".into(),
            defaults: Defaults::default(),
            log: LogConfig::default(),
            peek: PeekConfig::default(),
            alerts: Vec::new(),
            sensors: SensorKind::ALL
                .iter()
                .map(|k| (k.name().to_string(), SensorConfig { enabled: k.enabled_by_default(), ..Default::default() }))
                .collect(),
        }
    }
}

impl Default for Defaults {
    fn default() -> Defaults {
        Defaults { inspect_interval_s: 5, log_interval_s: 60, method: Method::Avg }
    }
}

impl Default for LogConfig {
    fn default() -> LogConfig {
        LogConfig { max_size_mb: 100, flush_interval_s: 300 }
    }
}

impl Config {
    /// Chaves desconhecidas são ignoradas e chaves ausentes recebem o padrão, então arquivos de versões
    /// vizinhas com o mesmo esquema são aceitos. Um esquema mais novo é recusado em vez de adivinhado.
    pub fn from_toml(text: &str) -> Result<Config, ConfigError> {
        let config: Config = toml::from_str(text).map_err(ConfigError::Invalid)?;
        if config.schema_version > SCHEMA_VERSION {
            return Err(ConfigError::NewerSchema(config.schema_version));
        }
        Ok(config)
    }

    pub fn to_toml(&self) -> String {
        toml::to_string_pretty(self).expect("config is always serializable")
    }

    /// Tamanho máximo do log em bytes, dentro dos limites aceitos.
    pub fn log_max_bytes(&self) -> u64 {
        self.log.max_size_mb.clamp(MIN_LOG_MB, MAX_LOG_MB) as u64 * 1024 * 1024
    }

    /// Corrige o que viola as regras e garante uma entrada por sensor. Devolve os
    /// sensores cujo intervalo de log precisou ser ajustado, com o novo valor,
    /// para a interface avisar o usuário.
    pub fn normalize(&mut self) -> Vec<(SensorKind, u32)> {
        let fit = |log_s: u32, inspect_s: u32| log_s.max(inspect_s).div_ceil(inspect_s).saturating_mul(inspect_s);
        self.log.max_size_mb = self.log.max_size_mb.clamp(MIN_LOG_MB, MAX_LOG_MB);
        self.defaults.inspect_interval_s = self.defaults.inspect_interval_s.max(1);
        self.defaults.log_interval_s = fit(self.defaults.log_interval_s, self.defaults.inspect_interval_s);

        let mut adjusted = Vec::new();
        for kind in SensorKind::ALL {
            let sensor = self
                .sensors
                .entry(kind.name().to_string())
                .or_insert_with(|| SensorConfig { enabled: kind.enabled_by_default(), ..Default::default() });
            sensor.inspect_interval_s = sensor.inspect_interval_s.map(|s| s.max(1));
            let inspect_s = sensor.inspect_interval_s.unwrap_or(self.defaults.inspect_interval_s);
            let log_s = sensor.log_interval_s.unwrap_or(self.defaults.log_interval_s);
            let fixed = fit(log_s, inspect_s);
            if fixed != log_s {
                sensor.log_interval_s = Some(fixed);
                adjusted.push((kind, fixed));
            }
        }
        adjusted
    }

    /// Configuração de um sensor; sem seção no arquivo, os padrões do tipo.
    pub fn sensor(&self, kind: SensorKind) -> SensorConfig {
        match self.sensors.get(kind.name()) {
            Some(sensor) => sensor.clone(),
            None => SensorConfig { enabled: kind.enabled_by_default(), ..Default::default() },
        }
    }

    pub fn peeks(&self, kind: SensorKind) -> bool {
        self.sensor(kind).peek.unwrap_or(kind.peek_by_default())
    }

    /// Amostragem efetiva dos tipos lidos, já com as regras aplicadas:
    /// inspeção de no mínimo 1 s; log de no mínimo uma inspeção e múltiplo dela
    /// (arredondado para cima). Um sensor é lido se grava no log, aparece na
    /// espiadinha ou tem alerta ligado; só o primeiro caso gera registros.
    pub fn kind_settings(&self) -> HashMap<SensorKind, KindSettings> {
        SensorKind::ALL
            .iter()
            .filter_map(|&kind| {
                let sensor = self.sensor(kind);
                let alerting = self.alerts.iter().any(|rule| rule.enabled && rule.sensor == kind.name());
                if !(sensor.enabled || self.peeks(kind) || alerting) {
                    return None;
                }
                let inspect_s = sensor.inspect_interval_s.unwrap_or(self.defaults.inspect_interval_s).max(1);
                let log_s = sensor.log_interval_s.unwrap_or(self.defaults.log_interval_s).max(inspect_s);
                let log_s = log_s.div_ceil(inspect_s).saturating_mul(inspect_s);
                let method = sensor.method.unwrap_or(self.defaults.method);
                Some((kind, KindSettings { inspect_s, log_s, method, record: sensor.enabled }))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_follow_product_decisions() {
        let config = Config::default();
        let settings = config.kind_settings();
        let mut active: Vec<_> = settings.keys().copied().collect();
        active.sort();
        assert_eq!(
            active,
            [
                SensorKind::CpuTotal,
                SensorKind::RamUsed,
                SensorKind::Commit,
                SensorKind::VolumeUsed,
                SensorKind::GpuTemp
            ]
        );
        assert_eq!(
            settings[&SensorKind::CpuTotal],
            KindSettings { inspect_s: 5, log_s: 60, method: Method::Avg, record: true }
        );
        assert_eq!(config.language, "en");
        assert_eq!(config.log_max_bytes(), 100 * 1024 * 1024);
    }

    #[test]
    fn peek_or_alert_reads_a_sensor_without_logging_it() {
        let config = Config::from_toml(
            r#"
            [sensors.cpu_freq]
            peek = true
            [sensors.gpu_temp]
            enabled = false
            peek = false
            [[alerts]]
            sensor = "net_down"
            trigger = 1000.0
            [[alerts]]
            enabled = false
            sensor = "battery"
            "#,
        )
        .unwrap();
        let settings = config.kind_settings();
        assert!(!settings[&SensorKind::CpuFreq].record);
        assert!(!settings[&SensorKind::NetDown].record);
        assert!(settings[&SensorKind::CpuTotal].record);
        assert!(!settings.contains_key(&SensorKind::GpuTemp));
        assert!(!settings.contains_key(&SensorKind::Battery));
        assert_eq!(config.alerts[0].sustain, 3);
        assert_eq!(Config::from_toml(&config.to_toml()).unwrap(), config);
    }

    #[test]
    fn default_file_roundtrips() {
        let config = Config::default();
        assert_eq!(Config::from_toml(&config.to_toml()).unwrap(), config);
    }

    #[test]
    fn sensor_overrides_and_inherits() {
        let config = Config::from_toml(
            r#"
            [defaults]
            inspect_interval_s = 2
            [sensors.cpu_total]
            enabled = true
            method = "max"
            [sensors.ram_used]
            enabled = true
            inspect_interval_s = 10
            log_interval_s = 30
            [sensors.commit]
            enabled = false
            [sensors.made_up]
            enabled = true
            "#,
        )
        .unwrap();
        let settings = config.kind_settings();
        assert_eq!(settings[&SensorKind::CpuTotal], KindSettings { inspect_s: 2, log_s: 60, method: Method::Max, record: true });
        assert_eq!(settings[&SensorKind::RamUsed], KindSettings { inspect_s: 10, log_s: 30, method: Method::Avg, record: true });
        assert!(!settings.contains_key(&SensorKind::Commit));
        // Sensor ausente do arquivo segue o padrão de fábrica.
        assert!(settings.contains_key(&SensorKind::VolumeUsed));
        assert!(!settings.contains_key(&SensorKind::NetUp));
    }

    #[test]
    fn intervals_are_normalized() {
        let config = Config::from_toml(
            r#"
            [defaults]
            inspect_interval_s = 0
            log_interval_s = 0
            [sensors.cpu_total]
            enabled = true
            [sensors.ram_used]
            enabled = true
            inspect_interval_s = 7
            log_interval_s = 60
            "#,
        )
        .unwrap();
        let settings = config.kind_settings();
        assert_eq!((settings[&SensorKind::CpuTotal].inspect_s, settings[&SensorKind::CpuTotal].log_s), (1, 1));
        assert_eq!((settings[&SensorKind::RamUsed].inspect_s, settings[&SensorKind::RamUsed].log_s), (7, 63));
    }

    #[test]
    fn normalize_adjusts_and_reports() {
        let mut config = Config::from_toml(
            r#"
            [defaults]
            inspect_interval_s = 10
            log_interval_s = 60
            [sensors.cpu_total]
            enabled = true
            log_interval_s = 25
            [sensors.ram_used]
            enabled = true
            inspect_interval_s = 0
            [sensors.commit]
            enabled = true
            inspect_interval_s = 7
            "#,
        )
        .unwrap();
        let adjusted = config.normalize();
        // 25 não é múltiplo de 10; 60 não é múltiplo de 7. RAM (1 s, 60 s) já é válido.
        assert_eq!(adjusted, [(SensorKind::CpuTotal, 30), (SensorKind::Commit, 63)]);
        assert_eq!(config.sensors["ram_used"].inspect_interval_s, Some(1));
        assert_eq!(config.sensors.len(), SensorKind::ALL.len());
        assert!(config.normalize().is_empty());
    }

    #[test]
    fn log_size_is_clamped() {
        let mut config = Config::default();
        config.log.max_size_mb = 0;
        assert_eq!(config.log_max_bytes(), 1024 * 1024);
        config.log.max_size_mb = u32::MAX;
        assert_eq!(config.log_max_bytes(), 16 * 1024 * 1024 * 1024);
    }

    #[test]
    fn invalid_file_is_an_error() {
        assert!(matches!(Config::from_toml("defaults = 3"), Err(ConfigError::Invalid(_))));
    }

    #[test]
    fn neighbouring_versions_with_the_same_schema_are_accepted() {
        // Arquivo de uma versão mais nova: chave e seção que esta não conhece.
        let newer = Config::from_toml("future_option = true\n[future_section]\nvalue = 1\n[log]\nmax_size_mb = 7\n").unwrap();
        assert_eq!(newer.log.max_size_mb, 7);
        // Arquivo de uma versão mais antiga: sem chaves que esta conhece.
        let older = Config::from_toml("schema_version = 1\n").unwrap();
        assert_eq!(older, Config::default());
    }

    #[test]
    fn newer_schema_is_refused() {
        let text = format!("schema_version = {}\n", SCHEMA_VERSION + 1);
        assert!(matches!(Config::from_toml(&text), Err(ConfigError::NewerSchema(v)) if v == SCHEMA_VERSION + 1));
    }
}

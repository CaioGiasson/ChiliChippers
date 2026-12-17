use std::borrow::Cow;

use serde::{Deserialize, Serialize};

/// Tipo de grandeza. O valor numérico é gravado no catálogo do log: nunca reutilizar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u16)]
pub enum SensorKind {
    CpuTotal = 1,
    CpuCore = 2,
    CpuFreq = 3,
    RamUsed = 4,
    Commit = 5,
    VolumeUsed = 6,
    DiskRead = 7,
    DiskWrite = 8,
    NetUp = 9,
    NetDown = 10,
    GpuTemp = 11,
    GpuUsage = 12,
    GpuMemory = 13,
    Battery = 14,
    CpuTemp = 15,
}

impl SensorKind {
    pub const ALL: [SensorKind; 15] = [
        SensorKind::CpuTotal,
        SensorKind::CpuCore,
        SensorKind::CpuFreq,
        SensorKind::RamUsed,
        SensorKind::Commit,
        SensorKind::VolumeUsed,
        SensorKind::DiskRead,
        SensorKind::DiskWrite,
        SensorKind::NetUp,
        SensorKind::NetDown,
        SensorKind::GpuTemp,
        SensorKind::GpuUsage,
        SensorKind::GpuMemory,
        SensorKind::Battery,
        SensorKind::CpuTemp,
    ];

    /// Nome da seção em `[sensors.<nome>]` no arquivo de configuração.
    pub fn name(self) -> &'static str {
        match self {
            SensorKind::CpuTotal => "cpu_total",
            SensorKind::CpuCore => "cpu_core",
            SensorKind::CpuFreq => "cpu_freq",
            SensorKind::RamUsed => "ram_used",
            SensorKind::Commit => "commit",
            SensorKind::VolumeUsed => "volume_used",
            SensorKind::DiskRead => "disk_read",
            SensorKind::DiskWrite => "disk_write",
            SensorKind::NetUp => "net_up",
            SensorKind::NetDown => "net_down",
            SensorKind::GpuTemp => "gpu_temp",
            SensorKind::GpuUsage => "gpu_usage",
            SensorKind::GpuMemory => "gpu_memory",
            SensorKind::Battery => "battery",
            SensorKind::CpuTemp => "cpu_temp",
        }
    }

    pub fn from_name(name: &str) -> Option<SensorKind> {
        SensorKind::ALL.into_iter().find(|k| k.name() == name)
    }

    pub fn from_code(code: u16) -> Option<SensorKind> {
        SensorKind::ALL.into_iter().find(|&k| k as u16 == code)
    }

    pub fn enabled_by_default(self) -> bool {
        matches!(
            self,
            SensorKind::CpuTotal
                | SensorKind::RamUsed
                | SensorKind::Commit
                | SensorKind::VolumeUsed
                | SensorKind::GpuTemp
        )
    }

    /// Unidade em que o sensor é lido (e em que os limites de alerta são digitados).
    pub fn unit(self) -> Unit {
        match self {
            SensorKind::CpuTotal
            | SensorKind::CpuCore
            | SensorKind::VolumeUsed
            | SensorKind::GpuUsage
            | SensorKind::Battery => Unit::Percent,
            SensorKind::CpuFreq => Unit::Mhz,
            SensorKind::RamUsed | SensorKind::Commit | SensorKind::GpuMemory => Unit::MiB,
            SensorKind::DiskRead | SensorKind::DiskWrite => Unit::MiBPerSec,
            SensorKind::NetUp | SensorKind::NetDown => Unit::BytesPerSec,
            SensorKind::GpuTemp | SensorKind::CpuTemp => Unit::Celsius,
        }
    }

    /// Aparece na espiadinha enquanto o usuário não escolher.
    pub fn peek_by_default(self) -> bool {
        matches!(self, SensorKind::CpuTotal | SensorKind::RamUsed | SensorKind::GpuTemp)
    }
}

/// Unidade do valor. O valor numérico é gravado no catálogo do log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Unit {
    Percent = 1,
    Mhz = 2,
    MiB = 3,
    MiBPerSec = 4,
    BytesPerSec = 5,
    Celsius = 6,
}

impl Unit {
    pub const ALL: [Unit; 6] =
        [Unit::Percent, Unit::Mhz, Unit::MiB, Unit::MiBPerSec, Unit::BytesPerSec, Unit::Celsius];

    pub fn from_code(code: u8) -> Option<Unit> {
        Unit::ALL.into_iter().find(|&u| u as u8 == code)
    }

    /// Símbolo usado na exportação.
    pub fn symbol(self) -> &'static str {
        match self {
            Unit::Percent => "%",
            Unit::Mhz => "MHz",
            Unit::MiB => "MiB",
            Unit::MiBPerSec => "MiB/s",
            Unit::BytesPerSec => "B/s",
            Unit::Celsius => "C",
        }
    }

    /// Valor legível para a tela, escolhendo o múltiplo mais cômodo.
    pub fn format(self, value: f32) -> String {
        match self {
            Unit::Percent => format!("{value:.1} %"),
            Unit::Mhz => format!("{value:.0} MHz"),
            Unit::MiB if value >= 1024.0 => format!("{:.1} GB", value / 1024.0),
            Unit::MiB => format!("{value:.0} MB"),
            Unit::MiBPerSec => format!("{value:.2} MB/s"),
            Unit::BytesPerSec if value >= 1_048_576.0 => format!("{:.2} MB/s", value / 1_048_576.0),
            Unit::BytesPerSec => format!("{:.1} KB/s", value / 1024.0),
            Unit::Celsius => format!("{value:.0} °C"),
        }
    }
}

/// Como as leituras de um intervalo de log viram um valor só.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Method {
    #[default]
    Avg,
    Min,
    Max,
}

impl Method {
    /// Código gravado no catálogo do log.
    pub fn code(self) -> u8 {
        match self {
            Method::Avg => 0,
            Method::Min => 1,
            Method::Max => 2,
        }
    }
}

/// Uma leitura instantânea.
#[derive(Debug, Clone)]
pub struct Sample {
    pub kind: SensorKind,
    /// Id estável da instância (núcleo, volume, interface); zeros quando só há uma.
    pub instance: [u8; 16],
    pub unit: Unit,
    pub label: Cow<'static, str>,
    pub value: f32,
}

/// Uma chamada ao sistema operacional, que pode render leituras de vários tipos.
pub trait Source: Send {
    fn kinds(&self) -> &'static [SensorKind];

    /// Acrescenta as leituras disponíveis. Falha de leitura é ausência de amostra,
    /// nunca um valor inventado.
    fn sample(&mut self, out: &mut Vec<Sample>);

    /// Descarta contadores anteriores (fontes de taxa) após uma lacuna.
    fn reset(&mut self) {}

    /// Avisa quais dos tipos da fonte estão em uso, para ela pular o trabalho dos demais.
    fn set_active(&mut self, _kinds: &[SensorKind]) {}
}

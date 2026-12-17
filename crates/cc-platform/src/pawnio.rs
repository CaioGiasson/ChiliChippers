//! Temperatura da CPU pelo driver PawnIO (https://pawnio.eu), só quando o usuário
//! o instalou. É o único sensor que depende de driver de terceiros e de
//! administrador; sem um dos dois, a fonte simplesmente não rende leitura.
//!
//! O driver executa módulos assinados pelo autor dele. O módulo usado aqui,
//! `IntelMSR`, só permite ler uma lista fixa de registradores; deste lado só
//! são pedidos os três de temperatura. Processadores AMD ainda não são lidos.

use std::time::{Duration, Instant};
use std::{mem, ptr};

use cc_core::{Sample, SensorKind, Source, Unit};
use windows_sys::core::w;
use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
use windows_sys::Win32::System::IO::DeviceIoControl;

/// Módulo oficial, release 0.2.12 de https://github.com/namazso/PawnIO.Modules (LGPL-2.1).
const INTEL_MSR_MODULE: &[u8] = include_bytes!("../../../third_party/pawnio/IntelMSR.bin");

/// `CTL_CODE(41394, função, METHOD_BUFFERED, FILE_ANY_ACCESS)`, de `pawnio_um.h`.
const fn ioctl(function: u32) -> u32 {
    (41394 << 16) | (function << 2)
}
const IOCTL_LOAD_BINARY: u32 = ioctl(0x821);
const IOCTL_EXECUTE_FN: u32 = ioctl(0x841);
/// O nome da função ocupa um campo fixo no começo do pedido.
const FUNCTION_NAME_LENGTH: usize = 32;

const MSR_TEMPERATURE_TARGET: u64 = 0x1A2;
const MSR_THERM_STATUS: u64 = 0x19C;
const MSR_PACKAGE_THERM_STATUS: u64 = 0x1B1;
/// Usado quando o processador não informa o próprio limite.
const DEFAULT_TJ_MAX: f64 = 100.0;

/// De quanto em quanto tempo se tenta de novo abrir um driver que não respondeu.
const RETRY_AFTER: Duration = Duration::from_secs(60);

/// O instalador do PawnIO registra a desinstalação nesta chave.
pub fn pawnio_installed() -> bool {
    let mut bytes = 0u32;
    // SAFETY: chave e valor são literais `w!` terminados em NUL; o buffer de dados é nulo, caso em
    // que a API só grava o tamanho necessário em `bytes`, que é um local válido.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\PawnIO"),
            w!("InstallLocation"),
            RRF_RT_REG_SZ,
            ptr::null_mut(),
            ptr::null_mut(),
            &mut bytes,
        )
    };
    status == 0
}

/// Pedido de execução: nome da função em campo fixo, seguido dos argumentos.
fn execute_request(function: &str, arguments: &[u64]) -> Vec<u8> {
    let mut request = vec![0u8; FUNCTION_NAME_LENGTH];
    let name = &function.as_bytes()[..function.len().min(FUNCTION_NAME_LENGTH - 1)];
    request[..name.len()].copy_from_slice(name);
    for argument in arguments {
        request.extend(argument.to_le_bytes());
    }
    request
}

/// Limite térmico do processador (TjMax), em °C.
fn tj_max(temperature_target: u64) -> f64 {
    match (temperature_target >> 16) & 0xFF {
        0 => DEFAULT_TJ_MAX,
        degrees => degrees as f64,
    }
}

/// Os registradores informam a distância até o limite, não a temperatura.
/// O bit 31 diz se a leitura é válida.
fn celsius(therm_status: u64, tj_max: f64) -> Option<f64> {
    (therm_status & (1 << 31) != 0).then_some(tj_max - ((therm_status >> 16) & 0x7F) as f64)
}

struct Driver(HANDLE);

// O handle só é usado pela thread de amostragem.
// SAFETY: um handle de dispositivo do kernel não tem afinidade de thread, e `Driver` não é `Sync`
// nem `Clone`: mover o valor leva o único acesso ao handle para a outra thread.
unsafe impl Send for Driver {}

impl Driver {
    fn open() -> Option<Driver> {
        // SAFETY: o caminho é um literal `w!` terminado em NUL; os atributos de segurança e o
        // arquivo-modelo são opcionais e vão nulos.
        let handle = unsafe {
            CreateFileW(
                w!("\\\\?\\GLOBALROOT\\Device\\PawnIO"),
                GENERIC_READ | GENERIC_WRITE,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                ptr::null(),
                OPEN_EXISTING,
                0,
                ptr::null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return None;
        }
        let driver = Driver(handle);
        let mut returned = 0u32;
        // SAFETY: `driver.0` acabou de ser aberto e conferido contra `INVALID_HANDLE_VALUE`; a entrada
        // é o módulo estático com o tamanho exato dele, não há buffer de saída (nulo, tamanho 0) e o
        // handle é síncrono, então `OVERLAPPED` nulo é permitido.
        let loaded = unsafe {
            DeviceIoControl(
                driver.0,
                IOCTL_LOAD_BINARY,
                INTEL_MSR_MODULE.as_ptr().cast(),
                INTEL_MSR_MODULE.len() as u32,
                ptr::null_mut(),
                0,
                &mut returned,
                ptr::null_mut(),
            )
        };
        (loaded != 0).then_some(driver)
    }

    fn read_msr(&self, msr: u64) -> Option<u64> {
        let request = execute_request("ioctl_read_msr", &[msr]);
        let mut value = 0u64;
        let mut returned = 0u32;
        // SAFETY: `self.0` fica aberto enquanto o `Driver` existe; `request` vive até o fim da chamada
        // e vai com o tamanho real dele; a saída é o `u64` local `value`, com 8 bytes informados.
        let done = unsafe {
            DeviceIoControl(
                self.0,
                IOCTL_EXECUTE_FN,
                request.as_ptr().cast(),
                request.len() as u32,
                (&mut value as *mut u64).cast(),
                mem::size_of::<u64>() as u32,
                &mut returned,
                ptr::null_mut(),
            )
        };
        (done != 0 && returned as usize == mem::size_of::<u64>()).then_some(value)
    }
}

impl Drop for Driver {
    fn drop(&mut self) {
        // SAFETY: um `Driver` só é construído em `open`, com handle válido, e o `Drop` roda uma
        // única vez: o handle está aberto e não é fechado em nenhum outro lugar.
        unsafe { CloseHandle(self.0) };
    }
}

/// Temperatura do encapsulamento do processador; nos modelos antigos, que não a
/// informam, a do núcleo em que a leitura rodou.
#[derive(Default)]
pub struct CpuTemperature {
    active: bool,
    driver: Option<Driver>,
    tj_max: f64,
    tried_at: Option<Instant>,
}

impl Source for CpuTemperature {
    fn kinds(&self) -> &'static [SensorKind] {
        &[SensorKind::CpuTemp]
    }

    fn set_active(&mut self, kinds: &[SensorKind]) {
        self.active = kinds.contains(&SensorKind::CpuTemp);
    }

    fn sample(&mut self, out: &mut Vec<Sample>) {
        if !self.active {
            return;
        }
        if self.driver.is_none() {
            let now = Instant::now();
            if self.tried_at.is_some_and(|at| now.duration_since(at) < RETRY_AFTER) {
                return;
            }
            self.tried_at = Some(now);
            self.driver = Driver::open();
            if let Some(driver) = &self.driver {
                self.tj_max = driver.read_msr(MSR_TEMPERATURE_TARGET).map_or(DEFAULT_TJ_MAX, tj_max);
            }
        }
        let Some(driver) = &self.driver else { return };
        let reading = [MSR_PACKAGE_THERM_STATUS, MSR_THERM_STATUS]
            .into_iter()
            .find_map(|msr| celsius(driver.read_msr(msr)?, self.tj_max));
        match reading {
            Some(degrees) => out.push(Sample {
                kind: SensorKind::CpuTemp,
                instance: [0; 16],
                unit: Unit::Celsius,
                label: "CPU temperature".into(),
                value: degrees as f32,
            }),
            // Driver removido ou parado com o programa aberto: tenta reabrir mais tarde.
            None => self.driver = None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ioctl_codes_match_the_driver_header() {
        assert_eq!(IOCTL_LOAD_BINARY, 0xA1B2_2084);
        assert_eq!(IOCTL_EXECUTE_FN, 0xA1B2_2104);
    }

    #[test]
    fn request_is_a_fixed_name_field_then_the_arguments() {
        let request = execute_request("ioctl_read_msr", &[0x1B1]);
        assert_eq!(request.len(), 40);
        assert_eq!(&request[..14], b"ioctl_read_msr");
        assert!(request[14..32].iter().all(|&b| b == 0));
        assert_eq!(request[32..], 0x1B1u64.to_le_bytes());
    }

    #[test]
    fn temperature_is_the_distance_below_tj_max() {
        // TjMax 100 °C nos bits 16 a 23.
        assert_eq!(tj_max(100 << 16), 100.0);
        assert_eq!(tj_max(0), DEFAULT_TJ_MAX);
        // Leitura válida, 42 graus abaixo do limite.
        assert_eq!(celsius((1 << 31) | (42 << 16), 100.0), Some(58.0));
        assert_eq!(celsius(42 << 16, 100.0), None);
    }

    #[test]
    fn module_is_the_pinned_release() {
        assert_eq!(INTEL_MSR_MODULE.len(), 5452);
    }

    /// Sem o driver ou sem administrador não há leitura, e nada quebra.
    #[test]
    fn reads_nothing_without_the_driver() {
        let mut source = CpuTemperature::default();
        source.set_active(&[SensorKind::CpuTemp]);
        let mut out = Vec::new();
        source.sample(&mut out);
        for reading in &out {
            println!("CpuTemp = {} °C", reading.value);
            assert!((0.0..=125.0).contains(&reading.value));
        }
    }
}

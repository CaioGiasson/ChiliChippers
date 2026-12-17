//! Fontes de sensores do Windows que não exigem administrador nem driver.
//! As APIs de disco, núcleo e frequência foram conferidas sem elevação em
//! `spikes/slice-0/RESULTADO.md`.

use std::collections::HashMap;
use std::ffi::c_void;
use std::time::{Duration, Instant};
use std::{mem, ptr, slice};

use cc_core::{Sample, SensorKind, Source, Unit};
use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    FreeMibTable, GetIfEntry2, GetIfTable2, IF_TYPE_SOFTWARE_LOOPBACK, MIB_IF_ROW2, MIB_IF_TABLE2,
};
use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeNameForVolumeMountPointW,
    FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows_sys::Win32::System::Ioctl::{DISK_PERFORMANCE, IOCTL_DISK_PERFORMANCE};
use windows_sys::Win32::System::SystemInformation::{
    GetSystemInfo, GlobalMemoryStatusEx, MEMORYSTATUSEX, SYSTEM_INFO,
};
use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows_sys::Win32::System::Threading::GetSystemTimes;
use windows_sys::Win32::System::IO::DeviceIoControl;

const MIB: f64 = 1024.0 * 1024.0;
const DRIVE_FIXED: u32 = 3;
const SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION: i32 = 8;
const PROCESSOR_INFORMATION: i32 = 11;
const STATUS_INFO_LENGTH_MISMATCH: i32 = 0xC000_0004u32 as i32;
const MAX_PROCESSORS: usize = 4096;

#[link(name = "ntdll")]
extern "system" {
    fn NtQuerySystemInformation(class: i32, info: *mut c_void, length: u32, returned: *mut u32) -> i32;
}

#[link(name = "powrprof")]
extern "system" {
    fn CallNtPowerInformation(
        level: i32,
        input: *const c_void,
        input_length: u32,
        output: *mut c_void,
        output_length: u32,
    ) -> i32;
}

pub fn sources() -> Vec<Box<dyn Source>> {
    vec![
        Box::new(CpuTotal::default()),
        Box::new(CpuCores::default()),
        Box::new(CpuFrequency),
        Box::new(Memory),
        Box::new(VolumeSpace::default()),
        Box::new(DiskIo::default()),
        Box::new(Network::default()),
        Box::new(crate::gpu::Gpu::default()),
        Box::new(Battery),
        Box::new(crate::pawnio::CpuTemperature::default()),
    ]
}

fn sample(kind: SensorKind, instance: [u8; 16], unit: Unit, label: impl Into<String>, value: f64) -> Sample {
    Sample { kind, instance, unit, label: label.into().into(), value: value as f32 }
}

/// Fração ocupada entre duas leituras de tempos acumulados, em %.
/// O tempo "total" (kernel + user) inclui o ocioso.
fn busy_percent(idle: (u64, u64), total: (u64, u64)) -> Option<f64> {
    // Contador que não avançou ou regrediu: não há taxa a calcular.
    if total.1 <= total.0 || idle.1 < idle.0 {
        return None;
    }
    let busy = 1.0 - (idle.1 - idle.0) as f64 / (total.1 - total.0) as f64;
    Some(busy.clamp(0.0, 1.0) * 100.0)
}

/// Uso total de CPU por `GetSystemTimes`.
#[derive(Default)]
struct CpuTotal {
    previous: Option<(u64, u64)>,
}

impl Source for CpuTotal {
    fn kinds(&self) -> &'static [SensorKind] {
        &[SensorKind::CpuTotal]
    }

    fn sample(&mut self, out: &mut Vec<Sample>) {
        let empty = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        let (mut idle, mut kernel, mut user) = (empty, empty, empty);
        // SAFETY: os três ponteiros de saída vêm de `FILETIME` locais, distintos e vivos na chamada.
        if unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) } == 0 {
            return;
        }
        let idle = ticks(idle);
        let total = ticks(kernel) + ticks(user);
        if let Some((prev_idle, prev_total)) = self.previous.replace((idle, total)) {
            if let Some(busy) = busy_percent((prev_idle, idle), (prev_total, total)) {
                out.push(sample(SensorKind::CpuTotal, [0; 16], Unit::Percent, "CPU total", busy));
            }
        }
    }

    fn reset(&mut self) {
        self.previous = None;
    }
}

fn ticks(time: FILETIME) -> u64 {
    (time.dwHighDateTime as u64) << 32 | time.dwLowDateTime as u64
}

/// `SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION`: 48 bytes por processador lógico.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ProcessorTimes {
    idle: i64,
    kernel: i64,
    user: i64,
    dpc: i64,
    interrupt: i64,
    interrupt_count: u32,
}

/// Uso por núcleo lógico. Cobre só o grupo de processadores da thread (até 64).
#[derive(Default)]
struct CpuCores {
    buffer: Vec<ProcessorTimes>,
    previous: Vec<(u64, u64)>,
}

impl Source for CpuCores {
    fn kinds(&self) -> &'static [SensorKind] {
        &[SensorKind::CpuCore]
    }

    fn sample(&mut self, out: &mut Vec<Sample>) {
        if self.buffer.is_empty() {
            self.buffer.resize(64, ProcessorTimes::default());
        }
        let count = loop {
            let bytes = (self.buffer.len() * mem::size_of::<ProcessorTimes>()) as u32;
            let mut returned = 0u32;
            // SAFETY: o destino é o `Vec` de `self.buffer` e `bytes` é o tamanho dele em bytes, então o
            // kernel não escreve além; `ProcessorTimes` é `repr(C)` só de inteiros, válido com qualquer bit.
            let status = unsafe {
                NtQuerySystemInformation(
                    SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION,
                    self.buffer.as_mut_ptr().cast(),
                    bytes,
                    &mut returned,
                )
            };
            if status == STATUS_INFO_LENGTH_MISMATCH && self.buffer.len() < MAX_PROCESSORS {
                self.buffer.resize(self.buffer.len() * 2, ProcessorTimes::default());
                continue;
            }
            if status < 0 {
                return;
            }
            break returned as usize / mem::size_of::<ProcessorTimes>();
        };

        let current: Vec<(u64, u64)> =
            self.buffer[..count].iter().map(|t| (t.idle as u64, (t.kernel + t.user) as u64)).collect();
        // Número de núcleos mudou: os índices deixam de ser comparáveis; rearma.
        if self.previous.len() == current.len() {
            for (index, (&(prev_idle, prev_total), &(idle, total))) in self.previous.iter().zip(&current).enumerate() {
                if let Some(busy) = busy_percent((prev_idle, idle), (prev_total, total)) {
                    let mut instance = [0u8; 16];
                    instance[..4].copy_from_slice(&(index as u32).to_le_bytes());
                    out.push(sample(SensorKind::CpuCore, instance, Unit::Percent, format!("CPU core {index}"), busy));
                }
            }
        }
        self.previous = current;
    }

    fn reset(&mut self) {
        self.previous.clear();
    }
}

/// `PROCESSOR_POWER_INFORMATION`.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ProcessorPower {
    number: u32,
    max_mhz: u32,
    current_mhz: u32,
    mhz_limit: u32,
    max_idle_state: u32,
    current_idle_state: u32,
}

/// Média de `CurrentMhz` entre os núcleos. Reflete o throttle, não o turbo:
/// o valor não passa do nominal.
struct CpuFrequency;

impl Source for CpuFrequency {
    fn kinds(&self) -> &'static [SensorKind] {
        &[SensorKind::CpuFreq]
    }

    fn sample(&mut self, out: &mut Vec<Sample>) {
        // SAFETY: `SYSTEM_INFO` só tem inteiros e ponteiros crus, para os quais nulo é válido.
        let mut info: SYSTEM_INFO = unsafe { mem::zeroed() };
        // SAFETY: o ponteiro de saída vem de `info`, local e do tipo exato que a API preenche.
        unsafe { GetSystemInfo(&mut info) };
        let mut cores = vec![ProcessorPower::default(); info.dwNumberOfProcessors.max(1) as usize];
        let bytes = (cores.len() * mem::size_of::<ProcessorPower>()) as u32;
        // SAFETY: não há entrada (nulo, tamanho 0); a saída é o `Vec` `cores` com `bytes` igual ao
        // tamanho dele, e `ProcessorPower` é `repr(C)` com o layout de `PROCESSOR_POWER_INFORMATION`.
        let status =
            unsafe { CallNtPowerInformation(PROCESSOR_INFORMATION, ptr::null(), 0, cores.as_mut_ptr().cast(), bytes) };
        if status != 0 {
            return;
        }
        let sum: u64 = cores.iter().map(|c| c.current_mhz as u64).sum();
        let average = sum as f64 / cores.len() as f64;
        out.push(sample(SensorKind::CpuFreq, [0; 16], Unit::Mhz, "CPU frequency (no turbo)", average));
    }
}

/// RAM em uso e commit, numa chamada só a `GlobalMemoryStatusEx`.
///
/// `GetPerformanceInfo` daria o commit do sistema sem ressalva, mas custa
/// milissegundos (medido: ~8 ms contra ~2 µs). Aqui o commit é
/// `ullTotalPageFile - ullAvailPageFile`, que só difere do valor do sistema
/// quando o processo roda dentro de um job com limite de memória.
struct Memory;

impl Source for Memory {
    fn kinds(&self) -> &'static [SensorKind] {
        &[SensorKind::RamUsed, SensorKind::Commit]
    }

    fn sample(&mut self, out: &mut Vec<Sample>) {
        // SAFETY: `MEMORYSTATUSEX` só tem campos inteiros; tudo zero é um valor válido.
        let mut status: MEMORYSTATUSEX = unsafe { mem::zeroed() };
        status.dwLength = mem::size_of::<MEMORYSTATUSEX>() as u32;
        // SAFETY: `status` é local e `dwLength` já traz o tamanho da struct, como a API exige.
        if unsafe { GlobalMemoryStatusEx(&mut status) } == 0 {
            return;
        }
        let used = status.ullTotalPhys.saturating_sub(status.ullAvailPhys) as f64 / MIB;
        let commit = status.ullTotalPageFile.saturating_sub(status.ullAvailPageFile) as f64 / MIB;
        out.push(sample(SensorKind::RamUsed, [0; 16], Unit::MiB, "RAM used", used));
        out.push(sample(SensorKind::Commit, [0; 16], Unit::MiB, "Commit", commit));
    }
}

/// Um volume fixo com letra.
#[derive(Clone)]
struct Volume {
    /// "C:\" em UTF-16, terminado em zero.
    root: [u16; 4],
    /// GUID do volume: não muda se a letra mudar.
    key: [u8; 16],
    label: String,
}

/// Volumes fixos presentes. Só reenumera quando o conjunto de letras muda.
#[derive(Default)]
struct VolumeList {
    mask: u32,
    volumes: Vec<Volume>,
}

impl VolumeList {
    /// Devolve `true` quando a lista foi refeita.
    fn refresh(&mut self) -> bool {
        // SAFETY: a função não recebe argumentos nem tem pré-condição; só devolve a máscara de letras.
        let mask = unsafe { GetLogicalDrives() };
        if mask == self.mask {
            return false;
        }
        self.mask = mask;
        self.volumes = (0..26u16)
            .filter(|bit| mask & (1 << bit) != 0)
            .filter_map(|bit| {
                let letter = b'A' as u16 + bit;
                let root = [letter, b':' as u16, b'\\' as u16, 0];
                // SAFETY: `root` é um vetor local cujo último elemento é 0: string UTF-16 terminada em NUL.
                if unsafe { GetDriveTypeW(root.as_ptr()) } != DRIVE_FIXED {
                    return None;
                }
                let label = format!("{}:", letter as u8 as char);
                Some(Volume { root, key: volume_key(&root, letter as u8), label })
            })
            .collect();
        true
    }
}

/// GUID de `\\?\Volume{...}\`; sem ele, a letra.
fn volume_key(root: &[u16; 4], letter: u8) -> [u8; 16] {
    let mut name = [0u16; 64];
    let mut key = [0u8; 16];
    key[0] = letter;
    // SAFETY: `root` termina em NUL (montado em `VolumeList::refresh`); `name` é local e o tamanho
    // passado é a capacidade dele em `u16`, a unidade que a API espera.
    if unsafe { GetVolumeNameForVolumeMountPointW(root.as_ptr(), name.as_mut_ptr(), name.len() as u32) } == 0 {
        return key;
    }
    let digits: Vec<u8> = String::from_utf16_lossy(&name)
        .chars()
        .skip_while(|&c| c != '{')
        .take_while(|&c| c != '}')
        .filter_map(|c| c.to_digit(16).map(|d| d as u8))
        .collect();
    if digits.len() == 32 {
        for (byte, pair) in key.iter_mut().zip(digits.chunks(2)) {
            *byte = pair[0] << 4 | pair[1];
        }
    }
    key
}

/// Espaço ocupado por volume, em %.
#[derive(Default)]
struct VolumeSpace {
    list: VolumeList,
}

impl Source for VolumeSpace {
    fn kinds(&self) -> &'static [SensorKind] {
        &[SensorKind::VolumeUsed]
    }

    fn sample(&mut self, out: &mut Vec<Sample>) {
        self.list.refresh();
        for volume in &self.list.volumes {
            let (mut total, mut free) = (0u64, 0u64);
            // SAFETY: `volume.root` termina em NUL por construção; o primeiro ponteiro de saída é
            // opcional e vai nulo, os outros dois vêm dos `u64` locais `total` e `free`.
            let ok = unsafe { GetDiskFreeSpaceExW(volume.root.as_ptr(), ptr::null_mut(), &mut total, &mut free) };
            if ok != 0 && total > 0 {
                let used = total.saturating_sub(free) as f64 / total as f64 * 100.0;
                out.push(sample(SensorKind::VolumeUsed, volume.key, Unit::Percent, volume.label.as_str(), used));
            }
        }
    }
}

struct Drive {
    volume: Volume,
    /// `HANDLE` guardado como inteiro para a fonte poder mudar de thread; 0 = fechado.
    handle: isize,
    previous: Option<(i64, i64)>,
}

impl Drive {
    /// Abre `\\.\C:` com acesso 0: basta para o IOCTL e não exige administrador.
    fn open(&mut self) -> bool {
        if self.handle == 0 {
            let path = [b'\\' as u16, b'\\' as u16, b'.' as u16, b'\\' as u16, self.volume.root[0], b':' as u16, 0];
            // SAFETY: `path` é um vetor local cujo último elemento é 0 (string terminada em NUL); os
            // atributos de segurança e o arquivo-modelo são opcionais e vão nulos.
            let handle = unsafe {
                CreateFileW(
                    path.as_ptr(),
                    0,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    ptr::null(),
                    OPEN_EXISTING,
                    0,
                    ptr::null_mut(),
                )
            };
            if handle != INVALID_HANDLE_VALUE {
                self.handle = handle as isize;
            }
        }
        self.handle != 0
    }

    fn close(&mut self) {
        if self.handle != 0 {
            // SAFETY: `handle` diferente de 0 só é gravado em `open`, a partir de um `CreateFileW` que deu
            // certo, e é zerado logo abaixo: o handle está aberto e é fechado uma única vez.
            unsafe { CloseHandle(self.handle as HANDLE) };
            self.handle = 0;
        }
        self.previous = None;
    }

    fn counters(&mut self) -> Option<(i64, i64)> {
        if !self.open() {
            return None;
        }
        // SAFETY: `DISK_PERFORMANCE` só tem inteiros e um vetor de `u16`; tudo zero é um valor válido.
        let mut performance: DISK_PERFORMANCE = unsafe { mem::zeroed() };
        let mut returned = 0u32;
        // SAFETY: `self.open()` acabou de garantir o handle aberto; não há entrada (nulo, tamanho 0), a
        // saída é `performance` com o tamanho exato da struct, e o handle é síncrono (`OVERLAPPED` nulo).
        let ok = unsafe {
            DeviceIoControl(
                self.handle as HANDLE,
                IOCTL_DISK_PERFORMANCE,
                ptr::null(),
                0,
                (&mut performance as *mut DISK_PERFORMANCE).cast(),
                mem::size_of::<DISK_PERFORMANCE>() as u32,
                &mut returned,
                ptr::null_mut(),
            )
        };
        if ok == 0 {
            // Volume removido ou handle inválido: reabre na próxima leitura.
            self.close();
            return None;
        }
        Some((performance.BytesRead, performance.BytesWritten))
    }
}

impl Drop for Drive {
    fn drop(&mut self) {
        self.close();
    }
}

/// Leitura e escrita por volume, em MiB/s, por `IOCTL_DISK_PERFORMANCE`.
#[derive(Default)]
struct DiskIo {
    list: VolumeList,
    drives: Vec<Drive>,
    last: Option<Instant>,
}

impl Source for DiskIo {
    fn kinds(&self) -> &'static [SensorKind] {
        &[SensorKind::DiskRead, SensorKind::DiskWrite]
    }

    fn sample(&mut self, out: &mut Vec<Sample>) {
        if self.list.refresh() {
            self.drives =
                self.list.volumes.iter().map(|v| Drive { volume: v.clone(), handle: 0, previous: None }).collect();
        }
        let now = Instant::now();
        let elapsed = self.last.replace(now).map(|last| now.duration_since(last).as_secs_f64());
        for drive in &mut self.drives {
            let Some(current) = drive.counters() else { continue };
            let previous = drive.previous.replace(current);
            let (Some((read, written)), Some(seconds)) = (previous, elapsed) else { continue };
            if seconds <= 0.0 || current.0 < read || current.1 < written {
                continue;
            }
            let rate = |delta: i64| delta as f64 / MIB / seconds;
            let label = drive.volume.label.as_str();
            out.push(sample(SensorKind::DiskRead, drive.volume.key, Unit::MiBPerSec, label, rate(current.0 - read)));
            out.push(sample(SensorKind::DiskWrite, drive.volume.key, Unit::MiBPerSec, label, rate(current.1 - written)));
        }
    }

    fn reset(&mut self) {
        self.last = None;
        for drive in &mut self.drives {
            drive.previous = None;
        }
    }
}

/// De quanto em quanto tempo a lista de interfaces físicas é refeita.
const RELIST_INTERFACES_AFTER: Duration = Duration::from_secs(60);

/// Upload e download somados das interfaces físicas ativas, em bytes/s.
/// Interface que aparece ou some entre duas leituras não entra na conta daquele
/// intervalo, então a transição não gera pico artificial.
///
/// Varrer a tabela inteira de interfaces custa ~2 ms; por isso a lista das
/// físicas é guardada e cada leitura consulta só essas.
#[derive(Default)]
struct Network {
    interfaces: Vec<u64>,
    listed_at: Option<Instant>,
    previous: HashMap<u64, (u64, u64)>,
    last: Option<Instant>,
}

/// LUIDs das interfaces de hardware, ligadas ou não: o estado é conferido a cada leitura.
fn hardware_interfaces() -> Vec<u64> {
    let mut table: *mut MIB_IF_TABLE2 = ptr::null_mut();
    // SAFETY: o ponteiro de saída vem de `table`, local; a API só grava nele o endereço da tabela.
    if unsafe { GetIfTable2(&mut table) } != 0 || table.is_null() {
        return Vec::new();
    }
    // SAFETY: `GetIfTable2` deu certo e `table` não é nulo, então aponta para uma tabela com
    // `NumEntries` linhas seguidas; `rows` não é mais usado depois de `FreeMibTable`, chamado uma só vez.
    unsafe {
        let rows = slice::from_raw_parts(ptr::addr_of!((*table).Table).cast::<MIB_IF_ROW2>(), (*table).NumEntries as usize);
        let found = rows
            .iter()
            .filter(|row| row.InterfaceAndOperStatusFlags._bitfield & 1 != 0 && row.Type != IF_TYPE_SOFTWARE_LOOPBACK)
            .map(|row| row.InterfaceLuid.Value)
            .collect();
        FreeMibTable(table.cast());
        found
    }
}

impl Source for Network {
    fn kinds(&self) -> &'static [SensorKind] {
        &[SensorKind::NetUp, SensorKind::NetDown]
    }

    fn sample(&mut self, out: &mut Vec<Sample>) {
        let now = Instant::now();
        if self.listed_at.is_none_or(|at| now.duration_since(at) >= RELIST_INTERFACES_AFTER) {
            self.listed_at = Some(now);
            self.interfaces = hardware_interfaces();
        }

        let mut current = HashMap::new();
        let (mut received, mut sent) = (0u64, 0u64);
        for &luid in &self.interfaces {
            // SAFETY: `MIB_IF_ROW2` só tem inteiros, GUIDs, vetores e uniões de inteiros; tudo zero é válido.
            let mut row: MIB_IF_ROW2 = unsafe { mem::zeroed() };
            row.InterfaceLuid.Value = luid;
            // SAFETY: `row` é local, do tipo exato que a API preenche, e já leva o LUID da consulta.
            if unsafe { GetIfEntry2(&mut row) } != 0 || row.OperStatus != IfOperStatusUp {
                continue;
            }
            current.insert(luid, (row.InOctets, row.OutOctets));
            if let Some(&(prev_in, prev_out)) = self.previous.get(&luid) {
                if row.InOctets >= prev_in && row.OutOctets >= prev_out {
                    received += row.InOctets - prev_in;
                    sent += row.OutOctets - prev_out;
                }
            }
        }
        self.previous = current;

        if let Some(last) = self.last.replace(now) {
            let seconds = now.duration_since(last).as_secs_f64();
            if seconds > 0.0 {
                out.push(sample(SensorKind::NetUp, [0; 16], Unit::BytesPerSec, "Network upload", sent as f64 / seconds));
                out.push(sample(
                    SensorKind::NetDown,
                    [0; 16],
                    Unit::BytesPerSec,
                    "Network download",
                    received as f64 / seconds,
                ));
            }
        }
    }

    fn reset(&mut self) {
        self.previous.clear();
        self.last = None;
        self.listed_at = None;
    }
}
/// Carga da bateria. Máquina sem bateria não rende leitura.
struct Battery;

impl Source for Battery {
    fn kinds(&self) -> &'static [SensorKind] {
        &[SensorKind::Battery]
    }

    fn sample(&mut self, out: &mut Vec<Sample>) {
        const NO_BATTERY: u8 = 128;
        const UNKNOWN: u8 = 255;
        // SAFETY: `SYSTEM_POWER_STATUS` só tem campos inteiros; tudo zero é um valor válido.
        let mut status: SYSTEM_POWER_STATUS = unsafe { mem::zeroed() };
        // SAFETY: o ponteiro de saída vem de `status`, local e do tipo exato que a API preenche.
        if unsafe { GetSystemPowerStatus(&mut status) } == 0 {
            return;
        }
        if status.BatteryFlag & NO_BATTERY != 0 || status.BatteryFlag == UNKNOWN || status.BatteryLifePercent > 100 {
            return;
        }
        out.push(sample(SensorKind::Battery, [0; 16], Unit::Percent, "Battery", status.BatteryLifePercent as f64));
    }
}

/// Quantas instâncias um tipo de sensor tem nesta máquina, para estimar o
/// volume do log antes de o sensor ser lido pela primeira vez.
pub fn instance_count(kind: SensorKind) -> u32 {
    match kind {
        SensorKind::CpuCore => std::thread::available_parallelism().map_or(1, |n| n.get() as u32),
        SensorKind::VolumeUsed | SensorKind::DiskRead | SensorKind::DiskWrite => {
            let mut list = VolumeList::default();
            list.refresh();
            list.volumes.len().max(1) as u32
        }
        _ => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread::sleep;
    use std::time::Duration;

    /// Lê todas as fontes duas vezes (a primeira arma as de taxa) nesta máquina.
    fn read_all() -> Vec<Sample> {
        let mut sources = sources();
        let mut out = Vec::new();
        for source in &mut sources {
            source.sample(&mut out);
        }
        out.clear();
        sleep(Duration::from_millis(300));
        for source in &mut sources {
            source.sample(&mut out);
        }
        out
    }

    fn of(samples: &[Sample], kind: SensorKind) -> Vec<&Sample> {
        samples.iter().filter(|s| s.kind == kind).collect()
    }

    /// Diagnóstico: quanto custa uma leitura de cada fonte nesta máquina.
    #[test]
    fn cost_per_source() {
        for mut source in sources() {
            let mut out = Vec::new();
            source.sample(&mut out);
            let started = std::time::Instant::now();
            for _ in 0..20 {
                out.clear();
                source.sample(&mut out);
            }
            println!("{:?}: {:?} per read, {} values", source.kinds(), started.elapsed() / 20, out.len());
        }
    }
    #[test]
    fn every_kind_reads_without_elevation() {
        let samples = read_all();
        // GPU e bateria dependem do hardware presente; os demais existem em qualquer máquina.
        let hardware = [SensorKind::GpuTemp, SensorKind::GpuUsage, SensorKind::GpuMemory, SensorKind::Battery, SensorKind::CpuTemp];
        for kind in SensorKind::ALL.into_iter().filter(|k| !hardware.contains(k)) {
            assert!(!of(&samples, kind).is_empty(), "{kind:?} produced nothing");
        }
        assert!(samples.iter().all(|s| s.value.is_finite() && s.value >= 0.0));
    }

    #[test]
    fn values_are_plausible() {
        let samples = read_all();
        for kind in [SensorKind::CpuTotal, SensorKind::CpuCore, SensorKind::VolumeUsed] {
            assert!(of(&samples, kind).iter().all(|s| s.value <= 100.0), "{kind:?} above 100%");
        }
        let cores = of(&samples, SensorKind::CpuCore);
        assert_eq!(cores.len(), std::thread::available_parallelism().unwrap().get());
        let mut keys: Vec<_> = cores.iter().map(|s| s.instance).collect();
        keys.dedup();
        assert_eq!(keys.len(), cores.len());
        assert!(of(&samples, SensorKind::CpuFreq)[0].value > 100.0);
        assert!(of(&samples, SensorKind::RamUsed)[0].value > 100.0);
        assert!(of(&samples, SensorKind::Commit)[0].value >= of(&samples, SensorKind::RamUsed)[0].value * 0.5);
        assert_eq!(of(&samples, SensorKind::DiskRead).len(), of(&samples, SensorKind::VolumeUsed).len());
    }

    #[test]
    fn reset_rearms_rate_sources() {
        let mut cpu = CpuTotal::default();
        let mut out = Vec::new();
        cpu.sample(&mut out);
        sleep(Duration::from_millis(50));
        cpu.reset();
        cpu.sample(&mut out);
        assert!(out.is_empty());
    }

    #[test]
    fn busy_percent_rejects_stalled_or_regressed_counters() {
        assert_eq!(busy_percent((0, 25), (0, 100)), Some(75.0));
        assert_eq!(busy_percent((0, 0), (100, 100)), None);
        assert_eq!(busy_percent((50, 10), (0, 100)), None);
    }
}

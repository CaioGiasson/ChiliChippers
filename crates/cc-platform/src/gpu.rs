//! GPU pelo próprio kernel gráfico do Windows (D3DKMT), sem biblioteca de
//! fabricante e sem privilégio elevado: vale para NVIDIA, AMD e Intel.
//! É a mesma origem dos números de GPU do Gerenciador de Tarefas.
//!
//! A temperatura exige driver WDDM 2.4 (Windows 10 1803) ou mais novo; placa
//! que não a informa simplesmente não rende essa leitura.

use std::collections::HashMap;
use std::ffi::c_void;
use std::time::{Duration, Instant};
use std::{mem, ptr};

use cc_core::{Sample, SensorKind, Source, Unit};
use windows_sys::Wdk::Graphics::Direct3D::{
    D3DKMTCloseAdapter, D3DKMTEnumAdapters2, D3DKMTQueryAdapterInfo, D3DKMTQueryStatistics, D3DKMT_ADAPTERINFO,
    D3DKMT_ADAPTERREGISTRYINFO, D3DKMT_ADAPTER_PERFDATA, D3DKMT_CLOSEADAPTER, D3DKMT_ENUMADAPTERS2,
    D3DKMT_QUERYADAPTERINFO, D3DKMT_QUERYSTATISTICS, D3DKMT_QUERYSTATISTICS_ADAPTER, D3DKMT_QUERYSTATISTICS_NODE,
    D3DKMT_QUERYSTATISTICS_SEGMENT, KMTQAITYPE_ADAPTERPERFDATA, KMTQAITYPE_ADAPTERREGISTRYINFO,
    KMTQAITYPE_ADAPTERTYPE,
};
use windows_sys::Win32::Foundation::LUID;

const MIB: f64 = 1024.0 * 1024.0;
/// Bit `SoftwareDevice` de `D3DKMT_ADAPTERTYPE`: adaptador sem hardware (renderizador básico).
const ADAPTER_TYPE_SOFTWARE: u32 = 1 << 2;
const MAX_ADAPTERS: usize = 16;

/// De quanto em quanto tempo a lista de placas é refeita (placa externa, troca de driver).
const REENUMERATE_AFTER: Duration = Duration::from_secs(60);

/// Uma placa com o handle mantido aberto: abrir e identificar a cada leitura
/// custava mais que todas as outras fontes juntas.
struct Adapter {
    handle: CloseOnDrop,
    luid: LUID,
    name: String,
    key: [u8; 16],
    /// Só os nós que já executaram algo. Consultar um nó custa ~0,3 ms e a maioria
    /// (codificadores, cópia, segurança) nunca é usada; os ociosos são reavaliados a
    /// cada reenumeração.
    nodes: Vec<u32>,
    segments: u32,
}

pub struct Gpu {
    adapters: Vec<Adapter>,
    enumerated_at: Option<Instant>,
    /// Tempo de execução acumulado por (adaptador, nó), para derivar o uso.
    running: HashMap<([u8; 16], u32), i64>,
    read_at: Option<Instant>,
    want_temperature: bool,
    want_usage: bool,
    want_memory: bool,
}

impl Default for Gpu {
    fn default() -> Gpu {
        Gpu {
            adapters: Vec::new(),
            enumerated_at: None,
            running: HashMap::new(),
            read_at: None,
            want_temperature: true,
            want_usage: true,
            want_memory: true,
        }
    }
}

impl Gpu {
    fn refresh_adapters(&mut self, now: Instant) {
        if self.enumerated_at.is_some_and(|at| now.duration_since(at) < REENUMERATE_AFTER) {
            return;
        }
        self.enumerated_at = Some(now);
        self.adapters.clear();
        let mut seen_names: HashMap<String, u32> = HashMap::new();
        for info in adapters() {
            let handle = CloseOnDrop(info.hAdapter);
            let mut kind = 0u32;
            // SAFETY: `u32` aceita qualquer padrão de bits.
            if !unsafe { query_adapter(handle.0, KMTQAITYPE_ADAPTERTYPE, &mut kind) } || kind & ADAPTER_TYPE_SOFTWARE != 0 {
                continue;
            }
            let name = adapter_name(handle.0);
            let ordinal = seen_names.entry(name.clone()).or_default();
            let key = instance_key(&name, *ordinal);
            *ordinal += 1;
            let (nodes, segments) = match statistics(info.AdapterLuid, D3DKMT_QUERYSTATISTICS_ADAPTER, 0) {
                // SAFETY: a consulta foi do tipo ADAPTER e deu certo, então `AdapterInformation` é o
                // membro que o kernel preencheu; a união só tem inteiros, válidos com qualquer bit.
                Some(stats) => unsafe {
                    (stats.QueryResult.AdapterInformation.NodeCount, stats.QueryResult.AdapterInformation.NbSegments)
                },
                None => (0, 0),
            };
            let nodes = (0..nodes)
                .filter(|&node| {
                    // SAFETY: a consulta foi do tipo NODE e deu certo, então `NodeInformation` é o
                    // membro que o kernel preencheu; a união só tem inteiros, válidos com qualquer bit.
                    statistics(info.AdapterLuid, D3DKMT_QUERYSTATISTICS_NODE, node).is_some_and(|stats| unsafe {
                        stats.QueryResult.NodeInformation.GlobalInformation.RunningTime > 0
                    })
                })
                .collect();
            self.adapters.push(Adapter { handle, luid: info.AdapterLuid, name, key, nodes, segments });
        }
    }
}

impl Source for Gpu {
    fn kinds(&self) -> &'static [SensorKind] {
        &[SensorKind::GpuTemp, SensorKind::GpuUsage, SensorKind::GpuMemory]
    }

    fn set_active(&mut self, kinds: &[SensorKind]) {
        self.want_temperature = kinds.contains(&SensorKind::GpuTemp);
        self.want_usage = kinds.contains(&SensorKind::GpuUsage);
        self.want_memory = kinds.contains(&SensorKind::GpuMemory);
    }

    fn sample(&mut self, out: &mut Vec<Sample>) {
        let now = Instant::now();
        self.refresh_adapters(now);
        // RunningTime vem em unidades de 100 ns.
        let elapsed = self.read_at.replace(now).map(|before| now.duration_since(before).as_secs_f64() * 1e7);

        for adapter in &self.adapters {
            let push = |out: &mut Vec<Sample>, kind, unit, value: f64| {
                let label = adapter.name.clone().into();
                out.push(Sample { kind, instance: adapter.key, unit, label, value: value as f32 });
            };

            if self.want_temperature {
                // SAFETY: `D3DKMT_ADAPTER_PERFDATA` só tem campos inteiros; tudo zero é um valor válido.
                let mut perf: D3DKMT_ADAPTER_PERFDATA = unsafe { mem::zeroed() };
                // Temperatura em décimos de grau; zero significa "o driver não informa".
                // SAFETY: a estrutura só tem inteiros, então qualquer conteúdo gravado pelo kernel é válido.
                let answered = unsafe { query_adapter(adapter.handle.0, KMTQAITYPE_ADAPTERPERFDATA, &mut perf) };
                if answered && perf.Temperature > 0 {
                    push(out, SensorKind::GpuTemp, Unit::Celsius, perf.Temperature as f64 / 10.0);
                }
            }

            if self.want_usage {
                // Uso: fração do intervalo em que o nó mais ocupado esteve executando.
                let mut busiest = None::<f64>;
                for &node in &adapter.nodes {
                    let Some(stats) = statistics(adapter.luid, D3DKMT_QUERYSTATISTICS_NODE, node) else { continue };
                    // SAFETY: a consulta foi do tipo NODE e deu certo, então `NodeInformation` é o
                    // membro que o kernel preencheu; a união só tem inteiros, válidos com qualquer bit.
                    let total = unsafe { stats.QueryResult.NodeInformation.GlobalInformation.RunningTime };
                    let previous = self.running.insert((adapter.key, node), total);
                    if let (Some(previous), Some(elapsed)) = (previous, elapsed) {
                        if total >= previous && elapsed > 0.0 {
                            let share = ((total - previous) as f64 / elapsed * 100.0).min(100.0);
                            busiest = Some(busiest.map_or(share, |b| b.max(share)));
                        }
                    }
                }
                if let Some(usage) = busiest {
                    push(out, SensorKind::GpuUsage, Unit::Percent, usage);
                }
            }

            if self.want_memory {
                // Memória dedicada: segmentos que não são "aperture" (memória do sistema compartilhada).
                let mut dedicated = None::<u64>;
                for segment in 0..adapter.segments {
                    let Some(stats) = statistics(adapter.luid, D3DKMT_QUERYSTATISTICS_SEGMENT, segment) else {
                        continue;
                    };
                    // SAFETY: a consulta foi do tipo SEGMENT e deu certo, então `SegmentInformation` é o
                    // membro que o kernel preencheu; a referência não sobrevive a `stats`, que é local.
                    let segment_info = unsafe { &stats.QueryResult.SegmentInformation };
                    if segment_info.Aperture == 0 {
                        dedicated = Some(dedicated.unwrap_or(0) + segment_info.BytesResident);
                    }
                }
                if let Some(bytes) = dedicated {
                    push(out, SensorKind::GpuMemory, Unit::MiB, bytes as f64 / MIB);
                }
            }
        }
    }

    fn reset(&mut self) {
        self.running.clear();
        self.read_at = None;
        // Depois de uma suspensão a placa pode ter mudado.
        self.enumerated_at = None;
    }
}
struct CloseOnDrop(u32);

impl Drop for CloseOnDrop {
    fn drop(&mut self) {
        // SAFETY: o handle veio aberto de `D3DKMTEnumAdapters2` e cada um é embrulhado num único
        // `CloseOnDrop`, então é fechado uma só vez; a struct do pedido vive até o fim da chamada.
        unsafe { D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER { hAdapter: self.0 }) };
    }
}

/// Os handles devolvidos estão abertos: quem chama fecha cada um.
fn adapters() -> Vec<D3DKMT_ADAPTERINFO> {
    // SAFETY: `D3DKMT_ADAPTERINFO` só tem inteiros (handle, LUID, contadores); tudo zero é válido.
    let mut list: [D3DKMT_ADAPTERINFO; MAX_ADAPTERS] = unsafe { mem::zeroed() };
    let mut request = D3DKMT_ENUMADAPTERS2 { NumAdapters: MAX_ADAPTERS as u32, pAdapters: list.as_mut_ptr() };
    // SAFETY: `pAdapters` aponta para `list`, que vive até depois da chamada e tem exatamente os
    // `MAX_ADAPTERS` elementos informados em `NumAdapters`.
    if unsafe { D3DKMTEnumAdapters2(&mut request) } < 0 {
        return Vec::new();
    }
    list[..(request.NumAdapters as usize).min(MAX_ADAPTERS)].to_vec()
}

/// # Safety
/// `T` precisa ser válido com qualquer padrão de bits (só inteiros): o kernel grava bytes arbitrários nele.
unsafe fn query_adapter<T>(adapter: u32, kind: i32, data: &mut T) -> bool {
    let mut query = D3DKMT_QUERYADAPTERINFO {
        hAdapter: adapter,
        Type: kind,
        pPrivateDriverData: (data as *mut T).cast::<c_void>(),
        PrivateDriverDataSize: mem::size_of::<T>() as u32,
    };
    // SAFETY: `pPrivateDriverData` vem de um `&mut T` exclusivo, com `size_of::<T>()` informado, então
    // o kernel não escreve fora de `data`; quem chama garante que `T` aceita qualquer padrão de bits.
    unsafe { D3DKMTQueryAdapterInfo(&mut query) >= 0 }
}

fn adapter_name(adapter: u32) -> String {
    // SAFETY: `D3DKMT_ADAPTERREGISTRYINFO` é só um conjunto de vetores de `u16`; tudo zero é válido.
    let mut info: D3DKMT_ADAPTERREGISTRYINFO = unsafe { mem::zeroed() };
    // SAFETY: vetores de `u16` aceitam qualquer padrão de bits.
    if !unsafe { query_adapter(adapter, KMTQAITYPE_ADAPTERREGISTRYINFO, &mut info) } {
        return "GPU".into();
    }
    let length = info.AdapterString.iter().position(|&c| c == 0).unwrap_or(info.AdapterString.len());
    let name = String::from_utf16_lossy(&info.AdapterString[..length]);
    if name.trim().is_empty() { "GPU".into() } else { name.trim().to_string() }
}

fn statistics(luid: LUID, kind: i32, index: u32) -> Option<D3DKMT_QUERYSTATISTICS> {
    // SAFETY: `D3DKMT_QUERYSTATISTICS` só tem inteiros, uniões de inteiros e o ponteiro `hProcess`,
    // para o qual nulo é válido; tudo zero é um valor válido.
    let mut query: D3DKMT_QUERYSTATISTICS = unsafe { mem::zeroed() };
    query.Type = kind;
    query.AdapterLuid = luid;
    query.hProcess = ptr::null_mut();
    // NodeId e SegmentId ocupam o mesmo lugar na união.
    query.Anonymous.QueryNode.NodeId = index;
    // SAFETY: `query` é local, está toda inicializada e vive até o fim da chamada. O kernel escreve
    // em `QueryResult` embora a assinatura peça `*const`, por isso o ponteiro sai de `&mut`.
    (unsafe { D3DKMTQueryStatistics(ptr::addr_of_mut!(query).cast_const()) } >= 0).then_some(query)
}

/// O LUID do adaptador muda a cada boot, então a identidade no log vem do nome
/// (FNV-1a de 64 bits) mais a posição entre placas de mesmo nome.
fn instance_key(name: &str, ordinal: u32) -> [u8; 16] {
    let mut hash = 0xCBF2_9CE4_8422_2325u64;
    for byte in name.bytes() {
        hash = (hash ^ byte as u64).wrapping_mul(0x0000_0100_0000_01B3);
    }
    let mut key = [0u8; 16];
    key[..8].copy_from_slice(&hash.to_le_bytes());
    key[8..12].copy_from_slice(&ordinal.to_le_bytes());
    key[12] = 1;
    key
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instance_key_is_stable_and_distinguishes_twins() {
        assert_eq!(instance_key("Some GPU", 0), instance_key("Some GPU", 0));
        assert_ne!(instance_key("Some GPU", 0), instance_key("Some GPU", 1));
        assert_ne!(instance_key("Some GPU", 0), instance_key("Other GPU", 0));
    }

    /// Roda no hardware real: imprime o que a máquina informa, e só exige coerência.
    #[test]
    fn reads_whatever_this_machine_reports() {
        let mut gpu = Gpu::default();
        let mut first = Vec::new();
        gpu.sample(&mut first);
        std::thread::sleep(std::time::Duration::from_millis(1100));
        let mut second = Vec::new();
        gpu.sample(&mut second);
        for sample in &second {
            println!("{:?} {} = {}", sample.kind, sample.label, sample.unit.format(sample.value));
            match sample.kind {
                SensorKind::GpuTemp => assert!((1.0..150.0).contains(&sample.value)),
                SensorKind::GpuUsage => assert!((0.0..=100.0).contains(&sample.value)),
                _ => assert!(sample.value >= 0.0),
            }
        }
        let started = Instant::now();
        for _ in 0..100 {
            second.clear();
            gpu.sample(&mut second);
        }
        println!("full sample: {:?} each", started.elapsed() / 100);
        gpu.set_active(&[SensorKind::GpuTemp]);
        let started = Instant::now();
        for _ in 0..100 {
            second.clear();
            gpu.sample(&mut second);
        }
        println!("temperature only: {:?} each", started.elapsed() / 100);
        // A primeira leitura só arma o cálculo de uso.
        assert!(first.iter().all(|s| s.kind != SensorKind::GpuUsage));
    }
}

//! Formato do log binário rotativo do ChiliChippers (versão 1).
//!
//! Arquivo único, pré-alocado, little-endian:
//!
//! ```text
//! 0            Header   4096 B                      imutável após a criação
//! 4096         Catalog  catalog_capacity * 128 B    append-only
//! data_offset  Ring     record_capacity * 16 B      sobrescreve os mais antigos
//! ```
//!
//! Não existe ponteiro de cabeça gravado: ao abrir, a cabeça é o registro
//! válido de maior `seq`. Registro rasgado por queda de energia falha no CRC
//! e é ignorado.

use std::fmt;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;

pub const MAGIC: [u8; 8] = *b"CCLOG\0\r\n";
pub const VERSION_MAJOR: u16 = 1;
pub const VERSION_MINOR: u16 = 0;
pub const HEADER_SIZE: u64 = 4096;
pub const CATALOG_ENTRY_SIZE: usize = 128;
pub const RECORD_SIZE: usize = 16;
pub const DEFAULT_CATALOG_CAPACITY: u32 = 1024;
/// `channel_id` reservado para registros de evento; `value` carrega o código.
pub const EVENT_CHANNEL: u16 = 0;

const HEADER_FIELDS_LEN: usize = 64;
const LABEL_LEN: usize = 92;
const ALIGN: u64 = 4096;
const SCAN_CHUNK_RECORDS: usize = 4096;

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    /// O arquivo não é um log válido desta versão.
    BadHeader(&'static str),
    /// `max_bytes` não comporta header, catálogo e ao menos um bloco de registros.
    TooSmall,
    CatalogFull,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(e) => write!(f, "I/O error: {e}"),
            Error::BadHeader(why) => write!(f, "invalid log header: {why}"),
            Error::TooSmall => write!(f, "log size too small"),
            Error::CatalogFull => write!(f, "channel catalog is full"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Error::Io(e)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// CRC-32/ISO-HDLC.
pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

/// CRC-16/CCITT-FALSE.
pub fn crc16(data: &[u8]) -> u16 {
    let mut crc = 0xFFFFu16;
    for &b in data {
        crc ^= (b as u16) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 { (crc << 1) ^ 0x1021 } else { crc << 1 };
        }
    }
    crc
}

/// `a` é mais novo que `b` em aritmética serial (tolera a volta do contador).
fn serial_gt(a: u32, b: u32) -> bool {
    (a.wrapping_sub(b) as i32) > 0
}

fn next_seq(seq: u32) -> u32 {
    match seq.wrapping_add(1) {
        0 => 1,
        n => n,
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Record {
    /// Contador monotônico; 0 nunca é gravado (marca slot vazio).
    pub seq: u32,
    /// UTC, segundos desde 1970.
    pub ts_unix_s: u32,
    pub channel_id: u16,
    /// Valor sumarizado na unidade do catálogo; `NaN` = sem dado.
    pub value: f32,
}

impl Record {
    pub fn encode(&self) -> [u8; RECORD_SIZE] {
        let mut b = [0u8; RECORD_SIZE];
        b[0..4].copy_from_slice(&self.seq.to_le_bytes());
        b[4..8].copy_from_slice(&self.ts_unix_s.to_le_bytes());
        b[8..10].copy_from_slice(&self.channel_id.to_le_bytes());
        b[12..16].copy_from_slice(&self.value.to_le_bytes());
        let crc = record_crc(&b);
        b[10..12].copy_from_slice(&crc.to_le_bytes());
        b
    }

    /// `None` para slot vazio ou registro com CRC inválido.
    pub fn decode(b: &[u8]) -> Option<Record> {
        let seq = u32::from_le_bytes(b[0..4].try_into().ok()?);
        if seq == 0 || u16::from_le_bytes([b[10], b[11]]) != record_crc(b) {
            return None;
        }
        Some(Record {
            seq,
            ts_unix_s: u32::from_le_bytes(b[4..8].try_into().ok()?),
            channel_id: u16::from_le_bytes([b[8], b[9]]),
            value: f32::from_le_bytes(b[12..16].try_into().ok()?),
        })
    }
}

fn record_crc(b: &[u8]) -> u16 {
    let mut covered = [0u8; 14];
    covered[..10].copy_from_slice(&b[..10]);
    covered[10..].copy_from_slice(&b[12..16]);
    crc16(&covered)
}

/// O que identifica um canal. Mudar qualquer campo gera um canal novo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelSpec {
    pub kind: u16,
    pub unit: u8,
    /// 0 média, 1 mínimo, 2 máximo.
    pub method: u8,
    pub log_interval_s: u32,
    /// Id estável da instância (índice do núcleo, GUID da interface, id do volume).
    pub instance_key: [u8; 16],
    /// Informativo; não participa da identidade.
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Channel {
    pub id: u16,
    pub first_seen_unix_s: u32,
    pub spec: ChannelSpec,
}

impl Channel {
    fn encode(&self) -> [u8; CATALOG_ENTRY_SIZE] {
        let mut b = [0u8; CATALOG_ENTRY_SIZE];
        b[0..2].copy_from_slice(&self.id.to_le_bytes());
        b[2..4].copy_from_slice(&self.spec.kind.to_le_bytes());
        b[4] = self.spec.unit;
        b[5] = self.spec.method;
        b[8..12].copy_from_slice(&self.spec.log_interval_s.to_le_bytes());
        b[12..16].copy_from_slice(&self.first_seen_unix_s.to_le_bytes());
        b[16..32].copy_from_slice(&self.spec.instance_key);
        let label = truncate_utf8(&self.spec.label, LABEL_LEN - 1);
        b[32..32 + label.len()].copy_from_slice(label.as_bytes());
        let crc = crc32(&b[..124]);
        b[124..128].copy_from_slice(&crc.to_le_bytes());
        b
    }

    fn decode(b: &[u8]) -> Option<Channel> {
        if u32::from_le_bytes(b[124..128].try_into().ok()?) != crc32(&b[..124]) {
            return None;
        }
        let label_bytes = &b[32..32 + LABEL_LEN];
        let end = label_bytes.iter().position(|&c| c == 0).unwrap_or(LABEL_LEN);
        Some(Channel {
            id: u16::from_le_bytes([b[0], b[1]]),
            first_seen_unix_s: u32::from_le_bytes(b[12..16].try_into().ok()?),
            spec: ChannelSpec {
                kind: u16::from_le_bytes([b[2], b[3]]),
                unit: b[4],
                method: b[5],
                log_interval_s: u32::from_le_bytes(b[8..12].try_into().ok()?),
                instance_key: b[16..32].try_into().ok()?,
                label: String::from_utf8_lossy(&label_bytes[..end]).into_owned(),
            },
        })
    }

    fn same_identity(&self, spec: &ChannelSpec) -> bool {
        let s = &self.spec;
        s.kind == spec.kind
            && s.unit == spec.unit
            && s.method == spec.method
            && s.log_interval_s == spec.log_interval_s
            && s.instance_key == spec.instance_key
    }
}

fn truncate_utf8(s: &str, max: usize) -> &str {
    let mut end = s.len().min(max);
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

fn data_offset_for(catalog_capacity: u32) -> u64 {
    let raw = HEADER_SIZE + catalog_capacity as u64 * CATALOG_ENTRY_SIZE as u64;
    raw.div_ceil(ALIGN) * ALIGN
}

/// Quantos registros cabem num arquivo de `max_bytes`.
pub fn record_capacity_for(max_bytes: u64, catalog_capacity: u32) -> u64 {
    max_bytes.saturating_sub(data_offset_for(catalog_capacity)) / RECORD_SIZE as u64
}

/// Registros gravados por dia com a máquina ligada continuamente,
/// dado o intervalo de log (em segundos) de cada canal ativo.
pub fn records_per_day(log_intervals_s: &[u32]) -> f64 {
    log_intervals_s.iter().filter(|&&i| i > 0).map(|&i| 86_400.0 / i as f64).sum()
}

/// Dias de histórico que cabem em `record_capacity` registros.
pub fn estimate_days(record_capacity: u64, log_intervals_s: &[u32]) -> f64 {
    let per_day = records_per_day(log_intervals_s);
    if per_day > 0.0 { record_capacity as f64 / per_day } else { f64::INFINITY }
}

pub struct LogFile {
    file: File,
    catalog_capacity: u32,
    data_offset: u64,
    record_capacity: u64,
    created_unix_s: u64,
    catalog: Vec<Channel>,
    next_slot: u64,
    next_seq: u32,
}

impl LogFile {
    /// Cria (ou substitui) o arquivo, pré-alocado em no máximo `max_bytes`.
    pub fn create(path: &Path, max_bytes: u64, catalog_capacity: u32, now_unix_s: u64) -> Result<LogFile> {
        let data_offset = data_offset_for(catalog_capacity);
        let record_capacity = record_capacity_for(max_bytes, catalog_capacity);
        if catalog_capacity == 0 || record_capacity < ALIGN / RECORD_SIZE as u64 {
            return Err(Error::TooSmall);
        }

        let mut header = [0u8; HEADER_SIZE as usize];
        header[0..8].copy_from_slice(&MAGIC);
        header[8..10].copy_from_slice(&VERSION_MAJOR.to_le_bytes());
        header[10..12].copy_from_slice(&VERSION_MINOR.to_le_bytes());
        header[12..16].copy_from_slice(&(HEADER_SIZE as u32).to_le_bytes());
        header[16..24].copy_from_slice(&HEADER_SIZE.to_le_bytes());
        header[24..28].copy_from_slice(&(CATALOG_ENTRY_SIZE as u32).to_le_bytes());
        header[28..32].copy_from_slice(&catalog_capacity.to_le_bytes());
        header[32..40].copy_from_slice(&data_offset.to_le_bytes());
        header[40..44].copy_from_slice(&(RECORD_SIZE as u32).to_le_bytes());
        header[44..52].copy_from_slice(&record_capacity.to_le_bytes());
        header[52..60].copy_from_slice(&now_unix_s.to_le_bytes());
        let crc = crc32(&header[..60]);
        header[60..64].copy_from_slice(&crc.to_le_bytes());

        let mut file = OpenOptions::new().read(true).write(true).create(true).truncate(true).open(path)?;
        file.set_len(data_offset + record_capacity * RECORD_SIZE as u64)?;
        file.write_all(&header)?;
        file.sync_all()?;

        Ok(LogFile {
            file,
            catalog_capacity,
            data_offset,
            record_capacity,
            created_unix_s: now_unix_s,
            catalog: Vec::new(),
            next_slot: 0,
            next_seq: 1,
        })
    }

    /// Abre um log existente e localiza a cabeça do ring.
    pub fn open(path: &Path) -> Result<LogFile> {
        let mut file = OpenOptions::new().read(true).write(true).open(path)?;
        let mut h = [0u8; HEADER_FIELDS_LEN];
        file.read_exact(&mut h).map_err(|_| Error::BadHeader("truncated"))?;

        if h[0..8] != MAGIC {
            return Err(Error::BadHeader("magic"));
        }
        if u32::from_le_bytes(h[60..64].try_into().unwrap()) != crc32(&h[..60]) {
            return Err(Error::BadHeader("crc"));
        }
        if u16::from_le_bytes([h[8], h[9]]) != VERSION_MAJOR {
            return Err(Error::BadHeader("unsupported major version"));
        }
        let catalog_offset = u64::from_le_bytes(h[16..24].try_into().unwrap());
        let entry_size = u32::from_le_bytes(h[24..28].try_into().unwrap());
        let catalog_capacity = u32::from_le_bytes(h[28..32].try_into().unwrap());
        let data_offset = u64::from_le_bytes(h[32..40].try_into().unwrap());
        let record_size = u32::from_le_bytes(h[40..44].try_into().unwrap());
        let record_capacity = u64::from_le_bytes(h[44..52].try_into().unwrap());
        let created_unix_s = u64::from_le_bytes(h[52..60].try_into().unwrap());

        if catalog_offset != HEADER_SIZE
            || entry_size as usize != CATALOG_ENTRY_SIZE
            || record_size as usize != RECORD_SIZE
            || data_offset != data_offset_for(catalog_capacity)
            || record_capacity == 0
        {
            return Err(Error::BadHeader("layout"));
        }
        // Os campos vêm do arquivo: uma capacidade absurda não pode estourar a conta nem passar por válida.
        let declared_len = record_capacity.checked_mul(RECORD_SIZE as u64).and_then(|data| data.checked_add(data_offset));
        if declared_len.is_none_or(|len| file.metadata().map_or(true, |meta| meta.len() < len)) {
            return Err(Error::BadHeader("file shorter than declared"));
        }

        let mut log = LogFile {
            file,
            catalog_capacity,
            data_offset,
            record_capacity,
            created_unix_s,
            catalog: Vec::new(),
            next_slot: 0,
            next_seq: 1,
        };
        log.load_catalog()?;
        log.find_head()?;
        Ok(log)
    }

    pub fn record_capacity(&self) -> u64 {
        self.record_capacity
    }

    pub fn created_unix_s(&self) -> u64 {
        self.created_unix_s
    }

    pub fn channels(&self) -> &[Channel] {
        &self.catalog
    }

    /// Devolve o id do canal com esta identidade, criando a entrada se preciso.
    /// A entrada nova é sincronizada em disco antes de qualquer registro a referenciar.
    pub fn register_channel(&mut self, spec: ChannelSpec, now_unix_s: u32) -> Result<u16> {
        if let Some(c) = self.catalog.iter().find(|c| c.same_identity(&spec)) {
            return Ok(c.id);
        }
        let index = self.catalog.len();
        if index >= self.catalog_capacity as usize || index >= u16::MAX as usize {
            return Err(Error::CatalogFull);
        }
        let id = index as u16 + 1;
        self.push_channel(Channel { id, first_seen_unix_s: now_unix_s, spec })?;
        Ok(id)
    }

    fn push_channel(&mut self, channel: Channel) -> Result<()> {
        let index = self.catalog.len();
        self.file.seek(SeekFrom::Start(HEADER_SIZE + (index * CATALOG_ENTRY_SIZE) as u64))?;
        self.file.write_all(&channel.encode())?;
        self.file.sync_data()?;
        self.catalog.push(channel);
        Ok(())
    }

    /// Quantos registros um arquivo de `max_bytes` teria com o catálogo deste log.
    pub fn record_capacity_at(&self, max_bytes: u64) -> u64 {
        record_capacity_for(max_bytes, self.catalog_capacity)
    }

    /// Recria o log em `path` com outro tamanho máximo, preservando o catálogo e
    /// os registros mais novos que couberem. A troca é por rename: uma queda no
    /// meio deixa o arquivo original intacto.
    pub fn resize(path: &Path, max_bytes: u64) -> Result<()> {
        let mut old = LogFile::open(path)?;
        let temp = path.with_extension("cclog.tmp");
        let mut new = LogFile::create(&temp, max_bytes, old.catalog_capacity, old.created_unix_s)?;
        for channel in old.catalog.clone() {
            new.push_channel(channel)?;
        }

        let head = old.next_slot;
        let capacity = old.record_capacity;
        let mut valid = 0u64;
        old.scan(0, capacity, |_, _| valid += 1)?;

        let mut skip = valid.saturating_sub(new.record_capacity);
        let mut batch: Vec<(u32, u16, f32)> = Vec::with_capacity(SCAN_CHUNK_RECORDS);
        let mut failure: Option<Error> = None;
        let mut copy = |_: u64, r: Record| {
            if skip > 0 {
                skip -= 1;
                return;
            }
            batch.push((r.ts_unix_s, r.channel_id, r.value));
            if batch.len() == SCAN_CHUNK_RECORDS && failure.is_none() {
                failure = new.append(&batch).err();
                batch.clear();
            }
        };
        old.scan(head, capacity, &mut copy)?;
        old.scan(0, head, &mut copy)?;
        if let Some(error) = failure {
            return Err(error);
        }
        new.append(&batch)?;
        new.file.sync_all()?;
        drop(new);
        drop(old);
        std::fs::rename(&temp, path)?;
        Ok(())
    }

    /// Grava um lote `(ts_unix_s, channel_id, value)`, sobrescrevendo os mais antigos.
    pub fn append(&mut self, items: &[(u32, u16, f32)]) -> Result<()> {
        let mut buf = Vec::with_capacity(items.len() * RECORD_SIZE);
        let mut seq = self.next_seq;
        for &(ts_unix_s, channel_id, value) in items {
            buf.extend_from_slice(&Record { seq, ts_unix_s, channel_id, value }.encode());
            seq = next_seq(seq);
        }

        let mut slot = self.next_slot;
        let mut rest = &buf[..];
        while !rest.is_empty() {
            let room = ((self.record_capacity - slot) as usize).saturating_mul(RECORD_SIZE);
            let n = rest.len().min(room);
            self.file.seek(SeekFrom::Start(self.data_offset + slot * RECORD_SIZE as u64))?;
            self.file.write_all(&rest[..n])?;
            slot = (slot + (n / RECORD_SIZE) as u64) % self.record_capacity;
            rest = &rest[n..];
        }
        self.next_slot = slot;
        self.next_seq = seq;
        Ok(())
    }

    /// Força os dados para o disco. Chamar periodicamente, não a cada escrita.
    pub fn sync(&mut self) -> Result<()> {
        self.file.sync_data()?;
        Ok(())
    }

    /// Todos os registros válidos, do mais antigo ao mais novo.
    pub fn records(&mut self) -> Result<Vec<Record>> {
        let mut out = Vec::new();
        let head = self.next_slot;
        self.scan(head, self.record_capacity, |_, r| out.push(r))?;
        self.scan(0, head, |_, r| out.push(r))?;
        Ok(out)
    }

    fn load_catalog(&mut self) -> Result<()> {
        self.file.seek(SeekFrom::Start(HEADER_SIZE))?;
        let mut entry = [0u8; CATALOG_ENTRY_SIZE];
        for index in 0..self.catalog_capacity as usize {
            self.file.read_exact(&mut entry)?;
            match Channel::decode(&entry) {
                Some(c) if c.id as usize == index + 1 => self.catalog.push(c),
                _ => break,
            }
        }
        Ok(())
    }

    fn read_slot(&mut self, slot: u64) -> Result<Option<Record>> {
        let mut b = [0u8; RECORD_SIZE];
        self.file.seek(SeekFrom::Start(self.data_offset + slot * RECORD_SIZE as u64))?;
        self.file.read_exact(&mut b)?;
        Ok(Record::decode(&b))
    }

    /// Chama `f(slot, record)` para cada registro válido em `[from, to)`.
    fn scan(&mut self, from: u64, to: u64, mut f: impl FnMut(u64, Record)) -> Result<()> {
        let mut buf = vec![0u8; SCAN_CHUNK_RECORDS * RECORD_SIZE];
        let mut slot = from;
        self.file.seek(SeekFrom::Start(self.data_offset + from * RECORD_SIZE as u64))?;
        while slot < to {
            let n = ((to - slot) as usize).min(SCAN_CHUNK_RECORDS);
            let chunk = &mut buf[..n * RECORD_SIZE];
            self.file.read_exact(chunk)?;
            for (i, raw) in chunk.as_chunks::<RECORD_SIZE>().0.iter().enumerate() {
                if let Some(r) = Record::decode(raw) {
                    f(slot + i as u64, r);
                }
            }
            slot += n as u64;
        }
        Ok(())
    }

    /// O ring é uma sequência ordenada rotacionada: busca binária pela fronteira,
    /// com varredura linear quando a hipótese não se confirma.
    fn find_head(&mut self) -> Result<()> {
        let head = match self.read_slot(0)? {
            Some(first) => {
                let (mut lo, mut hi) = (0u64, self.record_capacity);
                while hi - lo > 1 {
                    let mid = lo + (hi - lo) / 2;
                    match self.read_slot(mid)? {
                        Some(r) if !serial_gt(first.seq, r.seq) => lo = mid,
                        _ => hi = mid,
                    }
                }
                let candidate = self.read_slot(lo)?.unwrap_or(first);
                let after = self.read_slot((lo + 1) % self.record_capacity)?;
                match after {
                    Some(r) if serial_gt(r.seq, candidate.seq) => self.find_head_linear()?,
                    _ => Some((lo, candidate)),
                }
            }
            None => self.find_head_linear()?,
        };
        if let Some((slot, record)) = head {
            self.next_slot = (slot + 1) % self.record_capacity;
            self.next_seq = next_seq(record.seq);
        }
        Ok(())
    }

    fn find_head_linear(&mut self) -> Result<Option<(u64, Record)>> {
        let mut best: Option<(u64, Record)> = None;
        self.scan(0, self.record_capacity, |slot, r| match best {
            Some((_, b)) if !serial_gt(r.seq, b.seq) => {}
            _ => best = Some((slot, r)),
        })?;
        Ok(best)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    struct TempLog(PathBuf);

    impl TempLog {
        fn new(name: &str) -> TempLog {
            let path = std::env::temp_dir().join(format!("cc-logfmt-{}-{name}.cclog", std::process::id()));
            let _ = std::fs::remove_file(&path);
            TempLog(path)
        }
    }

    impl Drop for TempLog {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    const CATALOG: u32 = 4;
    /// Menor arquivo aceito com `CATALOG` entradas: 256 registros.
    const SMALL: u64 = 8192 + 4096;

    fn spec(kind: u16, interval: u32) -> ChannelSpec {
        ChannelSpec { kind, unit: 0, method: 0, log_interval_s: interval, instance_key: [0; 16], label: "cpu".into() }
    }

    fn corrupt(path: &Path, offset: u64, bytes: &[u8]) {
        let mut f = OpenOptions::new().write(true).open(path).unwrap();
        f.seek(SeekFrom::Start(offset)).unwrap();
        f.write_all(bytes).unwrap();
    }

    #[test]
    fn crc_check_values() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc16(b"123456789"), 0x29B1);
    }

    #[test]
    fn file_never_exceeds_max_bytes() {
        let t = TempLog::new("size");
        let max = 1_000_000;
        let mut log = LogFile::create(&t.0, max, CATALOG, 0).unwrap();
        for i in 0..200_000u32 {
            log.append(&[(i, 1, 0.0)]).unwrap();
        }
        assert!(std::fs::metadata(&t.0).unwrap().len() <= max);
    }

    #[test]
    fn survives_reopen_and_continues() {
        let t = TempLog::new("reopen");
        {
            let mut log = LogFile::create(&t.0, SMALL, CATALOG, 42).unwrap();
            let id = log.register_channel(spec(1, 60), 100).unwrap();
            log.append(&[(100, id, 1.5), (160, id, 2.5)]).unwrap();
        }
        let mut log = LogFile::open(&t.0).unwrap();
        assert_eq!(log.created_unix_s(), 42);
        assert_eq!(log.channels().len(), 1);
        log.append(&[(220, 1, 3.5)]).unwrap();
        let r = log.records().unwrap();
        assert_eq!(r.iter().map(|r| r.seq).collect::<Vec<_>>(), [1, 2, 3]);
        assert_eq!(r.iter().map(|r| r.value).collect::<Vec<_>>(), [1.5, 2.5, 3.5]);
    }

    #[test]
    fn rotation_keeps_newest() {
        let t = TempLog::new("rotate");
        let mut log = LogFile::create(&t.0, SMALL, CATALOG, 0).unwrap();
        let cap = log.record_capacity() as u32;
        assert_eq!(cap, 256);
        let total = cap * 2 + 37;
        for i in 0..total {
            log.append(&[(i, 1, i as f32)]).unwrap();
        }
        drop(log);

        let mut log = LogFile::open(&t.0).unwrap();
        let r = log.records().unwrap();
        assert_eq!(r.len(), cap as usize);
        assert_eq!(r.first().unwrap().ts_unix_s, total - cap);
        assert_eq!(r.last().unwrap().ts_unix_s, total - 1);
        assert!(r.windows(2).all(|w| w[1].seq == w[0].seq + 1));

        log.append(&[(total, 1, 0.0)]).unwrap();
        assert_eq!(log.records().unwrap().last().unwrap().ts_unix_s, total);
    }

    #[test]
    fn batch_wraps_around_end() {
        let t = TempLog::new("wrap");
        let mut log = LogFile::create(&t.0, SMALL, CATALOG, 0).unwrap();
        let cap = log.record_capacity() as u32;
        let batch: Vec<_> = (0..cap - 3).map(|i| (i, 1u16, 0.0f32)).collect();
        log.append(&batch).unwrap();
        let batch: Vec<_> = (0..10u32).map(|i| (1000 + i, 1u16, 0.0f32)).collect();
        log.append(&batch).unwrap();
        let r = log.records().unwrap();
        assert_eq!(r.len(), cap as usize);
        assert_eq!(r.last().unwrap().ts_unix_s, 1009);
    }

    #[test]
    fn torn_record_is_ignored() {
        let t = TempLog::new("torn");
        let data_offset = data_offset_for(CATALOG);
        {
            let mut log = LogFile::create(&t.0, SMALL, CATALOG, 0).unwrap();
            for i in 0..10u32 {
                log.append(&[(i, 1, 0.0)]).unwrap();
            }
        }
        // Último registro (slot 9) rasgado no meio.
        corrupt(&t.0, data_offset + 9 * RECORD_SIZE as u64 + 6, &[0xFF; 4]);

        let mut log = LogFile::open(&t.0).unwrap();
        let r = log.records().unwrap();
        assert_eq!(r.len(), 9);
        log.append(&[(99, 1, 0.0)]).unwrap();
        let r = log.records().unwrap();
        assert_eq!(r.len(), 10);
        assert_eq!((r[9].seq, r[9].ts_unix_s), (10, 99));
    }

    #[test]
    fn torn_first_slot_falls_back_to_linear_scan() {
        let t = TempLog::new("torn0");
        let data_offset = data_offset_for(CATALOG);
        {
            let mut log = LogFile::create(&t.0, SMALL, CATALOG, 0).unwrap();
            for i in 0..300u32 {
                log.append(&[(i, 1, 0.0)]).unwrap();
            }
        }
        corrupt(&t.0, data_offset + 6, &[0xFF; 4]);
        let mut log = LogFile::open(&t.0).unwrap();
        log.append(&[(300, 1, 0.0)]).unwrap();
        let r = log.records().unwrap();
        assert_eq!(r.last().unwrap().seq, 301);
        assert_eq!(r.len(), 255);
    }

    #[test]
    fn catalog_dedupes_and_versions() {
        let t = TempLog::new("catalog");
        let mut log = LogFile::create(&t.0, SMALL, CATALOG, 0).unwrap();
        let a = log.register_channel(spec(1, 60), 10).unwrap();
        let same = log.register_channel(ChannelSpec { label: "outro".into(), ..spec(1, 60) }, 20).unwrap();
        let changed = log.register_channel(spec(1, 30), 30).unwrap();
        assert_eq!((a, same, changed), (1, 1, 2));
        drop(log);

        let mut log = LogFile::open(&t.0).unwrap();
        assert_eq!(log.channels().len(), 2);
        assert_eq!(log.channels()[1].spec.log_interval_s, 30);
        assert_eq!(log.register_channel(spec(1, 30), 40).unwrap(), 2);
        log.register_channel(spec(2, 60), 0).unwrap();
        log.register_channel(spec(3, 60), 0).unwrap();
        assert!(matches!(log.register_channel(spec(4, 60), 0), Err(Error::CatalogFull)));
    }

    #[test]
    fn resize_keeps_catalog_and_newest_records() {
        let t = TempLog::new("resize");
        {
            let mut log = LogFile::create(&t.0, SMALL * 4, CATALOG, 7).unwrap();
            log.register_channel(spec(1, 60), 10).unwrap();
            log.register_channel(spec(2, 30), 20).unwrap();
            for i in 0..1000u32 {
                log.append(&[(i, 1 + (i % 2) as u16, i as f32)]).unwrap();
            }
        }
        // Encolher: sobram os 256 mais novos, em ordem.
        LogFile::resize(&t.0, SMALL).unwrap();
        assert!(std::fs::metadata(&t.0).unwrap().len() <= SMALL);
        let mut log = LogFile::open(&t.0).unwrap();
        assert_eq!((log.created_unix_s(), log.channels().len()), (7, 2));
        assert_eq!(log.channels()[1].first_seen_unix_s, 20);
        let r = log.records().unwrap();
        assert_eq!(r.len(), 256);
        assert_eq!((r[0].ts_unix_s, r[255].ts_unix_s), (744, 999));
        assert_eq!((r[255].channel_id, r[255].value), (2, 999.0));
        drop(log);

        // Crescer: nada se perde e a gravação continua depois do último.
        LogFile::resize(&t.0, SMALL * 8).unwrap();
        let mut log = LogFile::open(&t.0).unwrap();
        assert_eq!(log.records().unwrap().len(), 256);
        log.append(&[(1000, 1, 0.0)]).unwrap();
        let r = log.records().unwrap();
        assert_eq!((r.len(), r[256].ts_unix_s), (257, 1000));
        assert!(!t.0.with_extension("cclog.tmp").exists());
    }

    #[test]
    fn nan_and_event_roundtrip() {
        let t = TempLog::new("nan");
        let mut log = LogFile::create(&t.0, SMALL, CATALOG, 0).unwrap();
        log.append(&[(1, EVENT_CHANNEL, 3.0), (2, 1, f32::NAN)]).unwrap();
        let r = log.records().unwrap();
        assert_eq!(r[0].channel_id, EVENT_CHANNEL);
        assert!(r[1].value.is_nan());
    }

    #[test]
    fn rejects_foreign_or_damaged_header() {
        let t = TempLog::new("header");
        LogFile::create(&t.0, SMALL, CATALOG, 0).unwrap();
        corrupt(&t.0, 28, &[9]);
        assert!(matches!(LogFile::open(&t.0), Err(Error::BadHeader("crc"))));
        corrupt(&t.0, 0, b"NOPE");
        assert!(matches!(LogFile::open(&t.0), Err(Error::BadHeader("magic"))));
        assert!(matches!(LogFile::create(&t.0, 4096, CATALOG, 0), Err(Error::TooSmall)));
    }

    #[test]
    fn seq_wraps_past_zero() {
        assert_eq!(next_seq(u32::MAX), 1);
        assert!(serial_gt(1, u32::MAX));
        assert!(!serial_gt(u32::MAX, 1));
    }

    #[test]
    fn estimate_matches_trd_example() {
        let cap = record_capacity_for(100 * 1024 * 1024, DEFAULT_CATALOG_CAPACITY);
        assert_eq!(cap, 6_545_152);
        let days = estimate_days(cap, &[60; 26]);
        assert!((days - 174.8).abs() < 0.05, "{days}");
    }
}

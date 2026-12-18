//! Robustez do leitor contra arquivos estragados: bytes aleatórios, arquivos truncados, bits
//! trocados e cabeçalhos com CRC válido e campos incoerentes. Nenhum desses arquivos pode
//! derrubar o programa nem fazer o leitor devolver um registro que não foi gravado.
//!
//! O gerador é determinístico: uma falha se repete sempre, e a mensagem traz a rodada.

use std::path::{Path, PathBuf};

use cc_logfmt::{crc32, ChannelSpec, LogFile, Record, HEADER_SIZE, MAGIC, RECORD_SIZE};

const CATALOG: u32 = 4;
/// Menor arquivo aceito com `CATALOG` entradas: cabeçalho, catálogo e 256 registros.
const SMALL: u64 = 8192 + 4096;
const DATA_OFFSET: usize = 8192;

/// xorshift64*: basta para espalhar bytes, e não depende de biblioteca.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, limit: usize) -> usize {
        (self.next() % limit as u64) as usize
    }

    fn bytes(&mut self, length: usize) -> Vec<u8> {
        (0..length).map(|_| self.next() as u8).collect()
    }
}

struct TempLog(PathBuf);

impl TempLog {
    fn new(name: &str) -> TempLog {
        TempLog(std::env::temp_dir().join(format!("cc-logfmt-corruption-{}-{name}.cclog", std::process::id())))
    }
}

impl Drop for TempLog {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn spec(kind: u16) -> ChannelSpec {
    ChannelSpec { kind, unit: 1, method: 0, log_interval_s: 60, instance_key: [kind as u8; 16], label: "sensor".into() }
}

/// Um log válido que já deu a volta no arquivo. Devolve os bytes e os registros que ele contém.
fn pristine(path: &Path) -> (Vec<u8>, Vec<Record>) {
    let mut log = LogFile::create(path, SMALL, CATALOG, 1_700_000_000).unwrap();
    let first = log.register_channel(spec(1), 10).unwrap();
    let second = log.register_channel(spec(2), 10).unwrap();
    for i in 0..300u32 {
        log.append(&[(10 + i, if i % 2 == 0 { first } else { second }, i as f32 * 0.5)]).unwrap();
    }
    let records = log.records().unwrap();
    assert_eq!(records.len(), 256);
    drop(log);
    (std::fs::read(path).unwrap(), records)
}

/// Tudo o que o programa faz com um log: abrir, ler, registrar canal, gravar e sincronizar.
/// Devolve os registros lidos antes de gravar, ou `None` se o arquivo foi recusado.
fn exercise(path: &Path) -> Option<Vec<Record>> {
    let mut log = LogFile::open(path).ok()?;
    let records = log.records().ok()?;
    let _ = log.channels().len();
    let _ = log.register_channel(spec(9), 1);
    let _ = log.append(&[(1, 1, 1.0), (2, 1, 2.0)]);
    let _ = log.sync();
    let _ = log.records();
    Some(records)
}

fn same(a: &Record, b: &Record) -> bool {
    (a.seq, a.ts_unix_s, a.channel_id, a.value.to_bits()) == (b.seq, b.ts_unix_s, b.channel_id, b.value.to_bits())
}

/// Recalcula o CRC do cabeçalho, como faria quem o estragou de propósito.
fn seal(bytes: &mut [u8]) {
    let crc = crc32(&bytes[..60]);
    bytes[60..64].copy_from_slice(&crc.to_le_bytes());
}

#[test]
fn random_bytes_are_never_accepted_as_a_log() {
    let t = TempLog::new("random");
    let mut rng = Rng(0x5EED_0001);
    for round in 0..200 {
        let length = rng.below(16_384);
        let mut bytes = rng.bytes(length);
        // Metade das rodadas passa da primeira conferência, para chegar ao CRC do cabeçalho.
        if round % 2 == 0 && bytes.len() >= MAGIC.len() {
            bytes[..MAGIC.len()].copy_from_slice(&MAGIC);
        }
        std::fs::write(&t.0, &bytes).unwrap();
        assert!(LogFile::open(&t.0).is_err(), "rodada {round}: {} bytes aleatórios aceitos", bytes.len());
    }
}

#[test]
fn truncated_file_is_refused() {
    let t = TempLog::new("truncated");
    let (bytes, _) = pristine(&t.0);
    let mut rng = Rng(0x5EED_0002);
    let mut lengths: Vec<usize> = (0..100).map(|_| rng.below(bytes.len())).collect();
    lengths.extend([0, 1, 63, 64, HEADER_SIZE as usize, DATA_OFFSET, bytes.len() - 1]);
    for length in lengths {
        std::fs::write(&t.0, &bytes[..length]).unwrap();
        assert!(LogFile::open(&t.0).is_err(), "arquivo cortado em {length} bytes foi aceito");
    }
}

#[test]
fn flipped_bits_never_invent_records() {
    let t = TempLog::new("flips");
    let (bytes, written) = pristine(&t.0);
    let mut rng = Rng(0x5EED_0003);
    for round in 0..300 {
        let mut damaged = bytes.clone();
        let flips = 1 + rng.below(64);
        // Dois terços das rodadas estragam só os registros; o resto, qualquer parte do arquivo.
        let start = if round % 3 == 0 { 0 } else { DATA_OFFSET };
        for _ in 0..flips {
            let offset = start + rng.below(damaged.len() - start);
            damaged[offset] ^= 1 << rng.below(8);
        }
        std::fs::write(&t.0, &damaged).unwrap();

        let Some(read) = exercise(&t.0) else {
            assert!(start == 0, "rodada {round}: estragar só registros não pode invalidar o arquivo");
            continue;
        };
        for record in &read {
            assert!(written.iter().any(|w| same(w, record)), "rodada {round}: registro inventado {record:?}");
        }
        if start == DATA_OFFSET {
            // Cada bit trocado estraga no máximo um registro, e todos os outros continuam lá.
            assert!(read.len() + flips >= written.len(), "rodada {round}: {} de {} registros", read.len(), written.len());
        }
    }
}

#[test]
fn overwritten_blocks_never_panic() {
    let t = TempLog::new("blocks");
    let (bytes, _) = pristine(&t.0);
    let mut rng = Rng(0x5EED_0004);
    for round in 0..300 {
        let mut damaged = bytes.clone();
        for _ in 0..1 + rng.below(4) {
            let length = 1 + rng.below(600);
            let offset = rng.below(damaged.len() - length);
            let noise = rng.bytes(length);
            damaged[offset..offset + length].copy_from_slice(&noise);
        }
        // Em parte das rodadas o cabeçalho estragado ganha um CRC válido, para o leitor ir além dele.
        if round % 2 == 0 {
            seal(&mut damaged);
        }
        std::fs::write(&t.0, &damaged).unwrap();
        let _ = exercise(&t.0);
    }
}

#[test]
fn header_with_valid_crc_and_absurd_fields_is_refused() {
    let t = TempLog::new("header");
    let (bytes, _) = pristine(&t.0);
    let cases: [(&str, usize, &[u8]); 13] = [
        ("versão maior desconhecida", 8, &2u16.to_le_bytes()),
        ("catálogo fora do lugar", 16, &0u64.to_le_bytes()),
        ("entrada de catálogo de tamanho zero", 24, &0u32.to_le_bytes()),
        ("catálogo vazio com os dados no mesmo lugar", 28, &0u32.to_le_bytes()),
        ("catálogo maior que o arquivo", 28, &u32::MAX.to_le_bytes()),
        ("dados antes do catálogo", 32, &0u64.to_le_bytes()),
        ("dados no fim do mundo", 32, &u64::MAX.to_le_bytes()),
        ("registro de tamanho zero", 40, &0u32.to_le_bytes()),
        ("registro de outro tamanho", 40, &32u32.to_le_bytes()),
        ("nenhum registro", 44, &0u64.to_le_bytes()),
        ("um registro a mais do que cabe", 44, &257u64.to_le_bytes()),
        ("capacidade que estoura a multiplicação", 44, &(u64::MAX / RECORD_SIZE as u64 + 1).to_le_bytes()),
        ("capacidade máxima", 44, &u64::MAX.to_le_bytes()),
    ];
    for (name, offset, value) in cases {
        let mut damaged = bytes.clone();
        damaged[offset..offset + value.len()].copy_from_slice(value);
        seal(&mut damaged);
        std::fs::write(&t.0, &damaged).unwrap();
        assert!(LogFile::open(&t.0).is_err(), "cabeçalho aceito: {name}");
    }
}

#[test]
fn random_header_fields_with_valid_crc_never_panic() {
    let t = TempLog::new("fields");
    let (bytes, written) = pristine(&t.0);
    let mut rng = Rng(0x5EED_0005);
    for round in 0..500 {
        let mut damaged = bytes.clone();
        // Um campo por rodada, entre os que vêm depois da versão.
        let (offset, length) = [(12, 4), (16, 8), (24, 4), (28, 4), (32, 8), (40, 4), (44, 8), (52, 8)][rng.below(8)];
        let value = match rng.below(4) {
            0 => rng.next(),
            1 => rng.next() % 1024,
            2 => u64::MAX - rng.next() % 1024,
            _ => 1 << rng.below(64),
        };
        damaged[offset..offset + length].copy_from_slice(&value.to_le_bytes()[..length]);
        seal(&mut damaged);
        std::fs::write(&t.0, &damaged).unwrap();
        if let Some(read) = exercise(&t.0) {
            for record in &read {
                assert!(written.iter().any(|w| same(w, record)), "rodada {round}: registro inventado {record:?}");
            }
        }
    }
}

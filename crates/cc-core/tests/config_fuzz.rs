//! Robustez da configuração contra arquivos malformados e valores fora de qualquer intervalo.
//! O `chilichippers.toml` é texto que o usuário pode editar: nada que esteja nele pode derrubar
//! o programa, e o que for aceito tem de sair das regras de normalização com valores utilizáveis.
//!
//! O gerador é determinístico: uma falha se repete sempre, e a mensagem traz o texto que a causou.

use std::fmt::Write;

use cc_core::{AlertEngine, Config, Engine, Sample, SensorKind};

/// xorshift64*: basta para escolher valores, e não depende de biblioteca.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn pick<'a>(&mut self, options: &[&'a str]) -> &'a str {
        options[(self.next() % options.len() as u64) as usize]
    }
}

/// Inteiros que cabem no campo, dos limites para dentro.
const INTEGERS: &[&str] = &["0", "1", "2", "5", "7", "60", "300", "65535", "4294967294", "4294967295"];
/// Limites de alerta: qualquer número, inclusive os que não são número.
const DECIMALS: &[&str] = &["0", "1", "90", "-1", "1.5", "1e30", "-1e30", "3.4e38", "nan", "inf", "-inf"];
const METHODS: &[&str] = &["\"avg\"", "\"min\"", "\"max\""];
const DIRECTIONS: &[&str] = &["\"above\"", "\"below\""];
const CORNERS: &[&str] = &["\"top-left\"", "\"top-right\"", "\"bottom-left\"", "\"bottom-right\""];
const FLAGS: &[&str] = &["true", "false"];
const TEXTS: &[&str] = &["\"en\"", "\"pt-BR\"", "\"cpu_total\"", "\"gpu_temp\"", "\"nope\"", "\"\"", "\"ç\\u0000\""];
/// Valores do tipo errado ou que não cabem: o arquivo inteiro tem de ser recusado, sem pânico.
const JUNK: &[&str] =
    &["4294967296", "18446744073709551615", "-1", "-9223372036854775808", "1.5", "\"text\"", "[]", "{}", "true", "3"];
/// Tudo o que o programa faz com uma configuração aceita.
fn exercise(mut config: Config, source: &str) {
    let _ = config.kind_settings();
    let _ = config.log_max_bytes();
    let _ = config.normalize();
    assert!(config.normalize().is_empty(), "normalizar duas vezes mudou o resultado:\n{source}");

    let megabyte = 1024 * 1024;
    assert!((megabyte..=16 * 1024 * megabyte).contains(&config.log_max_bytes()), "tamanho fora dos limites:\n{source}");
    let settings = config.kind_settings();
    for (kind, setting) in &settings {
        assert!(setting.inspect_s >= 1, "{kind:?} com leitura a cada 0 s:\n{source}");
        assert!(setting.log_s >= setting.inspect_s, "{kind:?} grava mais rápido do que lê:\n{source}");
    }
    for kind in SensorKind::ALL {
        let _ = config.sensor(kind);
        let _ = config.peeks(kind);
    }

    // O arquivo regravado tem de continuar legível.
    assert!(Config::from_toml(&config.to_toml()).is_ok(), "o arquivo regravado não foi aceito:\n{source}");

    let mut engine = Engine::new(settings, Vec::new());
    for now_s in [0, 1, 59, 60, u32::MAX as u64, u64::MAX / 2] {
        let _ = engine.tick(now_s);
        let _ = engine.next_due(now_s);
    }
    let _ = engine.flush_partial();

    let mut alerts = AlertEngine::new(&config.alerts);
    let mut events = Vec::new();
    for kind in SensorKind::ALL {
        for value in [0.0, 50.0, 100.0, -1.0, f32::MAX, f32::INFINITY, f32::NAN] {
            let sample = Sample { kind, instance: [0; 16], unit: kind.unit(), label: "x".into(), value };
            alerts.observe(&sample, &mut events);
        }
    }
}

#[test]
fn random_text_never_panics() {
    const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyz_0123456789 \n\n\t=.[]{}\"'#,-+:\\/\0\xff";
    let mut rng = Rng(0x5EED_0011);
    for _ in 0..3000 {
        let length = (rng.next() % 200) as usize;
        let bytes: Vec<u8> = (0..length).map(|_| ALPHABET[(rng.next() % ALPHABET.len() as u64) as usize]).collect();
        let text = String::from_utf8_lossy(&bytes);
        if let Ok(config) = Config::from_toml(&text) {
            exercise(config, &text);
        }
    }
}

#[test]
fn out_of_range_values_never_panic() {
    let mut rng = Rng(0x5EED_0012);
    let mut accepted = 0;
    for _ in 0..3000 {
        let mut text = String::new();
        let field = |text: &mut String, rng: &mut Rng, key: &str, values: &[&str]| {
            match rng.next() % 40 {
                // Um quarto dos campos fica de fora, para os padrões também serem exercitados.
                0..=9 => {}
                10 => drop(writeln!(text, "{key} = {}", rng.pick(JUNK))),
                _ => drop(writeln!(text, "{key} = {}", rng.pick(values))),
            }
        };
        field(&mut text, &mut rng, "schema_version", &["0", "1"]);
        field(&mut text, &mut rng, "language", TEXTS);
        let _ = writeln!(text, "[defaults]");
        field(&mut text, &mut rng, "inspect_interval_s", INTEGERS);
        field(&mut text, &mut rng, "log_interval_s", INTEGERS);
        field(&mut text, &mut rng, "method", METHODS);
        let _ = writeln!(text, "[log]");
        field(&mut text, &mut rng, "max_size_mb", INTEGERS);
        field(&mut text, &mut rng, "flush_interval_s", INTEGERS);
        let _ = writeln!(text, "[peek]");
        field(&mut text, &mut rng, "hotkey_modifiers", INTEGERS);
        field(&mut text, &mut rng, "hotkey_key", INTEGERS);
        field(&mut text, &mut rng, "corner", CORNERS);
        field(&mut text, &mut rng, "monitor", INTEGERS);
        field(&mut text, &mut rng, "font_size", INTEGERS);
        for kind in SensorKind::ALL {
            if rng.next().is_multiple_of(2) {
                let _ = writeln!(text, "[sensors.{}]", kind.name());
                field(&mut text, &mut rng, "enabled", FLAGS);
                field(&mut text, &mut rng, "inspect_interval_s", INTEGERS);
                field(&mut text, &mut rng, "log_interval_s", INTEGERS);
                field(&mut text, &mut rng, "method", METHODS);
                field(&mut text, &mut rng, "peek", FLAGS);
            }
        }
        for _ in 0..rng.next() % 4 {
            let _ = writeln!(text, "[[alerts]]");
            field(&mut text, &mut rng, "enabled", FLAGS);
            field(&mut text, &mut rng, "sensor", TEXTS);
            field(&mut text, &mut rng, "direction", DIRECTIONS);
            field(&mut text, &mut rng, "trigger", DECIMALS);
            field(&mut text, &mut rng, "clear", DECIMALS);
            field(&mut text, &mut rng, "sustain", INTEGERS);
        }
        if let Ok(config) = Config::from_toml(&text) {
            accepted += 1;
            exercise(config, &text);
        }
    }
    // Se quase nada fosse aceito, o teste só estaria exercitando o analisador de TOML.
    assert!((500..2900).contains(&accepted), "{accepted} de 3000 configurações aceitas: o gerador tem de produzir as duas coisas");
}

#[test]
fn extreme_intervals_stay_usable() {
    let config = Config::from_toml(
        "[defaults]\ninspect_interval_s = 4294967295\nlog_interval_s = 4294967295\n\
         [sensors.cpu_total]\nenabled = true\ninspect_interval_s = 2\nlog_interval_s = 4294967295\n\
         [sensors.ram_used]\nenabled = true\ninspect_interval_s = 0\nlog_interval_s = 0\n\
         [log]\nmax_size_mb = 4294967295\nflush_interval_s = 0\n",
    )
    .unwrap();
    exercise(config, "intervalos extremos");
}

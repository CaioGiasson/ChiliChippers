//! Onde ficam o arquivo de configuração e o log.

use std::io;
use std::path::{Path, PathBuf};

use crate::{CONFIG_FILE, LOG_FILE};

const LOCATION_FILE: &str = "location.toml";
const APP_DIR: &str = "ChiliChippers";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Location {
    /// `%APPDATA%\ChiliChippers`.
    Default,
    /// Pasta escolhida pelo usuário.
    Custom(PathBuf),
    /// Ao lado do executável.
    Portable,
}

/// As duas pastas de que a resolução depende; separadas para poder testar.
pub struct Roots {
    pub exe_dir: PathBuf,
    pub default_dir: PathBuf,
}

impl Roots {
    pub fn system() -> Roots {
        let exe_dir = std::env::current_exe().ok().and_then(|p| p.parent().map(PathBuf::from)).unwrap_or_default();
        let default_dir = match std::env::var_os("APPDATA") {
            Some(appdata) => PathBuf::from(appdata).join(APP_DIR),
            None => exe_dir.clone(),
        };
        Roots { exe_dir, default_dir }
    }

    /// Ordem: portátil (existe config ao lado do exe), escolhida
    /// (`location.toml` na pasta padrão aponta uma pasta existente), padrão.
    pub fn current(&self) -> Location {
        if self.exe_dir.join(CONFIG_FILE).is_file() {
            return Location::Portable;
        }
        match self.chosen_dir() {
            Some(dir) => Location::Custom(dir),
            None => Location::Default,
        }
    }

    pub fn dir_of(&self, location: &Location) -> PathBuf {
        match location {
            Location::Default => self.default_dir.clone(),
            Location::Custom(dir) => dir.clone(),
            Location::Portable => self.exe_dir.clone(),
        }
    }

    pub fn data_dir(&self) -> PathBuf {
        self.dir_of(&self.current())
    }

    /// Move config e log para o novo local e ajusta os marcadores.
    /// Falha antes de mover qualquer coisa se o destino não aceitar escrita.
    pub fn relocate(&self, new: &Location) -> io::Result<()> {
        let old_dir = self.data_dir();
        let new_dir = self.dir_of(new);
        std::fs::create_dir_all(&new_dir)?;
        let probe = new_dir.join(".chilichippers-write-test");
        std::fs::write(&probe, b"")?;
        std::fs::remove_file(&probe)?;

        if old_dir != new_dir {
            for name in [LOG_FILE, CONFIG_FILE] {
                let from = old_dir.join(name);
                if from.is_file() {
                    move_file(&from, &new_dir.join(name))?;
                }
            }
        }

        // O marcador do modo portátil é o próprio arquivo de config ao lado do exe.
        let config = new_dir.join(CONFIG_FILE);
        if *new == Location::Portable && !config.exists() {
            std::fs::write(&config, b"")?;
        }
        let pointer = self.default_dir.join(LOCATION_FILE);
        match new {
            Location::Custom(dir) => {
                std::fs::create_dir_all(&self.default_dir)?;
                let mut table = toml::Table::new();
                table.insert("dir".into(), toml::Value::String(dir.to_string_lossy().into_owned()));
                std::fs::write(&pointer, table.to_string())?;
            }
            _ => {
                let _ = std::fs::remove_file(&pointer);
            }
        }
        Ok(())
    }

    fn chosen_dir(&self) -> Option<PathBuf> {
        let text = std::fs::read_to_string(self.default_dir.join(LOCATION_FILE)).ok()?;
        let table: toml::Table = text.parse().ok()?;
        let dir = PathBuf::from(table.get("dir")?.as_str()?);
        dir.is_dir().then_some(dir)
    }
}

/// `rename` não atravessa volumes; nesse caso copia e apaga a origem.
fn move_file(from: &Path, to: &Path) -> io::Result<()> {
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    std::fs::copy(from, to)?;
    std::fs::remove_file(from)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Sandbox {
        base: PathBuf,
        roots: Roots,
    }

    impl Sandbox {
        fn new(name: &str) -> Sandbox {
            let base = std::env::temp_dir().join(format!("cc-location-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&base);
            let roots = Roots { exe_dir: base.join("exe"), default_dir: base.join("appdata") };
            std::fs::create_dir_all(&roots.exe_dir).unwrap();
            Sandbox { base, roots }
        }
    }

    impl Drop for Sandbox {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.base);
        }
    }

    #[test]
    fn default_when_nothing_is_marked() {
        let s = Sandbox::new("default");
        assert_eq!(s.roots.current(), Location::Default);
        assert_eq!(s.roots.data_dir(), s.roots.default_dir);
    }

    #[test]
    fn files_follow_every_move() {
        let s = Sandbox::new("moves");
        std::fs::create_dir_all(&s.roots.default_dir).unwrap();
        std::fs::write(s.roots.default_dir.join(CONFIG_FILE), "language = \"en\"").unwrap();
        std::fs::write(s.roots.default_dir.join(LOG_FILE), "log").unwrap();

        let custom = Location::Custom(s.base.join("chosen 'dir'"));
        for target in [custom.clone(), Location::Portable, Location::Default, Location::Portable, custom] {
            s.roots.relocate(&target).unwrap();
            assert_eq!(s.roots.current(), target);
            let dir = s.roots.data_dir();
            assert_eq!(std::fs::read_to_string(dir.join(LOG_FILE)).unwrap(), "log");
            assert_eq!(std::fs::read_to_string(dir.join(CONFIG_FILE)).unwrap(), "language = \"en\"");
            let copies = [&s.roots.exe_dir, &s.roots.default_dir, &s.base.join("chosen 'dir'")]
                .iter()
                .filter(|d| d.join(LOG_FILE).exists())
                .count();
            assert_eq!(copies, 1, "log duplicated after moving to {target:?}");
        }
    }

    #[test]
    fn portable_without_config_gets_a_marker() {
        let s = Sandbox::new("marker");
        s.roots.relocate(&Location::Portable).unwrap();
        assert_eq!(s.roots.current(), Location::Portable);
    }

    #[test]
    fn unwritable_target_fails_before_moving() {
        let s = Sandbox::new("unwritable");
        std::fs::create_dir_all(&s.roots.default_dir).unwrap();
        std::fs::write(s.roots.default_dir.join(LOG_FILE), "log").unwrap();
        // Um arquivo no lugar da pasta: não dá para criar nada dentro.
        let blocker = s.base.join("blocker");
        std::fs::write(&blocker, "x").unwrap();
        assert!(s.roots.relocate(&Location::Custom(blocker.join("sub"))).is_err());
        assert_eq!(s.roots.current(), Location::Default);
        assert!(s.roots.default_dir.join(LOG_FILE).exists());
    }

    #[test]
    fn pointer_to_missing_dir_falls_back_to_default() {
        let s = Sandbox::new("missing");
        std::fs::create_dir_all(&s.roots.default_dir).unwrap();
        std::fs::write(s.roots.default_dir.join(LOCATION_FILE), "dir = 'Z:\\\\nope\\\\gone'").unwrap();
        assert_eq!(s.roots.current(), Location::Default);
    }
}

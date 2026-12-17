//! Tudo o que depende do sistema operacional fica atrás deste crate.
//! Hoje só Windows; Linux e macOS entram como módulos irmãos.

use std::path::PathBuf;

use cc_core::Source;

#[cfg(windows)]
mod autostart;
#[cfg(windows)]
mod gpu;
mod location;
#[cfg(windows)]
mod pawnio;
#[cfg(windows)]
mod windows;

#[cfg(windows)]
pub use autostart::{autostart_enabled, is_elevated, repair_autostart, set_autostart, TRAY_ARGUMENT};
#[cfg(windows)]
pub use pawnio::pawnio_installed;
pub use location::{Location, Roots};
#[cfg(windows)]
pub use windows::instance_count;

pub const CONFIG_FILE: &str = "chilichippers.toml";
pub const LOG_FILE: &str = "history.cclog";

/// Fontes de sensores. Só a temperatura da CPU depende de driver e de privilégio elevado.
pub fn sources() -> Vec<Box<dyn Source>> {
    #[cfg(windows)]
    {
        windows::sources()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// Pasta atual de config e log.
pub fn data_dir() -> PathBuf {
    Roots::system().data_dir()
}

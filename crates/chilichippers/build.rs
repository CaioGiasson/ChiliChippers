//! Embute no executável o manifesto (pelo próprio linker da Microsoft) e o ícone
//! com as informações de versão (pelo `rc.exe` do Windows SDK, que acompanha as
//! ferramentas de compilação). Sem dependência extra.

use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=../../assets/chilichippers.ico");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return;
    }
    let crate_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}", crate_dir.join("app.manifest").display());

    let resources = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("app.res");
    let compiled = resource_compiler().is_some_and(|rc| {
        Command::new(rc)
            .current_dir(&crate_dir)
            .args(["/nologo", "/fo"])
            .arg(&resources)
            .arg("app.rc")
            .status()
            .is_ok_and(|status| status.success())
    });
    if compiled {
        println!("cargo:rustc-link-arg-bins={}", resources.display());
    } else {
        // O programa funciona igual; só fica sem ícone no Explorer.
        println!("cargo:warning=rc.exe not found or failed: the executable will have no icon in Explorer");
    }
}

/// O `rc.exe` de 64 bits do Windows SDK mais recente instalado.
fn resource_compiler() -> Option<PathBuf> {
    let kits = Path::new(&std::env::var("ProgramFiles(x86)").ok()?).join("Windows Kits").join("10").join("bin");
    let mut versions: Vec<PathBuf> = std::fs::read_dir(kits).ok()?.flatten().map(|entry| entry.path()).collect();
    versions.sort();
    versions.into_iter().rev().map(|version| version.join("x64").join("rc.exe")).find(|rc| rc.is_file())
}
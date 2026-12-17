//! O que cerca o driver PawnIO: baixar o instalador oficial quando o usuário
//! pede, abrir o site e reiniciar o programa como administrador. É o único
//! ponto do programa que acessa a rede, e só depois de um aviso aceito.

use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::ptr;

use windows_sys::core::{w, PCWSTR};
use windows_sys::Win32::Foundation::{CloseHandle, HWND};
use windows_sys::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use crate::wide;

/// Argumento passado à cópia elevada, com o id do processo que a iniciou.
pub const ELEVATED_FROM: &str = "--elevated-from";

const SITE: &str = "https://pawnio.eu/";
/// Versão fixa, e não "a mais recente", para o arquivo poder ser conferido.
const INSTALLER_URL: &str = "https://github.com/namazso/PawnIO.Setup/releases/download/2.2.0/PawnIO_setup.exe";
/// SHA-256 publicado pelo GitHub para o arquivo acima.
const INSTALLER_SHA256: &str = "1f519a22e47187f70a1379a48ca604981c4fcf694f4e65b734aaa74a9fba3032";

/// Quanto a cópia elevada espera a anterior terminar.
const PARENT_EXIT_TIMEOUT_MS: u32 = 15_000;

#[link(name = "urlmon")]
extern "system" {
    fn URLDownloadToFileW(caller: *mut c_void, url: PCWSTR, file: PCWSTR, reserved: u32, callback: *mut c_void) -> i32;
}

#[link(name = "bcrypt")]
extern "system" {
    fn BCryptOpenAlgorithmProvider(algorithm: *mut *mut c_void, id: PCWSTR, implementation: PCWSTR, flags: u32) -> i32;
    fn BCryptHash(
        algorithm: *mut c_void,
        secret: *const u8,
        secret_length: u32,
        input: *const u8,
        input_length: u32,
        output: *mut u8,
        output_length: u32,
    ) -> i32;
    fn BCryptCloseAlgorithmProvider(algorithm: *mut c_void, flags: u32) -> i32;
}

fn sha256_hex(data: &[u8]) -> Option<String> {
    let mut digest = [0u8; 32];
    // SAFETY: `algorithm` só é usado depois de a abertura dar certo e é fechado antes de sair; `data` é uma
    // fatia viva, lida com o próprio tamanho, e `digest` tem os 32 bytes que o SHA-256 escreve.
    let status = unsafe {
        let mut algorithm = ptr::null_mut();
        if BCryptOpenAlgorithmProvider(&mut algorithm, w!("SHA256"), ptr::null(), 0) != 0 {
            return None;
        }
        let status =
            BCryptHash(algorithm, ptr::null(), 0, data.as_ptr(), data.len() as u32, digest.as_mut_ptr(), 32);
        BCryptCloseAlgorithmProvider(algorithm, 0);
        status
    };
    (status == 0).then(|| digest.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// Baixa `url` para `destination` e só mantém o arquivo se o conteúdo for o esperado.
fn download_verified(url: &str, sha256: &str, destination: &Path) -> bool {
    let (url, file) = (wide(url), wide(&destination.to_string_lossy()));
    // SAFETY: `url` e `file` vêm de `wide`, que termina em NUL, e vivem até o fim da função; a chamada é
    // síncrona, e chamador e callback nulos são aceitos pela API.
    let downloaded =
        unsafe { URLDownloadToFileW(ptr::null_mut(), url.as_ptr(), file.as_ptr(), 0, ptr::null_mut()) } == 0;
    let intact = downloaded
        && std::fs::read(destination).ok().and_then(|bytes| sha256_hex(&bytes)).is_some_and(|hash| hash == sha256);
    if !intact {
        let _ = std::fs::remove_file(destination);
    }
    intact
}

/// # Safety
/// `verb` precisa apontar para uma string UTF-16 terminada em NUL, e `owner` ser nulo ou uma janela viva.
unsafe fn shell(owner: HWND, verb: PCWSTR, target: &str, arguments: &str) -> bool {
    let (target, arguments) = (wide(target), wide(arguments));
    // Acima de 32 é sucesso; o usuário recusar a confirmação do Windows conta como falha.
    // SAFETY: `target` e `arguments` vêm de `wide`, terminam em NUL e vivem até o fim da chamada; o diretório
    // nulo é aceito pela API; `verb` e `owner` são garantidos por quem chama.
    unsafe { ShellExecuteW(owner, verb, target.as_ptr(), arguments.as_ptr(), ptr::null(), SW_SHOWNORMAL) as usize > 32 }
}

/// Baixa o instalador oficial do PawnIO, confere e o abre como administrador.
///
/// # Safety
/// `owner` precisa ser nulo ou uma janela viva.
pub unsafe fn install_pawnio(owner: HWND) -> bool {
    let folder: PathBuf = std::env::temp_dir().join("ChiliChippers");
    let installer = folder.join("PawnIO_setup.exe");
    std::fs::create_dir_all(&folder).is_ok()
        && download_verified(INSTALLER_URL, INSTALLER_SHA256, &installer)
        // SAFETY: o verbo é um literal `w!`, estático e terminado em NUL; `owner` é garantido por quem chama.
        && unsafe { shell(owner, w!("runas"), &installer.to_string_lossy(), "") }
}

/// # Safety
/// `owner` precisa ser nulo ou uma janela viva.
pub unsafe fn open_site(owner: HWND) -> bool {
    // SAFETY: o verbo é um literal `w!`, estático e terminado em NUL; `owner` é garantido por quem chama.
    unsafe { shell(owner, w!("open"), SITE, "") }
}

/// Inicia outra cópia do programa como administrador; esta deve sair em seguida.
pub fn relaunch_elevated(start_in_tray: bool) -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    let tray = if start_in_tray { cc_platform::TRAY_ARGUMENT } else { "" };
    let arguments = format!("{ELEVATED_FROM} {} {tray}", std::process::id());
    // SAFETY: o verbo é um literal `w!`, estático e terminado em NUL, e o dono é nulo, que `shell` aceita.
    unsafe { shell(ptr::null_mut(), w!("runas"), &exe.to_string_lossy(), &arguments) }
}

/// Na cópia elevada: espera a anterior sair, para não ser tomada por segunda execução.
pub fn wait_for_exit(process_id: u32) {
    // SAFETY: `OpenProcess` devolve nulo para id inexistente (inclusive 0), e o handle só é usado e fechado quando
    // não é nulo; nenhum ponteiro é passado.
    unsafe {
        let process = OpenProcess(PROCESS_SYNCHRONIZE, 0, process_id);
        if !process.is_null() {
            WaitForSingleObject(process, PARENT_EXIT_TIMEOUT_MS);
            CloseHandle(process);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_the_standard_test_vector() {
        assert_eq!(
            sha256_hex(b"abc").as_deref(),
            Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        );
    }

    /// Acessa a rede: baixa o pacote de módulos do PawnIO (84 KB), o mesmo de
    /// onde saiu o `IntelMSR.bin` do projeto. Rodar com `--ignored`.
    #[test]
    #[ignore]
    fn download_is_kept_only_when_the_hash_matches() {
        const URL: &str = "https://github.com/namazso/PawnIO.Modules/releases/download/0.2.12/release_0_2_12.zip";
        const SHA256: &str = "09698897ce19b92f1043a2e322cfcf0b1fe823e0b576971b178a65244fb0af9d";
        let file = std::env::temp_dir().join("chilichippers-download-test.zip");
        assert!(download_verified(URL, SHA256, &file));
        assert!(file.is_file());
        assert!(!download_verified(URL, INSTALLER_SHA256, &file));
        assert!(!file.exists());
    }
}

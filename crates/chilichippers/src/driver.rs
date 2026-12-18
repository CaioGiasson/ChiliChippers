//! O que cerca o driver PawnIO: baixar o instalador oficial quando o usuário
//! pede, abrir o site e reiniciar o programa como administrador. É o único
//! ponto do programa que acessa a rede, e só depois de um aviso aceito.

use std::ffi::c_void;
use std::fs::File;
use std::io::Read;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::ptr;

use windows_sys::core::{w, PCWSTR};
use windows_sys::Win32::Foundation::{CloseHandle, HWND};
use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;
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

/// Abre `path` e só devolve o arquivo se o conteúdo for o esperado.
///
/// O arquivo é aberto sem compartilhar escrita nem exclusão: enquanto o valor devolvido viver, nenhum
/// outro processo consegue alterar, apagar, renomear ou substituir o arquivo, então o que foi conferido
/// é o que será executado.
fn open_verified(path: &Path, sha256: &str) -> Option<File> {
    let mut file = File::options().read(true).share_mode(FILE_SHARE_READ).open(path).ok()?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    (sha256_hex(&bytes)? == sha256).then_some(file)
}

/// Baixa `url` para `destination` e só mantém o arquivo se o conteúdo for o esperado. O arquivo devolvido
/// é a trava de [`open_verified`]: quem chama o mantém vivo até terminar de usar `destination`.
fn download_verified(url: &str, sha256: &str, destination: &Path) -> Option<File> {
    // Sobra de uma tentativa anterior nunca passa por download de agora.
    let _ = std::fs::remove_file(destination);
    let (url, file) = (wide(url), wide(&destination.to_string_lossy()));
    // SAFETY: `url` e `file` vêm de `wide`, que termina em NUL, e vivem até o fim da função; a chamada é
    // síncrona, e chamador e callback nulos são aceitos pela API.
    let downloaded =
        unsafe { URLDownloadToFileW(ptr::null_mut(), url.as_ptr(), file.as_ptr(), 0, ptr::null_mut()) } == 0;
    let verified = if downloaded { open_verified(destination, sha256) } else { None };
    if verified.is_none() {
        let _ = std::fs::remove_file(destination);
    }
    verified
}

const INSTALLER_FOLDER_PREFIX: &str = "ChiliChippers-setup-";
const INSTALLER_NAME: &str = "PawnIO_setup.exe";

/// Cria, dentro de `parent`, uma pasta que não existia: `create_dir` falha se o nome já estiver em uso,
/// então a pasta devolvida nunca é um atalho (junction) deixado ali por outro programa para ser
/// redirecionado depois da conferência.
fn private_folder(parent: &Path) -> Option<PathBuf> {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos();
    (0..16).find_map(|attempt| {
        let name = format!("{INSTALLER_FOLDER_PREFIX}{:x}-{:x}", std::process::id(), stamp + attempt);
        let folder = parent.join(name);
        std::fs::create_dir(&folder).ok().map(|()| folder)
    })
}

/// Apaga o que instalações anteriores deixaram. Atalhos com o mesmo prefixo são ignorados: seguir um
/// deles apagaria um arquivo fora da pasta temporária.
fn remove_old_folders(parent: &Path) {
    let Ok(entries) = std::fs::read_dir(parent) else { return };
    for entry in entries.flatten() {
        let ours = entry.file_name().to_string_lossy().starts_with(INSTALLER_FOLDER_PREFIX);
        if ours && entry.file_type().is_ok_and(|kind| kind.is_dir() && !kind.is_symlink()) {
            let _ = std::fs::remove_file(entry.path().join(INSTALLER_NAME));
            let _ = std::fs::remove_dir(entry.path());
        }
    }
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
/// O instalador fica em `%TEMP%\ChiliChippers-setup-<aleatório>\PawnIO_setup.exe`. Qualquer programa do
/// usuário pode escrever em `%TEMP%`, então três coisas impedem que outro arquivo seja executado no
/// lugar do conferido, entre a conferência e a confirmação de administrador:
///
/// - a pasta é criada na hora, com nome novo, e não pode ser um atalho preparado antes;
/// - o arquivo é conferido pelo SHA-256 fixo e mantido travado até o Windows iniciá-lo;
/// - o Windows não deixa renomear nem apagar uma pasta com um arquivo aberto dentro dela.
///
/// Fora do alcance desta proteção: a trava é solta quando o instalador começa a rodar, e um programa que
/// já roda como o mesmo usuário tem outros meios de interferir em processos desse usuário.
/// A pasta permanece até a próxima instalação, que a apaga; o arquivo nunca é executado de novo sem
/// nova conferência.
///
/// # Safety
/// `owner` precisa ser nulo ou uma janela viva.
pub unsafe fn install_pawnio(owner: HWND) -> bool {
    let temp = std::env::temp_dir();
    remove_old_folders(&temp);
    let Some(folder) = private_folder(&temp) else { return false };
    let installer = folder.join(INSTALLER_NAME);
    let Some(_lock) = download_verified(INSTALLER_URL, INSTALLER_SHA256, &installer) else { return false };
    // `ShellExecuteW` só volta depois da confirmação do Windows, com o processo criado ou recusado.
    // SAFETY: o verbo é um literal `w!`, estático e terminado em NUL; `owner` é garantido por quem chama.
    unsafe { shell(owner, w!("runas"), &installer.to_string_lossy(), "") }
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
    use std::io::Write;
    use std::net::TcpListener;

    #[test]
    fn sha256_matches_the_standard_test_vector() {
        assert_eq!(
            sha256_hex(b"abc").as_deref(),
            Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        );
    }

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> TempDir {
            let path = std::env::temp_dir().join(format!("chilichippers-test-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            TempDir(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const PAYLOAD: &[u8] = b"conteudo esperado do instalador";

    fn payload_sha256() -> String {
        sha256_hex(PAYLOAD).unwrap()
    }

    /// Servidor HTTP mínimo, só na máquina local: responde `response` a toda conexão e a fecha.
    fn serve(response: Vec<u8>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://127.0.0.1:{}/PawnIO_setup.exe", listener.local_addr().unwrap().port());
        std::thread::spawn(move || {
            for mut connection in listener.incoming().flatten() {
                let mut request = [0u8; 2048];
                let _ = connection.read(&mut request);
                let _ = connection.write_all(&response);
            }
        });
        url
    }

    fn http_response(status: &str, declared_length: usize, body: &[u8]) -> Vec<u8> {
        let head = format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/octet-stream\r\nContent-Length: {declared_length}\r\n\
             Cache-Control: no-store\r\nConnection: close\r\n\r\n"
        );
        [head.as_bytes(), body].concat()
    }

    #[test]
    fn verified_file_cannot_be_swapped_while_the_lock_is_held() {
        let dir = TempDir::new("lock");
        let file = dir.0.join("installer.bin");
        std::fs::write(&file, PAYLOAD).unwrap();

        let lock = open_verified(&file, &payload_sha256()).expect("conteúdo esperado");
        assert!(std::fs::write(&file, b"outro programa").is_err(), "escrita deveria ser negada");
        assert!(std::fs::remove_file(&file).is_err(), "exclusão deveria ser negada");
        assert!(std::fs::rename(&file, dir.0.join("moved.bin")).is_err(), "renomear deveria ser negado");
        assert!(std::fs::rename(&dir.0, dir.0.with_extension("moved")).is_err(), "a pasta não pode ser trocada");
        assert_eq!(std::fs::read(&file).unwrap(), PAYLOAD, "leitura continua permitida");

        drop(lock);
        assert!(std::fs::remove_file(&file).is_ok());
    }

    #[test]
    fn installer_folder_is_always_a_new_real_folder() {
        let dir = TempDir::new("private");
        let (first, second) = (private_folder(&dir.0).unwrap(), private_folder(&dir.0).unwrap());
        assert_ne!(first, second);
        for folder in [&first, &second] {
            assert!(std::fs::symlink_metadata(folder).unwrap().file_type().is_dir());
            assert_eq!(std::fs::read_dir(folder).unwrap().count(), 0, "a pasta nasce vazia");
        }
    }

    #[test]
    fn cleanup_removes_old_folders_but_never_follows_a_junction() {
        let dir = TempDir::new("cleanup");
        let old = private_folder(&dir.0).unwrap();
        std::fs::write(old.join(INSTALLER_NAME), PAYLOAD).unwrap();
        // Um atalho com o prefixo da pasta, apontando para outro lugar que tem um arquivo de mesmo nome.
        let outside = dir.0.join("outside");
        std::fs::create_dir(&outside).unwrap();
        std::fs::write(outside.join(INSTALLER_NAME), PAYLOAD).unwrap();
        let junction = dir.0.join(format!("{INSTALLER_FOLDER_PREFIX}junction"));
        let made = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(&junction).arg(&outside).output();
        assert!(made.is_ok_and(|output| output.status.success()), "mklink /J não exige administrador");

        remove_old_folders(&dir.0);
        assert!(!old.exists(), "a pasta antiga é apagada");
        assert!(outside.join(INSTALLER_NAME).exists(), "o arquivo atrás do atalho não é tocado");
        let _ = std::fs::remove_dir(&junction);
    }

    #[test]
    fn locked_executable_can_still_be_started() {
        let dir = TempDir::new("run");
        let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32").join("whoami.exe");
        let copy = dir.0.join("whoami.exe");
        std::fs::copy(&system, &copy).unwrap();
        let sha256 = sha256_hex(&std::fs::read(&copy).unwrap()).unwrap();

        let lock = open_verified(&copy, &sha256).expect("conteúdo esperado");
        let status = std::process::Command::new(&copy).output().expect("o Windows inicia o arquivo travado");
        assert!(status.status.success());
        drop(lock);
    }

    #[test]
    fn corrupted_file_is_rejected() {
        let dir = TempDir::new("corrupt");
        let file = dir.0.join("installer.bin");
        std::fs::write(&file, &PAYLOAD[..PAYLOAD.len() - 1]).unwrap();
        assert!(open_verified(&file, &payload_sha256()).is_none());
        assert!(open_verified(&dir.0.join("missing.bin"), &payload_sha256()).is_none());
    }

    #[test]
    fn complete_download_is_kept_and_locked() {
        let dir = TempDir::new("complete");
        let file = dir.0.join("installer.bin");
        let url = serve(http_response("200 OK", PAYLOAD.len(), PAYLOAD));
        let lock = download_verified(&url, &payload_sha256(), &file).expect("download íntegro");
        assert!(std::fs::write(&file, b"outro programa").is_err());
        drop(lock);
        assert_eq!(std::fs::read(&file).unwrap(), PAYLOAD);
    }

    #[test]
    fn truncated_download_is_discarded() {
        let dir = TempDir::new("truncated");
        let file = dir.0.join("installer.bin");
        let url = serve(http_response("200 OK", PAYLOAD.len(), &PAYLOAD[..10]));
        assert!(download_verified(&url, &payload_sha256(), &file).is_none());
        assert!(!file.exists());
    }

    #[test]
    fn unexpected_http_response_is_discarded() {
        let dir = TempDir::new("http");
        let file = dir.0.join("installer.bin");
        let page = b"<html>Not Found</html>";
        for status in ["404 Not Found", "200 OK"] {
            let url = serve(http_response(status, page.len(), page));
            assert!(download_verified(&url, &payload_sha256(), &file).is_none(), "{status}");
            assert!(!file.exists(), "{status}");
        }
    }

    #[test]
    fn failed_download_does_not_leave_a_stale_file_behind() {
        let dir = TempDir::new("stale");
        let file = dir.0.join("installer.bin");
        // Uma tentativa anterior deixou o arquivo certo; o download de agora falha.
        std::fs::write(&file, PAYLOAD).unwrap();
        let closed_port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let url = format!("http://127.0.0.1:{closed_port}/PawnIO_setup.exe");
        assert!(download_verified(&url, &payload_sha256(), &file).is_none());
        assert!(!file.exists());
    }

    /// Acessa a rede: baixa o pacote de módulos do PawnIO (84 KB), o mesmo de
    /// onde saiu o `IntelMSR.bin` do projeto. Rodar com `--ignored`.
    #[test]
    #[ignore]
    fn download_from_github_is_kept_only_when_the_hash_matches() {
        const URL: &str = "https://github.com/namazso/PawnIO.Modules/releases/download/0.2.12/release_0_2_12.zip";
        const SHA256: &str = "09698897ce19b92f1043a2e322cfcf0b1fe823e0b576971b178a65244fb0af9d";
        let dir = TempDir::new("github");
        let file = dir.0.join("modules.zip");
        assert!(download_verified(URL, SHA256, &file).is_some());
        assert!(file.is_file());
        assert!(download_verified(URL, INSTALLER_SHA256, &file).is_none());
        assert!(!file.exists());
    }
}

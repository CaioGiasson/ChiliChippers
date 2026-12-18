//! "Iniciar com o Windows": valor em `HKCU\...\Run`, que não exige administrador,
//! ou tarefa agendada quando o programa precisa iniciar elevado.
//! O sistema é a fonte da verdade; a opção não é espelhada no arquivo de config.

use std::os::windows::ffi::OsStrExt;
use std::{mem, ptr};

use windows_sys::core::{w, PCWSTR};
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows_sys::Win32::System::Registry::{
    RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ,
};

const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const VALUE: PCWSTR = w!("ChiliChippers");

/// Passado ao programa quando é o Windows que o inicia: fica só na bandeja, sem abrir a janela.
pub const TRAY_ARGUMENT: &str = "--tray";

/// Linha de comando registrada: o caminho do executável atual entre aspas, mais o argumento acima.
fn expected_command() -> Option<Vec<u16>> {
    let exe = std::env::current_exe().ok()?;
    let mut command: Vec<u16> = vec![b'"' as u16];
    command.extend(exe.as_os_str().encode_wide());
    command.push(b'"' as u16);
    command.extend(format!(" {TRAY_ARGUMENT}").encode_utf16());
    command.push(0);
    Some(command)
}

fn registered_command() -> Option<Vec<u16>> {
    let mut buffer = [0u16; 1024];
    let mut bytes = mem::size_of_val(&buffer) as u32;
    // SAFETY: `RUN_KEY` e `VALUE` são literais `w!` terminados em NUL; `buffer` é local e `bytes`
    // informa o tamanho dele em bytes, então a API não escreve além dos 1024 `u16`.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN_KEY,
            VALUE,
            RRF_RT_REG_SZ,
            ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    (status == 0).then(|| buffer[..bytes as usize / 2].to_vec())
}

/// Tarefa agendada usada no lugar do valor em `Run` quando o programa precisa
/// iniciar elevado: um programa iniciado pelo `Run` teria de pedir a confirmação
/// do Windows (UAC) a cada login.
const TASK_NAME: &str = "ChiliChippers";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn schtasks(arguments: &[&str]) -> bool {
    use std::os::windows::process::CommandExt;
    // Caminho completo: o programa pode estar elevado e não deve confiar no PATH.
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    std::process::Command::new(std::path::Path::new(&root).join("System32").join("schtasks.exe"))
        .args(arguments)
        .creation_flags(CREATE_NO_WINDOW)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Definição da tarefa: no login deste usuário, com o privilégio mais alto, sem
/// os limites padrão do agendador (parar após 3 dias, não rodar na bateria).
fn task_xml(user: &str, exe: &str) -> String {
    let (user, exe) = (xml_escape(user), xml_escape(exe));
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <Triggers><LogonTrigger><Enabled>true</Enabled><UserId>{user}</UserId></LogonTrigger></Triggers>
  <Principals><Principal id="Author"><UserId>{user}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>HighestAvailable</RunLevel></Principal></Principals>
  <Settings><MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy><DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries><StopIfGoingOnBatteries>false</StopIfGoingOnBatteries><ExecutionTimeLimit>PT0S</ExecutionTimeLimit><Enabled>true</Enabled></Settings>
  <Actions Context="Author"><Exec><Command>{exe}</Command><Arguments>{TRAY_ARGUMENT}</Arguments></Exec></Actions>
</Task>
"#
    )
}

fn create_task() -> bool {
    let (Ok(exe), Ok(domain), Ok(name)) =
        (std::env::current_exe(), std::env::var("USERDOMAIN"), std::env::var("USERNAME"))
    else {
        return false;
    };
    let xml = task_xml(&format!("{domain}\\{name}"), &exe.to_string_lossy());
    // O agendador espera UTF-16 com marca de ordem de bytes.
    let bytes: Vec<u8> = std::iter::once(0xFEFFu16).chain(xml.encode_utf16()).flat_map(u16::to_le_bytes).collect();
    let file = std::env::temp_dir().join("chilichippers-task.xml");
    if std::fs::write(&file, bytes).is_err() {
        return false;
    }
    let created = schtasks(&["/Create", "/TN", TASK_NAME, "/XML", &file.to_string_lossy(), "/F"]);
    let _ = std::fs::remove_file(&file);
    created
}

fn task_exists() -> bool {
    schtasks(&["/Query", "/TN", TASK_NAME])
}

fn set_run_value(enabled: bool) -> bool {
    let status = if enabled {
        let Some(command) = expected_command() else { return false };
        let bytes = mem::size_of_val(command.as_slice()) as u32;
        // SAFETY: `command` segue vivo até o fim da chamada, termina em NUL (`expected_command`) e
        // `bytes` é o tamanho exato do slice em bytes; os nomes são literais `w!` terminados em NUL.
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, RUN_KEY, VALUE, REG_SZ, command.as_ptr().cast(), bytes) }
    } else {
        // SAFETY: só recebe a chave predefinida `HKEY_CURRENT_USER` e literais `w!` terminados em NUL.
        unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, VALUE) }
    };
    status == 0 || !enabled
}

/// Com esta variável de ambiente definida, o programa não lê nem altera o início com o Windows.
/// Existe para os roteiros de `tests/windows`, que rodam cópias descartáveis do executável: sem ela,
/// uma cópia de teste regravaria o valor em `Run` do usuário apontando para si mesma.
pub const AUTOSTART_OFF_VARIABLE: &str = "CHILICHIPPERS_NO_AUTOSTART";

fn autostart_off() -> bool {
    std::env::var_os(AUTOSTART_OFF_VARIABLE).is_some()
}

pub fn autostart_enabled() -> bool {
    !autostart_off() && (registered_command().is_some() || task_exists())
}

/// O que fazer com o valor em `Run` quando o início não é pela tarefa agendada: `(gravar, deu certo)`.
/// Uma tarefa que não pôde ser removida continua iniciando o programa a cada login, então o valor
/// em `Run` não é criado junto (seriam dois inícios) e o pedido de desligar não foi atendido.
fn run_value_plan(enabled: bool, task_left: bool) -> (bool, bool) {
    (enabled && !task_left, enabled || !task_left)
}

/// `elevated`: iniciar já como administrador, pela tarefa agendada. Criar ou
/// remover a tarefa só funciona com o programa elevado. Devolve `false` quando o
/// início com o Windows não ficou como pedido.
pub fn set_autostart(enabled: bool, elevated: bool) -> bool {
    if autostart_off() {
        return true;
    }
    if enabled && elevated {
        return create_task() && set_run_value(false);
    }
    let task_left = task_exists() && !schtasks(&["/Delete", "/TN", TASK_NAME, "/F"]);
    let (run_value, done) = run_value_plan(enabled, task_left);
    set_run_value(run_value) && done
}

/// O processo atual roda com privilégio de administrador?
pub fn is_elevated() -> bool {
    // SAFETY: `token` só é usado e fechado depois de `OpenProcessToken` ter dado certo, e é fechado
    // uma única vez; `elevation` e `returned` são locais, com o tamanho exato de `TOKEN_ELEVATION` informado.
    unsafe {
        let mut token = ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut returned = 0u32;
        let known = GetTokenInformation(
            token,
            TokenElevation,
            (&mut elevation as *mut TOKEN_ELEVATION).cast(),
            mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut returned,
        );
        CloseHandle(token);
        known != 0 && elevation.TokenIsElevated != 0
    }
}

/// Executável movido com a opção ligada: corrige o caminho registrado.
pub fn repair_autostart() {
    if autostart_off() {
        return;
    }
    if let (Some(registered), Some(expected)) = (registered_command(), expected_command()) {
        if registered != expected {
            set_run_value(true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leftover_task_never_gets_a_run_value_beside_it() {
        assert_eq!(run_value_plan(true, false), (true, true));
        assert_eq!(run_value_plan(false, false), (false, true));
        assert_eq!(run_value_plan(true, true), (false, true));
        assert_eq!(run_value_plan(false, true), (false, false));
    }

    #[test]
    fn task_runs_elevated_at_logon_without_scheduler_limits() {
        let xml = task_xml("PC\\Ana & Bia", "C:\\Apps\\<x>\\chilichippers.exe");
        assert!(xml.contains("<UserId>PC\\Ana &amp; Bia</UserId>"));
        assert!(xml.contains("<Command>C:\\Apps\\&lt;x&gt;\\chilichippers.exe</Command><Arguments>--tray</Arguments>"));
        assert!(xml.contains("<RunLevel>HighestAvailable</RunLevel>"));
        assert!(xml.contains("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>"));
        assert!(xml.contains("<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>"));
    }
}

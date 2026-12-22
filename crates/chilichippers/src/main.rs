#![windows_subsystem = "windows"]

mod driver;
mod i18n;
mod overlay;
mod sampler;
mod settings;

use std::cell::RefCell;
use std::collections::HashMap;
use std::fs::File;
use std::io::{self, BufWriter};
use std::ops::RangeInclusive;
use std::path::Path;
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};
use std::sync::Mutex;
use std::{mem, ptr};

use cc_core::{AlertEvent, Config, PeekConfig, Sample, SensorKind};
use cc_logfmt::LogFile;
use i18n::{tr, Lang, Msg};
use sampler::{Notice, Sampler, Status};
use windows_sys::core::w;
use windows_sys::Win32::Foundation::{
    GetLastError, ERROR_ALREADY_EXISTS, FILETIME, HWND, LPARAM, LRESULT, POINT, SYSTEMTIME, WPARAM,
};
use windows_sys::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::System::Time::{SystemTimeToFileTime, TzSpecificLocalTimeToSystemTime};
use windows_sys::Win32::UI::Controls::{
    InitCommonControlsEx, ICC_DATE_CLASSES, ICC_HOTKEY_CLASS, ICC_STANDARD_CLASSES, ICC_TAB_CLASSES, INITCOMMONCONTROLSEX,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT,
};
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE,
    NIM_MODIFY, NIM_SETVERSION, NOTIFYICONDATAW, NOTIFYICON_VERSION_4,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, AppendMenuW, ChangeWindowMessageFilterEx, CreateIconFromResourceEx, CreatePopupMenu,
    CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu, DestroyWindow, DispatchMessageW, FindWindowW, GetCursorPos,
    GetMessageW, GetSystemMetrics, IsDialogMessageW, KillTimer, PostMessageW, PostQuitMessage, RegisterClassW,
    RegisterWindowMessageW, SetForegroundWindow, SetTimer, TrackPopupMenu, TranslateMessage, ASFW_ANY, HICON,
    LR_DEFAULTCOLOR, MF_SEPARATOR, MF_STRING, MSG, MSGFLT_ALLOW, SM_CXSMICON, TPM_RIGHTBUTTON, WM_APP, WM_CLOSE,
    WM_COMMAND, WM_CONTEXTMENU, WM_DESTROY, WM_ENDSESSION, WM_HOTKEY, WM_LBUTTONDBLCLK, WM_NULL, WM_RBUTTONUP,
    WM_TIMER, WNDCLASSW,
};

const WM_TRAY: u32 = WM_APP + 1;
/// Enviada pela thread de amostragem; `wParam` carrega o `Status`.
const WM_STATUS: u32 = WM_APP + 2;
/// Enviada por uma segunda execução do programa: abre as configurações desta.
const WM_SHOW_SETTINGS: u32 = WM_APP + 3;
/// Há leituras novas em `LIVE`.
const WM_LIVE: u32 = WM_APP + 4;
/// Há eventos de alerta em `ALERTS`.
const WM_ALERT: u32 = WM_APP + 5;
const TRAY_ICON_ID: u32 = 1;
/// Temporizador que tenta de novo pôr o ícone na bandeja enquanto ela não existe (início do login).
const TRAY_RETRY_TIMER: usize = 1;
const TRAY_RETRY_MS: u32 = 2000;
/// Cinco minutos de tentativas; depois disso só o aviso `TaskbarCreated` recoloca o ícone.
const TRAY_RETRY_LIMIT: u32 = 150;
const PEEK_HOTKEY_ID: i32 = 1;
const MENU_EXIT: usize = 1;
const MENU_SETTINGS: usize = 2;
const MENU_PEEK: usize = 3;
const MENU_EXPORT: usize = 4;

const STATUS_OK: u32 = 0;
const STATUS_LOG_UNAVAILABLE: u32 = 1;
const STATUS_CONFIG_INVALID: u32 = 2;

// Modificadores como o controle de atalho do Windows os devolve (HOTKEYF_*).
const HOTKEYF_SHIFT: u32 = 1;
const HOTKEYF_CONTROL: u32 = 2;
const HOTKEYF_ALT: u32 = 4;

static ICON_FILE: &[u8] = include_bytes!("../../../assets/chilichippers.ico");
/// Mensagem que o Explorer difunde ao recriar a barra de tarefas.
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
static TRAY_RETRIES: AtomicU32 = AtomicU32::new(0);
static STATUS: AtomicU32 = AtomicU32::new(STATUS_OK);
static LANGUAGE: AtomicU32 = AtomicU32::new(0);
/// `HWND` da janela oculta da bandeja, como inteiro.
static TRAY_WINDOW: AtomicIsize = AtomicIsize::new(0);
/// Última leitura de cada sensor, escrita pela thread de amostragem.
static LIVE: Mutex<Vec<Sample>> = Mutex::new(Vec::new());
/// Alertas à espera da thread da interface.
static ALERTS: Mutex<Vec<AlertEvent>> = Mutex::new(Vec::new());

thread_local! {
    static SAMPLER: RefCell<Option<Sampler>> = const { RefCell::new(None) };
}

pub(crate) fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

pub(crate) fn lang() -> Lang {
    Lang::ALL[LANGUAGE.load(Ordering::Relaxed) as usize % Lang::ALL.len()]
}

pub(crate) fn set_lang(lang: Lang) {
    LANGUAGE.store(Lang::ALL.iter().position(|&l| l == lang).unwrap_or(0) as u32, Ordering::Relaxed);
    refresh_tooltip();
}

/// Configuração salva; ausente ou inválida, os padrões.
/// Encerra o programa pelo mesmo caminho do "Sair" do menu.
pub(crate) fn quit() {
    // SAFETY: `PostMessageW` só enfileira a mensagem, sem ponteiro nos parâmetros; com o HWND nulo ou já
    // destruído a chamada apenas falha.
    unsafe { PostMessageW(TRAY_WINDOW.load(Ordering::Relaxed) as HWND, WM_CLOSE, 0, 0) };
}

pub(crate) fn load_config() -> Config {
    std::fs::read_to_string(cc_platform::data_dir().join(cc_platform::CONFIG_FILE))
        .ok()
        .and_then(|text| Config::from_toml(&text).ok())
        .unwrap_or_default()
}

pub(crate) fn live_values() -> Vec<Sample> {
    LIVE.lock().map(|live| live.clone()).unwrap_or_default()
}

/// Quantas instâncias de cada sensor estão sendo lidas agora.
pub(crate) fn live_counts() -> HashMap<SensorKind, u32> {
    let mut counts = HashMap::new();
    for sample in live_values() {
        *counts.entry(sample.kind).or_default() += 1;
    }
    counts
}

/// Exporta para CSV os registros do período (segundos Unix). Devolve quantos foram escritos.
pub(crate) fn export_csv(destination: &Path, period: RangeInclusive<u32>) -> io::Result<usize> {
    let source = cc_platform::data_dir().join(cc_platform::LOG_FILE);
    let mut log = LogFile::open(&source).map_err(|e| io::Error::other(e.to_string()))?;
    cc_core::export::write_csv(&mut log, BufWriter::new(File::create(destination)?), period)
}

/// Segundos Unix de um instante dado no horário local do computador.
pub(crate) fn local_to_unix(local: &SYSTEMTIME) -> Option<u32> {
    // SAFETY: `SYSTEMTIME` e `FILETIME` só têm inteiros, então zeradas são válidas.
    let (mut utc, mut file): (SYSTEMTIME, FILETIME) = unsafe { (mem::zeroed(), mem::zeroed()) };
    // SAFETY: os três ponteiros apontam para structs locais vivas; o fuso nulo significa o do sistema, e uma data
    // impossível faz as chamadas falharem.
    let converted = unsafe {
        TzSpecificLocalTimeToSystemTime(ptr::null(), local, &mut utc) != 0 && SystemTimeToFileTime(&utc, &mut file) != 0
    };
    // FILETIME conta intervalos de 100 ns desde 1601; 11.644.473.600 s separam 1601 de 1970.
    let seconds = (((file.dwHighDateTime as u64) << 32) | file.dwLowDateTime as u64) / 10_000_000;
    converted.then(|| seconds.checked_sub(11_644_473_600)).flatten().and_then(|s| u32::try_from(s).ok())
}

/// Primeiro (`end = false`) ou último segundo de um dia do calendário local.
pub(crate) fn local_day(year: u16, month: u16, day: u16, end: bool) -> Option<u32> {
    // SAFETY: `SYSTEMTIME` só tem inteiros, então zerada é válida.
    let mut local: SYSTEMTIME = unsafe { mem::zeroed() };
    (local.wYear, local.wMonth, local.wDay) = (year, month, day);
    if end {
        (local.wHour, local.wMinute, local.wSecond) = (23, 59, 59);
    }
    local_to_unix(&local)
}

/// `AAAA-MM-DD` de `--from` e `--to`.
fn parse_day(text: &str, end: bool) -> Option<u32> {
    let mut parts = text.split('-').map(|part| part.parse::<u16>().ok());
    let (year, month, day) = (parts.next()??, parts.next()??, parts.next()??);
    if parts.next().is_some() {
        return None;
    }
    local_day(year, month, day, end)
}

/// Período pedido na linha de comando, depois de `--export-csv arquivo`: `--from` e `--to`, opcionais, em dias
/// do horário local e inclusivos. `None` para argumento desconhecido, data inválida ou período vazio.
fn parse_period(options: &[String]) -> Option<RangeInclusive<u32>> {
    let (mut from, mut to) = (0, u32::MAX);
    for pair in options.chunks(2) {
        match pair {
            [flag, day] if flag == "--from" => from = parse_day(day, false)?,
            [flag, day] if flag == "--to" => to = parse_day(day, true)?,
            _ => return None,
        }
    }
    (from <= to).then_some(from..=to)
}

/// Grava só a ordem das linhas da espiadinha; `false` quando não gravou. Arquivo ausente ou que o programa não
/// soube ler fica como está.
pub(crate) fn save_peek_order(order: &[String]) -> bool {
    let file = cc_platform::data_dir().join(cc_platform::CONFIG_FILE);
    let Some(mut config) = std::fs::read_to_string(&file).ok().and_then(|text| Config::from_toml(&text).ok()) else {
        return false;
    };
    config.peek.order = order.to_vec();
    std::fs::write(&file, config.to_toml()).is_ok()
}

pub(crate) fn start_sampler() {
    STATUS.store(STATUS_OK, Ordering::Relaxed);
    // As últimas leituras ficam para a espiadinha não abrir vazia; só saem as de sensores desligados.
    let read = load_config().kind_settings();
    if let Ok(mut live) = LIVE.lock() {
        live.retain(|sample| read.contains_key(&sample.kind));
    }
    // Alerta que a amostragem anterior deixou na fila não vale para a nova configuração.
    if let Ok(mut alerts) = ALERTS.lock() {
        alerts.clear();
    }
    overlay::clear_alerts();
    refresh_tooltip();
    // HWND não é `Send`; o valor inteiro é, e `PostMessageW` aceita qualquer thread.
    let target = TRAY_WINDOW.load(Ordering::Relaxed);
    let sampler = Sampler::spawn(move |notice| {
        // Leituras novas só interessam à interface com a espiadinha aberta; acordá-la à toa custa CPU.
        let wake = !matches!(notice, Notice::Live(_)) || overlay::peek_visible();
        let (message, wparam) = match notice {
            Notice::Status(Status::LogUnavailable | Status::LogWriteFailed) => (WM_STATUS, STATUS_LOG_UNAVAILABLE),
            Notice::Status(Status::LogRecovered) => (WM_STATUS, STATUS_OK),
            Notice::Status(Status::ConfigInvalid) => (WM_STATUS, STATUS_CONFIG_INVALID),
            Notice::Live(samples) => {
                if let Ok(mut live) = LIVE.lock() {
                    for sample in samples {
                        match live.iter_mut().find(|s| s.kind == sample.kind && s.instance == sample.instance) {
                            Some(slot) => *slot = sample,
                            None => live.push(sample),
                        }
                    }
                }
                (WM_LIVE, 0)
            }
            Notice::Alert(alert) => {
                if let Ok(mut alerts) = ALERTS.lock() {
                    alerts.push(alert);
                }
                (WM_ALERT, 0)
            }
        };
        if wake {
            // SAFETY: `PostMessageW` aceita qualquer thread e só enfileira inteiros (os dados vão pelos `Mutex`);
            // se a janela da bandeja já foi destruída, a chamada apenas falha.
            unsafe { PostMessageW(target as HWND, message, wparam as WPARAM, 0) };
        }
    });
    SAMPLER.with(|s| *s.borrow_mut() = Some(sampler));
}

pub(crate) fn stop_sampler() {
    if let Some(sampler) = SAMPLER.with(|s| s.borrow_mut().take()) {
        sampler.shutdown();
    }
}

/// Registra o atalho global da espiadinha. `false` quando outro programa já o usa.
pub(crate) fn register_hotkey(peek: &PeekConfig) -> bool {
    let window = TRAY_WINDOW.load(Ordering::Relaxed) as HWND;
    // SAFETY: só inteiros e o handle nos parâmetros; com janela nula, destruída ou de outra thread, ou sem
    // atalho registrado, a chamada apenas falha.
    unsafe { UnregisterHotKey(window, PEEK_HOTKEY_ID) };
    if peek.hotkey_key == 0 {
        return true;
    }
    let mut modifiers = MOD_NOREPEAT;
    for (flag, modifier) in [(HOTKEYF_SHIFT, MOD_SHIFT), (HOTKEYF_CONTROL, MOD_CONTROL), (HOTKEYF_ALT, MOD_ALT)] {
        if peek.hotkey_modifiers & flag != 0 {
            modifiers |= modifier;
        }
    }
    // SAFETY: mesmo handle do `UnregisterHotKey` acima; só inteiros nos parâmetros, e janela, tecla ou
    // modificador inválido faz a chamada falhar.
    unsafe { RegisterHotKey(window, PEEK_HOTKEY_ID, modifiers, peek.hotkey_key) != 0 }
}

/// Os avisos são bits independentes: `STATUS_OK` desfaz só o do log, porque a gravação voltar não
/// conserta um arquivo de configuração inválido.
fn merge_status(current: u32, notice: u32) -> u32 {
    if notice == STATUS_OK {
        current & !STATUS_LOG_UNAVAILABLE
    } else {
        current | notice
    }
}

/// Com os dois avisos ativos, a dica mostra o do log: é o que está perdendo dados agora.
fn tooltip_message(status: u32) -> Msg {
    if status & STATUS_LOG_UNAVAILABLE != 0 {
        Msg::TipLogUnavailable
    } else if status & STATUS_CONFIG_INVALID != 0 {
        Msg::TipConfigInvalid
    } else {
        Msg::TipOk
    }
}

fn tooltip() -> &'static str {
    tr(lang(), tooltip_message(STATUS.load(Ordering::Relaxed)))
}

fn main() {
    // `chilichippers.exe --export-csv arquivo.csv [--from AAAA-MM-DD] [--to AAAA-MM-DD]`: exporta e sai, sem
    // ir para a bandeja.
    let arguments: Vec<String> = std::env::args().collect();
    if let [_, flag, destination, options @ ..] = arguments.as_slice() {
        if flag == "--export-csv" {
            let exported = parse_period(options).is_some_and(|period| export_csv(Path::new(destination), period).is_ok());
            std::process::exit(!exported as i32);
        }
    }

    // SAFETY: esta é a thread principal: cria as janelas e roda o laço de mensagens, como as funções
    // `unsafe` chamadas aqui exigem. As strings de `w!` são estáticas e terminam em NUL; `WNDCLASSW` e `MSG`
    // zeradas são valores válidos (ponteiros nulos, `None`); os ponteiros passados apontam para locais vivos
    // durante cada chamada, e os HWND são conferidos contra nulo antes do uso.
    unsafe {
        let class_name = w!("ChiliChippersTray");
        let window_name = w!("ChiliChippers");

        // A temperatura da CPU exige administrador. Quem a ligou já aceitou o aviso;
        // recusada a confirmação do Windows, o programa segue sem esse sensor.
        let reads_cpu_temp = load_config().kind_settings().contains_key(&SensorKind::CpuTemp);
        // Iniciado com o Windows: fica só na bandeja. Aberto pelo usuário: mostra a janela.
        let start_in_tray = arguments.iter().any(|argument| argument == cc_platform::TRAY_ARGUMENT);
        let parent = arguments.iter().position(|argument| argument == driver::ELEVATED_FROM);
        match parent {
            Some(flag) => {
                driver::wait_for_exit(arguments.get(flag + 1).and_then(|id| id.parse().ok()).unwrap_or(0));
            }
            None => {
                let needs_elevation =
                    reads_cpu_temp && cc_platform::pawnio_installed() && !cc_platform::is_elevated();
                let alone = FindWindowW(class_name, window_name).is_null();
                if needs_elevation && alone && driver::relaunch_elevated(start_in_tray) {
                    return;
                }
            }
        }

        // O handle fica aberto até o processo terminar: é ele que marca a instância.
        CreateMutexW(ptr::null(), 0, w!("Local\\ChiliChippers-6f0d1c3e-8a52-4b7e-9d41-c5a7e2b90f13"));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            // Já está rodando: pede à primeira instância que mostre as configurações.
            let running = FindWindowW(class_name, window_name);
            if !running.is_null() {
                AllowSetForegroundWindow(ASFW_ANY);
                PostMessageW(running, WM_SHOW_SETTINGS, 0, 0);
            }
            return;
        }

        // O seletor de pastas precisa de COM; os controles temáticos, da comctl32 v6.
        CoInitializeEx(ptr::null(), COINIT_APARTMENTTHREADED as u32);
        InitCommonControlsEx(&INITCOMMONCONTROLSEX {
            dwSize: mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_STANDARD_CLASSES | ICC_TAB_CLASSES | ICC_HOTKEY_CLASS | ICC_DATE_CLASSES,
        });

        let first_run = !cc_platform::data_dir().join(cc_platform::CONFIG_FILE).is_file();
        let config = load_config();
        LANGUAGE.store(
            Lang::ALL.iter().position(|&l| l == Lang::from_code(&config.language)).unwrap_or(0) as u32,
            Ordering::Relaxed,
        );
        cc_platform::repair_autostart();
        // Elevado, o início com o Windows passa para a tarefa agendada, que não pede confirmação.
        if reads_cpu_temp && cc_platform::is_elevated() && cc_platform::autostart_enabled() {
            cc_platform::set_autostart(true, true);
        }
        TASKBAR_CREATED.store(RegisterWindowMessageW(w!("TaskbarCreated")), Ordering::Relaxed);

        let instance = GetModuleHandleW(ptr::null());
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            lpszClassName: class_name,
            ..mem::zeroed()
        };
        if RegisterClassW(&class) == 0 {
            return;
        }
        // Janela oculta de nível superior: janela message-only não recebe "TaskbarCreated".
        let window = CreateWindowExW(
            0,
            class_name,
            window_name,
            0,
            0,
            0,
            0,
            0,
            ptr::null_mut(),
            ptr::null_mut(),
            instance,
            ptr::null(),
        );
        if window.is_null() {
            return;
        }
        TRAY_WINDOW.store(window as isize, Ordering::Relaxed);
        // Elevado, o programa não recebe mensagens de processos comuns: sem estas duas exceções, o aviso do
        // Explorer de que a barra de tarefas foi criada e o pedido de uma segunda execução se perdem.
        for allowed in [TASKBAR_CREATED.load(Ordering::Relaxed), WM_SHOW_SETTINGS] {
            ChangeWindowMessageFilterEx(window, allowed, MSGFLT_ALLOW, ptr::null_mut());
        }
        if !add_tray_icon(window) {
            SetTimer(window, TRAY_RETRY_TIMER, TRAY_RETRY_MS, None);
        }
        register_hotkey(&config.peek);
        start_sampler();
        if first_run {
            settings::show(Some(tr(lang(), Msg::Welcome).to_string()));
        } else if !start_in_tray {
            settings::show(None);
        }

        let mut message: MSG = mem::zeroed();
        while GetMessageW(&mut message, ptr::null_mut(), 0, 0) > 0 {
            // Tab, Enter e Esc dentro da janela de configuração.
            let dialog = settings::window();
            if !dialog.is_null() && IsDialogMessageW(dialog, &message) != 0 {
                continue;
            }
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

unsafe extern "system" fn window_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: o Windows chama este procedimento na thread que criou a janela da bandeja (a do laço de mensagens),
    // com `window` vivo durante a chamada: é o que as funções `unsafe` chamadas aqui exigem. A struct de
    // `tray_data` é um temporário que vive até o fim do `Shell_NotifyIconW`.
    unsafe {
        match message {
            WM_TRAY => {
                // Com NOTIFYICON_VERSION_4 o evento vem na palavra baixa de lParam.
                match (lparam & 0xFFFF) as u32 {
                    WM_CONTEXTMENU | WM_RBUTTONUP => show_menu(window),
                    WM_LBUTTONDBLCLK => settings::show(None),
                    _ => {}
                }
                0
            }
            WM_SHOW_SETTINGS => {
                settings::show(None);
                0
            }
            WM_COMMAND => {
                match wparam & 0xFFFF {
                    MENU_SETTINGS => settings::show(None),
                    MENU_PEEK => overlay::toggle_peek(&load_config()),
                    MENU_EXPORT => settings::export_from_menu(),
                    MENU_EXIT => {
                        DestroyWindow(window);
                    }
                    _ => {}
                }
                0
            }
            WM_HOTKEY => {
                overlay::toggle_peek(&load_config());
                0
            }
            WM_LIVE => {
                if overlay::peek_visible() {
                    overlay::refresh_peek();
                }
                0
            }
            WM_ALERT => {
                let pending = ALERTS.lock().map(|mut alerts| mem::take(&mut *alerts)).unwrap_or_default();
                for alert in &pending {
                    overlay::alert(alert);
                }
                0
            }
            // Iniciado no login antes de a barra de tarefas existir: insiste até o ícone entrar.
            WM_TIMER if wparam == TRAY_RETRY_TIMER => {
                let tries = TRAY_RETRIES.fetch_add(1, Ordering::Relaxed) + 1;
                if add_tray_icon(window) || tries >= TRAY_RETRY_LIMIT {
                    KillTimer(window, TRAY_RETRY_TIMER);
                }
                0
            }
            WM_STATUS => {
                // Só esta thread grava em `STATUS`, então ler e gravar em separado não perde aviso.
                STATUS.store(merge_status(STATUS.load(Ordering::Relaxed), wparam as u32), Ordering::Relaxed);
                refresh_tooltip();
                0
            }
            // Desligamento ou logoff: o processo pode morrer logo depois desta mensagem.
            WM_ENDSESSION if wparam != 0 => {
                stop_sampler();
                0
            }
            WM_DESTROY => {
                let dialog = settings::window();
                if !dialog.is_null() {
                    DestroyWindow(dialog);
                }
                stop_sampler();
                UnregisterHotKey(window, PEEK_HOTKEY_ID);
                Shell_NotifyIconW(NIM_DELETE, &tray_data(window));
                PostQuitMessage(0);
                0
            }
            _ if message != 0 && message == TASKBAR_CREATED.load(Ordering::Relaxed) => {
                add_tray_icon(window);
                0
            }
            _ => DefWindowProcW(window, message, wparam, lparam),
        }
    }
}

fn tray_data(window: HWND) -> NOTIFYICONDATAW {
    // SAFETY: `NOTIFYICONDATAW` só tem inteiros, handles, vetores de `u16`, um GUID e uma união de inteiros:
    // tudo zerado é um valor válido.
    let mut data: NOTIFYICONDATAW = unsafe { mem::zeroed() };
    data.cbSize = mem::size_of::<NOTIFYICONDATAW>() as u32;
    data.hWnd = window;
    data.uID = TRAY_ICON_ID;
    data
}

/// Põe o ícone na bandeja. `false` quando ela ainda não existe.
///
/// # Safety
/// `window` precisa ser a janela da bandeja, viva.
unsafe fn add_tray_icon(window: HWND) -> bool {
    // SAFETY: `data` é local, tem `cbSize` preenchido e vive até o fim das chamadas; `szTip` termina em NUL
    // (ver `set_tip`) e `hIcon` é nulo ou um ícone recém-criado, destruído aqui mesmo depois de o shell ter
    // guardado a própria cópia; `window` é garantido por quem chama.
    unsafe {
        let mut data = tray_data(window);
        data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
        data.uCallbackMessage = WM_TRAY;
        data.hIcon = load_icon(GetSystemMetrics(SM_CXSMICON));
        set_tip(&mut data);
        // O shell recusa o `NIM_ADD` de um ícone que já está lá; nesse caso o `NIM_MODIFY` dá certo.
        let shown = Shell_NotifyIconW(NIM_ADD, &data) != 0 || Shell_NotifyIconW(NIM_MODIFY, &data) != 0;
        data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        Shell_NotifyIconW(NIM_SETVERSION, &data);
        DestroyIcon(data.hIcon);
        shown
    }
}

fn refresh_tooltip() {
    let window = TRAY_WINDOW.load(Ordering::Relaxed) as HWND;
    if window.is_null() {
        return;
    }
    let mut data = tray_data(window);
    data.uFlags = NIF_TIP | NIF_SHOWTIP;
    set_tip(&mut data);
    // SAFETY: `data` é local, tem `cbSize` preenchido e vive até o fim da chamada, e `szTip` termina em NUL
    // (ver `set_tip`); se a janela da bandeja já foi destruída, o shell apenas recusa o pedido.
    unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) };
}

fn set_tip(data: &mut NOTIFYICONDATAW) {
    // O último elemento fica zerado: é o terminador da string.
    let room = data.szTip.len() - 1;
    for (slot, unit) in data.szTip[..room].iter_mut().zip(tooltip().encode_utf16()) {
        *slot = unit;
    }
}

/// # Safety
/// `window` precisa ser a janela da bandeja, e a chamada vir da thread que a criou.
unsafe fn show_menu(window: HWND) {
    // SAFETY: `menu` foi conferido contra nulo e é destruído no fim; cada texto de `wide` termina em NUL e vive até
    // o `AppendMenuW` copiá-lo; `cursor` é local; `window` é garantido por quem chama.
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        let item = |id, msg| AppendMenuW(menu, MF_STRING, id, wide(tr(lang(), msg)).as_ptr());
        item(MENU_SETTINGS, Msg::MenuSettings);
        item(MENU_PEEK, Msg::MenuPeek);
        item(MENU_EXPORT, Msg::MenuExport);
        AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
        item(MENU_EXIT, Msg::MenuExit);
        let mut cursor = POINT { x: 0, y: 0 };
        GetCursorPos(&mut cursor);
        // Sem estes dois passos o menu não fecha ao clicar fora dele.
        SetForegroundWindow(window);
        TrackPopupMenu(menu, TPM_RIGHTBUTTON, cursor.x, cursor.y, 0, window, ptr::null());
        PostMessageW(window, WM_NULL, 0, 0);
        DestroyMenu(menu);
    }
}

/// Escolhe, no .ico embutido, a menor imagem que cobre `size` pixels.
pub(crate) fn load_icon(size: i32) -> HICON {
    let count = u16::from_le_bytes([ICON_FILE[4], ICON_FILE[5]]) as usize;
    let mut best: Option<(i32, &[u8])> = None;
    for entry in ICON_FILE[6..6 + count * 16].as_chunks::<16>().0 {
        let width = if entry[0] == 0 { 256 } else { entry[0] as i32 };
        let length = u32::from_le_bytes([entry[8], entry[9], entry[10], entry[11]]) as usize;
        let offset = u32::from_le_bytes([entry[12], entry[13], entry[14], entry[15]]) as usize;
        let better = match best {
            None => true,
            Some((current, _)) if current < size => width > current,
            Some((current, _)) => width >= size && width < current,
        };
        if better {
            best = Some((width, &ICON_FILE[offset..offset + length]));
        }
    }
    match best {
        // SAFETY: `image` é uma fatia do .ico embutido, estático, passada com o próprio comprimento; a API só lê
        // esses bytes e devolve nulo se não forem uma imagem válida.
        Some((_, image)) => unsafe {
            CreateIconFromResourceEx(image.as_ptr(), image.len() as u32, 1, 0x0003_0000, size, size, LR_DEFAULTCOLOR)
        },
        None => ptr::null_mut(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_period_comes_from_whole_local_days() {
        let period = |options: &[&str]| parse_period(&options.iter().map(|o| o.to_string()).collect::<Vec<_>>());
        assert_eq!(period(&[]), Some(0..=u32::MAX));
        let day = period(&["--from", "2026-06-15", "--to", "2026-06-15"]).unwrap();
        assert_eq!(day.end() - day.start(), 86_399);
        assert_eq!(period(&["--to", "2026-06-15"]), Some(0..=*day.end()));
        for refused in [
            &["--from"][..],
            &["--since", "2026-06-15"],
            &["--from", "ontem"],
            &["--from", "2026-13-01"],
            &["--from", "2026-02-30"],
            &["--from", "1969-12-30"],
            &["--from", "2026-06-15-01"],
            &["--from", "2026-06-16", "--to", "2026-06-15"],
        ] {
            assert_eq!(period(refused), None, "{refused:?}");
        }
    }

    #[test]
    fn log_recovery_keeps_the_invalid_config_warning() {
        let status = merge_status(STATUS_OK, STATUS_CONFIG_INVALID);
        assert!(matches!(tooltip_message(status), Msg::TipConfigInvalid));
        let status = merge_status(status, STATUS_LOG_UNAVAILABLE);
        assert!(matches!(tooltip_message(status), Msg::TipLogUnavailable));
        let status = merge_status(status, STATUS_OK);
        assert!(matches!(tooltip_message(status), Msg::TipConfigInvalid));
        assert!(matches!(tooltip_message(merge_status(STATUS_LOG_UNAVAILABLE, STATUS_OK)), Msg::TipOk));
    }
}
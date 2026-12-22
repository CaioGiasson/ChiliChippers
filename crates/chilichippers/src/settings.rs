//! Janela de configuração, em Win32 puro. Criada sob demanda e destruída ao fechar.
//!
//! Quatro abas (Geral, Sensores, Alertas, Espiadinha). Todos os controles são
//! filhos diretos da janela; trocar de aba é mostrar um grupo e esconder os outros.

use std::cell::{Cell, RefCell};
use std::ops::RangeInclusive;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use std::{mem, ptr};

use cc_core::{AlertRule, Config, Corner, Direction, Method, SensorConfig, SensorKind, Unit};
use cc_logfmt::{estimate_days, record_capacity_for, records_per_day, LogFile, DEFAULT_CATALOG_CAPACITY};
use cc_platform::{Location, Roots, CONFIG_FILE, LOG_FILE};
use windows_sys::core::{w, PCWSTR};
use windows_sys::Win32::Foundation::{FILETIME, HWND, LPARAM, LRESULT, RECT, SYSTEMTIME, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    CreateFontIndirectW, CreateSolidBrush, DeleteObject, InvalidateRect, SetBkColor, SetTextColor, HBRUSH, HDC, HFONT,
};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
use windows_sys::Win32::UI::Controls::Dialogs::{
    GetSaveFileNameW, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows_sys::Win32::UI::Controls::{
    DATETIMEPICK_CLASSW, DTM_GETSYSTEMTIME, DTM_SETSYSTEMTIME, DTS_SHOWNONE, GDT_NONE, GDT_VALID, HOTKEY_CLASSW, NMHDR,
    TCIF_TEXT, TCITEMW, WC_TABCONTROLW,
};
use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::Shell::{
    SHBrowseForFolderW, SHGetPathFromIDListW, BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS, BROWSEINFOW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AdjustWindowRectEx, CreateWindowExW, DefWindowProcW, DestroyWindow, GetDlgItem, GetSystemMetrics,
    GetWindowTextLengthW, GetWindowTextW, KillTimer, LoadCursorW, MessageBoxW, RegisterClassW, SendMessageW, SetTimer,
    SetForegroundWindow, SetWindowTextW, ShowWindow, SystemParametersInfoW, BM_GETCHECK, BM_SETCHECK,
    BS_AUTOCHECKBOX, BS_DEFPUSHBUTTON, CBN_SELCHANGE, CBS_DROPDOWNLIST, CB_ADDSTRING, CB_GETCURSEL, CB_SETCURSEL,
    CW_USEDEFAULT, ES_AUTOHSCROLL, ES_NUMBER, HMENU, ICON_BIG, ICON_SMALL, IDC_ARROW, IDNO, IDYES, MB_ICONWARNING,
    MB_YESNO, MB_YESNOCANCEL, NONCLIENTMETRICSW, SM_CXICON, SM_CXSMICON, SPI_GETNONCLIENTMETRICS, SW_HIDE, SW_RESTORE, SW_SHOW,
    WM_CLOSE, WM_COMMAND, WM_CTLCOLORSTATIC, WM_DESTROY, WM_NOTIFY, WM_SETFONT, WM_SETICON, WM_TIMER, WNDCLASSW, WS_CAPTION, WS_CHILD,
    WS_EX_CLIENTEDGE, WS_EX_CONTROLPARENT, WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
    WS_VSCROLL,
};

use crate::i18n::{estimate_text, sensor_name, sorted_kinds, tr, Lang, Msg};
use crate::{overlay, wide};

// IDOK e IDCANCEL: é o que Enter e Esc enviam.
const ID_APPLY: i32 = 1;
const ID_CLOSE: i32 = 2;
const ID_AUTOSTART: i32 = 10;
const ID_LANGUAGE: i32 = 11;
const ID_DEFAULT_INSPECT: i32 = 12;
const ID_DEFAULT_LOG: i32 = 13;
const ID_DEFAULT_METHOD: i32 = 14;
const ID_LOG_SIZE: i32 = 15;
const ID_LOCATION: i32 = 16;
const ID_PATH: i32 = 17;
const ID_BROWSE: i32 = 18;
const ID_STATUS: i32 = 19;
const ID_ESTIMATE: i32 = 20;
const ID_EXPORT_CSV: i32 = 21;
const ID_EXPORT_BINARY: i32 = 22;
const ID_EXPORT_FROM: i32 = 23;
const ID_EXPORT_TO: i32 = 24;
const ID_TABS: i32 = 30;
const ID_HOTKEY: i32 = 40;
const ID_CORNER: i32 = 41;
const ID_MONITOR: i32 = 42;
const ID_FONT_SIZE: i32 = 43;
const ID_TEST: i32 = 44;
const ID_PEEK_RESET: i32 = 45;
// Uma linha por sensor: base + índice em `SensorKind::ALL`, qualquer que seja a ordem na tela.
const ID_ENABLE: i32 = 100;
const ID_INSPECT: i32 = 200;
const ID_LOG: i32 = 300;
const ID_METHOD: i32 = 400;
const ID_PEEK: i32 = 500;
// Uma linha por alerta: base + linha.
const ID_ALERT_ENABLED: i32 = 600;
const ID_ALERT_SENSOR: i32 = 620;
const ID_ALERT_DIRECTION: i32 = 640;
const ID_ALERT_TRIGGER: i32 = 660;
const ID_ALERT_CLEAR: i32 = 680;
const ID_ALERT_SUSTAIN: i32 = 700;
const ID_ALERT_UNIT: i32 = 720;
const ALERT_ROWS: i32 = 8;
const DEFAULT_SUSTAIN: u32 = 3;

const PAGE_GENERAL: usize = 0;
const PAGE_SENSORS: usize = 1;
const PAGE_ALERTS: usize = 2;
const PAGE_PEEK: usize = 3;
const PAGE_COUNT: usize = 4;

const CLIENT_WIDTH: i32 = 640;
const CLIENT_HEIGHT: i32 = 612;
const WINDOW_STYLE: u32 = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
const COLOR_BTNFACE: usize = 15;
const BST_CHECKED: usize = 1;
const EN_CHANGE: u32 = 0x0300;
const TCM_INSERTITEMW: u32 = 0x133E;
const TCM_GETCURSEL: u32 = 0x130B;
const TCM_SETCURSEL: u32 = 0x130C;
const SS_CENTER: u32 = 1;
/// Temporizador que apaga o destaque verde da linha de status.
const STATUS_TIMER: usize = 1;
const STATUS_HIGHLIGHT_MS: u32 = 4000;
// COLORREF é 0x00BBGGRR.
const STATUS_OK_COLOR: u32 = 0x0032_7D2E;
const STATUS_ERROR_COLOR: u32 = 0x001E_26B3;
const STATUS_TEXT_COLOR: u32 = 0x00FF_FFFF;
const TCN_SELCHANGE: u32 = -551i32 as u32;
const HKM_SETHOTKEY: u32 = 0x0401;
const HKM_GETHOTKEY: u32 = 0x0402;
/// Shift, Ctrl e Alt, como o controle de atalho os numera.
const HOTKEY_MODIFIER_MASK: u32 = 7;

const LOCATION_DEFAULT: usize = 0;
const LOCATION_CUSTOM: usize = 1;
const LOCATION_PORTABLE: usize = 2;

const CORNERS: [Corner; 4] = [Corner::TopLeft, Corner::TopRight, Corner::BottomLeft, Corner::BottomRight];

static CLASS_REGISTERED: AtomicBool = AtomicBool::new(false);

/// Como a linha de status aparece: texto simples, faixa verde (deu certo) ou faixa vermelha (não deu).
#[derive(Clone, Copy, PartialEq)]
enum Tone {
    Plain,
    Done,
    Failed,
}

thread_local! {
    static WINDOW: Cell<HWND> = const { Cell::new(ptr::null_mut()) };
    static FONT: Cell<HFONT> = const { Cell::new(ptr::null_mut()) };
    /// Os controles de cada aba.
    static PAGES: RefCell<Vec<Vec<HWND>>> = const { RefCell::new(Vec::new()) };
    static TONE: Cell<Tone> = const { Cell::new(Tone::Plain) };
    /// Pincéis das faixas verde e vermelha da linha de status.
    static STATUS_BRUSHES: Cell<(HBRUSH, HBRUSH)> = const { Cell::new((ptr::null_mut(), ptr::null_mut())) };
}

/// A janela aberta, ou nulo. O laço de mensagens usa para a navegação por Tab.
pub fn window() -> HWND {
    WINDOW.with(Cell::get)
}

/// Abre a janela (ou traz a já aberta para a frente), com um aviso opcional.
pub fn show(status: Option<String>) {
    // SAFETY: a janela existente vem do `thread_local` desta thread e é zerada no `WM_DESTROY`; a nova é conferida
    // contra nulo antes de receber os controles. As strings (`w!`, `wide`) terminam em NUL e vivem até o fim de
    // cada chamada; `WNDCLASSW` e `NONCLIENTMETRICSW` zeradas são válidas, e a segunda vai com `cbSize` igual ao
    // tamanho do buffer passado. Os dois pincéis criados aqui são apagados no `WM_DESTROY`; a data inicial do
    // período é local e vive até o fim do `SendMessageW` do `DTM_SETSYSTEMTIME`, que é síncrono e a copia.
    unsafe {
        let existing = window();
        if !existing.is_null() {
            ShowWindow(existing, SW_RESTORE);
            SetForegroundWindow(existing);
            return;
        }

        let instance = GetModuleHandleW(ptr::null());
        let class_name = w!("ChiliChippersSettings");
        if !CLASS_REGISTERED.swap(true, Ordering::Relaxed) {
            let class = WNDCLASSW {
                lpfnWndProc: Some(window_proc),
                hInstance: instance,
                lpszClassName: class_name,
                hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW),
                hbrBackground: (COLOR_BTNFACE + 1) as HBRUSH,
                ..mem::zeroed()
            };
            RegisterClassW(&class);
        }

        let lang = crate::lang();
        let dpi = GetDpiForSystem() as i32;
        let mut frame = RECT { left: 0, top: 0, right: CLIENT_WIDTH * dpi / 96, bottom: CLIENT_HEIGHT * dpi / 96 };
        AdjustWindowRectEx(&mut frame, WINDOW_STYLE, 0, WS_EX_CONTROLPARENT);
        let title = wide(tr(lang, Msg::Title));
        let window = CreateWindowExW(
            WS_EX_CONTROLPARENT,
            class_name,
            title.as_ptr(),
            WINDOW_STYLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            frame.right - frame.left,
            frame.bottom - frame.top,
            ptr::null_mut(),
            ptr::null_mut(),
            instance,
            ptr::null(),
        );
        if window.is_null() {
            return;
        }
        WINDOW.with(|w| w.set(window));
        for (kind, metric) in [(ICON_SMALL, SM_CXSMICON), (ICON_BIG, SM_CXICON)] {
            SendMessageW(window, WM_SETICON, kind as WPARAM, crate::load_icon(GetSystemMetrics(metric)) as LPARAM);
        }

        let mut metrics: NONCLIENTMETRICSW = mem::zeroed();
        metrics.cbSize = mem::size_of::<NONCLIENTMETRICSW>() as u32;
        SystemParametersInfoW(SPI_GETNONCLIENTMETRICS, metrics.cbSize, (&mut metrics as *mut NONCLIENTMETRICSW).cast(), 0);
        let font = CreateFontIndirectW(&metrics.lfMessageFont);
        FONT.with(|f| f.set(font));
        PAGES.with(|pages| *pages.borrow_mut() = vec![Vec::new(); PAGE_COUNT]);
        TONE.with(|tone| tone.set(Tone::Plain));
        STATUS_BRUSHES.with(|b| b.set((CreateSolidBrush(STATUS_OK_COLOR), CreateSolidBrush(STATUS_ERROR_COLOR))));

        build(&Builder { parent: window, font, dpi, page: Cell::new(None) }, lang);
        fill(window, lang);
        // Período sugerido para o CSV: a última semana, sem data final.
        if let Some(start) = week_ago() {
            let start = &start as *const SYSTEMTIME as LPARAM;
            SendMessageW(GetDlgItem(window, ID_EXPORT_FROM), DTM_SETSYSTEMTIME, GDT_VALID as WPARAM, start);
        }
        SendMessageW(GetDlgItem(window, ID_EXPORT_TO), DTM_SETSYSTEMTIME, GDT_NONE as WPARAM, 0);
        show_page(PAGE_GENERAL);
        if let Some(text) = status {
            set_text(window, ID_STATUS, &text);
        }
        ShowWindow(window, SW_SHOW);
        SetForegroundWindow(window);
    }
}

/// Item "Exportar" do menu da bandeja: abre a janela na aba Geral, onde ficam o período e os botões.
pub fn export_from_menu() {
    show(None);
    let window = window();
    if !window.is_null() {
        // SAFETY: `window` acabou de sair do `thread_local` desta thread, que só guarda a janela de configurações
        // enquanto ela está viva, e foi conferido contra nulo; `TCM_SETCURSEL` leva só inteiros.
        unsafe {
            SendMessageW(GetDlgItem(window, ID_TABS), TCM_SETCURSEL, PAGE_GENERAL, 0);
            show_page(PAGE_GENERAL);
            update_estimate(window);
            announce(window, Tone::Plain, tr(crate::lang(), Msg::ExportChoose));
        }
    }
}

/// Sete dias atrás, no horário local.
fn week_ago() -> Option<SYSTEMTIME> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    // FILETIME conta intervalos de 100 ns desde 1601; 11.644.473.600 s separam 1601 de 1970.
    let ticks = (now.saturating_sub(7 * 86_400) + 11_644_473_600) * 10_000_000;
    let file = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    // SAFETY: `SYSTEMTIME` só tem inteiros, então zerada é válida.
    let (mut utc, mut local): (SYSTEMTIME, SYSTEMTIME) = unsafe { (mem::zeroed(), mem::zeroed()) };
    // SAFETY: os ponteiros apontam para structs locais vivas; o fuso nulo significa o do sistema.
    let converted = unsafe {
        FileTimeToSystemTime(&file, &mut utc) != 0 && SystemTimeToTzSpecificLocalTime(ptr::null(), &utc, &mut local) != 0
    };
    converted.then_some(local)
}

/// Escreve na linha de status com o destaque pedido. O verde some sozinho; o vermelho fica até o próximo aviso.
///
/// # Safety
/// `window` precisa ser a janela de configurações viva, na thread que a criou.
unsafe fn announce(window: HWND, tone: Tone, text: &str) {
    // SAFETY: `window` é garantido por quem chama; o retângulo nulo do `InvalidateRect` significa o controle
    // inteiro, e as chamadas de temporizador levam só o handle e inteiros.
    unsafe {
        TONE.with(|t| t.set(if text.is_empty() { Tone::Plain } else { tone }));
        set_text(window, ID_STATUS, text);
        InvalidateRect(GetDlgItem(window, ID_STATUS), ptr::null(), 1);
        KillTimer(window, STATUS_TIMER);
        if tone == Tone::Done {
            SetTimer(window, STATUS_TIMER, STATUS_HIGHLIGHT_MS, None);
        }
    }
}

unsafe extern "system" fn window_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: o Windows chama este procedimento na thread que criou a janela de configurações, com `window` vivo: é
    // o que os auxiliares chamados aqui exigem. Em `WM_NOTIFY`, `lparam` é o `NMHDR` que o controle filho mantém
    // válido durante a mensagem; a fonte apagada no `WM_DESTROY` foi criada em `show` e sai do `thread_local` na
    // mesma hora.
    unsafe {
        match message {
            WM_COMMAND => {
                let id = (wparam & 0xFFFF) as i32;
                let notification = ((wparam >> 16) & 0xFFFF) as u32;
                match id {
                    ID_APPLY => apply(window),
                    ID_CLOSE => {
                        DestroyWindow(window);
                    }
                    ID_BROWSE => browse(window),
                    ID_EXPORT_CSV => export(window, true),
                    ID_EXPORT_BINARY => export(window, false),
                    ID_PEEK_RESET => {
                        overlay::hide_peek();
                        let (tone, msg) = match crate::save_peek_order(&[]) {
                            true => (Tone::Done, Msg::PeekOrderReset),
                            false => (Tone::Failed, Msg::ErrSave),
                        };
                        announce(window, tone, tr(crate::lang(), msg));
                    }
                    ID_TEST => {
                        // Usa o que está na tela, mesmo sem salvar; com erro no formulário, o que está salvo.
                        let config = read_form(window, crate::load_config()).map_or_else(|_| crate::load_config(), |f| f.config);
                        overlay::toggle_peek(&config);
                    }
                    ID_LOCATION if notification == CBN_SELCHANGE => show_location_path(window, None),
                    ID_LOG_SIZE if notification == EN_CHANGE => update_estimate(window),
                    _ if notification == CBN_SELCHANGE && (ID_ALERT_SENSOR..ID_ALERT_SENSOR + ALERT_ROWS).contains(&id) => {
                        show_alert_unit(window, id - ID_ALERT_SENSOR);
                    }
                    _ => {}
                }
                0
            }
            WM_NOTIFY => {
                let header = &*(lparam as *const NMHDR);
                if header.idFrom == ID_TABS as usize && header.code == TCN_SELCHANGE {
                    let page = SendMessageW(header.hwndFrom, TCM_GETCURSEL, 0, 0).max(0) as usize;
                    show_page(page);
                    if page == PAGE_GENERAL {
                        update_estimate(window);
                    }
                }
                0
            }
            // A linha de status com destaque: fundo verde ou vermelho e texto branco.
            WM_CTLCOLORSTATIC
                if TONE.with(Cell::get) != Tone::Plain && lparam as HWND == GetDlgItem(window, ID_STATUS) =>
            {
                let (done, failed) = STATUS_BRUSHES.with(Cell::get);
                let (color, brush) = match TONE.with(Cell::get) {
                    Tone::Failed => (STATUS_ERROR_COLOR, failed),
                    _ => (STATUS_OK_COLOR, done),
                };
                SetTextColor(wparam as HDC, STATUS_TEXT_COLOR);
                SetBkColor(wparam as HDC, color);
                brush as LRESULT
            }
            WM_TIMER if wparam == STATUS_TIMER => {
                KillTimer(window, STATUS_TIMER);
                TONE.with(|tone| tone.set(Tone::Plain));
                InvalidateRect(GetDlgItem(window, ID_STATUS), ptr::null(), 1);
                0
            }
            WM_CLOSE => {
                DestroyWindow(window);
                0
            }
            WM_DESTROY => {
                WINDOW.with(|w| w.set(ptr::null_mut()));
                PAGES.with(|pages| pages.borrow_mut().clear());
                DeleteObject(FONT.with(|f| f.replace(ptr::null_mut())));
                let (done, failed) = STATUS_BRUSHES.with(|b| b.replace((ptr::null_mut(), ptr::null_mut())));
                DeleteObject(done);
                DeleteObject(failed);
                0
            }
            _ => DefWindowProcW(window, message, wparam, lparam),
        }
    }
}

fn show_page(index: usize) {
    let pages = PAGES.with(|pages| pages.borrow().clone());
    for (page, controls) in pages.iter().enumerate() {
        for &control in controls {
            // SAFETY: os controles vêm do `thread_local`, esvaziado no `WM_DESTROY` da janela que os contém; só
            // o handle é passado, e a chamada apenas falha se ele não valer mais.
            unsafe { ShowWindow(control, if page == index { SW_SHOW } else { SW_HIDE }) };
        }
    }
}

struct Builder {
    parent: HWND,
    font: HFONT,
    dpi: i32,
    /// Aba a que os próximos controles pertencem; `None` para os que ficam sempre à vista.
    page: Cell<Option<usize>>,
}

impl Builder {
    /// Coordenadas em pixels de 96 DPI; a escala do sistema é aplicada aqui.
    ///
    /// # Safety
    /// `class` precisa apontar para um nome de classe UTF-16 terminado em NUL, e `self.parent` ser uma janela viva
    /// desta thread.
    #[allow(clippy::too_many_arguments)]
    unsafe fn add(&self, class: PCWSTR, text: &str, style: u32, ex_style: u32, x: i32, y: i32, w: i32, h: i32, id: i32) -> HWND {
        // SAFETY: `text` vem de `wide`, termina em NUL e vive até o fim do `CreateWindowExW`; `class` e
        // `self.parent` são garantidos por quem chama; se a criação falhar, `control` é nulo e o `SendMessageW`
        // apenas falha.
        unsafe {
            let scale = |v: i32| v * self.dpi / 96;
            let text = wide(text);
            let visible = if self.page.get().is_none() { WS_VISIBLE } else { 0 };
            let control = CreateWindowExW(
                ex_style,
                class,
                text.as_ptr(),
                WS_CHILD | visible | style,
                scale(x),
                scale(y),
                scale(w),
                scale(h),
                self.parent,
                id as usize as HMENU,
                GetModuleHandleW(ptr::null()),
                ptr::null(),
            );
            SendMessageW(control, WM_SETFONT, self.font as WPARAM, 1);
            if let Some(page) = self.page.get() {
                PAGES.with(|pages| pages.borrow_mut()[page].push(control));
            }
            control
        }
    }

    /// # Safety
    /// `self.parent` precisa ser uma janela viva desta thread.
    unsafe fn label(&self, text: &str, x: i32, y: i32, w: i32, h: i32, id: i32) {
        // SAFETY: o nome da classe é um literal `w!`, terminado em NUL; `self.parent` é garantido por quem chama.
        unsafe {
            self.add(w!("STATIC"), text, 0, 0, x, y, w, h, id);
        }
    }

    /// # Safety
    /// `self.parent` precisa ser uma janela viva desta thread.
    unsafe fn edit(&self, numeric: bool, x: i32, y: i32, w: i32, id: i32) {
        // SAFETY: o nome da classe é um literal `w!`, terminado em NUL; `self.parent` é garantido por quem chama.
        unsafe {
            let digits = if numeric { ES_NUMBER as u32 } else { 0 };
            self.add(w!("EDIT"), "", WS_TABSTOP | ES_AUTOHSCROLL as u32 | digits, WS_EX_CLIENTEDGE, x, y, w, 22, id);
        }
    }

    /// # Safety
    /// `self.parent` precisa ser uma janela viva desta thread.
    unsafe fn combo(&self, items: &[&str], x: i32, y: i32, w: i32, id: i32) {
        // SAFETY: o nome da classe é um literal `w!`; cada `item` vem de `wide`, termina em NUL e vive até o
        // `CB_ADDSTRING`, síncrono, copiá-lo; `self.parent` é garantido por quem chama.
        unsafe {
            let style = WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32;
            // A altura de um combo inclui a lista aberta.
            let combo = self.add(w!("COMBOBOX"), "", style, 0, x, y, w, 300, id);
            for item in items {
                let item = wide(item);
                SendMessageW(combo, CB_ADDSTRING, 0, item.as_ptr() as LPARAM);
            }
        }
    }

    /// # Safety
    /// `self.parent` precisa ser uma janela viva desta thread.
    unsafe fn checkbox(&self, text: &str, x: i32, y: i32, w: i32, id: i32) {
        // SAFETY: o nome da classe é um literal `w!`, terminado em NUL; `self.parent` é garantido por quem chama.
        unsafe {
            self.add(w!("BUTTON"), text, WS_TABSTOP | BS_AUTOCHECKBOX as u32, 0, x, y, w, 22, id);
        }
    }

    /// # Safety
    /// `self.parent` precisa ser uma janela viva desta thread.
    unsafe fn button(&self, text: &str, style: u32, x: i32, y: i32, w: i32, id: i32) {
        // SAFETY: o nome da classe é um literal `w!`, terminado em NUL; `self.parent` é garantido por quem chama.
        unsafe {
            self.add(w!("BUTTON"), text, WS_TABSTOP | style, 0, x, y, w, 26, id);
        }
    }
}

/// # Safety
/// `b.parent` precisa ser uma janela viva desta thread.
unsafe fn build(b: &Builder, lang: Lang) {
    // SAFETY: todos os controles são criados como filhos de `b.parent`, garantido por quem chama; os nomes de
    // classe são constantes UTF-16 terminadas em NUL; `text` e `item` são locais e vivem até o `TCM_INSERTITEMW`,
    // síncrono, e `TCITEMW` zerada é válida.
    unsafe {
        const LEFT: i32 = 12;
        const FULL: i32 = CLIENT_WIDTH - 2 * LEFT;
        let t = |msg| tr(lang, msg);

        let tabs = b.add(WC_TABCONTROLW, "", WS_TABSTOP, 0, 8, 8, CLIENT_WIDTH - 16, 26, ID_TABS);
        for (index, msg) in [Msg::TabGeneral, Msg::TabSensors, Msg::TabAlerts, Msg::TabPeek].into_iter().enumerate() {
            let mut text = wide(t(msg));
            let item = TCITEMW { mask: TCIF_TEXT, pszText: text.as_mut_ptr(), ..mem::zeroed() };
            SendMessageW(tabs, TCM_INSERTITEMW, index, &item as *const TCITEMW as LPARAM);
        }
        b.add(w!("STATIC"), "", SS_CENTER, 0, LEFT, 532, FULL, 36, ID_STATUS);
        b.button(t(Msg::Apply), BS_DEFPUSHBUTTON as u32, 444, 576, 88, ID_APPLY);
        b.button(t(Msg::Close), 0, 540, 576, 88, ID_CLOSE);

        // ------------------------------------------------------------------ Geral
        b.page.set(Some(PAGE_GENERAL));
        b.checkbox(t(Msg::Autostart), LEFT, 52, 280, ID_AUTOSTART);
        b.label(t(Msg::Language), 330, 55, 70, 18, 0);
        let languages: Vec<&str> = Lang::ALL.iter().map(|l| l.native_name()).collect();
        b.combo(&languages, 400, 52, 228, ID_LANGUAGE);

        b.label(t(Msg::LogSize), LEFT, 95, 250, 18, 0);
        b.edit(true, 270, 92, 90, ID_LOG_SIZE);
        b.label("", LEFT, 122, FULL, 50, ID_ESTIMATE);

        b.label(t(Msg::DataFolder), LEFT, 187, 250, 18, 0);
        b.combo(&[t(Msg::LocDefault), t(Msg::LocCustom), t(Msg::LocPortable)], 270, 184, 358, ID_LOCATION);
        b.edit(false, LEFT, 214, 518, ID_PATH);
        b.button(t(Msg::Browse), 0, 538, 212, 90, ID_BROWSE);

        // Seletores de data com caixa de marcar: desmarcada, aquele lado do período fica em aberto.
        b.label(t(Msg::ExportPeriod), LEFT, 265, 170, 18, 0);
        b.add(DATETIMEPICK_CLASSW, "", WS_TABSTOP | DTS_SHOWNONE, 0, 186, 262, 130, 22, ID_EXPORT_FROM);
        b.label(t(Msg::ExportTo), 326, 265, 30, 18, 0);
        b.add(DATETIMEPICK_CLASSW, "", WS_TABSTOP | DTS_SHOWNONE, 0, 360, 262, 130, 22, ID_EXPORT_TO);
        b.button(t(Msg::ExportCsv), 0, LEFT, 294, 250, ID_EXPORT_CSV);
        b.button(t(Msg::ExportBinary), 0, 270, 294, 250, ID_EXPORT_BINARY);
        b.label(t(Msg::ExportHint), LEFT, 330, FULL, 66, 0);

        // --------------------------------------------------------------- Sensores
        const INSPECT_X: i32 = 270;
        const LOG_X: i32 = 362;
        const METHOD_X: i32 = 454;
        const PEEK_X: i32 = 574;
        b.page.set(Some(PAGE_SENSORS));
        let methods = [t(Msg::MethodAvg), t(Msg::MethodMin), t(Msg::MethodMax)];
        let methods_with_inherit = [t(Msg::MethodInherit), methods[0], methods[1], methods[2]];
        b.label(t(Msg::ColSensor), LEFT, 48, 254, 18, 0);
        b.label(t(Msg::ColInspect), INSPECT_X, 48, 90, 18, 0);
        b.label(t(Msg::ColLog), LOG_X, 48, 90, 18, 0);
        b.label(t(Msg::ColMethod), METHOD_X, 48, 110, 18, 0);
        b.label(t(Msg::ColPeek), PEEK_X, 48, 54, 18, 0);

        b.label(t(Msg::DefaultsRow), LEFT, 73, 254, 18, 0);
        b.edit(true, INSPECT_X, 70, 84, ID_DEFAULT_INSPECT);
        b.edit(true, LOG_X, 70, 84, ID_DEFAULT_LOG);
        b.combo(&methods, METHOD_X, 70, 110, ID_DEFAULT_METHOD);

        let sorted = sorted_kinds(lang);
        for (position, &kind) in sorted.iter().enumerate() {
            let row = SensorKind::ALL.iter().position(|&k| k == kind).unwrap_or(0) as i32;
            let y = 98 + 25 * position as i32;
            b.checkbox(sensor_name(lang, kind), LEFT, y, 254, ID_ENABLE + row);
            b.edit(true, INSPECT_X, y, 84, ID_INSPECT + row);
            b.edit(true, LOG_X, y, 84, ID_LOG + row);
            b.combo(&methods_with_inherit, METHOD_X, y, 110, ID_METHOD + row);
            b.checkbox("", PEEK_X + 14, y, 20, ID_PEEK + row);
        }
        b.label(t(Msg::SensorsHint), LEFT, 481, FULL, 48, 0);

        // ---------------------------------------------------------------- Alertas
        const SENSOR_X: i32 = 36;
        const DIRECTION_X: i32 = 254;
        const TRIGGER_X: i32 = 380;
        const CLEAR_X: i32 = 452;
        const UNIT_X: i32 = 524;
        const SUSTAIN_X: i32 = 572;
        b.page.set(Some(PAGE_ALERTS));
        b.label(t(Msg::TabSensors), SENSOR_X, 48, 210, 18, 0);
        b.label(t(Msg::AlertWhen), DIRECTION_X, 48, 120, 18, 0);
        b.label(t(Msg::AlertTrigger), TRIGGER_X, 48, 70, 18, 0);
        b.label(t(Msg::AlertClear), CLEAR_X, 48, 70, 18, 0);
        b.label(t(Msg::AlertSustain), SUSTAIN_X, 48, 60, 18, 0);
        let mut sensors = vec![t(Msg::AlertNone)];
        sensors.extend(sorted.iter().map(|&kind| sensor_name(lang, kind)));
        for row in 0..ALERT_ROWS {
            let y = 72 + 28 * row;
            b.checkbox("", LEFT, y, 20, ID_ALERT_ENABLED + row);
            b.combo(&sensors, SENSOR_X, y, 212, ID_ALERT_SENSOR + row);
            b.combo(&[t(Msg::DirAbove), t(Msg::DirBelow)], DIRECTION_X, y, 120, ID_ALERT_DIRECTION + row);
            b.edit(false, TRIGGER_X, y, 66, ID_ALERT_TRIGGER + row);
            b.edit(false, CLEAR_X, y, 66, ID_ALERT_CLEAR + row);
            b.label("", UNIT_X, y + 3, 44, 18, ID_ALERT_UNIT + row);
            b.edit(true, SUSTAIN_X, y, 50, ID_ALERT_SUSTAIN + row);
        }
        b.label(t(Msg::AlertHint), LEFT, 304, FULL, 220, 0);

        // ------------------------------------------------------------- Espiadinha
        b.page.set(Some(PAGE_PEEK));
        b.label(t(Msg::PeekHotkey), LEFT, 55, 300, 18, 0);
        b.add(HOTKEY_CLASSW, "", WS_TABSTOP, WS_EX_CLIENTEDGE, 320, 52, 200, 22, ID_HOTKEY);
        b.label(t(Msg::PeekCorner), LEFT, 87, 300, 18, 0);
        let corners = [Msg::CornerTopLeft, Msg::CornerTopRight, Msg::CornerBottomLeft, Msg::CornerBottomRight].map(t);
        b.combo(&corners, 320, 84, 200, ID_CORNER);
        b.label(t(Msg::PeekMonitor), LEFT, 119, 300, 18, 0);
        let numbers: Vec<String> = (1..=overlay::monitor_count()).map(|n| n.to_string()).collect();
        let mut monitors = vec![t(Msg::MonitorPrimary)];
        monitors.extend(numbers.iter().map(String::as_str));
        b.combo(&monitors, 320, 116, 200, ID_MONITOR);
        b.label(t(Msg::PeekFont), LEFT, 151, 300, 18, 0);
        b.edit(true, 320, 148, 60, ID_FONT_SIZE);
        b.button(t(Msg::PeekTest), 0, LEFT, 188, 120, ID_TEST);
        b.button(t(Msg::PeekResetOrder), 0, 140, 188, 180, ID_PEEK_RESET);
        b.label(t(Msg::PeekHint), LEFT, 228, FULL, 110, 0);
    }
}

/// # Safety
/// `window` precisa ser a janela de configurações viva, na thread que a criou.
unsafe fn get_text(window: HWND, id: i32) -> String {
    // SAFETY: `buffer` tem o comprimento do texto mais um, e esse mesmo tamanho vai ao `GetWindowTextW`, que não
    // escreve além dele e devolve quantas unidades copiou, sem contar o NUL.
    unsafe {
        let control = GetDlgItem(window, id);
        let mut buffer = vec![0u16; GetWindowTextLengthW(control) as usize + 1];
        let length = GetWindowTextW(control, buffer.as_mut_ptr(), buffer.len() as i32);
        String::from_utf16_lossy(&buffer[..length as usize])
    }
}

/// # Safety
/// `window` precisa ser a janela de configurações viva, na thread que a criou.
unsafe fn set_text(window: HWND, id: i32, text: &str) {
    // SAFETY: o texto de `wide` termina em NUL e vive até o fim do `SetWindowTextW`, que o copia; com controle
    // inexistente a chamada apenas falha.
    unsafe {
        SetWindowTextW(GetDlgItem(window, id), wide(text).as_ptr());
    }
}

/// # Safety
/// `window` precisa ser a janela de configurações viva, na thread que a criou.
unsafe fn set_number(window: HWND, id: i32, value: Option<u32>) {
    // SAFETY: repassa a `set_text` o mesmo `window`, garantido por quem chama.
    unsafe {
        set_text(window, id, &value.map(|v| v.to_string()).unwrap_or_default());
    }
}

/// `Ok(None)` para campo vazio; `Err` para texto que não é número inteiro.
///
/// # Safety
/// `window` precisa ser a janela de configurações viva, na thread que a criou.
unsafe fn get_number(window: HWND, id: i32) -> Result<Option<u32>, ()> {
    // SAFETY: repassa a `get_text` o mesmo `window`, garantido por quem chama.
    unsafe {
        let text = get_text(window, id);
        let text = text.trim();
        if text.is_empty() {
            return Ok(None);
        }
        text.parse().map(Some).map_err(|_| ())
    }
}

/// Número com casas decimais; aceita vírgula ou ponto.
///
/// # Safety
/// `window` precisa ser a janela de configurações viva, na thread que a criou.
unsafe fn get_decimal(window: HWND, id: i32) -> Option<f32> {
    // SAFETY: repassa a `get_text` o mesmo `window`, garantido por quem chama.
    unsafe {
        get_text(window, id).trim().replace(',', ".").parse::<f32>().ok().filter(|value| value.is_finite())
    }
}

/// # Safety
/// `window` precisa ser a janela de configurações viva, na thread que a criou.
unsafe fn is_checked(window: HWND, id: i32) -> bool {
    // SAFETY: `BM_GETCHECK` leva só inteiros; com controle inexistente o `SendMessageW` devolve zero.
    unsafe {
        SendMessageW(GetDlgItem(window, id), BM_GETCHECK, 0, 0) as usize == BST_CHECKED
    }
}

/// # Safety
/// `window` precisa ser a janela de configurações viva, na thread que a criou.
unsafe fn set_checked(window: HWND, id: i32, checked: bool) {
    // SAFETY: `BM_SETCHECK` leva só inteiros; com controle inexistente o `SendMessageW` apenas falha.
    unsafe {
        SendMessageW(GetDlgItem(window, id), BM_SETCHECK, checked as WPARAM, 0);
    }
}

/// # Safety
/// `window` precisa ser a janela de configurações viva, na thread que a criou.
unsafe fn selection(window: HWND, id: i32) -> usize {
    // SAFETY: `CB_GETCURSEL` leva só inteiros; com controle inexistente o `SendMessageW` devolve zero.
    unsafe {
        SendMessageW(GetDlgItem(window, id), CB_GETCURSEL, 0, 0).max(0) as usize
    }
}

/// # Safety
/// `window` precisa ser a janela de configurações viva, na thread que a criou.
unsafe fn select(window: HWND, id: i32, index: usize) {
    // SAFETY: `CB_SETCURSEL` leva só inteiros; com controle inexistente o `SendMessageW` apenas falha.
    unsafe {
        SendMessageW(GetDlgItem(window, id), CB_SETCURSEL, index, 0);
    }
}

fn method_at(index: usize) -> Method {
    [Method::Avg, Method::Min, Method::Max][index.min(2)]
}

fn unit_label(unit: Unit) -> &'static str {
    match unit {
        Unit::Celsius => "°C",
        other => other.symbol(),
    }
}

/// Sensor na posição `index` da lista de alertas, que tem "(nenhum)" no topo e
/// segue a ordem alfabética do idioma em que a janela foi montada.
fn alert_sensor(index: usize) -> Option<SensorKind> {
    sorted_kinds(crate::lang()).get(index.checked_sub(1)?).copied()
}

/// Mostra a unidade do sensor escolhido na linha de alerta.
///
/// # Safety
/// `window` precisa ser a janela de configurações viva, na thread que a criou.
unsafe fn show_alert_unit(window: HWND, row: i32) {
    // SAFETY: repassa a `selection` e `set_text` o mesmo `window`, garantido por quem chama.
    unsafe {
        let unit = alert_sensor(selection(window, ID_ALERT_SENSOR + row)).map_or("", |kind| unit_label(kind.unit()));
        set_text(window, ID_ALERT_UNIT + row, unit);
    }
}

/// Preenche os controles com o que está salvo.
///
/// # Safety
/// `window` precisa ser a janela de configurações viva, na thread que a criou.
unsafe fn fill(window: HWND, lang: Lang) {
    // SAFETY: `window` é garantido por quem chama e é só o que os auxiliares exigem; `HKM_SETHOTKEY` leva apenas
    // inteiros.
    unsafe {
        let config = crate::load_config();
        set_checked(window, ID_AUTOSTART, cc_platform::autostart_enabled());
        select(window, ID_LANGUAGE, Lang::ALL.iter().position(|&l| l == lang).unwrap_or(0));
        set_number(window, ID_DEFAULT_INSPECT, Some(config.defaults.inspect_interval_s));
        set_number(window, ID_DEFAULT_LOG, Some(config.defaults.log_interval_s));
        select(window, ID_DEFAULT_METHOD, config.defaults.method.code() as usize);

        for (row, kind) in SensorKind::ALL.into_iter().enumerate() {
            let row = row as i32;
            let sensor = config.sensor(kind);
            set_checked(window, ID_ENABLE + row, sensor.enabled);
            set_number(window, ID_INSPECT + row, sensor.inspect_interval_s);
            set_number(window, ID_LOG + row, sensor.log_interval_s);
            select(window, ID_METHOD + row, sensor.method.map_or(0, |m| m.code() as usize + 1));
            set_checked(window, ID_PEEK + row, config.peeks(kind));
        }

        for row in 0..ALERT_ROWS {
            let rule = config.alerts.get(row as usize);
            let sensor = rule.and_then(|r| SensorKind::from_name(&r.sensor));
            let rule = rule.filter(|_| sensor.is_some());
            // Linha vazia já vem marcada: escolher o sensor basta para o alerta valer.
            set_checked(window, ID_ALERT_ENABLED + row, rule.is_none_or(|r| r.enabled));
            let index = sensor.and_then(|kind| sorted_kinds(lang).iter().position(|&k| k == kind)).map_or(0, |i| i + 1);
            select(window, ID_ALERT_SENSOR + row, index);
            select(window, ID_ALERT_DIRECTION + row, rule.is_some_and(|r| r.direction == Direction::Below) as usize);
            set_text(window, ID_ALERT_TRIGGER + row, &rule.map(|r| r.trigger.to_string()).unwrap_or_default());
            set_text(window, ID_ALERT_CLEAR + row, &rule.map(|r| r.clear.to_string()).unwrap_or_default());
            set_number(window, ID_ALERT_SUSTAIN + row, Some(rule.map_or(DEFAULT_SUSTAIN, |r| r.sustain)));
            show_alert_unit(window, row);
        }

        let hotkey = (config.peek.hotkey_key & 0xFF) | ((config.peek.hotkey_modifiers & HOTKEY_MODIFIER_MASK) << 8);
        SendMessageW(GetDlgItem(window, ID_HOTKEY), HKM_SETHOTKEY, hotkey as WPARAM, 0);
        select(window, ID_CORNER, CORNERS.iter().position(|&c| c == config.peek.corner).unwrap_or(3));
        select(window, ID_MONITOR, config.peek.monitor.min(overlay::monitor_count()) as usize);
        set_number(window, ID_FONT_SIZE, Some(config.peek.font_size));

        set_number(window, ID_LOG_SIZE, Some(config.log.max_size_mb));
        let location = Roots::system().current();
        let (index, custom) = match &location {
            Location::Default => (LOCATION_DEFAULT, None),
            Location::Custom(dir) => (LOCATION_CUSTOM, Some(dir.clone())),
            Location::Portable => (LOCATION_PORTABLE, None),
        };
        select(window, ID_LOCATION, index);
        show_location_path(window, custom);
        update_estimate(window);
    }
}

/// Mostra a pasta da opção selecionada; só a pasta escolhida é editável.
///
/// # Safety
/// `window` precisa ser a janela de configurações viva, na thread que a criou.
unsafe fn show_location_path(window: HWND, custom: Option<PathBuf>) {
    // SAFETY: `window` é garantido por quem chama; `EnableWindow` leva só o handle e um inteiro, e falha sem efeito
    // se o controle não existir.
    unsafe {
        let roots = Roots::system();
        let index = selection(window, ID_LOCATION);
        let path = match index {
            LOCATION_DEFAULT => roots.default_dir,
            LOCATION_PORTABLE => roots.exe_dir,
            _ => custom.unwrap_or_else(|| match roots.current() {
                Location::Custom(dir) => dir,
                _ => PathBuf::new(),
            }),
        };
        set_text(window, ID_PATH, &path.to_string_lossy());
        let editable = (index == LOCATION_CUSTOM) as i32;
        EnableWindow(GetDlgItem(window, ID_PATH), editable);
        EnableWindow(GetDlgItem(window, ID_BROWSE), editable);
    }
}

/// Quanto histórico cabe no tamanho digitado, com os sensores marcados na tela.
///
/// # Safety
/// `window` precisa ser a janela de configurações viva, na thread que a criou.
unsafe fn update_estimate(window: HWND) {
    let lang = crate::lang();
    // SAFETY: repassa a `read_form` o mesmo `window`, garantido por quem chama.
    let Ok(mut form) = (unsafe { read_form(window, crate::load_config()) }) else {
        // SAFETY: repassa a `set_text` o mesmo `window`, garantido por quem chama.
        return unsafe { set_text(window, ID_ESTIMATE, "") };
    };
    form.config.normalize();
    // Sensor já em leitura: conta as instâncias reais (núcleos, unidades). Senão, as da máquina.
    let reading = crate::live_counts();
    let mut intervals = Vec::new();
    for (kind, settings) in form.config.kind_settings() {
        if settings.record {
            let instances = reading.get(&kind).copied().unwrap_or_else(|| cc_platform::instance_count(kind));
            intervals.extend(std::iter::repeat_n(settings.log_s, instances as usize));
        }
    }
    let capacity = record_capacity_for(form.config.log_max_bytes(), DEFAULT_CATALOG_CAPACITY);
    let text = estimate_text(lang, estimate_days(capacity, &intervals), records_per_day(&intervals));
    // SAFETY: repassa a `set_text` o mesmo `window`, garantido por quem chama.
    unsafe { set_text(window, ID_ESTIMATE, &text) };
}

/// # Safety
/// `window` precisa ser a janela de configurações viva, na thread que a criou.
unsafe fn browse(window: HWND) {
    // SAFETY: `title` termina em NUL e vive até o diálogo fechar; `BROWSEINFOW` zerada é válida; `item` é conferido
    // contra nulo e liberado com `CoTaskMemFree`, como a API pede; `path` tem os 260 elementos (`MAX_PATH`) que o
    // `SHGetPathFromIDListW` exige.
    unsafe {
        let title = wide(tr(crate::lang(), Msg::PickFolder));
        let info = BROWSEINFOW {
            hwndOwner: window,
            lpszTitle: title.as_ptr(),
            ulFlags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE,
            ..mem::zeroed()
        };
        let item = SHBrowseForFolderW(&info);
        if item.is_null() {
            return;
        }
        let mut path = [0u16; 260];
        if SHGetPathFromIDListW(item, path.as_mut_ptr()) != 0 {
            let length = path.iter().position(|&c| c == 0).unwrap_or(path.len());
            set_text(window, ID_PATH, &String::from_utf16_lossy(&path[..length]));
        }
        CoTaskMemFree(item.cast());
    }
}

/// Pergunta onde salvar e exporta o histórico: em CSV ou como cópia do arquivo binário.
///
/// # Safety
/// `window` precisa ser a janela de configurações viva, na thread que a criou.
unsafe fn export(window: HWND, csv: bool) {
    let lang = crate::lang();
    // O período só vale para o CSV: a cópia binária leva o arquivo inteiro e não depende das datas.
    // SAFETY: repassa a `export_period` o mesmo `window`, garantido por quem chama.
    let period = if csv { unsafe { export_period(window) } } else { Some(cc_core::export::WHOLE_HISTORY) };
    let Some(period) = period else {
        // SAFETY: repassa a `announce` o mesmo `window`, garantido por quem chama.
        return unsafe { announce(window, Tone::Failed, tr(lang, Msg::ErrPeriod)) };
    };
    let (filter, extension, name) = if csv {
        ("CSV (*.csv)\0*.csv\0\0", "csv", "chilichippers-history.csv")
    } else {
        ("ChiliChippers log (*.cclog)\0*.cclog\0\0", "cclog", "chilichippers-history.cclog")
    };
    let filter: Vec<u16> = filter.encode_utf16().collect();
    let extension = wide(extension);
    let mut file = [0u16; 520];
    for (slot, unit) in file.iter_mut().zip(name.encode_utf16()) {
        *slot = unit;
    }
    // SAFETY: `OPENFILENAMEW` zerada é válida: inteiros, ponteiros nulos e `None` no lugar do hook.
    let mut dialog: OPENFILENAMEW = unsafe { mem::zeroed() };
    dialog.lStructSize = mem::size_of::<OPENFILENAMEW>() as u32;
    dialog.hwndOwner = window;
    dialog.lpstrFilter = filter.as_ptr();
    dialog.lpstrFile = file.as_mut_ptr();
    dialog.nMaxFile = file.len() as u32;
    dialog.lpstrDefExt = extension.as_ptr();
    dialog.Flags = OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
    // SAFETY: `filter` termina em dois NUL e `extension` em um; `file` é um buffer local de 520 elementos, já com
    // o nome sugerido e o resto zerado, e `nMaxFile` leva esse mesmo tamanho; os três vivem até o diálogo fechar.
    if unsafe { GetSaveFileNameW(&mut dialog) } == 0 {
        return;
    }
    let length = file.iter().position(|&c| c == 0).unwrap_or(file.len());
    let destination = PathBuf::from(String::from_utf16_lossy(&file[..length]));
    let exported = if csv {
        crate::export_csv(&destination, period).ok().map(Some)
    } else {
        std::fs::copy(cc_platform::data_dir().join(LOG_FILE), &destination).ok().map(|_| None)
    };
    let (tone, status) = match exported {
        Some(Some(records)) => {
            let path = destination.display();
            (Tone::Done, format!("{} {path} ({records} {})", tr(lang, Msg::Exported), tr(lang, Msg::ExportedRecords)))
        }
        Some(None) => (Tone::Done, format!("{} {}", tr(lang, Msg::Exported), destination.display())),
        None => (Tone::Failed, tr(lang, Msg::ErrExport).to_string()),
    };
    // SAFETY: repassa a `announce` o mesmo `window`, garantido por quem chama.
    unsafe { announce(window, tone, &status) };
}

/// Período escolhido para o CSV, em segundos Unix: do começo do primeiro dia ao fim do último, no horário
/// local. Data desmarcada deixa aquele lado em aberto. `None` quando o início fica depois do fim.
///
/// # Safety
/// `window` precisa ser a janela de configurações viva, na thread que a criou.
unsafe fn export_period(window: HWND) -> Option<RangeInclusive<u32>> {
    let day = |id: i32, end: bool| -> Option<Option<u32>> {
        // SAFETY: `SYSTEMTIME` só tem inteiros, então zerada é válida.
        let mut date: SYSTEMTIME = unsafe { mem::zeroed() };
        // SAFETY: `date` é local e vive até o fim do `SendMessageW`, que é síncrono e escreve no máximo um
        // `SYSTEMTIME`; `window` é garantido por quem chama. Com controle inexistente a chamada devolve zero, que
        // é `GDT_VALID`, sem escrever: a data zerada cai no limite de 1970 logo abaixo.
        let state = unsafe {
            SendMessageW(GetDlgItem(window, id), DTM_GETSYSTEMTIME, 0, &mut date as *mut SYSTEMTIME as LPARAM)
        };
        if state != GDT_VALID as LRESULT {
            return Some(None);
        }
        // O histórico só guarda de 1970 a 2106: uma data fora disso vale como o limite daquele lado.
        match date.wYear {
            ..1970 => Some(Some(0)),
            2106.. => Some(Some(u32::MAX)),
            _ => crate::local_day(date.wYear, date.wMonth, date.wDay, end).map(Some),
        }
    };
    let from = day(ID_EXPORT_FROM, false)?.unwrap_or(0);
    let to = day(ID_EXPORT_TO, true)?.unwrap_or(u32::MAX);
    (from <= to).then_some(from..=to)
}

/// O que o formulário pede, já validado.
struct Form {
    config: Config,
    location: Location,
    autostart: bool,
    lang: Lang,
}

/// # Safety
/// `window` precisa ser a janela de configurações viva, na thread que a criou.
unsafe fn read_form(window: HWND, mut config: Config) -> Result<Form, Msg> {
    // SAFETY: `window` é garantido por quem chama e é só o que os auxiliares de leitura exigem; `HKM_GETHOTKEY`
    // leva apenas inteiros.
    unsafe {
        let required = |id| get_number(window, id).ok().flatten().ok_or(Msg::ErrNumber);
        let optional = |id| get_number(window, id).map_err(|_| Msg::ErrNumber);

        let lang = Lang::ALL[selection(window, ID_LANGUAGE).min(Lang::ALL.len() - 1)];
        config.language = lang.code().to_string();
        config.defaults.inspect_interval_s = required(ID_DEFAULT_INSPECT)?;
        config.defaults.log_interval_s = required(ID_DEFAULT_LOG)?;
        config.defaults.method = method_at(selection(window, ID_DEFAULT_METHOD));
        config.log.max_size_mb = required(ID_LOG_SIZE)?;

        for (row, kind) in SensorKind::ALL.into_iter().enumerate() {
            let row = row as i32;
            let method = selection(window, ID_METHOD + row);
            config.sensors.insert(
                kind.name().to_string(),
                SensorConfig {
                    enabled: is_checked(window, ID_ENABLE + row),
                    inspect_interval_s: optional(ID_INSPECT + row)?,
                    log_interval_s: optional(ID_LOG + row)?,
                    method: (method > 0).then(|| method_at(method - 1)),
                    peek: Some(is_checked(window, ID_PEEK + row)),
                },
            );
        }

        let mut alerts = Vec::new();
        for row in 0..ALERT_ROWS {
            let Some(sensor) = alert_sensor(selection(window, ID_ALERT_SENSOR + row)) else { continue };
            let rule = AlertRule {
                enabled: is_checked(window, ID_ALERT_ENABLED + row),
                sensor: sensor.name().to_string(),
                direction: [Direction::Above, Direction::Below][selection(window, ID_ALERT_DIRECTION + row).min(1)],
                trigger: get_decimal(window, ID_ALERT_TRIGGER + row).ok_or(Msg::ErrAlertNumber)?,
                clear: get_decimal(window, ID_ALERT_CLEAR + row).ok_or(Msg::ErrAlertNumber)?,
                sustain: optional(ID_ALERT_SUSTAIN + row)?.unwrap_or(DEFAULT_SUSTAIN).max(1),
            };
            if !rule.hysteresis_ok() {
                return Err(Msg::ErrHysteresis);
            }
            alerts.push(rule);
        }
        // Regras além das linhas da tela (escritas à mão no arquivo) são preservadas.
        alerts.extend(config.alerts.iter().skip(ALERT_ROWS as usize).cloned());
        config.alerts = alerts;

        let hotkey = SendMessageW(GetDlgItem(window, ID_HOTKEY), HKM_GETHOTKEY, 0, 0) as u32;
        config.peek.hotkey_key = hotkey & 0xFF;
        config.peek.hotkey_modifiers = (hotkey >> 8) & HOTKEY_MODIFIER_MASK;
        config.peek.corner = CORNERS[selection(window, ID_CORNER).min(CORNERS.len() - 1)];
        config.peek.monitor = selection(window, ID_MONITOR) as u32;
        config.peek.font_size = required(ID_FONT_SIZE)?.clamp(6, 72);

        let location = match selection(window, ID_LOCATION) {
            LOCATION_DEFAULT => Location::Default,
            LOCATION_PORTABLE => Location::Portable,
            _ => {
                let path = get_text(window, ID_PATH);
                if path.trim().is_empty() {
                    return Err(Msg::ErrFolder);
                }
                Location::Custom(PathBuf::from(path.trim()))
            }
        };
        Ok(Form { config, location, autostart: is_checked(window, ID_AUTOSTART), lang })
    }
}

/// # Safety
/// `window` precisa ser a janela de configurações viva, na thread que a criou.
unsafe fn confirm(window: HWND, lang: Lang, msg: Msg) -> bool {
    // SAFETY: `text` e `title` vêm de `wide`, terminam em NUL e vivem até o `MessageBoxW` voltar; `window` é
    // garantido por quem chama.
    unsafe {
        let (text, title) = (wide(tr(lang, msg)), wide(tr(lang, Msg::Title)));
        MessageBoxW(window, text.as_ptr(), title.as_ptr(), MB_YESNO | MB_ICONWARNING) == IDYES
    }
}

enum DriverStep {
    Ready,
    Note(Msg),
    /// Uma cópia elevada foi iniciada; esta precisa sair.
    Restarting,
}

/// Com a temperatura da CPU ligada: oferece instalar o driver que falta e
/// reiniciar como administrador. Só chega aqui quem já aceitou o aviso.
///
/// # Safety
/// `window` precisa ser a janela de configurações viva, na thread que a criou.
unsafe fn driver_step(window: HWND, lang: Lang) -> DriverStep {
    // SAFETY: `text` e `title` vêm de `wide`, terminam em NUL e vivem até o `MessageBoxW` voltar; `window`,
    // garantido por quem chama, é o dono que as funções de `driver` pedem.
    unsafe {
        if !cc_platform::pawnio_installed() {
            let (text, title) = (wide(tr(lang, Msg::AskInstall)), wide(tr(lang, Msg::Title)));
            let note = match MessageBoxW(window, text.as_ptr(), title.as_ptr(), MB_YESNOCANCEL | MB_ICONWARNING) {
                IDYES if crate::driver::install_pawnio(window) => Msg::InstallerStarted,
                IDYES => Msg::ErrDownload,
                IDNO if crate::driver::open_site(window) => Msg::SiteOpened,
                _ => Msg::DriverPending,
            };
            return DriverStep::Note(note);
        }
        if cc_platform::is_elevated() {
            return DriverStep::Ready;
        }
        if confirm(window, lang, Msg::ConfirmElevate) && crate::driver::relaunch_elevated(false) {
            return DriverStep::Restarting;
        }
        DriverStep::Note(Msg::DriverPending)
    }
}

/// # Safety
/// `window` precisa ser a janela de configurações viva, na thread que a criou.
unsafe fn apply(window: HWND) {
    // SAFETY: `window` é garantido por quem chama e não é mais usado depois do `DestroyWindow` do fim (`show` cria
    // outra janela). Se o "Sair" da bandeja o destruir durante uma confirmação, as chamadas seguintes apenas
    // falham, sem tocar em memória nossa.
    unsafe {
        let lang = crate::lang();
        let mut form = match read_form(window, crate::load_config()) {
            Ok(form) => form,
            Err(msg) => return announce(window, Tone::Failed, tr(lang, msg)),
        };
        let adjusted = form.config.normalize();
        let reads_cpu_temp = |config: &Config| config.kind_settings().contains_key(&SensorKind::CpuTemp);
        let wants_driver = reads_cpu_temp(&form.config);
        if wants_driver && !reads_cpu_temp(&crate::load_config()) && !confirm(window, lang, Msg::ConfirmDriver) {
            return;
        }

        let roots = Roots::system();
        let old_dir = roots.data_dir();
        let new_bytes = form.config.log_max_bytes();
        // Só recria o log quando a capacidade muda de fato; encolher descarta registros.
        let resize = match LogFile::open(&old_dir.join(LOG_FILE)) {
            Ok(log) => {
                let target = log.record_capacity_at(new_bytes);
                if target < log.record_capacity() && !confirm(window, lang, Msg::ConfirmShrink) {
                    return;
                }
                target != log.record_capacity()
            }
            Err(_) => false,
        };
        let moving = roots.dir_of(&form.location) != old_dir;
        if moving && !confirm(window, lang, Msg::ConfirmMove) {
            return;
        }

        // Com a amostragem parada ninguém mais tem o log aberto.
        overlay::hide_peek();
        // As confirmações acima rodam o laço de mensagens: uma ordem arrastada na espiadinha nesse meio tempo já
        // está no arquivo e não pode ser trocada pela que foi lida antes delas.
        form.config.peek.order = crate::load_config().peek.order;
        crate::stop_sampler();
        let mut failure = None;
        if form.location != roots.current() && roots.relocate(&form.location).is_err() {
            failure = Some(Msg::ErrLocation);
        }
        let dir = roots.data_dir();
        if failure.is_none() {
            let file = dir.join(CONFIG_FILE);
            // Arquivo de uma versão mais nova, que este programa não soube ler: fica guardado ao lado.
            let newer = std::fs::read_to_string(&file).ok().and_then(|text| match Config::from_toml(&text) {
                Err(cc_core::ConfigError::NewerSchema(version)) => Some(version),
                _ => None,
            });
            let kept = newer.is_none_or(|version| {
                std::fs::copy(&file, dir.join(format!("{CONFIG_FILE}.v{version}"))).is_ok()
            });
            let saved = kept && std::fs::write(&file, form.config.to_toml()).is_ok();
            if !saved || (resize && LogFile::resize(&dir.join(LOG_FILE), new_bytes).is_err()) {
                failure = Some(Msg::ErrSave);
            }
        }
        let autostart_set = cc_platform::set_autostart(form.autostart, wants_driver && cc_platform::is_elevated());
        crate::start_sampler();
        let hotkey_free = crate::register_hotkey(&crate::load_config().peek);

        let new_lang = if failure.is_none() { form.lang } else { lang };
        let mut status = tr(new_lang, failure.unwrap_or(Msg::Saved)).to_string();
        if failure.is_none() && !adjusted.is_empty() {
            let list: Vec<String> =
                adjusted.iter().map(|&(kind, seconds)| format!("{} = {seconds} s", sensor_name(new_lang, kind))).collect();
            status = format!("{status} {} {}.", tr(new_lang, Msg::Adjusted), list.join("; "));
        }
        if !hotkey_free {
            status = format!("{status} {}", tr(new_lang, Msg::ErrHotkey));
        }
        if !autostart_set {
            status = format!("{status} {}", tr(new_lang, Msg::ErrAutostart));
        }
        let mut tone = if failure.is_none() && hotkey_free && autostart_set { Tone::Done } else { Tone::Failed };
        if failure.is_none() && wants_driver {
            match driver_step(window, new_lang) {
                DriverStep::Restarting => return crate::quit(),
                DriverStep::Note(note) => {
                    if matches!(note, Msg::ErrDownload | Msg::DriverPending) {
                        tone = Tone::Failed;
                    }
                    status = format!("{status} {}", tr(new_lang, note));
                }
                DriverStep::Ready => {}
            }
        }

        if new_lang != lang {
            // Trocar de idioma recria a janela, que é a forma simples de refazer todos os textos.
            crate::set_lang(new_lang);
            DestroyWindow(window);
            show(None);
            let recreated = WINDOW.with(Cell::get);
            if !recreated.is_null() {
                announce(recreated, tone, &status);
            }
        } else {
            fill(window, lang);
            announce(window, tone, &status);
        }
    }
}

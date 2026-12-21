//! As duas janelas que aparecem sobre a tela sem tomar o teclado: o aviso de
//! alerta, perto da bandeja, e a espiadinha, um painel preto com os valores atuais.

use std::cell::RefCell;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::{mem, ptr};

use cc_core::{AlertEvent, Config, Corner, Direction, SensorKind};
use windows_sys::core::w;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreateSolidBrush, DeleteObject, EndPaint, EnumDisplayMonitors, FillRect, GetDC,
    GetMonitorInfoW, GetTextExtentPoint32W, InvalidateRect, MonitorFromPoint, ReleaseDC, SelectObject, SetBkMode,
    SetTextColor, TextOutW, HDC, HFONT, HMONITOR, MONITORINFO, MONITOR_DEFAULTTOPRIMARY, PAINTSTRUCT, TRANSPARENT,
};
use windows_sys::Win32::System::Diagnostics::Debug::MessageBeep;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetWindowRect, IsWindowVisible, LoadCursorW,
    RegisterClassW, SetWindowPos, ShowWindow, HWND_TOPMOST, IDC_ARROW, MB_ICONWARNING, SWP_NOACTIVATE,
    SWP_SHOWWINDOW, SW_HIDE, WM_CAPTURECHANGED, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_POPUP,
};

use crate::i18n::{reading_name, tr, Msg};
use crate::wide;

// COLORREF é 0x00BBGGRR.
const PEEK_BACKGROUND: u32 = 0x0000_0000;
const PEEK_TEXT: u32 = 0x00CC_CCCC;
/// Fundo da linha que está sendo arrastada.
const PEEK_DRAG_ROW: u32 = 0x0050_3A1E;
/// Bit de `wParam` das mensagens de mouse: o botão esquerdo está apertado.
const MK_LBUTTON: WPARAM = 1;
const ALERT_BACKGROUND: u32 = 0x001E_26B3;
const ALERT_TEXT: u32 = 0x00FF_FFFF;
const ALERT_FONT_SIZE: u32 = 11;
/// Distância, em pixels de 96 DPI, entre o painel e a borda da área de trabalho.
const MARGIN: i32 = 12;
const PADDING: i32 = 10;

/// `HWND` da espiadinha, como inteiro: a thread de amostragem consulta se ela está à mostra.
static PEEK_WINDOW: AtomicIsize = AtomicIsize::new(0);

struct Panel {
    window: HWND,
    font: HFONT,
    lines: Vec<String>,
    line_height: i32,
    /// Linha desenhada com fundo de destaque.
    highlight: Option<usize>,
}

impl Panel {
    const fn new() -> Panel {
        Panel { window: ptr::null_mut(), font: ptr::null_mut(), lines: Vec::new(), line_height: 0, highlight: None }
    }
}

/// Uma linha da espiadinha presa pelo mouse.
#[derive(Clone, Copy)]
struct Drag {
    row: usize,
    moved: bool,
}

struct ActiveAlert {
    rule: usize,
    instance: [u8; 16],
    kind: SensorKind,
    text: String,
}

struct State {
    peek: Panel,
    alert: Panel,
    /// A configuração com que a espiadinha foi aberta (posição, fonte, sensores).
    peek_config: Option<Config>,
    /// Chave de cada linha da espiadinha, na ordem em que estão na tela; vazia sem leituras.
    peek_keys: Vec<String>,
    drag: Option<Drag>,
    active: Vec<ActiveAlert>,
    class_registered: bool,
}

thread_local! {
    static STATE: RefCell<State> = const {
        RefCell::new(State {
            peek: Panel::new(),
            alert: Panel::new(),
            peek_config: None,
            peek_keys: Vec::new(),
            drag: None,
            active: Vec::new(),
            class_registered: false,
        })
    };
}

fn scaled(value: i32) -> i32 {
    // SAFETY: `GetDpiForSystem` não recebe ponteiro nem handle e não tem pré-condição.
    value * unsafe { GetDpiForSystem() } as i32 / 96
}

fn create_window() -> HWND {
    // SAFETY: o nome da classe é um literal `w!`, estático e terminado em NUL; `WNDCLASSW` zerada é válida
    // (ponteiros nulos, `None`) e só precisa viver até o fim do `RegisterClassW`; os demais ponteiros são nulos,
    // que as APIs aceitam.
    unsafe {
        let instance = GetModuleHandleW(ptr::null());
        let class_name = w!("ChiliChippersPanel");
        if !STATE.with(|s| mem::replace(&mut s.borrow_mut().class_registered, true)) {
            let class = WNDCLASSW {
                lpfnWndProc: Some(window_proc),
                hInstance: instance,
                lpszClassName: class_name,
                hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW),
                ..mem::zeroed()
            };
            RegisterClassW(&class);
        }
        // NOACTIVATE: aparece por cima de tudo sem tirar o teclado do que o usuário está fazendo.
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class_name,
            ptr::null(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            ptr::null_mut(),
            ptr::null_mut(),
            instance,
            ptr::null(),
        )
    }
}

fn create_font(points: u32, face: &str) -> HFONT {
    // SAFETY: `GetDpiForSystem` não recebe ponteiro nem handle e não tem pré-condição.
    let height = -((points.clamp(6, 72) * unsafe { GetDpiForSystem() }) as i32 / 72);
    // SAFETY: o nome da fonte vem de `wide`, termina em NUL e vive até o fim da chamada, que o copia.
    unsafe { CreateFontW(height, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 0, 0, wide(face).as_ptr()) }
}

unsafe extern "system" fn window_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: o Windows chama este procedimento na thread que criou o painel, com `window` vivo. `PAINTSTRUCT`
    // zerada é válida e é preenchida pelo `BeginPaint`, cujo `dc` vale até o `EndPaint` desta mesma mensagem,
    // depois do `draw`.
    unsafe {
        match message {
            WM_PAINT => {
                let mut paint: PAINTSTRUCT = mem::zeroed();
                let dc = BeginPaint(window, &mut paint);
                STATE.with(|state| {
                    // Durante uma atualização o estado está emprestado; a próxima pintura corrige.
                    let Ok(state) = state.try_borrow() else { return };
                    let (panel, background, text) = if window == state.peek.window {
                        (&state.peek, PEEK_BACKGROUND, PEEK_TEXT)
                    } else {
                        (&state.alert, ALERT_BACKGROUND, ALERT_TEXT)
                    };
                    draw(window, dc, panel, background, text);
                });
                EndPaint(window, &paint);
                0
            }
            // Segurar uma linha da espiadinha e arrastar muda a ordem; o clique simples continua fechando.
            WM_LBUTTONDOWN if window as isize == PEEK_WINDOW.load(Ordering::Relaxed) => {
                let held = STATE.with(|s| {
                    let mut state = s.borrow_mut();
                    let row = row_at(state.peek.line_height, state.peek_keys.len(), pointer_y(lparam))?;
                    (state.peek_keys.len() > 1).then(|| state.drag = Some(Drag { row, moved: false }))
                });
                if held.is_some() {
                    SetCapture(window);
                    refresh_peek();
                }
                0
            }
            // A captura foi para outra janela (tela de bloqueio, confirmação do Windows): o arrasto acabou.
            WM_CAPTURECHANGED => {
                if end_drag().is_some() {
                    refresh_peek();
                }
                0
            }
            // O botão foi solto sem a mensagem chegar aqui: encerra em vez de seguir reordenando.
            WM_MOUSEMOVE if wparam & MK_LBUTTON == 0 => {
                if end_drag().is_some() {
                    ReleaseCapture();
                    refresh_peek();
                }
                0
            }
            WM_MOUSEMOVE => {
                let moved = STATE.with(|s| {
                    let mut state = s.borrow_mut();
                    let state = &mut *state;
                    let drag = state.drag.as_mut()?;
                    let target = row_at(state.peek.line_height, state.peek_keys.len(), pointer_y(lparam))?;
                    if target == drag.row || drag.row >= state.peek_keys.len() {
                        return None;
                    }
                    let key = state.peek_keys.remove(drag.row);
                    state.peek_keys.insert(target, key);
                    *drag = Drag { row: target, moved: true };
                    let config = state.peek_config.as_mut()?;
                    config.peek.order = merged_order(&state.peek_keys, &config.peek.order);
                    Some(())
                });
                if moved.is_some() {
                    refresh_peek();
                }
                0
            }
            WM_LBUTTONUP => {
                match end_drag() {
                    Some(drag) => {
                        ReleaseCapture();
                        if drag.moved {
                            refresh_peek();
                        } else {
                            ShowWindow(window, SW_HIDE);
                        }
                    }
                    None => {
                        ShowWindow(window, SW_HIDE);
                    }
                }
                0
            }
            _ => DefWindowProcW(window, message, wparam, lparam),
        }
    }
}

/// # Safety
/// `dc` precisa ser um contexto de dispositivo válido de `window`, e `panel.font` uma fonte viva ou nula.
unsafe fn draw(window: HWND, dc: HDC, panel: &Panel, background: u32, text: u32) {
    // SAFETY: `client` é local; o pincel criado aqui é apagado depois do uso; cada linha vai com o próprio
    // comprimento (sem depender de NUL) e vive até o fim do `TextOutW`; a fonte anterior volta ao `dc` antes de
    // sair.
    unsafe {
        let mut client: RECT = mem::zeroed();
        GetClientRect(window, &mut client);
        let brush = CreateSolidBrush(background);
        FillRect(dc, &client, brush);
        DeleteObject(brush);
        let previous = SelectObject(dc, panel.font);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, text);
        let padding = scaled(PADDING);
        if let Some(row) = panel.highlight {
            let top = padding + row as i32 * panel.line_height;
            let band = RECT { left: 0, top, right: client.right, bottom: top + panel.line_height };
            let brush = CreateSolidBrush(PEEK_DRAG_ROW);
            FillRect(dc, &band, brush);
            DeleteObject(brush);
        }
        for (row, line) in panel.lines.iter().enumerate() {
            let line: Vec<u16> = line.encode_utf16().collect();
            TextOutW(dc, padding, padding + row as i32 * panel.line_height, line.as_ptr(), line.len() as i32);
        }
        SelectObject(dc, previous);
    }
}

/// Mede o texto e devolve o tamanho da janela; guarda a altura da linha.
///
/// # Safety
/// `panel.window` precisa ser nulo ou uma janela viva desta thread, e `panel.font` nula ou uma fonte viva.
unsafe fn measure(panel: &mut Panel) -> (i32, i32) {
    // SAFETY: o `dc` obtido aqui é devolvido com `ReleaseDC` antes de sair, já com a fonte anterior restaurada;
    // `probe` vai com o próprio comprimento (sem depender de NUL) e `size` é local.
    unsafe {
        let dc = GetDC(panel.window);
        let previous = SelectObject(dc, panel.font);
        let mut width = 0;
        let mut size = SIZE { cx: 0, cy: 0 };
        for line in panel.lines.iter().map(|l| l.encode_utf16().collect::<Vec<u16>>()) {
            // Linha vazia ainda precisa de altura: mede um espaço.
            let probe: &[u16] = if line.is_empty() { &[b' ' as u16] } else { &line };
            GetTextExtentPoint32W(dc, probe.as_ptr(), probe.len() as i32, &mut size);
            width = width.max(size.cx);
        }
        SelectObject(dc, previous);
        ReleaseDC(panel.window, dc);
        panel.line_height = size.cy;
        let padding = scaled(PADDING);
        (width + 2 * padding, panel.lines.len() as i32 * size.cy + 2 * padding)
    }
}

/// # Safety
/// `list` precisa ser o endereço de um `Vec<HMONITOR>` vivo e sem outro empréstimo.
unsafe extern "system" fn collect_monitor(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> i32 {
    // SAFETY: `list` é o endereço do `Vec<HMONITOR>` local de `monitors`, único lugar que passa este callback; o
    // `EnumDisplayMonitors` o chama de forma síncrona, na mesma thread, com o vetor vivo e sem outro empréstimo.
    unsafe {
        (*(list as *mut Vec<HMONITOR>)).push(monitor);
        1
    }
}

fn monitors() -> Vec<HMONITOR> {
    let mut list: Vec<HMONITOR> = Vec::new();
    // SAFETY: `collect_monitor` recebe o endereço de `list`, que vive e não é tocado por mais ninguém durante a
    // chamada: a enumeração é síncrona e termina antes de `EnumDisplayMonitors` voltar.
    unsafe {
        EnumDisplayMonitors(ptr::null_mut(), ptr::null(), Some(collect_monitor), &mut list as *mut Vec<HMONITOR> as LPARAM)
    };
    list
}

pub fn monitor_count() -> u32 {
    monitors().len() as u32
}

/// Área útil (sem a barra de tarefas) do monitor: 0 é o principal, 1.. na ordem do Windows.
fn work_area(monitor: u32) -> RECT {
    let handle = match monitors().get((monitor as usize).wrapping_sub(1)) {
        Some(&handle) if monitor > 0 => handle,
        // SAFETY: recebe o ponto por valor, sem ponteiro, e com `MONITOR_DEFAULTTOPRIMARY` sempre devolve um monitor.
        _ => unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) },
    };
    // SAFETY: `MONITORINFO` só tem inteiros, então zerada é válida.
    let mut info: MONITORINFO = unsafe { mem::zeroed() };
    info.cbSize = mem::size_of::<MONITORINFO>() as u32;
    // SAFETY: `info` é local e leva em `cbSize` o próprio tamanho; se o monitor já saiu do sistema, a chamada
    // falha e `info` fica zerada.
    unsafe { GetMonitorInfoW(handle, &mut info) };
    info.rcWork
}

fn corner_origin(area: &RECT, corner: Corner, width: i32, height: i32) -> (i32, i32) {
    let margin = scaled(MARGIN);
    let x = match corner {
        Corner::TopLeft | Corner::BottomLeft => area.left + margin,
        Corner::TopRight | Corner::BottomRight => area.right - margin - width,
    };
    let y = match corner {
        Corner::TopLeft | Corner::TopRight => area.top + margin,
        Corner::BottomLeft | Corner::BottomRight => area.bottom - margin - height,
    };
    (x, y)
}

/// # Safety
/// `window` precisa ser nulo ou um painel vivo desta thread.
unsafe fn place(window: HWND, x: i32, y: i32, width: i32, height: i32) {
    // SAFETY: o único ponteiro é o retângulo nulo do `InvalidateRect`, que significa a janela inteira; `window` é
    // garantido por quem chama.
    unsafe {
        SetWindowPos(window, HWND_TOPMOST, x, y, width, height, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        InvalidateRect(window, ptr::null(), 1);
    }
}

fn visible(window: HWND) -> bool {
    // SAFETY: `IsWindowVisible` só consulta: aceita qualquer thread e devolve falso para um HWND já destruído,
    // sem tocar em memória nossa.
    !window.is_null() && unsafe { IsWindowVisible(window) } != 0
}

// ---------------------------------------------------------------- espiadinha

/// Coordenada vertical do mouse numa mensagem de clique ou movimento: a palavra alta de `lParam`, com sinal
/// (durante o arrasto o mouse pode estar acima da janela).
fn pointer_y(lparam: LPARAM) -> i32 {
    ((lparam >> 16) & 0xFFFF) as u16 as i16 as i32
}

/// Linha sob a altura `y` do painel; fora dele, a primeira ou a última.
fn row_at(line_height: i32, rows: usize, y: i32) -> Option<usize> {
    if line_height <= 0 || rows == 0 {
        return None;
    }
    Some((((y - scaled(PADDING)).max(0) / line_height) as usize).min(rows - 1))
}

/// Chave de uma linha em `[peek] order`: o sensor e, quando ele identifica instâncias (núcleo, disco, GPU), a
/// instância, mesmo havendo uma só.
fn row_key(kind: SensorKind, instance: &[u8; 16]) -> String {
    if instance.iter().all(|&byte| byte == 0) {
        return kind.name().to_string();
    }
    let hex: String = instance.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("{}:{hex}", kind.name())
}

/// Põe na frente, na ordem de `order`, as linhas que estão nela; as outras ficam depois, como chegaram.
fn apply_order<T>(rows: &mut [T], order: &[String], key: impl Fn(&T) -> &str) {
    rows.sort_by_key(|row| order.iter().position(|saved| saved == key(row)).unwrap_or(usize::MAX));
}

/// As chaves na tela seguidas das salvas que não estão nela: uma linha ausente agora (disco removido, sensor
/// ainda sem leitura) continua na ordem gravada.
fn merged_order(shown: &[String], saved: &[String]) -> Vec<String> {
    let mut order = shown.to_vec();
    order.extend(saved.iter().filter(|key| !shown.contains(key)).cloned());
    order
}

/// Encerra o arrasto em curso, se houver, e grava a ordem quando alguma linha mudou de lugar. Devolve o arrasto
/// encerrado. Não mexe na captura do mouse nem na janela.
fn end_drag() -> Option<Drag> {
    let (drag, order) = STATE.with(|s| {
        let mut state = s.borrow_mut();
        let order = state.peek_config.as_ref().map(|config| config.peek.order.clone()).unwrap_or_default();
        (state.drag.take(), order)
    });
    if drag.is_some_and(|drag| drag.moved) {
        crate::save_peek_order(&order);
    }
    drag
}

/// Chave e texto de cada linha; sem leituras, nenhuma chave e uma linha de aviso.
fn peek_rows(config: &Config) -> (Vec<String>, Vec<String>) {
    let lang = crate::lang();
    let live: Vec<_> = crate::live_values().into_iter().filter(|sample| config.peeks(sample.kind)).collect();
    let mut rows: Vec<(String, [u8; 16], String, String)> = live
        .iter()
        .map(|s| {
            // Sensor com uma única instância (uma GPU, um disco) dispensa o nome dela.
            let alone = live.iter().filter(|other| other.kind == s.kind).count() == 1;
            let instance = if alone { [0; 16] } else { s.instance };
            let name = reading_name(lang, s.kind, &instance, &s.label);
            (row_key(s.kind, &s.instance), s.instance, name, s.unit.format(s.value))
        })
        .collect();
    if rows.is_empty() {
        return (Vec::new(), vec![tr(lang, Msg::NoData).to_string()]);
    }
    // Ordem alfabética; número no fim do nome ("Core 10") ordena como número.
    rows.sort_by_cached_key(|row| {
        let name = row.2.to_lowercase();
        let stem = name.trim_end_matches(|c: char| c.is_ascii_digit()).to_string();
        let number = name[stem.len()..].parse::<u64>().unwrap_or(0);
        (stem, number, row.1)
    });
    apply_order(&mut rows, &config.peek.order, |row| &row.0);
    let name_width = rows.iter().map(|r| r.2.chars().count()).max().unwrap_or(0);
    let value_width = rows.iter().map(|r| r.3.chars().count()).max().unwrap_or(0);
    let lines = rows.iter().map(|(_, _, name, value)| format!("{name:<name_width$}  {value:>value_width$}")).collect();
    (rows.into_iter().map(|row| row.0).collect(), lines)
}

/// Pode ser chamada de qualquer thread.
pub fn peek_visible() -> bool {
    visible(PEEK_WINDOW.load(Ordering::Relaxed) as HWND)
}

/// Mostra a espiadinha se estiver escondida, esconde se estiver à mostra.
pub fn toggle_peek(config: &Config) {
    if peek_visible() {
        hide_peek();
        return;
    }
    let (stale_window, stale_font) = STATE.with(|s| {
        let mut state = s.borrow_mut();
        state.peek_config = Some(config.clone());
        state.drag = None;
        (mem::replace(&mut state.peek.window, ptr::null_mut()), mem::replace(&mut state.peek.font, ptr::null_mut()))
    });
    // Recriar a cada abertura garante que posição e fonte novas valham.
    PEEK_WINDOW.store(0, Ordering::Relaxed);
    if !stale_window.is_null() {
        // SAFETY: janela e fonte foram criadas por esta thread (vêm do `thread_local`) e acabaram de sair do
        // estado, então ninguém mais as usa; a janela é destruída antes da fonte que ela desenhava.
        unsafe {
            DestroyWindow(stale_window);
            DeleteObject(stale_font);
        }
    }
    let window = create_window();
    let font = create_font(config.peek.font_size, "Consolas");
    PEEK_WINDOW.store(window as isize, Ordering::Relaxed);
    STATE.with(|s| {
        let mut state = s.borrow_mut();
        state.peek.window = window;
        state.peek.font = font;
    });
    refresh_peek();
}

pub fn hide_peek() {
    // Escondida no meio de um arrasto, a janela ficaria com o mouse e reapareceria no movimento seguinte.
    if end_drag().is_some() {
        // SAFETY: `ReleaseCapture` não recebe parâmetro; a mensagem que ele despacha encontra o arrasto já
        // encerrado e o estado sem empréstimo.
        unsafe { ReleaseCapture() };
    }
    let window = STATE.with(|s| s.borrow().peek.window);
    if !window.is_null() {
        // SAFETY: a janela vem do `thread_local`, logo foi criada por esta thread; só o handle é passado.
        unsafe { ShowWindow(window, SW_HIDE) };
    }
}

/// Atualiza valores, tamanho e posição. Chamada a cada leitura nova, enquanto visível,
/// e uma vez ao abrir.
pub fn refresh_peek() {
    let prepared = STATE.with(|s| {
        let mut state = s.borrow_mut();
        let config = state.peek_config.clone()?;
        if state.peek.window.is_null() {
            return None;
        }
        let (keys, lines) = peek_rows(&config);
        state.peek.lines = lines;
        state.peek.highlight = state.drag.map(|drag| drag.row.min(keys.len().saturating_sub(1)));
        state.peek_keys = keys;
        // SAFETY: a janela acabou de ser conferida contra nulo e, como a fonte, foi criada por esta thread em
        // `toggle_peek`, que guarda as duas juntas no estado.
        let size = unsafe { measure(&mut state.peek) };
        Some((state.peek.window, config.peek, size, state.alert.window))
    });
    let Some((window, style, (width, height), alert)) = prepared else { return };

    let area = work_area(style.monitor);
    let (x, mut y) = corner_origin(&area, style.corner, width, height);
    // No mesmo canto que o aviso de alerta, a espiadinha fica logo acima dele.
    if visible(alert) {
        let mut taken = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        // SAFETY: `alert` vem do `thread_local` e está visível, logo vivo; `taken` é local.
        unsafe { GetWindowRect(alert, &mut taken) };
        let overlaps = x < taken.right && x + width > taken.left && y < taken.bottom && y + height > taken.top;
        if overlaps {
            y = taken.top - scaled(MARGIN) / 2 - height;
        }
    }
    // SAFETY: `window` é a espiadinha guardada no `thread_local`, conferida contra nulo acima e criada por esta thread.
    unsafe { place(window, x, y, width, height) };
}

// -------------------------------------------------------------------- alertas

/// Registra o disparo ou o fim de um alerta e atualiza o aviso perto da bandeja.
pub fn alert(event: &AlertEvent) {
    let lang = crate::lang();
    STATE.with(|s| {
        let mut state = s.borrow_mut();
        state.active.retain(|a| !(a.rule == event.rule && a.instance == event.instance));
        if event.raised {
            let sign = match event.direction {
                Direction::Above => '>',
                Direction::Below => '<',
            };
            let text = format!(
                "{}: {}  ({sign} {})",
                reading_name(lang, event.kind, &event.instance, &event.label),
                event.unit.format(event.value),
                event.unit.format(event.trigger)
            );
            state.active.push(ActiveAlert { rule: event.rule, instance: event.instance, kind: event.kind, text });
            state.active.sort_by_key(|a| (a.kind, a.rule, a.instance));
        }
    });
    if event.raised {
        // Um som do próprio Windows, uma vez por disparo.
        // SAFETY: `MessageBeep` recebe só um inteiro e não tem pré-condição.
        unsafe { MessageBeep(MB_ICONWARNING) };
        show_alerts();
    } else if visible(STATE.with(|s| s.borrow().alert.window)) {
        show_alerts();
    }
    if peek_visible() {
        refresh_peek();
    }
}

/// Esquece todos os alertas (a coleta foi reiniciada).
pub fn clear_alerts() {
    let window = STATE.with(|s| {
        let mut state = s.borrow_mut();
        state.active.clear();
        state.alert.window
    });
    if !window.is_null() {
        // SAFETY: a janela vem do `thread_local`, logo foi criada por esta thread; só o handle é passado.
        unsafe { ShowWindow(window, SW_HIDE) };
    }
}

fn show_alerts() {
    let lang = crate::lang();
    let (window, existed) = STATE.with(|s| {
        let state = s.borrow();
        (state.alert.window, !state.alert.window.is_null())
    });
    let window = if existed { window } else { create_window() };
    let font = if existed { ptr::null_mut() } else { create_font(ALERT_FONT_SIZE, "Segoe UI") };

    let size = STATE.with(|s| {
        let mut state = s.borrow_mut();
        if !existed {
            state.alert.window = window;
            state.alert.font = font;
        }
        if state.active.is_empty() {
            return None;
        }
        let mut lines = vec![tr(lang, Msg::AlertTitle).to_string(), String::new()];
        lines.extend(state.active.iter().map(|a| a.text.clone()));
        lines.extend([String::new(), tr(lang, Msg::AlertDismiss).to_string()]);
        state.alert.lines = lines;
        // SAFETY: janela e fonte do aviso foram criadas por esta thread, aqui mesmo ou numa chamada anterior, e
        // ficam guardadas juntas no `thread_local`; se a criação falhou, são nulas, o que `measure` aceita.
        Some(unsafe { measure(&mut state.alert) })
    });
    match size {
        Some((width, height)) => {
            // Canto inferior direito do monitor principal: é onde fica a bandeja.
            let (x, y) = corner_origin(&work_area(0), Corner::BottomRight, width, height);
            // SAFETY: `window` é o aviso desta thread, o já guardado no `thread_local` ou o recém-criado (nulo
            // se a criação falhou).
            unsafe { place(window, x, y, width, height) };
        }
        None => {
            // SAFETY: mesma janela do ramo acima; só o handle é passado.
            unsafe { ShowWindow(window, SW_HIDE) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dragged_rows_come_first_and_the_rest_keep_their_order() {
        let mut rows = vec!["battery", "cpu_total", "gpu_temp", "ram_used"];
        let order = ["ram_used".to_string(), "gone".to_string(), "battery".to_string()];
        apply_order(&mut rows, &order, |row| row);
        assert_eq!(rows, ["ram_used", "battery", "cpu_total", "gpu_temp"]);
        apply_order(&mut rows, &[], |row| row);
        assert_eq!(rows, ["ram_used", "battery", "cpu_total", "gpu_temp"]);
    }

    #[test]
    fn rows_missing_from_the_screen_stay_in_the_saved_order() {
        let key = |name: &str| name.to_string();
        let shown = [key("ram_used"), key("cpu_total")];
        let saved = [key("cpu_total"), key("volume_used:aa"), key("ram_used"), key("battery")];
        assert_eq!(merged_order(&shown, &saved), ["ram_used", "cpu_total", "volume_used:aa", "battery"]);
        assert_eq!(merged_order(&shown, &[]), shown);
    }

    #[test]
    fn row_keys_tell_instances_apart() {
        assert_eq!(row_key(SensorKind::CpuTotal, &[0; 16]), "cpu_total");
        let mut instance = [0; 16];
        instance[0] = 0xC3;
        assert_eq!(row_key(SensorKind::VolumeUsed, &instance), format!("volume_used:c3{}", "00".repeat(15)));
    }

    #[test]
    fn pointer_maps_to_a_row_even_outside_the_panel() {
        assert_eq!(row_at(0, 3, 10), None);
        assert_eq!(row_at(20, 0, 10), None);
        let padding = scaled(PADDING);
        assert_eq!(row_at(20, 3, -50), Some(0));
        assert_eq!(row_at(20, 3, padding + 25), Some(1));
        assert_eq!(row_at(20, 3, padding + 500), Some(2));
        assert_eq!(pointer_y(((-7i16 as u16 as isize) << 16) | 12), -7);
    }
}

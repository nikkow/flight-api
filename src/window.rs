//! The program's window: the flight in a few lines, drawn again only when one of them changes.

mod draw;
#[cfg(test)]
mod tests;

use std::env;
use std::io;
use std::net::{TcpListener, UdpSocket};
use std::path::PathBuf;
use std::process::Command;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, OnceLock, PoisonError, mpsc};
use std::thread;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_CAPTION_COLOR, DwmSetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::{HDC, InvalidateRect};
use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows_sys::Win32::UI::Controls::DRAWITEMSTRUCT;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AdjustWindowRectEx, BS_OWNERDRAW, CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DispatchMessageW, GetClientRect, GetDlgItem, GetMessageW, IDC_ARROW,
    IsDialogMessageW, KillTimer, LoadCursorW, LoadIconW, MB_ICONERROR, MSG, MessageBoxW, PostMessageW, PostQuitMessage, RegisterClassW, SW_HIDE, SW_SHOW,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER, SendMessageW, SetProcessDPIAware, SetTimer, SetWindowPos, SetWindowTextW, ShowWindow, TranslateMessage, WM_APP,
    WM_COMMAND, WM_CTLCOLORSTATIC, WM_DESTROY, WM_DRAWITEM, WM_ERASEBKGND, WM_PAINT, WM_SETFONT, WM_TIMER, WNDCLASSW, WS_CAPTION, WS_CHILD, WS_CLIPCHILDREN,
    WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
};

use crate::api::board::Board;
use crate::api::server;
use crate::probe;
use crate::settings::{self, Settings};
use crate::summary::Summary;
use draw::{HEIGHT, MARGIN, WIDTH};

const TITLE: &str = "FlightDeck Link";
const STYLE: u32 = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
// With the details, under the rest.
const DETAILED: (i32, i32) = (1_120, HEIGHT + 440);

// 1 and 2 are kept by Windows for the Enter and Escape keys.
const TOKEN_ID: i32 = 10;
const FOLDER_ID: i32 = 11;
const DETAILS_ID: i32 = 12;
const COLUMN_IDS: [i32; 2] = [20, 21];
const BUTTONS: [(i32, &str, i32); 3] = [
    (TOKEN_ID, "Copier le jeton", 124),
    (FOLDER_ID, "Enregistrements", 116),
    (DETAILS_ID, "Détails", 76),
];
const COPIED: &str = "Jeton copié";
const COPIED_TIMER: usize = 1;
const COPIED_MS: u32 = 2_000;

// SS_NOPREFIX: an "&" in an aircraft's name is shown as it is.
const PLAIN_TEXT: u32 = 0x80;
const REFRESH: u32 = WM_APP;
// The number `build.rs` gives the icon.
const ICON_ID: usize = 1;
// CF_UNICODETEXT
const CLIPBOARD_TEXT: u32 = 13;

/// What the recording thread wants shown.
#[derive(Default, PartialEq)]
struct Screen {
    summary: Summary,
    /// Empty while the details are hidden: they are not even written.
    columns: [String; 2],
}

static SCREEN: LazyLock<Mutex<Screen>> = LazyLock::new(Mutex::default);
static DETAILS: AtomicBool = AtomicBool::new(false);
static JUST_COPIED: AtomicBool = AtomicBool::new(false);
static ADDRESS: OnceLock<String> = OnceLock::new();

// Copied by a button, never shown.
static TOKEN: OnceLock<String> = OnceLock::new();

fn screen() -> MutexGuard<'static, Screen> {
    SCREEN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Shows the window, serves the flight and records it until the window is closed.
pub fn run() {
    let recorded = folder().and_then(|folder| probe::create(&folder));
    let (file, record) = match recorded {
        Ok(created) => created,
        Err(error) => return complain(&format!("Impossible de créer le fichier à côté du programme.\n\n{error}")),
    };
    let Some(window) = open() else {
        return complain("Impossible d'ouvrir la fenêtre.");
    };

    let board = Arc::new(Board::default());
    let _ = ADDRESS.set(start_api(&board));
    // SAFETY: `window` is open.
    unsafe { InvalidateRect(window, ptr::null(), 0) };

    // Dropped when the window closes, which ends the recording.
    let (running, stop) = mpsc::channel();
    // A window handle may be used from any thread to post a message, but is not `Send`.
    let address = window as usize;
    let recording = thread::spawn(move || {
        let show = |summary: Summary, details: &dyn Fn() -> [String; 2]| {
            let columns = if DETAILS.load(Ordering::Relaxed) { details() } else { Default::default() };
            let wanted = Screen { summary, columns };
            let mut shown = screen();
            if *shown == wanted {
                return;
            }
            *shown = wanted;
            // SAFETY: a posted message carries no pointer; a closed window only makes it fail.
            unsafe { PostMessageW(address as HWND, REFRESH, 0, 0) };
        };
        if let Err(error) = probe::run(&file, record, &stop, &board, show) {
            show(Summary::message("Erreur", &format!("Enregistrement arrêté : {error}")), &Default::default);
        }
    });

    // SAFETY: `message` is valid for the calls; the loop ends with the window.
    unsafe {
        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, ptr::null_mut(), 0, 0) > 0 {
            // Lets the Tab and space keys reach the buttons.
            if IsDialogMessageW(window, &message) == 0 {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }
    drop(running);
    // Waited for, so that what is shared with FSUIPC is released.
    let _ = recording.join();
}

// Returns what to say about it. Without the API, the flight is still shown and recorded.
fn start_api(board: &Arc<Board>) -> String {
    let Settings { port, token } = match settings::load() {
        Ok(settings) => settings,
        Err(error) => return format!("API arrêtée : réglages illisibles ({error})"),
    };
    let listener = match TcpListener::bind(("0.0.0.0", port)) {
        Ok(listener) => listener,
        Err(error) => return format!("API arrêtée : port {port} indisponible ({error})"),
    };
    let _ = TOKEN.set(token.clone());
    let board = Arc::clone(board);
    thread::spawn(move || server::serve(&listener, &board, &token));
    match local_address() {
        Some(address) => format!("http://{address}:{port}"),
        None => format!("Port {port}, PC hors réseau"),
    }
}

// The address the PC has on its network. Nothing is sent: only the route is looked up,
// towards an address reserved for documentation.
fn local_address() -> Option<String> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("192.0.2.1:9").ok()?;
    Some(socket.local_addr().ok()?.ip().to_string())
}

fn open() -> Option<HWND> {
    let class = wide("FlightDeckLink");
    // SAFETY: every string ends with a zero and outlives the calls, and `handle` matches the
    // signature Windows expects.
    unsafe {
        SetProcessDPIAware();
        let instance = GetModuleHandleW(ptr::null());
        let mut definition: WNDCLASSW = std::mem::zeroed();
        definition.lpfnWndProc = Some(handle);
        definition.hInstance = instance;
        definition.hIcon = LoadIconW(instance, ICON_ID as _);
        definition.hCursor = LoadCursorW(ptr::null_mut(), IDC_ARROW);
        definition.lpszClassName = class.as_ptr();
        if RegisterClassW(&definition) == 0 {
            return None;
        }
        let (width, height) = outer(WIDTH, HEIGHT);
        let title = wide(TITLE);
        let window = CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            STYLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            width,
            height,
            ptr::null_mut(),
            ptr::null_mut(),
            instance,
            ptr::null(),
        );
        if window.is_null() {
            return None;
        }
        // Before Windows 11, the title bar keeps its usual colour.
        DwmSetWindowAttribute(window, DWMWA_CAPTION_COLOR as u32, (&raw const draw::TITLE_BAR).cast(), 4);
        let child = |class: &str, text: &str, style: u32, id: i32, area: RECT| {
            CreateWindowExW(
                0,
                wide(class).as_ptr(),
                wide(text).as_ptr(),
                WS_CHILD | style,
                area.left,
                area.top,
                area.right - area.left,
                area.bottom - area.top,
                window,
                id as usize as _,
                instance,
                ptr::null(),
            )
        };
        let mut x = MARGIN;
        for (id, text, width) in BUTTONS {
            let area = draw::area(x, 216, width, 30);
            child("BUTTON", text, WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW as u32, id, area);
            x += width + 8;
        }
        let column = (DETAILED.0 - 3 * MARGIN) / 2;
        for (id, x) in COLUMN_IDS.into_iter().zip([MARGIN, 2 * MARGIN + column]) {
            let area = draw::area(x, HEIGHT, column, DETAILED.1 - HEIGHT - MARGIN);
            let child = child("STATIC", "", PLAIN_TEXT, id, area);
            SendMessageW(child, WM_SETFONT, draw::fixed_font() as usize, 0);
        }
        ShowWindow(window, SW_SHOW);
        Some(window)
    }
}

// The size of the window, its frame included, around an inside of this size.
fn outer(width: i32, height: i32) -> (i32, i32) {
    let mut area = draw::area(0, 0, width, height);
    // SAFETY: `area` is valid for the call.
    unsafe { AdjustWindowRectEx(&mut area, STYLE, 0, 0) };
    (area.right - area.left, area.bottom - area.top)
}

unsafe extern "system" fn handle(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        REFRESH => {
            refresh(window);
            0
        }
        WM_PAINT => {
            // Copied first: the lock is not held while Windows draws.
            let summary = screen().summary.clone();
            draw::paint(window, &summary, ADDRESS.get().map_or("", String::as_str));
            0
        }
        WM_ERASEBKGND => {
            let mut area = draw::area(0, 0, 0, 0);
            // SAFETY: `area` is valid for the call.
            unsafe { GetClientRect(window, &mut area) };
            draw::background(wparam as HDC, &area);
            1
        }
        WM_CTLCOLORSTATIC => draw::details(wparam as HDC) as LRESULT,
        WM_DRAWITEM => {
            // SAFETY: Windows gives a valid description with this message.
            let item = unsafe { &*(lparam as *const DRAWITEMSTRUCT) };
            if let Some((id, text, _)) = BUTTONS.into_iter().find(|(id, ..)| *id == item.CtlID as i32) {
                let copied = id == TOKEN_ID && JUST_COPIED.load(Ordering::Relaxed);
                draw::button(item, if copied { COPIED } else { text });
            }
            1
        }
        // The low half is the button, the high half zero for a click.
        WM_COMMAND => {
            match wparam as i32 {
                TOKEN_ID => {
                    if let Some(token) = TOKEN.get() {
                        copy(window, token);
                        say_copied(window, true);
                    }
                }
                FOLDER_ID => {
                    if let Ok(folder) = folder() {
                        // Explorer missing or refused: the button does nothing, the record goes on.
                        let _ = Command::new("explorer").arg(folder).spawn();
                    }
                }
                DETAILS_ID => toggle_details(window),
                _ => {}
            }
            0
        }
        WM_TIMER => {
            say_copied(window, false);
            0
        }
        WM_DESTROY => {
            // SAFETY: no precondition.
            unsafe { PostQuitMessage(0) };
            0
        }
        // SAFETY: the arguments are those Windows gave.
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}

// Only asks for a drawing: Windows skips it while the window is minimized or hidden.
fn refresh(window: HWND) {
    let flight = draw::area(0, 0, WIDTH, draw::FLIGHT_HEIGHT);
    // SAFETY: `window` is open and the texts end with a zero.
    unsafe {
        InvalidateRect(window, &flight, 0);
        if DETAILS.load(Ordering::Relaxed) {
            let columns = screen().columns.clone();
            for (id, text) in COLUMN_IDS.into_iter().zip(&columns) {
                SetWindowTextW(GetDlgItem(window, id), wide(text).as_ptr());
            }
        }
    }
}

// The details come with the next reading, a second later at most.
fn toggle_details(window: HWND) {
    let shown = !DETAILS.fetch_xor(true, Ordering::Relaxed);
    let (width, height) = if shown { outer(DETAILED.0, DETAILED.1) } else { outer(WIDTH, HEIGHT) };
    // SAFETY: `window` is open.
    unsafe {
        for id in COLUMN_IDS {
            ShowWindow(GetDlgItem(window, id), if shown { SW_SHOW } else { SW_HIDE });
        }
        SetWindowPos(window, ptr::null_mut(), 0, 0, width, height, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

fn say_copied(window: HWND, copied: bool) {
    JUST_COPIED.store(copied, Ordering::Relaxed);
    // SAFETY: `window` is open.
    unsafe {
        if copied {
            SetTimer(window, COPIED_TIMER, COPIED_MS, None);
        } else {
            KillTimer(window, COPIED_TIMER);
        }
        InvalidateRect(GetDlgItem(window, TOKEN_ID), ptr::null(), 0);
    }
}

// Where the program is, so that the record is found next to it.
fn folder() -> io::Result<PathBuf> {
    let program = env::current_exe()?;
    program.parent().map(PathBuf::from).ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
}

// When another program holds the clipboard, nothing is copied: the button can be pressed again.
fn copy(window: HWND, text: &str) {
    let text = wide(text);
    // SAFETY: the memory is as long as the text, unlocked before it is given, and belongs to
    // Windows once given.
    unsafe {
        if OpenClipboard(window) == 0 {
            return;
        }
        let memory = GlobalAlloc(GMEM_MOVEABLE, text.len() * size_of::<u16>());
        let target = if memory.is_null() { ptr::null_mut() } else { GlobalLock(memory) };
        if !target.is_null() {
            ptr::copy_nonoverlapping(text.as_ptr(), target.cast(), text.len());
            GlobalUnlock(memory);
            EmptyClipboard();
            SetClipboardData(CLIPBOARD_TEXT, memory);
        }
        CloseClipboard();
    }
}

fn complain(text: &str) {
    // SAFETY: both strings end with a zero and outlive the call.
    unsafe { MessageBoxW(ptr::null_mut(), wide(text).as_ptr(), wide(TITLE).as_ptr(), MB_ICONERROR) };
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

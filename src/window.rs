//! The program's window: what FSUIPC gives, refreshed every second.

use std::env;
use std::io;
use std::net::{TcpListener, UdpSocket};
use std::path::PathBuf;
use std::process::Command;
use std::ptr;
use std::sync::{Arc, Mutex, OnceLock, PoisonError, mpsc};
use std::thread;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{COLOR_WINDOW, CreateFontW, HFONT};
use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DispatchMessageW, GetDlgItem, GetMessageW, IDC_ARROW, LoadCursorW, LoadIconW, MB_ICONERROR, MSG,
    MessageBoxW, PostMessageW, PostQuitMessage, RegisterClassW, SendMessageW, SetProcessDPIAware, SetWindowTextW, TranslateMessage, WM_APP, WM_COMMAND,
    WM_DESTROY, WM_SETFONT, WNDCLASSW, WS_CAPTION, WS_CHILD, WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
};

use crate::api::board::Board;
use crate::api::server;
use crate::probe;
use crate::settings::{self, Settings};

const TITLE: &str = "FlightDeck Link";
const WIDTH: i32 = 1_120;
const HEIGHT: i32 = 600;
const MARGIN: i32 = 16;
const BUTTON_HEIGHT: i32 = 34;
// Below the text: the button, its margins and the title bar.
const FOOTER: i32 = 110;

const FOLDER_ID: i32 = 1;
const COLUMN_IDS: [i32; 2] = [2, 3];
const TOKEN_ID: i32 = 4;
const API_ID: i32 = 5;
// SS_NOPREFIX: an "&" in an aircraft's name is shown as it is.
const PLAIN_TEXT: u32 = 0x80;
const REFRESH: u32 = WM_APP;
// The number `build.rs` gives the icon.
const ICON_ID: usize = 1;
// CF_UNICODETEXT
const CLIPBOARD_TEXT: u32 = 13;

// What the recording thread wants shown; the window reads it on REFRESH.
static TEXT: Mutex<[String; 2]> = Mutex::new([String::new(), String::new()]);

// Copied by a button, never shown.
static TOKEN: OnceLock<String> = OnceLock::new();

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
    // SAFETY: the text ends with a zero and outlives the call.
    unsafe { SetWindowTextW(GetDlgItem(window, API_ID), wide(&start_api(&board)).as_ptr()) };

    // Dropped when the window closes, which ends the recording.
    let (running, stop) = mpsc::channel();
    // A window handle may be used from any thread to post a message, but is not `Send`.
    let address = window as usize;
    let recording = thread::spawn(move || {
        let show = |text: [String; 2]| {
            *TEXT.lock().unwrap_or_else(PoisonError::into_inner) = text;
            // SAFETY: a posted message carries no pointer; a closed window only makes it fail.
            unsafe { PostMessageW(address as HWND, REFRESH, 0, 0) };
        };
        if let Err(error) = probe::run(&file, record, &stop, &board, show) {
            show([format!("L'enregistrement s'est arrêté : {error}"), String::new()]);
        }
    });

    // SAFETY: `message` is valid for the calls; the loop ends with the window.
    unsafe {
        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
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
        Some(address) => format!("API : http://{address}:{port}"),
        None => format!("API : port {port}, PC hors réseau"),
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
        let scaled = |size: i32| size * GetDpiForSystem() as i32 / 96;
        let instance = GetModuleHandleW(ptr::null());
        let mut definition: WNDCLASSW = std::mem::zeroed();
        definition.lpfnWndProc = Some(handle);
        definition.hInstance = instance;
        definition.hIcon = LoadIconW(instance, ICON_ID as _);
        definition.hCursor = LoadCursorW(ptr::null_mut(), IDC_ARROW);
        definition.hbrBackground = (COLOR_WINDOW + 1) as usize as _;
        definition.lpszClassName = class.as_ptr();
        if RegisterClassW(&definition) == 0 {
            return None;
        }
        let window = CreateWindowExW(
            0,
            class.as_ptr(),
            wide(TITLE).as_ptr(),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_VISIBLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            scaled(WIDTH),
            scaled(HEIGHT),
            ptr::null_mut(),
            ptr::null_mut(),
            instance,
            ptr::null(),
        );
        if window.is_null() {
            return None;
        }
        let child = |class: &str, text: &str, style: u32, id: i32, [x, y, width, height]: [i32; 4], font: HFONT| {
            let child = CreateWindowExW(
                0,
                wide(class).as_ptr(),
                wide(text).as_ptr(),
                WS_CHILD | WS_VISIBLE | style,
                scaled(x),
                scaled(y),
                scaled(width),
                scaled(height),
                window,
                id as usize as _,
                instance,
                ptr::null(),
            );
            SendMessageW(child, WM_SETFONT, font as usize, 0);
        };
        let text_height = HEIGHT - FOOTER;
        let column = (WIDTH - 4 * MARGIN) / 2;
        let fixed = font(scaled(14), "Consolas");
        let plain = font(scaled(16), "Segoe UI");
        for (id, x) in COLUMN_IDS.into_iter().zip([MARGIN, 2 * MARGIN + column]) {
            child("STATIC", "", PLAIN_TEXT, id, [x, MARGIN, column, text_height - MARGIN], fixed);
        }
        child(
            "BUTTON",
            "Ouvrir le dossier du fichier",
            WS_TABSTOP,
            FOLDER_ID,
            [MARGIN, text_height + MARGIN / 2, 240, BUTTON_HEIGHT],
            plain,
        );
        child(
            "BUTTON",
            "Copier le jeton de l'API",
            WS_TABSTOP,
            TOKEN_ID,
            [2 * MARGIN + 240, text_height + MARGIN / 2, 220, BUTTON_HEIGHT],
            plain,
        );
        let after = 3 * MARGIN + 240 + 220;
        child(
            "STATIC",
            "",
            PLAIN_TEXT,
            API_ID,
            [after, text_height + MARGIN, WIDTH - after - 2 * MARGIN, BUTTON_HEIGHT - MARGIN / 2],
            plain,
        );
        Some(window)
    }
}

unsafe extern "system" fn handle(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        REFRESH => {
            // Copied first: the lock is not held while Windows redraws.
            let columns = TEXT.lock().unwrap_or_else(PoisonError::into_inner).clone();
            for (id, text) in COLUMN_IDS.into_iter().zip(&columns) {
                // SAFETY: the text ends with a zero and outlives the call.
                unsafe { SetWindowTextW(GetDlgItem(window, id), wide(text).as_ptr()) };
            }
            0
        }
        // The low half is the button, the high half zero for a click.
        WM_COMMAND if wparam == FOLDER_ID as usize => {
            if let Ok(folder) = folder() {
                // Explorer missing or refused: the button does nothing, the record goes on.
                let _ = Command::new("explorer").arg(folder).spawn();
            }
            0
        }
        WM_COMMAND if wparam == TOKEN_ID as usize => {
            if let Some(token) = TOKEN.get() {
                copy(window, token);
            }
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

// Lives as long as the program: nothing to release.
unsafe fn font(height: i32, face: &str) -> HFONT {
    // SAFETY: the name ends with a zero and outlives the call.
    unsafe { CreateFontW(-height, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, wide(face).as_ptr()) }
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

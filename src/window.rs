//! The program's window: what FSUIPC gives, refreshed every second.

use std::env;
use std::io;
use std::path::PathBuf;
use std::process::Command;
use std::ptr;
use std::sync::{Mutex, PoisonError, mpsc};
use std::thread;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{COLOR_WINDOW, CreateFontW, HFONT};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DispatchMessageW, GetDlgItem, GetMessageW, IDC_ARROW, LoadCursorW, MB_ICONERROR, MSG, MessageBoxW,
    PostMessageW, PostQuitMessage, RegisterClassW, SendMessageW, SetProcessDPIAware, SetWindowTextW, TranslateMessage, WM_APP, WM_COMMAND, WM_DESTROY,
    WM_SETFONT, WNDCLASSW, WS_CAPTION, WS_CHILD, WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
};

use crate::probe;

const TITLE: &str = "Flight API";
const WIDTH: i32 = 1_120;
const HEIGHT: i32 = 600;
const MARGIN: i32 = 16;
const BUTTON_HEIGHT: i32 = 34;
// Below the text: the button, its margins and the title bar.
const FOOTER: i32 = 110;

const FOLDER_ID: i32 = 1;
const COLUMN_IDS: [i32; 2] = [2, 3];
// SS_NOPREFIX: an "&" in an aircraft's name is shown as it is.
const PLAIN_TEXT: u32 = 0x80;
const REFRESH: u32 = WM_APP;

// What the recording thread wants shown; the window reads it on REFRESH.
static TEXT: Mutex<[String; 2]> = Mutex::new([String::new(), String::new()]);

/// Shows the window and records the flight until it is closed.
pub fn run() {
    let recorded = folder().and_then(|folder| probe::create(&folder));
    let (file, record) = match recorded {
        Ok(created) => created,
        Err(error) => return complain(&format!("Impossible de créer le fichier à côté du programme.\n\n{error}")),
    };
    let Some(window) = open() else {
        return complain("Impossible d'ouvrir la fenêtre.");
    };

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
        if let Err(error) = probe::run(&file, record, &stop, show) {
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

fn open() -> Option<HWND> {
    let class = wide("FlightApi");
    // SAFETY: every string ends with a zero and outlives the calls, and `handle` matches the
    // signature Windows expects.
    unsafe {
        SetProcessDPIAware();
        let scaled = |size: i32| size * GetDpiForSystem() as i32 / 96;
        let instance = GetModuleHandleW(ptr::null());
        let mut definition: WNDCLASSW = std::mem::zeroed();
        definition.lpfnWndProc = Some(handle);
        definition.hInstance = instance;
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
        for (id, x) in COLUMN_IDS.into_iter().zip([MARGIN, 2 * MARGIN + column]) {
            child("STATIC", "", PLAIN_TEXT, id, [x, MARGIN, column, text_height - MARGIN], fixed);
        }
        child(
            "BUTTON",
            "Ouvrir le dossier du fichier",
            WS_TABSTOP,
            FOLDER_ID,
            [MARGIN, text_height + MARGIN / 2, 240, BUTTON_HEIGHT],
            font(scaled(16), "Segoe UI"),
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

fn complain(text: &str) {
    // SAFETY: both strings end with a zero and outlive the call.
    unsafe { MessageBoxW(ptr::null_mut(), wide(text).as_ptr(), wide(TITLE).as_ptr(), MB_ICONERROR) };
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

//! The program's window: the flight in a few lines, drawn again only when one of them changes.

mod draw;
mod picker;
mod preferences;
mod program;
#[cfg(test)]
mod tests;
mod tips;

use std::cell::{Cell, RefCell};
use std::fs::File;
use std::process::Command;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::thread;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_CAPTION_COLOR, DwmSetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::{HDC, InvalidateRect, RDW_ALLCHILDREN, RDW_ERASE, RDW_INVALIDATE, RedrawWindow};
use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows_sys::Win32::UI::Controls::{DRAWITEMSTRUCT, ICC_BAR_CLASSES, INITCOMMONCONTROLSEX, InitCommonControlsEx};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AdjustWindowRectEx, BS_OWNERDRAW, CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DispatchMessageW, GetClientRect, GetDlgItem, GetMessageW, IDC_ARROW,
    IsDialogMessageW, KillTimer, LoadCursorW, LoadIconW, MB_ICONERROR, MSG, MessageBoxW, PostMessageW, PostQuitMessage, RegisterClassW, SW_HIDE, SW_SHOW,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER, SendMessageW, SetProcessDPIAware, SetTimer, SetWindowPos, SetWindowTextW, ShowWindow, TranslateMessage,
    UIS_CLEAR, UIS_SET, UISF_HIDEFOCUS, WM_APP, WM_CHANGEUISTATE, WM_COMMAND, WM_DESTROY, WM_DRAWITEM, WM_ERASEBKGND, WM_PAINT, WM_TIMER, WNDCLASSW,
    WS_CAPTION, WS_CHILD, WS_CLIPCHILDREN, WS_DISABLED, WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
};

use crate::api::board::Board;
use crate::details::Line;
use crate::language::Language;
use crate::probe::{self, Records};
use crate::settings::{self, Settings};
use crate::summary::Summary;
use crate::update::{self, Update, VERSION};
use crate::voice::output::Speakers;
use crate::voice::{Choices, View, Voice};
use crate::words::Words;
use draw::{DETAILED, HEIGHT, MARGIN, WIDTH};
use program::{Program, Reading};

const TITLE: &str = "FlightDeck Link";
const STYLE: u32 = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;

// 1 and 2 are kept by Windows for the Enter and Escape keys.
const SETTINGS_ID: i32 = 10;
const FOLDER_ID: i32 = 11;
const DETAILS_ID: i32 = 12;
const UPDATE_ID: i32 = 13;
const MESSAGE_ID: i32 = 14;
/// The buttons that are only an icon: what they are called, and where they are.
const BUTTONS: [(i32, Text, [i32; 2]); 3] = [
    (DETAILS_ID, |words| words.details, [draw::ICON_X, 130]),
    (FOLDER_ID, |words| words.records, [draw::ICON_X - 36, 219]),
    (SETTINGS_ID, |words| words.settings, [draw::ICON_X, 219]),
];

const REFRESH: u32 = WM_APP;
const UPDATED: u32 = WM_APP + 1;
const VOICE: u32 = WM_APP + 2;
const PLAYING_TIMER: usize = 1;
const PLAYING_MS: u32 = 200;
// The number `build.rs` gives the icon.
const ICON_ID: usize = 1;
// CF_UNICODETEXT
const CLIPBOARD_TEXT: u32 = 13;

/// A text of the window, in the language given.
type Text = fn(&Words) -> &'static str;

/// What the recording thread wants shown.
#[derive(Default, PartialEq)]
struct Screen {
    summary: Summary,
    /// Empty while the details are hidden: they are not even written.
    columns: [Vec<Line>; 2],
}

static SCREEN: LazyLock<Mutex<Screen>> = LazyLock::new(Mutex::default);
/// The language of the window.
static LANGUAGE: LazyLock<Mutex<Language>> = LazyLock::new(|| Mutex::new(Language::of_windows()));
static DETAILS: AtomicBool = AtomicBool::new(false);
static UPDATES: Mutex<Update> = Mutex::new(Update::Unasked);
/// Whether the pre-releases counted, the last time newer versions were looked for.
static PRERELEASES: AtomicBool = AtomicBool::new(false);

thread_local! {
    /// `None` when the settings cannot be read.
    static PROGRAM: RefCell<Option<Program>> = const { RefCell::new(None) };
    /// Where the clients find the flight, or why they cannot.
    static ADDRESS: RefCell<Result<String, String>> = const { RefCell::new(Ok(String::new())) };
    static MESSAGES: RefCell<Option<Arc<Voice>>> = const { RefCell::new(None) };
    /// What is shown of the messages.
    static VIEW: Cell<View> = const { Cell::new(View::Off) };
}

fn screen() -> MutexGuard<'static, Screen> {
    SCREEN.lock().unwrap_or_else(PoisonError::into_inner)
}

fn updates() -> MutexGuard<'static, Update> {
    UPDATES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The words of the language in use.
fn words() -> &'static Words {
    LANGUAGE.lock().unwrap_or_else(PoisonError::into_inner).words()
}

/// Shows the window, serves the flight and records it until the window is closed.
pub fn run() {
    let Some(window) = open() else {
        return complain(ptr::null_mut(), words().no_window);
    };
    let board = Arc::new(Board::default());
    // A window handle may be used from any thread to post a message, but is not `Send`.
    let address = window as usize;
    // SAFETY: a posted message carries no pointer; a closed window only makes it fail.
    let changed = move || unsafe {
        PostMessageW(address as HWND, VOICE, 0, 0);
    };
    let voice = Voice::new(Arc::clone(&board), Box::new(Speakers), Box::new(changed));
    MESSAGES.set(Some(Arc::clone(&voice)));
    let (Reading { records, orders }, closing) = start(window, &board, &voice);
    let reading = thread::spawn(move || {
        let show = |summary: Summary, details: &dyn Fn() -> [Vec<Line>; 2]| {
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
        probe::run(records, &orders, &board, &voice, words, show);
    });

    // SAFETY: `message` is valid for the calls; the loop ends with the window.
    unsafe {
        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, ptr::null_mut(), 0, 0) > 0 {
            // Lets the Tab and space keys reach the buttons.
            if !preferences::takes(&message) && IsDialogMessageW(window, &message) == 0 {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }
    // Ends the reading. Waited for, so that what is shared with FSUIPC is released.
    drop((PROGRAM.take(), closing));
    if let Some(voice) = MESSAGES.take() {
        voice.stop();
    }
    let _ = reading.join();
}

// Without settings, the flight is still shown and recorded. The reading then ends with what is given beside it.
fn start(window: HWND, board: &Arc<Board>, voice: &Arc<Voice>) -> (Reading, Option<Sender<Records<File>>>) {
    let started = settings::path().and_then(|path| Program::start(path, Arc::clone(board), Arc::clone(voice)));
    let (reading, closing, problem) = match started {
        Ok((program, reading, problem)) => {
            let Settings {
                looks_for_updates,
                prereleases,
                records,
                ..
            } = *program.settings();
            show_folder(window, records);
            PRERELEASES.store(prereleases, Ordering::Relaxed);
            show_address(window, program.address());
            speak(window, program.settings().spoken());
            PROGRAM.set(Some(program));
            if looks_for_updates {
                look_for_updates(window, prereleases);
            }
            (reading, None, problem)
        }
        Err(error) => {
            show_address(window, Err((words().api_unreadable)(&error.to_string())));
            let (records, problem) = program::records_or_none(&Settings::new(String::new()));
            let (closing, orders) = channel();
            (Reading { records, orders }, Some(closing), problem)
        }
    };
    // SAFETY: `window` is open.
    unsafe { InvalidateRect(window, ptr::null(), 0) };
    if let Some(problem) = problem {
        complain(window, &(words().not_recorded)(&problem));
    }
    (reading, closing)
}

// Changes the language of the window. The flight follows with the next reading, a second later at most.
fn speak(window: HWND, language: Language) {
    *LANGUAGE.lock().unwrap_or_else(PoisonError::into_inner) = language;
    // SAFETY: `window` is open, and each text ends with a zero.
    unsafe {
        for (id, text, _) in BUTTONS {
            let button = GetDlgItem(window, id);
            SetWindowTextW(button, wide(text(words())).as_ptr());
            tips::rename(button, text(words()));
        }
        name_message(window);
        RedrawWindow(window, ptr::null(), ptr::null_mut(), RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN);
    }
}

fn show_address(window: HWND, address: Result<String, String>) {
    // SAFETY: `window` is open.
    unsafe {
        InvalidateRect(window, &draw::area(0, draw::ADDRESS_Y, WIDTH, HEIGHT - draw::ADDRESS_Y), 1);
    }
    ADDRESS.set(address);
}

// Without records, their folder is of no use.
fn show_folder(window: HWND, is_recording: bool) {
    // SAFETY: `window` is open.
    unsafe { ShowWindow(GetDlgItem(window, FOLDER_ID), if is_recording { SW_SHOW } else { SW_HIDE }) };
}

// Follows what is heard, or was.
fn show_message(window: HWND, view: View) {
    VIEW.set(view);
    let is_playing = matches!(view, View::Playing { .. });
    // SAFETY: `window` is open.
    unsafe {
        let button = GetDlgItem(window, MESSAGE_ID);
        EnableWindow(button, (is_playing || matches!(view, View::Last(..))).into());
        if is_playing {
            SetTimer(window, PLAYING_TIMER, PLAYING_MS, None);
        } else {
            KillTimer(window, PLAYING_TIMER);
        }
        InvalidateRect(button, ptr::null(), 0);
    }
    name_message(window);
}

// For those who have the window read to them.
fn name_message(window: HWND) {
    // SAFETY: `window` is open, and the text ends with a zero.
    unsafe { SetWindowTextW(GetDlgItem(window, MESSAGE_ID), wide(draw::told(VIEW.get(), words())).as_ptr()) };
}

/// Plays the chime as `choices` say.
fn try_chime(choices: Choices) {
    MESSAGES.with_borrow(|voice| {
        if let Some(voice) = voice {
            voice.try_out(choices);
        }
    });
}

fn press_message() {
    MESSAGES.with_borrow(|voice| match (voice, VIEW.get()) {
        (Some(voice), View::Playing { .. }) => voice.stop(),
        (Some(voice), View::Last(..)) => voice.replay(),
        _ => {}
    });
}

fn open_settings(window: HWND) {
    let settings = PROGRAM.with_borrow(|program| program.as_ref().map(|program| program.settings().clone()));
    match settings {
        Some(settings) => {
            preferences::open(window, &settings);
        }
        None => complain(window, words().settings_unreadable),
    }
}

/// Follows the settings just chosen.
///
/// # Errors
/// As [`Program::apply`].
fn apply(settings: Settings) -> Result<(), String> {
    PROGRAM.with_borrow_mut(|program| program.as_mut().map_or(Ok(()), |program| program.apply(settings)))
}

// The settings may have changed, or a version been looked for with a choice given up since.
fn settings_closed(window: HWND) {
    let chosen = PROGRAM.with_borrow(|program| {
        let program = program.as_ref()?;
        Some((program.address(), program.settings().clone()))
    });
    let Some((address, settings)) = chosen else { return };
    let (prereleases, language) = (settings.prereleases, settings.spoken());
    show_address(window, address);
    show_folder(window, settings.records);
    speak(window, language);
    if PRERELEASES.load(Ordering::Relaxed) != prereleases {
        look_for_updates(window, prereleases);
    }
}

// Asks GitHub once, away from the window. The thread ends with the answer.
fn look_for_updates(window: HWND, prereleases: bool) {
    PRERELEASES.store(prereleases, Ordering::Relaxed);
    *updates() = Update::Checking;
    show_updates(window);
    let address = window as usize;
    thread::spawn(move || {
        let found = update::check(prereleases);
        // The channel may have changed meanwhile: its own answer is on its way.
        if PRERELEASES.load(Ordering::Relaxed) == prereleases {
            *updates() = found;
            // SAFETY: a posted message carries no pointer; a closed window only makes it fail.
            unsafe { PostMessageW(address as HWND, UPDATED, 0, 0) };
        }
    });
}

fn show_updates(window: HWND) {
    let available = matches!(*updates(), Update::Available(_));
    let program = draw::area(WIDTH, 0, WIDTH, HEIGHT);
    // SAFETY: `window` is open.
    unsafe {
        let link = GetDlgItem(window, UPDATE_ID);
        EnableWindow(link, available.into());
        InvalidateRect(link, ptr::null(), 0);
        InvalidateRect(window, &program, 0);
    }
    preferences::refresh();
}

fn open() -> Option<HWND> {
    let class = wide("FlightDeckLink");
    // SAFETY: every string ends with a zero and outlives the calls, and `handle` matches the
    // signature Windows expects.
    unsafe {
        SetProcessDPIAware();
        // The names under the mouse, and the slider of the settings.
        InitCommonControlsEx(&INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_BAR_CLASSES,
        });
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
        darken_title(window);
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
        let style = WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW as u32;
        child("BUTTON", "", style | WS_DISABLED, MESSAGE_ID, draw::area(MARGIN, 168, WIDTH - 2 * MARGIN, 38));
        for (id, text, [x, y]) in BUTTONS {
            let button = child("BUTTON", text(words()), style, id, draw::area(x, y, draw::ICON_SIDE, draw::ICON_SIDE));
            tips::add(button, text(words()));
        }
        let area = draw::area(MARGIN, draw::VERSION_Y, draw::ADDRESS_WIDTH, 17);
        child("BUTTON", "", style | WS_DISABLED, UPDATE_ID, area);
        show_focus(window, false);
        ShowWindow(window, SW_SHOW);
        Some(window)
    }
}

// Whether the button the keyboard is on stands out. Windows shows it by itself at the first press of Tab.
fn show_focus(window: HWND, is_shown: bool) {
    let action = if is_shown { UIS_CLEAR } else { UIS_SET };
    // SAFETY: `window` is open, and the message carries no pointer.
    unsafe { SendMessageW(window, WM_CHANGEUISTATE, (action | UISF_HIDEFOCUS << 16) as WPARAM, 0) };
}

// Before Windows 11, the title bar keeps its usual colour.
fn darken_title(window: HWND) {
    // SAFETY: `window` is open, and the colour is as long as said.
    unsafe { DwmSetWindowAttribute(window, DWMWA_CAPTION_COLOR as u32, (&raw const draw::TITLE_BAR).cast(), 4) };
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
        UPDATED => {
            show_updates(window);
            0
        }
        VOICE => {
            let view = MESSAGES.with_borrow(|voice| voice.as_ref().map(|voice| voice.view()));
            show_message(window, view.unwrap_or_default());
            0
        }
        WM_TIMER => {
            // SAFETY: `window` is open.
            unsafe { InvalidateRect(GetDlgItem(window, MESSAGE_ID), ptr::null(), 0) };
            0
        }
        WM_PAINT => {
            // Held while drawing, which only this thread does and which sends no message back.
            let shown = screen();
            ADDRESS.with_borrow(|address| {
                draw::paint(window, &shown.summary, &shown.columns, address, &updates(), PRERELEASES.load(Ordering::Relaxed));
            });
            0
        }
        WM_ERASEBKGND => {
            let mut area = draw::area(0, 0, 0, 0);
            // SAFETY: `area` is valid for the call.
            unsafe { GetClientRect(window, &mut area) };
            draw::background(wparam as HDC, &area);
            1
        }
        WM_DRAWITEM => {
            // SAFETY: Windows gives a valid description with this message.
            let item = unsafe { &*(lparam as *const DRAWITEMSTRUCT) };
            draw_button(item);
            1
        }
        // The low half is the button, the high half zero for a click.
        WM_COMMAND => {
            match wparam as i32 {
                SETTINGS_ID => open_settings(window),
                FOLDER_ID => {
                    if let Ok(folder) = PROGRAM.with_borrow(|program| program::folder(program.as_ref().map(Program::settings))) {
                        // Explorer missing or refused: the button does nothing, the record goes on.
                        let _ = Command::new("explorer").arg(folder).spawn();
                    }
                }
                DETAILS_ID => toggle_details(window),
                MESSAGE_ID => press_message(),
                UPDATE_ID => {
                    // Opens the browser.
                    let _ = Command::new("explorer").arg(update::PAGE).spawn();
                }
                _ => {}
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

fn draw_button(item: &DRAWITEMSTRUCT) {
    match item.CtlID as i32 {
        UPDATE_ID => match &*updates() {
            Update::Available(version) => draw::link(item, &(words().newer)(&format!("v{version}"))),
            _ => draw::link(item, &format!("v{VERSION}")),
        },
        MESSAGE_ID => draw::message(item, VIEW.get(), words()),
        SETTINGS_ID => draw::quiet_button(item, draw::fonts().icons, draw::SETTINGS),
        FOLDER_ID => draw::quiet_button(item, draw::fonts().icons, draw::FOLDER),
        DETAILS_ID => {
            let icon = if DETAILS.load(Ordering::Relaxed) { draw::CLOSE } else { draw::OPEN };
            draw::quiet_button(item, draw::fonts().small_icons, icon);
        }
        _ => {}
    }
}

// Only asks for a drawing: Windows skips it while the window is minimized or hidden.
fn refresh(window: HWND) {
    let flight = draw::area(0, 0, WIDTH, draw::FLIGHT_HEIGHT);
    let details = draw::area(0, HEIGHT, DETAILED.0, DETAILED.1 - HEIGHT);
    // SAFETY: `window` is open.
    unsafe {
        InvalidateRect(window, &flight, 0);
        if DETAILS.load(Ordering::Relaxed) {
            InvalidateRect(window, &details, 0);
        }
    }
}

// The details come with the next reading, a second later at most.
fn toggle_details(window: HWND) {
    let shown = !DETAILS.fetch_xor(true, Ordering::Relaxed);
    let (width, height) = if shown { outer(DETAILED.0, DETAILED.1) } else { outer(WIDTH, HEIGHT) };
    // SAFETY: `window` is open.
    unsafe {
        SetWindowPos(window, ptr::null_mut(), 0, 0, width, height, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
        // After the new size: Windows may keep the pixels from before it.
        InvalidateRect(GetDlgItem(window, DETAILS_ID), ptr::null(), 0);
    }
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

fn complain(owner: HWND, text: &str) {
    // SAFETY: both strings end with a zero and outlive the call.
    unsafe { MessageBoxW(owner, wide(text).as_ptr(), wide(TITLE).as_ptr(), MB_ICONERROR) };
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

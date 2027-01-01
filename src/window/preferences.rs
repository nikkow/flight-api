//! The window of the settings. Nothing changes before they are saved.

mod messages;

use std::cell::RefCell;
use std::ptr;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, DC_BRUSH, EndPaint, GetMonitorInfoW, GetStockObject, HDC, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow, PAINTSTRUCT,
    RDW_ALLCHILDREN, RDW_ERASE, RDW_INVALIDATE, RedrawWindow, SetBkColor, SetDCBrushColor, SetTextColor, SetViewportOrgEx,
};
use windows_sys::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::{DRAWITEMSTRUCT, EM_SETLIMITTEXT, MEASUREITEMSTRUCT, NM_CUSTOMDRAW, NMCUSTOMDRAW, NMHDR, ODT_MENU, TRACKBAR_CLASSW};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, GetFocus, SetFocus};
use windows_sys::Win32::UI::Shell::{BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS, BROWSEINFOW, SHBrowseForFolderW, SHGetPathFromIDListEx};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AdjustWindowRectEx, BS_OWNERDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow, EN_CHANGE, ES_NUMBER, GetClientRect, GetDlgItem, GetWindowRect,
    GetWindowTextW, IDC_ARROW, IDCANCEL, IDOK, IsDialogMessageW, KillTimer, LoadCursorW, LoadIconW, MSG, RegisterClassW, SW_HIDE, SW_SHOW, SendMessageW,
    SetTimer, SetWindowTextW, ShowWindow, WM_CLOSE, WM_COMMAND, WM_CTLCOLOREDIT, WM_CTLCOLORSTATIC, WM_DEVICECHANGE, WM_DRAWITEM, WM_ERASEBKGND, WM_HSCROLL,
    WM_MEASUREITEM, WM_NOTIFY, WM_PAINT, WM_SETFONT, WM_TIMER, WNDCLASSW, WS_CAPTION, WS_CHILD, WS_CLIPCHILDREN, WS_POPUP, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
};

use super::draw::{self, AMBER, DIM, FAINT, IVORY, LINE, MARGIN, NIGHT, PANEL, fonts};
use super::{Text, copy, darken_title, picker, program, wide, words};
use crate::language::Language;
use crate::settings::{self, PACES, Settings};
use crate::update::{Update, VERSION};

const WIDTH: i32 = 800;
const HEIGHT: i32 = TOP + 448;
/// The names of the two parts are above. The places below start from here.
const TOP: i32 = 44;
const COLUMN: i32 = 352;
/// Where the right column starts.
const RIGHT: i32 = WIDTH - MARGIN - COLUMN;
const STYLE: u32 = WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;

const TOKEN_Y: i32 = 94;
const PORT_Y: i32 = 224;
const WARNING_Y: i32 = 302;
const FOLDER_Y: i32 = 76;
const FOLDER_WIDTH: i32 = 244;
const VERSION_Y: i32 = 280;
const LANGUAGE_Y: i32 = 338;
const BOTTOM_Y: i32 = 400;

// 1 and 2 are what Windows makes of the Enter and Escape keys.
const ASK_ID: i32 = 20;
const REVEAL_ID: i32 = 21;
const RENEW_ID: i32 = 22;
const COPY_ID: i32 = 23;
const KEEP_ID: i32 = 24;
const REPLACE_ID: i32 = 25;
const PORT_ID: i32 = 26;
const RECORDS_ID: i32 = 27;
const BROWSE_ID: i32 = 28;
const LOOK_ID: i32 = 29;
const PRERELEASES_ID: i32 = 30;
const CHECK_ID: i32 = 31;
const CANCEL_ID: i32 = 32;
const SAVE_ID: i32 = 33;
/// The first of as many as [`PACES`].
const PACE_ID: i32 = 40;
const PACE_WIDTH: i32 = 48;
/// The first of as many as [`Language::ALL`].
const LANGUAGE_ID: i32 = 50;
const LANGUAGE_WIDTH: i32 = 80;

const GENERAL_ID: i32 = 60;
const MESSAGES_ID: i32 = 61;
/// The names of the two parts.
const TABS: [(i32, Text, [i32; 4]); 2] = [
    (GENERAL_ID, |words| words.general, [MARGIN, 12 - TOP, 84, 31]),
    (MESSAGES_ID, |words| words.messages, [MARGIN + 92, 12 - TOP, 100, 31]),
];

/// Every button of the first part in the order of the Tab key, the port aside: its words, read aloud too, and its place.
const BUTTONS: [(i32, Text, [i32; 4]); 13] = [
    (ASK_ID, |words| words.ask_token, [MARGIN, 48, COLUMN, 18]),
    (REVEAL_ID, |words| words.reveal, [MARGIN + 288, TOKEN_Y, 30, 30]),
    (RENEW_ID, |words| words.renew, [MARGIN + 322, TOKEN_Y, 30, 30]),
    (COPY_ID, |words| words.copy, [MARGIN, 132, 130, 30]),
    (KEEP_ID, |words| words.keep, [MARGIN + 140, 206, 100, 30]),
    (REPLACE_ID, |words| words.replace, [MARGIN + 248, 206, 104, 30]),
    (RECORDS_ID, |words| words.record, [RIGHT, 48, COLUMN, 18]),
    (BROWSE_ID, |words| words.browse, [RIGHT + COLUMN - 100, FOLDER_Y, 100, 30]),
    (LOOK_ID, |words| words.look, [RIGHT, 168, COLUMN, 18]),
    (PRERELEASES_ID, |words| words.prereleases, [RIGHT, 196, COLUMN, 18]),
    (CHECK_ID, |words| words.check, [RIGHT + COLUMN - 110, VERSION_Y, 110, 30]),
    (CANCEL_ID, |words| words.cancel, [WIDTH - MARGIN - 212, BOTTOM_Y, 100, 30]),
    (SAVE_ID, |words| words.save, [WIDTH - MARGIN - 104, BOTTOM_Y, 104, 30]),
];
const COPIED_TIMER: usize = 1;
const COPIED_MS: u32 = 2_000;

/// The choices being made.
struct Draft {
    window: HWND,
    owner: HWND,
    kept: Settings,
    new: Settings,
    port: String,
    is_revealed: bool,
    is_renewing: bool,
    was_copied: bool,
    problem: String,
    /// Whether the part about the messages is shown, in place of the rest.
    is_on_messages: bool,
    /// Whether the output chosen for the messages is missing.
    is_unplugged: bool,
}

thread_local! {
    // Never borrowed during a call to Windows that may call `handle` back.
    static DRAFT: RefCell<Option<Draft>> = const { RefCell::new(None) };
}

fn with<T>(act: impl FnOnce(&mut Draft) -> T) -> Option<T> {
    DRAFT.with_borrow_mut(|draft| draft.as_mut().map(act))
}

/// Gives the window the keys meant for it. Returns whether `message` was.
pub fn takes(message: &MSG) -> bool {
    // SAFETY: `message` came from Windows and the window is open.
    with(|draft| draft.window).is_some_and(|window| unsafe { IsDialogMessageW(window, message) != 0 })
}

/// Opens the window over `owner`, which waits for it to close.
pub fn open(owner: HWND, settings: &Settings) -> Option<HWND> {
    let class = wide("FlightDeckLinkSettings");
    // SAFETY: every string ends with a zero and outlives the calls, and `handle` matches the
    // signature Windows expects.
    unsafe {
        let instance = GetModuleHandleW(ptr::null());
        let mut definition: WNDCLASSW = std::mem::zeroed();
        definition.lpfnWndProc = Some(handle);
        definition.hInstance = instance;
        definition.hIcon = LoadIconW(instance, super::ICON_ID as _);
        definition.hCursor = LoadCursorW(ptr::null_mut(), IDC_ARROW);
        definition.lpszClassName = class.as_ptr();
        // Refused the second time: the class is still there.
        RegisterClassW(&definition);
        let place = place(owner);
        let create = |class: &str, text: &str, style: u32, id: i32, area: RECT, parent: HWND| {
            CreateWindowExW(
                0,
                wide(class).as_ptr(),
                wide(text).as_ptr(),
                style,
                area.left,
                area.top,
                area.right - area.left,
                area.bottom - area.top,
                parent,
                id as usize as _,
                instance,
                ptr::null(),
            )
        };
        let window = create("FlightDeckLinkSettings", words().settings, STYLE, 0, place, owner);
        if window.is_null() {
            return None;
        }
        darken_title(window);
        let button = |id: i32, text: &str, [x, y, width, height]: [i32; 4]| {
            let style = WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW as u32;
            create("BUTTON", text, style, id, draw::area(x, TOP + y, width, height), window);
        };
        for (id, text, place) in TABS.into_iter().chain(messages::BUTTONS) {
            button(id, text(words()), place);
        }
        messages::prepare();
        let [x, y, width, height] = messages::VOLUME_AREA;
        let slider = CreateWindowExW(
            0,
            TRACKBAR_CLASSW,
            wide(words().volume).as_ptr(),
            WS_CHILD | WS_TABSTOP | messages::VOLUME_STYLE,
            draw::scaled(x),
            draw::scaled(TOP + y),
            draw::scaled(width),
            draw::scaled(height),
            window,
            messages::VOLUME_ID as usize as _,
            instance,
            ptr::null(),
        );
        messages::set_volume(slider, settings.volume);
        for (id, text, place) in BUTTONS {
            if id == CANCEL_ID {
                for (index, language) in Language::ALL.into_iter().enumerate() {
                    let x = RIGHT + COLUMN - LANGUAGE_WIDTH * (Language::ALL.len() - index) as i32 + 2;
                    button(LANGUAGE_ID + index as i32, language.name(), [x, LANGUAGE_Y, LANGUAGE_WIDTH - 2, 28]);
                }
            }
            button(id, text(words()), place);
            if id == REPLACE_ID {
                let area = draw::area(MARGIN + COLUMN - 80, TOP + PORT_Y + 5, 70, 20);
                let port = create("EDIT", "", WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_NUMBER as u32, PORT_ID, area, window);
                SendMessageW(port, WM_SETFONT, fonts().text, 0);
                SendMessageW(port, EM_SETLIMITTEXT, 5, 0);
                for (index, pace) in PACES.into_iter().enumerate() {
                    let x = MARGIN + COLUMN - PACE_WIDTH * (PACES.len() - index) as i32 + 2;
                    button(PACE_ID + index as i32, &format!("{pace} s"), [x, PORT_Y + 38, PACE_WIDTH - 2, 28]);
                }
            }
        }
        let port = settings.port.to_string();
        SetWindowTextW(GetDlgItem(window, PORT_ID), wide(&port).as_ptr());
        DRAFT.set(Some(Draft {
            window,
            owner,
            kept: settings.clone(),
            new: settings.clone(),
            port,
            is_revealed: false,
            is_renewing: false,
            was_copied: false,
            problem: String::new(),
            is_on_messages: false,
            is_unplugged: messages::is_unplugged(settings),
        }));
        arrange(window);
        EnableWindow(owner, 0);
        super::show_focus(window, false);
        ShowWindow(window, SW_SHOW);
        Some(window)
    }
}

// Over the owner, but whole on its screen.
fn place(owner: HWND) -> RECT {
    let mut area = draw::area(0, 0, WIDTH, HEIGHT);
    let mut over = draw::area(0, 0, 0, 0);
    // SAFETY: every structure is valid for the calls, and `owner` is open.
    let screen = unsafe {
        AdjustWindowRectEx(&mut area, STYLE, 0, 0);
        GetWindowRect(owner, &mut over);
        let mut monitor: MONITORINFO = std::mem::zeroed();
        monitor.cbSize = size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(MonitorFromWindow(owner, MONITOR_DEFAULTTONEAREST), &mut monitor);
        monitor.rcWork
    };
    let (width, height) = (area.right - area.left, area.bottom - area.top);
    let left = (over.left + draw::scaled(24)).min(screen.right - width).max(screen.left);
    let top = (over.top + draw::scaled(24)).min(screen.bottom - height).max(screen.top);
    RECT {
        left,
        top,
        right: left + width,
        bottom: top + height,
    }
}

/// Shows what is now known about newer versions.
pub fn refresh() {
    if let Some(window) = with(|draft| draft.window) {
        arrange(window);
    }
}

fn buttons() -> impl Iterator<Item = i32> {
    let paces = (0..PACES.len() as i32).map(|index| PACE_ID + index);
    let languages = (0..Language::ALL.len() as i32).map(|index| LANGUAGE_ID + index);
    let named = TABS.into_iter().chain(messages::BUTTONS).chain(BUTTONS);
    named.map(|(id, ..)| id).chain(paces).chain(languages)
}

// Shows, hides and enables what the choices made so far call for, then draws all of it again.
fn arrange(window: HWND) {
    let Some((asks, renewing, records)) = with(|draft| (draft.new.asks_token, draft.is_renewing, draft.new.records)) else {
        return;
    };
    let is_checking = matches!(*super::updates(), Update::Checking);
    let Some(is_on_messages) = with(|draft| draft.is_on_messages) else { return };
    for id in buttons().chain([PORT_ID, messages::VOLUME_ID]) {
        let is_shown = match id {
            GENERAL_ID | MESSAGES_ID | CANCEL_ID | SAVE_ID => true,
            messages::TAKE_ID..=messages::VOLUME_ID => is_on_messages,
            _ if is_on_messages => false,
            KEEP_ID | REPLACE_ID => renewing,
            COPY_ID | PORT_ID | PACE_ID..LANGUAGE_ID => !renewing,
            _ => true,
        };
        let is_enabled = match id {
            ASK_ID => !renewing,
            REVEAL_ID | COPY_ID => asks,
            RENEW_ID => asks && !renewing,
            BROWSE_ID => records,
            CHECK_ID => !is_checking,
            messages::TAKE_ID..=messages::VOLUME_ID => with(|draft| messages::is_enabled(id, draft)).unwrap_or(false),
            _ => true,
        };
        // SAFETY: `window` is open.
        unsafe {
            let control = GetDlgItem(window, id);
            EnableWindow(control, is_enabled.into());
            ShowWindow(control, if is_shown { SW_SHOW } else { SW_HIDE });
        }
    }
    // SAFETY: `window` is open.
    unsafe { RedrawWindow(window, ptr::null(), ptr::null_mut(), RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN) };
}

unsafe extern "system" fn handle(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_PAINT => {
            paint(window);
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
            if item.CtlType == ODT_MENU {
                // SAFETY: as above, and the only menus are those of the picker.
                unsafe { picker::draw(item) };
            } else {
                draw_button(item);
            }
            1
        }
        WM_MEASUREITEM => {
            // SAFETY: Windows gives a valid description with this message, sent for the menus of the picker.
            unsafe {
                let item = &mut *(lparam as *mut MEASUREITEMSTRUCT);
                if item.CtlType == ODT_MENU {
                    picker::measure(item);
                }
            }
            1
        }
        WM_NOTIFY => {
            // SAFETY: Windows gives a valid description with this message, longer for the drawing of the slider.
            unsafe {
                let about = &*(lparam as *const NMHDR);
                if about.idFrom == messages::VOLUME_ID as usize && about.code == NM_CUSTOMDRAW {
                    messages::draw_volume(&*(lparam as *const NMCUSTOMDRAW))
                } else {
                    0
                }
            }
        }
        WM_HSCROLL => {
            messages::volume_changed(lparam as HWND);
            0
        }
        // Something was plugged in or out.
        WM_DEVICECHANGE => {
            let is_new = with(|draft| {
                let is_unplugged = messages::is_unplugged(&draft.new);
                std::mem::replace(&mut draft.is_unplugged, is_unplugged) != is_unplugged
            });
            if is_new == Some(true) {
                arrange(window);
            }
            1
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => {
            let dc = wparam as HDC;
            let back = if message == WM_CTLCOLOREDIT { PANEL } else { NIGHT };
            // SAFETY: `dc` is the one the port or the slider is about to be drawn with; the brush belongs to Windows.
            unsafe {
                SetTextColor(dc, IVORY);
                SetBkColor(dc, back);
                SetDCBrushColor(dc, back);
                GetStockObject(DC_BRUSH) as LRESULT
            }
        }
        // The low half is the control, the high half what happened to it: zero for a click.
        WM_COMMAND => {
            let (id, event) = ((wparam & 0xFFFF) as i32, (wparam >> 16 & 0xFFFF) as u32);
            match id {
                PORT_ID if event == EN_CHANGE => port_changed(window),
                PORT_ID => {}
                IDOK => press(window, focused(window)),
                _ => press(window, id),
            }
            0
        }
        WM_TIMER => {
            say_copied(window, false);
            0
        }
        WM_CLOSE => {
            close();
            0
        }
        // SAFETY: the arguments are those Windows gave.
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}

// What the Enter key presses: the button chosen with the keyboard, or the one that saves.
fn focused(window: HWND) -> i32 {
    // SAFETY: `window` is open.
    let focus = unsafe { GetFocus() };
    buttons()
        // SAFETY: `window` is open.
        .find(|&id| !focus.is_null() && unsafe { GetDlgItem(window, id) } == focus)
        .unwrap_or(SAVE_ID)
}

fn press(window: HWND, id: i32) {
    match id {
        COPY_ID => {
            if let Some(token) = with(|draft| draft.new.token.clone()) {
                copy(window, &token);
                say_copied(window, true);
            }
            return;
        }
        BROWSE_ID => {
            if let Some(folder) = browse(window) {
                with(|draft| draft.new.folder = Some(folder));
            }
        }
        CHECK_ID => {
            if let Some((owner, prereleases)) = with(|draft| (draft.owner, draft.new.prereleases)) {
                super::look_for_updates(owner, prereleases);
            }
        }
        messages::CHIME_ID => messages::pick_chime(window),
        messages::OUTPUT_ID => messages::pick_output(window),
        messages::HEAR_ID => {
            if let Some(choices) = with(|draft| draft.new.voice()) {
                super::try_chime(choices);
            }
            return;
        }
        IDCANCEL | CANCEL_ID => return close(),
        SAVE_ID => return save(window),
        _ => choose(id),
    }
    arrange(window);
    let next = match id {
        RENEW_ID => KEEP_ID,
        KEEP_ID | REPLACE_ID => RENEW_ID,
        _ => return,
    };
    // The button pressed is hidden now, and would keep the keyboard.
    // SAFETY: `window` is open.
    unsafe { SetFocus(GetDlgItem(window, next)) };
}

fn choose(id: i32) {
    with(|draft| {
        let Draft { new, .. } = draft;
        match id {
            ASK_ID => new.asks_token = !new.asks_token,
            RECORDS_ID => new.records = !new.records,
            LOOK_ID => new.looks_for_updates = !new.looks_for_updates,
            PRERELEASES_ID => new.prereleases = !new.prereleases,
            REVEAL_ID => draft.is_revealed = !draft.is_revealed,
            RENEW_ID => draft.is_renewing = true,
            KEEP_ID => draft.is_renewing = false,
            REPLACE_ID => {
                draft.is_renewing = false;
                match settings::new_token() {
                    Ok(token) => new.token = token,
                    Err(error) => draft.problem = (words().no_new_token)(&error.to_string()),
                }
            }
            GENERAL_ID | MESSAGES_ID => draft.is_on_messages = id == MESSAGES_ID,
            messages::TAKE_ID => new.takes_messages = !new.takes_messages,
            LANGUAGE_ID..GENERAL_ID => {
                if let Some(&language) = Language::ALL.get((id - LANGUAGE_ID) as usize) {
                    new.language = Some(language);
                }
            }
            PACE_ID..LANGUAGE_ID => {
                if let Some(&pace) = PACES.get((id - PACE_ID) as usize) {
                    new.every_s = pace;
                }
            }
            _ => {}
        }
    });
}

fn port_changed(window: HWND) {
    let mut text = [0; 8];
    // SAFETY: `text` is as long as said, and `window` is open.
    let length = unsafe { GetWindowTextW(GetDlgItem(window, PORT_ID), text.as_mut_ptr(), text.len() as i32) };
    with(|draft| {
        draft.port = String::from_utf16_lossy(&text[..length as usize]);
        draft.problem.clear();
    });
    let below = draw::area(0, TOP + WARNING_Y, WIDTH, HEIGHT - TOP - WARNING_Y);
    // SAFETY: `window` is open.
    unsafe { RedrawWindow(window, &below, ptr::null_mut(), RDW_INVALIDATE | RDW_ERASE) };
}

fn port(text: &str) -> Option<u16> {
    text.parse().ok().filter(|&port| port > 0)
}

fn save(window: HWND) {
    let Some((new, port)) = with(|draft| (draft.new.clone(), port(&draft.port))) else {
        return;
    };
    let saved = match port {
        Some(port) => super::apply(Settings { port, ..new }),
        None => Err(words().port_range.to_owned()),
    };
    match saved {
        Ok(()) => close(),
        Err(problem) => {
            with(|draft| draft.problem = problem);
            arrange(window);
        }
    }
}

fn close() {
    let Some(Draft { window, owner, .. }) = DRAFT.take() else { return };
    // SAFETY: both are open. The owner first: otherwise Windows brings another program forward.
    unsafe {
        EnableWindow(owner, 1);
        DestroyWindow(window);
    }
    super::settings_closed(owner);
}

fn say_copied(window: HWND, copied: bool) {
    with(|draft| draft.was_copied = copied);
    // SAFETY: `window` is open.
    unsafe {
        if copied {
            SetTimer(window, COPIED_TIMER, COPIED_MS, None);
        } else {
            KillTimer(window, COPIED_TIMER);
        }
        RedrawWindow(GetDlgItem(window, COPY_ID), ptr::null(), ptr::null_mut(), RDW_INVALIDATE);
    }
}

// Windows' own choice of a folder. `None` when it is given up, or not a real folder.
fn browse(window: HWND) -> Option<String> {
    let title = wide(words().browse_title);
    let mut path = [0; 1024];
    // SAFETY: the strings end with a zero and outlive the calls, `path` is as long as said, and what
    // Windows gives is released.
    let found = unsafe {
        CoInitializeEx(ptr::null(), COINIT_APARTMENTTHREADED as u32);
        let mut question: BROWSEINFOW = std::mem::zeroed();
        question.hwndOwner = window;
        question.lpszTitle = title.as_ptr();
        question.ulFlags = BIF_NEWDIALOGSTYLE | BIF_RETURNONLYFSDIRS;
        let chosen = SHBrowseForFolderW(&question);
        if chosen.is_null() {
            return None;
        }
        let found = SHGetPathFromIDListEx(chosen, path.as_mut_ptr(), path.len() as u32, 0);
        CoTaskMemFree(chosen.cast());
        found
    };
    let length = path.iter().position(|&unit| unit == 0)?;
    String::from_utf16(&path[..length]).ok().filter(|path| found != 0 && !path.is_empty())
}

fn draw_button(item: &DRAWITEMSTRUCT) {
    let id = item.CtlID as i32;
    with(|draft| {
        let new = &draft.new;
        let text = BUTTONS.into_iter().find(|(button, ..)| *button == id).map_or("", |(_, text, _)| text(words()));
        match id {
            ASK_ID => draw::check(item, new.asks_token, text),
            RECORDS_ID => draw::check(item, new.records, text),
            LOOK_ID => draw::check(item, new.looks_for_updates, text),
            PRERELEASES_ID => draw::check(item, new.prereleases, text),
            REVEAL_ID => draw::icon_button(item, if draft.is_revealed { draw::HIDE } else { draw::SHOW }),
            RENEW_ID => draw::icon_button(item, draw::RENEW),
            COPY_ID if draft.was_copied => draw::button(item, words().copied),
            REPLACE_ID | SAVE_ID => draw::main_button(item, text),
            GENERAL_ID => draw::tab(item, words().general, !draft.is_on_messages),
            MESSAGES_ID => draw::tab(item, words().messages, draft.is_on_messages),
            messages::TAKE_ID..=messages::VOLUME_ID => messages::draw_button(item, draft),
            LANGUAGE_ID.. => {
                let language = Language::ALL[(id - LANGUAGE_ID) as usize];
                draw::choice(item, language.name(), language == new.spoken());
            }
            PACE_ID.. => {
                let pace = PACES[(id - PACE_ID) as usize];
                draw::choice(item, &format!("{pace} s"), pace == new.every_s);
            }
            _ => draw::button(item, text),
        }
    });
}

// The first characters are enough to tell one token from another.
fn masked(token: &str) -> String {
    let shown: String = token.chars().take(3).collect();
    shown + &"•".repeat(token.chars().count().saturating_sub(3))
}

fn version(update: &Update) -> String {
    let words = words();
    match update {
        Update::Unasked => format!("{} {VERSION}", words.version),
        Update::Checking => words.checking.to_owned(),
        Update::Current => (words.current)(VERSION),
        Update::Available(version) => (words.available)(version),
        Update::Unknown => words.unknown.to_owned(),
    }
}

fn paint(window: HWND) {
    // SAFETY: called while Windows asks `window` to paint; `paint` is valid for both calls. Drawing
    // sends no message back.
    unsafe {
        let mut paint: PAINTSTRUCT = std::mem::zeroed();
        let dc = BeginPaint(window, &mut paint);
        SetViewportOrgEx(dc, 0, draw::scaled(TOP), ptr::null_mut());
        with(|draft| {
            draw::fill(dc, draw::area(MARGIN, -1, WIDTH - 2 * MARGIN, 1), LINE);
            if draft.is_on_messages {
                messages::paint(dc, &draft.new);
            } else {
                general(dc, draft);
            }
            draw::fill(dc, draw::area(MARGIN, BOTTOM_Y - 14, WIDTH - 2 * MARGIN, 1), LINE);
            draw::row(dc, fonts().text, AMBER, draw::area(MARGIN, BOTTOM_Y + 6, 510, 20), &draft.problem, false);
        });
        EndPaint(window, &paint);
    }
}

unsafe fn general(dc: HDC, draft: &Draft) {
    // SAFETY: `dc` is valid while painting.
    unsafe {
        access(dc, draft);
        if draft.is_renewing {
            draw::warning(dc, MARGIN, 134, COLUMN, &words().renew_warning);
        } else {
            network(dc, draft);
        }
        records(dc, &draft.new);
        versions(dc, &draft.new);
        draw::fill(dc, draw::area(RIGHT, LANGUAGE_Y - 14, COLUMN, 1), LINE);
        heading(dc, RIGHT, LANGUAGE_Y + 4, words().language);
    }
}

unsafe fn heading(dc: HDC, x: i32, y: i32, text: &str) {
    // SAFETY: `dc` is valid while painting.
    unsafe { draw::row(dc, fonts().text, AMBER, draw::area(x, y, COLUMN, 20), text, false) };
}

unsafe fn access(dc: HDC, draft: &Draft) {
    let Draft { kept, new, .. } = draft;
    // SAFETY: `dc` is valid while painting.
    unsafe {
        heading(dc, MARGIN, 18, words().access);
        draw::row(
            dc,
            fonts().small,
            DIM,
            draw::area(MARGIN + 26, 68, COLUMN - 26, 17),
            words().ask_token_advice,
            false,
        );
        draw::fill(dc, draw::area(MARGIN, TOKEN_Y, 284, 30), PANEL);
        let token = if draft.is_revealed { new.token.clone() } else { masked(&new.token) };
        let color = if new.asks_token { IVORY } else { FAINT };
        draw::row_on(dc, PANEL, fonts().code, color, draw::area(MARGIN + 10, TOKEN_Y + 7, 264, 18), &token, false);
        if new.token != kept.token && !draft.is_renewing {
            draw::row(dc, fonts().small, AMBER, draw::area(MARGIN + 142, 139, 210, 17), words().unsaved_token, false);
        }
    }
}

unsafe fn network(dc: HDC, draft: &Draft) {
    // SAFETY: `dc` is valid while painting.
    unsafe {
        draw::fill(dc, draw::area(MARGIN, 178, COLUMN, 1), LINE);
        heading(dc, MARGIN, 194, words().network);
        draw::row(dc, fonts().text, DIM, draw::area(MARGIN, PORT_Y + 4, 160, 20), words().port, false);
        draw::fill(dc, draw::area(MARGIN + COLUMN - 90, PORT_Y, 90, 28), PANEL);
        draw::row(dc, fonts().text, DIM, draw::area(MARGIN, PORT_Y + 42, 130, 20), words().pace, false);
        if port(&draft.port).is_some_and(|port| port != draft.kept.port) {
            draw::warning(dc, MARGIN, WARNING_Y, COLUMN, &words().port_warning);
        }
    }
}

unsafe fn records(dc: HDC, new: &Settings) {
    let folder = program::folder(Some(new)).map_or(String::new(), |folder| folder.to_string_lossy().into_owned());
    // SAFETY: `dc` is valid while painting.
    unsafe { heading(dc, RIGHT, 18, words().records) };
    draw::fill(dc, draw::area(RIGHT, FOLDER_Y, FOLDER_WIDTH, 30), PANEL);
    let color = if new.records { IVORY } else { FAINT };
    draw::file_path(dc, color, draw::area(RIGHT + 10, FOLDER_Y, FOLDER_WIDTH - 20, 30), &folder);
    draw::fill(dc, draw::area(RIGHT, 122, COLUMN, 1), LINE);
}

unsafe fn versions(dc: HDC, new: &Settings) {
    // SAFETY: `dc` is valid while painting.
    unsafe {
        heading(dc, RIGHT, 138, words().updates);
        if new.prereleases {
            draw::warning(dc, RIGHT, 222, COLUMN, &words().prerelease_warning);
        }
        let area = draw::area(RIGHT, VERSION_Y + 6, COLUMN - 118, 20);
        draw::row(dc, fonts().text, DIM, area, &version(&super::updates()), false);
    }
}

#[cfg(test)]
pub mod tests {
    use super::super::tests::Camera;
    use super::*;
    use crate::voice::Output;
    use crate::voice::chime::Chime;

    #[test]
    fn hides_most_of_the_token() {
        assert_eq!(masked("a1b2c3"), "a1b•••");
        assert_eq!(masked("é"), "é");
    }

    // The pictures do not depend on what the machine has plugged in.
    fn walk_through_the_messages(window: HWND, camera: &Camera) {
        // SAFETY: `window` is open.
        let click = |id: i32| unsafe { SendMessageW(window, WM_COMMAND, id as usize, 0) };
        let plug = |is_unplugged: bool| {
            with(|draft| draft.is_unplugged = is_unplugged);
            arrange(window);
        };
        click(MESSAGES_ID);
        plug(false);
        camera.see(window, "messages-off");
        click(messages::TAKE_ID);
        with(|draft| {
            draft.new.output = Some(Output {
                id: "gone".to_owned(),
                name: "Casque (USB Audio)".to_owned(),
            });
        });
        // SAFETY: `window` is open.
        let slider = unsafe { GetDlgItem(window, messages::VOLUME_ID) };
        messages::set_volume(slider, 35);
        // SAFETY: as above.
        unsafe { SendMessageW(window, WM_HSCROLL, 0, slider as LPARAM) };
        plug(false);
        let (_, _, pixels) = camera.see(window, "messages");
        let grey = pixels.as_chunks::<4>().0.iter().filter(|pixel| pixel[..3] == [0xF0; 3]).count();
        assert_eq!(grey, 0);
        plug(true);
        camera.see(window, "messages-unplugged");
        picker::tests::answer(window, 4, camera, "messages-chimes");
        click(messages::CHIME_ID);
        picker::tests::answer(window, 0, camera, "messages-outputs");
        click(messages::OUTPUT_ID);
        let choices = with(|draft| draft.new.voice()).unwrap();
        assert_eq!(choices.chime, Chime::Melody);
        assert!(choices.output.is_some());
        assert_eq!((choices.is_on, choices.volume), (true, 35));
        click(GENERAL_ID);
        click(ASK_ID);
        click(MESSAGES_ID);
        camera.see(window, "messages-no-token");
        assert!(!with(|draft| draft.new.voice().is_on).unwrap());
        click(GENERAL_ID);
        click(ASK_ID);
    }

    /// Goes through the choices over `owner`, and gives them up.
    pub fn walk_through(owner: HWND, camera: &Camera) {
        let chosen = *super::super::LANGUAGE.lock().unwrap();
        let kept = Settings::new("a1b2c3d4e5f60718293a4b5c6d7e8f90".to_owned());
        let window = open(
            owner,
            &Settings {
                language: Some(chosen),
                folder: Some("C:\\Users\\Moi\\Documents\\Simulateur de vol\\Enregistrements".to_owned()),
                ..kept.clone()
            },
        )
        .expect("a window");
        // SAFETY: `window` is open; the text ends with a zero.
        let click = |id: i32| unsafe { SendMessageW(window, WM_COMMAND, id as usize, 0) };
        let type_port = |port: &str| unsafe { SetWindowTextW(GetDlgItem(window, PORT_ID), wide(port).as_ptr()) };
        let token = || with(|draft| draft.new.token.clone()).unwrap();

        // Windows' own grey shows wherever a control is not drawn.
        let (_, _, pixels) = camera.see(window, "settings");
        let grey = pixels.as_chunks::<4>().0.iter().filter(|pixel| pixel[..3] == [0xF0; 3]).count();
        assert_eq!(grey, 0);
        for id in [REVEAL_ID, PRERELEASES_ID] {
            click(id);
        }
        type_port("47900");
        camera.see(window, "settings-warnings");
        click(RENEW_ID);
        camera.see(window, "settings-new-token");
        click(KEEP_ID);
        assert_eq!(token(), kept.token);
        click(RENEW_ID);
        click(REPLACE_ID);
        assert_ne!(token(), kept.token);
        click(REVEAL_ID);
        walk_through_the_messages(window, camera);
        for id in [ASK_ID, RECORDS_ID, PACE_ID + 2, LANGUAGE_ID + 2] {
            click(id);
        }
        type_port("0");
        click(SAVE_ID);
        assert!(with(|draft| draft.problem.contains("65535")).unwrap());
        camera.see(window, "settings-problem");
        let new = with(|draft| draft.new.clone()).unwrap();
        assert_eq!((new.asks_token, new.records, new.every_s), (false, false, 5));
        assert_eq!(new.language, Some(Language::German));
        // Only a choice so far: the window keeps its language.
        assert_eq!(*super::super::LANGUAGE.lock().unwrap(), chosen);
        click(CANCEL_ID);
        assert!(with(|_| ()).is_none());
    }
}

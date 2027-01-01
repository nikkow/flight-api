//! Draws the window with what Windows always has loaded: flat fills and text, no picture and no buffer.

use std::ptr;
use std::sync::OnceLock;

use windows_sys::Win32::Foundation::{COLORREF, HWND, RECT, SIZE};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, DC_BRUSH, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_PATH_ELLIPSIS, DT_SINGLELINE, DT_VCENTER, DrawTextW, ETO_CLIPPED,
    ETO_OPAQUE, EndPaint, ExtTextOutW, FillRect, GetStockObject, GetTextExtentPoint32W, HDC, HFONT, PAINTSTRUCT, SelectObject, SetBkColor, SetBkMode,
    SetDCBrushColor, SetTextAlign, SetTextColor, TA_LEFT, TA_RIGHT, TRANSPARENT,
};
use windows_sys::Win32::UI::Controls::{DRAWITEMSTRUCT, ODS_DISABLED, ODS_FOCUS, ODS_NOFOCUSRECT, ODS_SELECTED};
use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;

use super::{wide, words};
use crate::details::{LINES, Line};
use crate::summary::Summary;
use crate::update::{Update, VERSION};
use crate::voice::View;
use crate::words::Words;

pub const WIDTH: i32 = 380;
pub const HEIGHT: i32 = 266;
pub const MARGIN: i32 = 24;
/// The size with the details, under the rest.
pub const DETAILED: (i32, i32) = (2 * WIDTH, HEIGHT + LINES as i32 * LINE_HEIGHT + MARGIN);
const LINE_HEIGHT: i32 = 22;
const LABEL_WIDTH: i32 = 128;
/// Everything about the flight is above.
pub const FLIGHT_HEIGHT: i32 = 160;
/// The address, over the version. The buttons are at their right.
pub const ADDRESS_Y: i32 = 216;
pub const VERSION_Y: i32 = 234;
pub const ADDRESS_WIDTH: i32 = 264;
/// The side of a button that is only an icon.
pub const ICON_SIDE: i32 = 30;
/// Where the last icon of a line starts, for its drawing to end at the margin.
pub const ICON_X: i32 = WIDTH - MARGIN - ICON_SIDE + 7;

pub const NIGHT: COLORREF = rgb(0x0C, 0x26, 0x32);
pub const PANEL: COLORREF = rgb(0x16, 0x3B, 0x49);
pub const LINE: COLORREF = rgb(0x1D, 0x43, 0x50);
pub const IVORY: COLORREF = rgb(0xFB, 0xF3, 0xE3);
pub const DIM: COLORREF = rgb(0x8F, 0xA9, 0xB1);
pub const FAINT: COLORREF = rgb(0x5F, 0x7D, 0x87);
pub const AMBER: COLORREF = rgb(0xF2, 0xA5, 0x41);
/// Behind a warning.
pub const EMBER: COLORREF = rgb(0x3A, 0x2F, 0x1C);

/// The icons used, in the font of Windows' own.
const CHECK: &str = "\u{e73e}";
pub const SHOW: &str = "\u{e7b3}";
pub const HIDE: &str = "\u{ed1a}";
pub const RENEW: &str = "\u{e72c}";
pub const PLAY: &str = "\u{e768}";
pub const STOP: &str = "\u{e71a}";
pub const SPEAKER: &str = "\u{e767}";
pub const HEADSET: &str = "\u{e7f6}";
pub const DISC: &str = "\u{e91f}";
pub const SETTINGS: &str = "\u{e713}";
pub const FOLDER: &str = "\u{e8b7}";
pub const OPEN: &str = "\u{e70d}";
pub const CLOSE: &str = "\u{e70e}";

/// The colour of the title bar.
pub static TITLE_BAR: COLORREF = NIGHT;

const fn rgb(red: u8, green: u8, blue: u8) -> COLORREF {
    red as u32 | (green as u32) << 8 | (blue as u32) << 16
}

/// The fonts, which live as long as the program.
pub struct Fonts {
    pub title: usize,
    pub text: usize,
    pub small: usize,
    pub code: usize,
    pub icons: usize,
    pub small_icons: usize,
}

pub fn fonts() -> &'static Fonts {
    static FONTS: OnceLock<Fonts> = OnceLock::new();
    FONTS.get_or_init(|| Fonts {
        title: font(30, 300, "Segoe UI"),
        text: font(14, 400, "Segoe UI"),
        small: font(12, 400, "Segoe UI"),
        code: font(13, 400, "Consolas"),
        icons: font(15, 400, "Segoe MDL2 Assets"),
        small_icons: font(10, 400, "Segoe MDL2 Assets"),
    })
}

fn font(height: i32, weight: i32, face: &str) -> usize {
    // SAFETY: the name ends with a zero and outlives the call.
    unsafe { CreateFontW(-scaled(height), 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, 5, 0, wide(face).as_ptr()) as usize }
}

/// The real pixels of a size on this screen.
pub fn scaled(size: i32) -> i32 {
    // SAFETY: no precondition.
    size * unsafe { GetDpiForSystem() } as i32 / 96
}

/// The rectangle at `x`, `y`, in real pixels.
pub fn area(x: i32, y: i32, width: i32, height: i32) -> RECT {
    RECT {
        left: scaled(x),
        top: scaled(y),
        right: scaled(x + width),
        bottom: scaled(y + height),
    }
}

/// Answers `WM_PAINT`: Windows keeps to the part that must be drawn again.
pub fn paint(window: HWND, summary: &Summary, columns: &[Vec<Line>; 2], address: &Result<String, String>, updates: &Update, prereleases: bool) {
    // SAFETY: called while Windows asks `window` to paint; `paint` is valid for both calls.
    unsafe {
        let mut paint: PAINTSTRUCT = std::mem::zeroed();
        let dc = BeginPaint(window, &mut paint);
        let inner = WIDTH - 2 * MARGIN;
        let Fonts { title, text, .. } = *fonts();
        row(dc, text, AMBER, area(MARGIN, 18, inner / 2, 20), &summary.status, false);
        row(dc, text, DIM, area(MARGIN + inner / 2, 18, inner / 2, 20), &summary.flight_number, true);
        row(dc, title, IVORY, area(MARGIN, 42, inner, 42), &summary.title, false);
        row(dc, text, IVORY, area(MARGIN, 88, inner, 20), &summary.detail, false);
        let done = summary.done.map_or(0, |done| inner * i32::from(done.min(1_000)) / 1_000);
        fill(dc, area(MARGIN, 120, done, 3), AMBER);
        fill(dc, area(MARGIN + done, 120, inner - done, 3), if summary.done.is_some() { LINE } else { NIGHT });
        row(dc, text, DIM, area(MARGIN, 136, inner - ICON_SIDE, 20), &summary.aircraft, false);
        let (color, address) = match address {
            Ok(address) => (DIM, address),
            Err(problem) => (AMBER, problem),
        };
        row(dc, fonts().small, color, area(MARGIN, ADDRESS_Y, ADDRESS_WIDTH, 17), address, false);
        details(dc, columns);
        program(dc, updates, prereleases);
        EndPaint(window, &paint);
    }
}

/// Fills the background of the window.
pub fn background(dc: HDC, area: &RECT) {
    fill(dc, *area, NIGHT);
}

// Every place is drawn, even without a line: nothing stays from before.
unsafe fn details(dc: HDC, columns: &[Vec<Line>; 2]) {
    let font = fonts().text;
    for (column, x) in columns.iter().zip([MARGIN, WIDTH + MARGIN]) {
        for index in 0..LINES {
            let y = HEIGHT + index as i32 * LINE_HEIGHT;
            let whole = area(x, y, WIDTH - 2 * MARGIN, LINE_HEIGHT);
            // SAFETY: `dc` is valid while painting.
            unsafe {
                match column.get(index) {
                    Some(Line::Heading(text)) => row(dc, font, AMBER, whole, text, false),
                    Some(Line::Value(label, text)) => value(dc, x, y, label, text.as_deref()),
                    Some(Line::Space) | None => fill(dc, whole, NIGHT),
                }
            }
        }
    }
}

// Beside the flight, seen only with the details.
unsafe fn program(dc: HDC, updates: &Update, prereleases: bool) {
    let words = words();
    let state = match updates {
        Update::Unasked => words.unchecked,
        Update::Checking => words.checking,
        Update::Current => words.up_to_date,
        Update::Available(version) => &(words.available)(version),
        Update::Unknown => words.unknown,
    };
    let channel = if prereleases { words.prerelease_channel } else { words.stable_channel };
    // SAFETY: `dc` is valid while painting.
    unsafe {
        row(
            dc,
            fonts().text,
            AMBER,
            area(WIDTH + MARGIN, 18, WIDTH - 2 * MARGIN, LINE_HEIGHT),
            words.program,
            false,
        );
        for (index, (label, text)) in [(words.version, VERSION), (words.updates, state), (words.channel, channel)]
            .into_iter()
            .enumerate()
        {
            let y = 18 + (index as i32 + 1) * LINE_HEIGHT;
            value(dc, WIDTH + MARGIN, y, label, Some(text));
        }
    }
}

unsafe fn value(dc: HDC, x: i32, y: i32, label: &str, value: Option<&str>) {
    let (color, text) = value.map_or((FAINT, words().missing), |value| (IVORY, value));
    let font = fonts().text;
    // SAFETY: `dc` is valid while painting.
    unsafe {
        row(dc, font, DIM, area(x, y, LABEL_WIDTH, LINE_HEIGHT), label, false);
        let place = area(x + LABEL_WIDTH, y, WIDTH - 2 * MARGIN - LABEL_WIDTH, LINE_HEIGHT);
        row(dc, font, color, place, text, false);
    }
}

/// Draws a button that looks like a small line of text, lit when it leads somewhere.
pub fn link(item: &DRAWITEMSTRUCT, text: &str) {
    let color = match item.itemState {
        state if state & ODS_DISABLED != 0 => FAINT,
        _ if is_lit(item) => IVORY,
        _ => AMBER,
    };
    // SAFETY: `item` is the one Windows gave.
    unsafe { row(item.hDC, fonts().small, color, item.rcItem, text, false) };
}

/// Draws a button that is only an icon, quiet until it is pressed or chosen with the keyboard.
pub fn quiet_button(item: &DRAWITEMSTRUCT, font: usize, icon: &str) {
    fill(item.hDC, item.rcItem, NIGHT);
    centered(item.hDC, font, if is_lit(item) { IVORY } else { DIM }, item.rcItem, icon);
}

/// Draws a button: a flat fill, lighter while it is pressed or chosen with the keyboard.
pub fn button(item: &DRAWITEMSTRUCT, text: &str) {
    face(item, fonts().text, text, false);
}

/// Draws the button to press first.
pub fn main_button(item: &DRAWITEMSTRUCT, text: &str) {
    face(item, fonts().text, text, true);
}

// Pressed, or reached with the keyboard. What was clicked keeps its colour afterwards.
fn is_lit(item: &DRAWITEMSTRUCT) -> bool {
    let has = |state| item.itemState & state != 0;
    has(ODS_SELECTED) || has(ODS_FOCUS) && !has(ODS_NOFOCUSRECT)
}

/// Draws the name of a part of the settings, underlined when it is the one shown.
pub fn tab(item: &DRAWITEMSTRUCT, text: &str, is_shown: bool) {
    let is_lit = is_lit(item);
    let line = RECT {
        top: item.rcItem.bottom - scaled(3),
        ..item.rcItem
    };
    let above = RECT {
        bottom: line.top,
        ..item.rcItem
    };
    // SAFETY: `item` is the one Windows gave.
    unsafe { row(item.hDC, fonts().text, if is_shown || is_lit { IVORY } else { DIM }, above, text, false) };
    let under = RECT {
        right: line.left + width(item.hDC, text),
        ..line
    };
    fill(item.hDC, line, NIGHT);
    if is_shown {
        fill(item.hDC, under, AMBER);
    }
}

// In the font last used.
fn width(dc: HDC, text: &str) -> i32 {
    let text: Vec<u16> = text.encode_utf16().collect();
    let mut size = SIZE { cx: 0, cy: 0 };
    // SAFETY: `dc` is valid while painting, and the length given is the text's.
    unsafe { GetTextExtentPoint32W(dc, text.as_ptr(), text.len() as i32, &mut size) };
    size.cx
}

// What is left of a place once it has a thin edge.
fn within_edge(place: RECT) -> RECT {
    let edge = scaled(1);
    RECT {
        left: place.left + edge,
        top: place.top + edge,
        right: place.right - edge,
        bottom: place.bottom - edge,
    }
}

/// Draws a button that opens a list, with what is chosen in it.
pub fn picker(item: &DRAWITEMSTRUCT, icon: Option<&str>, text: &str, is_wrong: bool) {
    let has = |state| item.itemState & state != 0;
    let RECT { left, right, .. } = item.rcItem;
    let color = match is_wrong {
        _ if has(ODS_DISABLED) => FAINT,
        true => AMBER,
        false => IVORY,
    };
    let is_lit = is_lit(item);
    fill(item.hDC, item.rcItem, if is_wrong { AMBER } else { PANEL });
    let inside = if is_wrong { within_edge(item.rcItem) } else { item.rcItem };
    fill(item.hDC, inside, if is_lit { LINE } else { PANEL });
    let end = right - scaled(32);
    if let Some(icon) = icon {
        let place = RECT {
            right: left + scaled(36),
            ..item.rcItem
        };
        centered(item.hDC, fonts().icons, color, place, icon);
    }
    let place = RECT {
        left: left + scaled(if icon.is_some() { 38 } else { 12 }),
        right: end,
        ..item.rcItem
    };
    write_over(item.hDC, fonts().text, color, place, text, DT_END_ELLIPSIS);
    centered(item.hDC, fonts().small_icons, color, RECT { left: end, ..item.rcItem }, OPEN);
}

/// Draws a line of an open list.
pub fn listed(item: &DRAWITEMSTRUCT, text: &str, is_chosen: bool) {
    let is_lit = item.itemState & ODS_SELECTED != 0;
    fill(item.hDC, item.rcItem, if is_lit { LINE } else { PANEL });
    let place = RECT {
        left: item.rcItem.left + scaled(12),
        right: item.rcItem.right - scaled(12),
        ..item.rcItem
    };
    write_over(item.hDC, fonts().text, if is_chosen { AMBER } else { IVORY }, place, text, DT_END_ELLIPSIS);
}

/// What the window says of the messages.
pub fn told(view: View, words: &Words) -> &'static str {
    match view {
        View::Off => words.messages_off,
        View::Empty => words.no_message,
        View::Playing { .. } => words.message_playing,
        View::Last(..) => words.hear_again,
    }
}

/// Draws the last message, or that there is none. No place is filled twice: nothing flickers while it plays.
pub fn message(item: &DRAWITEMSTRUCT, view: View, words: &Words) {
    let dc = item.hDC;
    let RECT { left, top, right, bottom } = item.rcItem;
    let side = RECT {
        right: left + (bottom - top),
        ..item.rcItem
    };
    let text = told(view, words);
    let (icon, since, part) = match view {
        View::Off | View::Empty => {
            fill(dc, item.rcItem, LINE);
            let inside = within_edge(item.rcItem);
            fill(dc, inside, NIGHT);
            centered(dc, fonts().icons, LINE, side, PLAY);
            let place = RECT {
                left: side.right + scaled(14),
                ..inside
            };
            return write_over(dc, fonts().text, FAINT, place, text, DT_LEFT);
        }
        View::Playing { since, length } => {
            let elapsed = since.elapsed().min(length);
            let part = elapsed.as_secs_f32() / length.as_secs_f32().max(0.1);
            (STOP, format!("{}:{:02}", elapsed.as_secs() / 60, elapsed.as_secs() % 60), part)
        }
        View::Last(hour, minute) => (PLAY, (words.clock)(hour, minute), 0.0),
    };
    let is_lit = is_lit(item);
    fill(dc, side, if is_lit { IVORY } else { AMBER });
    centered(dc, fonts().icons, NIGHT, side, icon);
    let (text_top, text_bottom) = (top + scaled(9), bottom - scaled(9));
    let (start, middle) = (side.right + scaled(14), right - scaled(64));
    let line = bottom - scaled(3);
    let done = side.right + ((right - side.right) as f32 * part) as i32;
    for (left, top, right, bottom) in [
        (side.right, top, right, text_top),
        (side.right, text_top, start, text_bottom),
        (right - scaled(12), text_top, right, text_bottom),
        (side.right, text_bottom, right, line),
        (done, line, right, bottom),
    ] {
        fill(dc, RECT { left, top, right, bottom }, EMBER);
    }
    fill(
        dc,
        RECT {
            left: side.right,
            top: line,
            right: done,
            bottom,
        },
        AMBER,
    );
    let place = |left, right| RECT {
        left,
        top: text_top,
        right,
        bottom: text_bottom,
    };
    // SAFETY: `item` is the one Windows gave.
    unsafe {
        row_on(dc, EMBER, fonts().text, IVORY, place(start, middle), text, false);
        row_on(dc, EMBER, fonts().text, DIM, place(middle, right - scaled(12)), &since, true);
    }
}

/// Draws one of several choices, lit when it is the one made.
pub fn choice(item: &DRAWITEMSTRUCT, text: &str, is_made: bool) {
    face(item, fonts().text, text, is_made);
}

/// Draws a button with a picture from the font of Windows' own icons.
pub fn icon_button(item: &DRAWITEMSTRUCT, icon: &str) {
    face(item, fonts().icons, icon, false);
}

fn face(item: &DRAWITEMSTRUCT, font: usize, text: &str, is_main: bool) {
    let has = |state| item.itemState & state != 0;
    let is_lit = is_lit(item);
    let (back, color) = match is_main {
        true if is_lit => (IVORY, NIGHT),
        true => (AMBER, NIGHT),
        false if has(ODS_DISABLED) => (PANEL, FAINT),
        false => (if is_lit { LINE } else { PANEL }, if has(ODS_SELECTED) { AMBER } else { IVORY }),
    };
    fill(item.hDC, item.rcItem, back);
    centered(item.hDC, font, color, item.rcItem, text);
}

/// Draws a box to tick, and what it is for.
pub fn check(item: &DRAWITEMSTRUCT, is_on: bool, text: &str) {
    let RECT { left, top, bottom, .. } = item.rcItem;
    let square = |inset: i32| RECT {
        left: left + inset,
        top: top + inset,
        right: left + (bottom - top) - inset,
        bottom: bottom - inset,
    };
    let is_lit = is_lit(item);
    let edge = match is_on {
        _ if is_lit => IVORY,
        true => AMBER,
        false => FAINT,
    };
    fill(item.hDC, item.rcItem, NIGHT);
    fill(item.hDC, square(0), edge);
    fill(item.hDC, square(scaled(1)), if is_on { AMBER } else { NIGHT });
    if is_on {
        centered(item.hDC, fonts().icons, NIGHT, square(0), CHECK);
    }
    let area = RECT {
        left: left + scaled(26),
        ..item.rcItem
    };
    let color = if item.itemState & ODS_DISABLED != 0 { FAINT } else { IVORY };
    // SAFETY: `item` is the one Windows gave.
    unsafe { row(item.hDC, fonts().text, color, area, text, false) };
}

/// Draws lines of advice beside an amber edge, the first one brighter.
///
/// # Safety
/// `dc` is valid while painting.
pub unsafe fn warning(dc: HDC, x: i32, y: i32, width: i32, lines: &[&str]) {
    let height = 12 + 17 * lines.len() as i32;
    fill(dc, area(x, y, width, height), EMBER);
    fill(dc, area(x, y, 3, height), AMBER);
    for (index, line) in lines.iter().enumerate() {
        let place = area(x + 14, y + 6 + 17 * index as i32, width - 20, 17);
        // SAFETY: as asked of the caller.
        unsafe { row_on(dc, EMBER, fonts().small, if index == 0 { IVORY } else { DIM }, place, line, false) };
    }
}

/// Writes in the middle of `area`, over what is there.
pub fn centered(dc: HDC, font: usize, color: COLORREF, area: RECT, text: &str) {
    write_over(dc, font, color, area, text, DT_CENTER);
}

/// Writes a path from the left of `area`. Too long, it loses its middle.
pub fn file_path(dc: HDC, color: COLORREF, area: RECT, text: &str) {
    write_over(dc, fonts().text, color, area, text, DT_PATH_ELLIPSIS);
}

fn write_over(dc: HDC, font: usize, color: COLORREF, mut area: RECT, text: &str, how: u32) {
    let text = wide(text);
    // SAFETY: `dc` is valid while painting; the text ends with a zero.
    unsafe {
        SelectObject(dc, font as HFONT);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextAlign(dc, TA_LEFT);
        SetTextColor(dc, color);
        #[cfg(test)]
        if how & (DT_PATH_ELLIPSIS | DT_END_ELLIPSIS) == 0 {
            super::tests::measure(dc, &text[..text.len() - 1], area.right - area.left);
        }
        DrawTextW(dc, text.as_ptr(), -1, &mut area, how | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
    }
}

pub fn fill(dc: HDC, area: RECT, color: COLORREF) {
    // SAFETY: `dc` is valid while painting; the brush belongs to Windows.
    unsafe {
        SetDCBrushColor(dc, color);
        FillRect(dc, &area, GetStockObject(DC_BRUSH));
    }
}

/// Draws the text and its background in one go: nothing flickers, without a buffer.
///
/// # Safety
/// `dc` is valid while painting.
pub unsafe fn row(dc: HDC, font: usize, color: COLORREF, area: RECT, text: &str, right: bool) {
    // SAFETY: as asked of the caller.
    unsafe { row_on(dc, NIGHT, font, color, area, text, right) };
}

/// As [`row`], over another colour than the window's.
///
/// # Safety
/// `dc` is valid while painting.
pub unsafe fn row_on(dc: HDC, back: COLORREF, font: usize, color: COLORREF, area: RECT, text: &str, right: bool) {
    let text: Vec<u16> = text.encode_utf16().collect();
    // SAFETY: `dc` is valid while painting; the length given is the text's.
    unsafe {
        SelectObject(dc, font as HFONT);
        SetTextColor(dc, color);
        SetBkColor(dc, back);
        #[cfg(test)]
        super::tests::measure(dc, &text, area.right - area.left);
        SetTextAlign(dc, if right { TA_RIGHT } else { TA_LEFT });
        let x = if right { area.right } else { area.left };
        ExtTextOutW(dc, x, area.top, ETO_OPAQUE | ETO_CLIPPED, &area, text.as_ptr(), text.len() as u32, ptr::null());
    }
}

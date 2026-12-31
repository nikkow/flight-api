//! Draws the window with what Windows always has loaded: flat fills and text, no picture and no buffer.

use std::ptr;
use std::sync::OnceLock;

use windows_sys::Win32::Foundation::{COLORREF, HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, DC_BRUSH, DT_CENTER, DT_SINGLELINE, DT_VCENTER, DrawTextW, ETO_CLIPPED, ETO_OPAQUE, EndPaint, ExtTextOutW, FillRect,
    GetStockObject, HDC, HFONT, PAINTSTRUCT, SelectObject, SetBkColor, SetBkMode, SetDCBrushColor, SetTextAlign, SetTextColor, TA_LEFT, TA_RIGHT, TRANSPARENT,
};
use windows_sys::Win32::UI::Controls::{DRAWITEMSTRUCT, ODS_FOCUS, ODS_SELECTED};
use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;

use super::wide;
use crate::details::{LINES, Line};
use crate::summary::Summary;

pub const WIDTH: i32 = 380;
pub const HEIGHT: i32 = 268;
pub const MARGIN: i32 = 24;
/// The size with the details, under the rest.
pub const DETAILED: (i32, i32) = (2 * WIDTH, HEIGHT + LINES as i32 * LINE_HEIGHT + MARGIN);
const LINE_HEIGHT: i32 = 22;
const LABEL_WIDTH: i32 = 128;
/// Everything about the flight is above.
pub const FLIGHT_HEIGHT: i32 = 172;

const NIGHT: COLORREF = rgb(0x0C, 0x26, 0x32);
const PANEL: COLORREF = rgb(0x16, 0x3B, 0x49);
const LINE: COLORREF = rgb(0x1D, 0x43, 0x50);
const IVORY: COLORREF = rgb(0xFB, 0xF3, 0xE3);
const DIM: COLORREF = rgb(0x8F, 0xA9, 0xB1);
const FAINT: COLORREF = rgb(0x5F, 0x7D, 0x87);
const AMBER: COLORREF = rgb(0xF2, 0xA5, 0x41);

/// The colour of the title bar.
pub static TITLE_BAR: COLORREF = NIGHT;

const fn rgb(red: u8, green: u8, blue: u8) -> COLORREF {
    red as u32 | (green as u32) << 8 | (blue as u32) << 16
}

/// The fonts, which live as long as the program.
struct Fonts {
    title: usize,
    text: usize,
}

fn fonts() -> &'static Fonts {
    static FONTS: OnceLock<Fonts> = OnceLock::new();
    FONTS.get_or_init(|| Fonts {
        title: font(30, 300, "Segoe UI"),
        text: font(14, 400, "Segoe UI"),
    })
}

fn font(height: i32, weight: i32, face: &str) -> usize {
    // SAFETY: the name ends with a zero and outlives the call.
    unsafe { CreateFontW(-scaled(height), 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, 5, 0, wide(face).as_ptr()) as usize }
}

/// The font of the buttons.
pub fn text_font() -> HFONT {
    fonts().text as HFONT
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
pub fn paint(window: HWND, summary: &Summary, columns: &[Vec<Line>; 2], address: &str) {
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
        row(dc, text, DIM, area(MARGIN, 136, inner, 20), &summary.aircraft, false);
        fill(dc, area(MARGIN, FLIGHT_HEIGHT, inner, 1), LINE);
        row(dc, text, DIM, area(MARGIN, 184, inner, 20), address, false);
        details(dc, columns);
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
                    Some(Line::Value(label, value)) => {
                        let (color, text) = value.as_deref().map_or((FAINT, "non reçu"), |value| (IVORY, value));
                        row(dc, font, DIM, area(x, y, LABEL_WIDTH, LINE_HEIGHT), label, false);
                        let place = area(x + LABEL_WIDTH, y, WIDTH - 2 * MARGIN - LABEL_WIDTH, LINE_HEIGHT);
                        row(dc, font, color, place, text, false);
                    }
                    Some(Line::Space) | None => fill(dc, whole, NIGHT),
                }
            }
        }
    }
}

/// Draws a button: a flat fill, lighter while it is pressed or chosen with the keyboard.
pub fn button(item: &DRAWITEMSTRUCT, text: &str) {
    let lit = item.itemState & (ODS_SELECTED | ODS_FOCUS) != 0;
    fill(item.hDC, item.rcItem, if lit { LINE } else { PANEL });
    let text = wide(text);
    let mut area = item.rcItem;
    // SAFETY: `item` is the one Windows gave; the text ends with a zero.
    unsafe {
        SelectObject(item.hDC, text_font());
        SetBkMode(item.hDC, TRANSPARENT as i32);
        SetTextColor(item.hDC, if item.itemState & ODS_SELECTED != 0 { AMBER } else { IVORY });
        DrawTextW(item.hDC, text.as_ptr(), -1, &mut area, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
    }
}

fn fill(dc: HDC, area: RECT, color: COLORREF) {
    // SAFETY: `dc` is valid while painting; the brush belongs to Windows.
    unsafe {
        SetDCBrushColor(dc, color);
        FillRect(dc, &area, GetStockObject(DC_BRUSH));
    }
}

// The text and its background in one go: nothing flickers, without a buffer.
unsafe fn row(dc: HDC, font: usize, color: COLORREF, area: RECT, text: &str, right: bool) {
    let text: Vec<u16> = text.encode_utf16().collect();
    // SAFETY: `dc` is valid while painting; the length given is the text's.
    unsafe {
        SelectObject(dc, font as HFONT);
        SetTextColor(dc, color);
        SetBkColor(dc, NIGHT);
        SetTextAlign(dc, if right { TA_RIGHT } else { TA_LEFT });
        let x = if right { area.right } else { area.left };
        ExtTextOutW(dc, x, area.top, ETO_OPAQUE | ETO_CLIPPED, &area, text.as_ptr(), text.len() as u32, ptr::null());
    }
}

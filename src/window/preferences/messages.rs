//! The part of the settings about the voice messages.

use std::ptr;

use windows_sys::Win32::Foundation::{HWND, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{HDC, InvalidateRect};
use windows_sys::Win32::UI::Controls::{
    CDDS_ITEMPREPAINT, CDDS_PREPAINT, CDRF_DODEFAULT, CDRF_NOTIFYITEMDRAW, CDRF_SKIPDEFAULT, DRAWITEMSTRUCT, ICC_BAR_CLASSES, INITCOMMONCONTROLSEX,
    InitCommonControlsEx, NMCUSTOMDRAW, TBCD_CHANNEL, TBCD_THUMB, TBM_GETTHUMBRECT, TBM_SETPAGESIZE, TBM_SETPOS, TBM_SETRANGE, TBM_SETTHUMBLENGTH, TBS_BOTH,
    TBS_FIXEDLENGTH, TBS_NOTICKS,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetFocus, IsWindowEnabled};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetDlgItem, SendMessageW, UIS_SET, UISF_HIDEFOCUS, WM_UPDATEUISTATE, WM_USER};

use super::super::draw::{self, AMBER, DIM, FAINT, IVORY, LINE, MARGIN, fonts};
use super::super::{Text, picker, words};
use super::{COLUMN, Draft, RIGHT, heading, with};
use crate::settings::Settings;
use crate::voice::chime::Chime;
use crate::voice::output::{Speakers, outputs};
use crate::voice::{Output, Player};

pub const TAKE_ID: i32 = 70;
pub const CHIME_ID: i32 = 71;
pub const HEAR_ID: i32 = 72;
pub const OUTPUT_ID: i32 = 73;
pub const VOLUME_ID: i32 = 74;

// Left out of `windows-sys`.
const TBM_GETPOS: u32 = WM_USER;

/// As the buttons of the other part. The volume comes after them.
pub const BUTTONS: [(i32, Text, [i32; 4]); 4] = [
    (TAKE_ID, |words| words.take_messages, [MARGIN, 48, COLUMN, 18]),
    (CHIME_ID, |words| words.chime, [MARGIN, 126, COLUMN - 38, 30]),
    (HEAR_ID, |words| words.hear_chime, [MARGIN + COLUMN - 30, 126, 30, 30]),
    (OUTPUT_ID, |words| words.output, [RIGHT, 44, COLUMN, 30]),
];
// Windows draws the line above the middle: level with the icon from here.
pub const VOLUME_AREA: [i32; 4] = [RIGHT + 30, 131, COLUMN - 30, 30];
pub const VOLUME_STYLE: u32 = TBS_NOTICKS | TBS_BOTH | TBS_FIXEDLENGTH;

/// Makes the slider known to Windows, before it is created.
pub fn prepare() {
    let wanted = INITCOMMONCONTROLSEX {
        dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
        dwICC: ICC_BAR_CLASSES,
    };
    // SAFETY: `wanted` is valid for the call.
    unsafe { InitCommonControlsEx(&wanted) };
}

/// Sets the slider just created.
pub fn set_volume(slider: HWND, volume: u8) {
    // SAFETY: `slider` is open, and these messages carry no pointer.
    unsafe {
        SendMessageW(slider, TBM_SETRANGE, 0, 100 << 16);
        SendMessageW(slider, TBM_SETPAGESIZE, 0, 10);
        SendMessageW(slider, TBM_SETTHUMBLENGTH, draw::scaled(18) as WPARAM, 0);
        SendMessageW(slider, TBM_SETPOS, 1, volume.into());
        // The dots of Windows around what the keyboard moves: the colour says it here.
        SendMessageW(slider, WM_UPDATEUISTATE, (UIS_SET | UISF_HIDEFOCUS << 16) as WPARAM, 0);
    }
}

/// Takes the volume in from the slider.
pub fn volume_changed(slider: HWND) {
    // SAFETY: `slider` is open.
    let volume = unsafe {
        InvalidateRect(slider, ptr::null(), 0);
        SendMessageW(slider, TBM_GETPOS, 0, 0)
    };
    with(|draft| draft.new.volume = volume.clamp(0, 100) as u8);
}

/// Whether the output chosen is missing.
pub fn is_unplugged(settings: &Settings) -> bool {
    !Speakers.has(settings.output.as_ref())
}

/// Whether the control `id` can be used.
pub fn is_enabled(id: i32, draft: &Draft) -> bool {
    let voice = draft.new.voice();
    match id {
        TAKE_ID => draft.new.asks_token,
        HEAR_ID => voice.is_on && !draft.is_unplugged && voice.chime != Chime::None,
        _ => voice.is_on,
    }
}

/// Lets a chime be chosen.
pub fn pick_chime(window: HWND) {
    let Some(chime) = with(|draft| draft.new.chime) else { return };
    let texts = words().chimes.map(str::to_owned).to_vec();
    let chosen = Chime::ALL.into_iter().position(|other| other == chime);
    // SAFETY: `window` is open.
    let button = unsafe { GetDlgItem(window, CHIME_ID) };
    if let Some(index) = picker::pick(window, button, texts, chosen) {
        with(|draft| draft.new.chime = Chime::ALL[index]);
    }
}

/// Lets an output be chosen.
pub fn pick_output(window: HWND) {
    let Some(kept) = with(|draft| draft.new.output.clone()) else { return };
    let choices: Vec<Option<Output>> = [None].into_iter().chain(outputs().into_iter().map(Some)).collect();
    let texts = choices.iter().map(named).collect();
    let id = |output: &Option<Output>| output.as_ref().map(|output| output.id.clone());
    let chosen = choices.iter().position(|output| id(output) == id(&kept));
    // SAFETY: `window` is open.
    let button = unsafe { GetDlgItem(window, OUTPUT_ID) };
    if let Some(index) = picker::pick(window, button, texts, chosen) {
        with(|draft| {
            draft.new.output.clone_from(&choices[index]);
            draft.is_unplugged = is_unplugged(&draft.new);
        });
    }
}

fn named(output: &Option<Output>) -> String {
    output.as_ref().map_or(words().default_output, |output| &output.name).to_owned()
}

/// Draws the control of `item`, when it is one of this part.
pub fn draw_button(item: &DRAWITEMSTRUCT, draft: &Draft) {
    let new = &draft.new;
    match item.CtlID as i32 {
        TAKE_ID => draw::check(item, new.voice().is_on, words().take_messages),
        CHIME_ID => {
            let index = Chime::ALL.into_iter().position(|chime| chime == new.chime).unwrap_or(0);
            draw::picker(item, None, words().chimes[index], false);
        }
        HEAR_ID => draw::icon_button(item, draw::PLAY),
        _ => {
            let is_wrong = draft.is_unplugged && new.voice().is_on;
            let name = named(&new.output);
            let text = if is_wrong { (words().unplugged)(&name) } else { name };
            draw::picker(item, Some(draw::HEADSET), &text, is_wrong);
        }
    }
}

/// Draws what is not a control.
///
/// # Safety
/// `dc` is valid while painting.
pub unsafe fn paint(dc: HDC, new: &Settings) {
    let words = words();
    // SAFETY: as asked of the caller.
    unsafe {
        heading(dc, MARGIN, 18, words.audio_messages);
        let advice = if new.asks_token { words.only_in_flight } else { words.needs_token };
        draw::row(dc, fonts().small, DIM, draw::area(MARGIN + 26, 68, COLUMN - 26, 17), advice, false);
        heading(dc, MARGIN, 100, words.chime);
        heading(dc, RIGHT, 18, words.output);
        heading(dc, RIGHT, 100, words.volume);
    }
    let color = if new.voice().is_on { IVORY } else { FAINT };
    draw::centered(dc, fonts().icons, color, draw::area(RIGHT, 126, 20, 30), draw::SPEAKER);
}

/// Draws the slider: a thin line, lit up to a disc.
///
/// # Safety
/// `stage` is the one Windows gave.
pub unsafe fn draw_volume(stage: &NMCUSTOMDRAW) -> LRESULT {
    if stage.dwDrawStage == CDDS_PREPAINT {
        return CDRF_NOTIFYITEMDRAW as LRESULT;
    }
    if stage.dwDrawStage != CDDS_ITEMPREPAINT {
        return CDRF_DODEFAULT as LRESULT;
    }
    let slider = stage.hdr.hwndFrom;
    let mut thumb = RECT::default();
    // SAFETY: the slider is open, and `thumb` is valid for the call.
    let (is_enabled, has_focus) = unsafe {
        SendMessageW(slider, TBM_GETTHUMBRECT, 0, &raw mut thumb as isize);
        (IsWindowEnabled(slider) != 0, GetFocus() == slider)
    };
    let center = (thumb.left + thumb.right) / 2;
    match stage.dwItemSpec as u32 {
        TBCD_CHANNEL => {
            let middle = (thumb.top + thumb.bottom) / 2;
            let line = RECT {
                top: middle - draw::scaled(3) / 2,
                bottom: middle - draw::scaled(3) / 2 + draw::scaled(3),
                ..stage.rc
            };
            draw::fill(stage.hdc, line, LINE);
            if is_enabled {
                draw::fill(stage.hdc, RECT { right: center, ..line }, AMBER);
            }
        }
        TBCD_THUMB => {
            let half = draw::scaled(12);
            let place = RECT {
                left: center - half,
                right: center + half,
                ..thumb
            };
            let color = match is_enabled {
                true if has_focus => AMBER,
                true => IVORY,
                false => FAINT,
            };
            draw::centered(stage.hdc, fonts().icons, color, place, draw::DISC);
        }
        _ => {}
    }
    CDRF_SKIPDEFAULT as LRESULT
}

//! The names of the buttons that are only an icon, shown by Windows under the mouse.

use std::cell::Cell;
use std::ptr;

use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::UI::Controls::{
    TOOLTIPS_CLASSW, TTF_IDISHWND, TTF_SUBCLASS, TTM_ADDTOOLW, TTM_UPDATETIPTEXTW, TTS_ALWAYSTIP, TTS_NOPREFIX, TTTOOLINFOW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, GetParent, SendMessageW, WS_POPUP};

use super::wide;

thread_local! {
    /// The window that shows the names. It closes with the one it belongs to.
    static TIPS: Cell<HWND> = const { Cell::new(ptr::null_mut()) };
}

/// Shows `text` when the mouse stays on `button`.
///
/// # Safety
/// `button` is open, in a window of this thread.
pub unsafe fn add(button: HWND, text: &str) {
    // SAFETY: as asked of the caller; the class belongs to Windows.
    unsafe {
        if TIPS.get().is_null() {
            let style = WS_POPUP | TTS_ALWAYSTIP | TTS_NOPREFIX;
            let owner = GetParent(button);
            TIPS.set(CreateWindowExW(
                0,
                TOOLTIPS_CLASSW,
                ptr::null(),
                style,
                0,
                0,
                0,
                0,
                owner,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null(),
            ));
        }
        send(TTM_ADDTOOLW, button, &mut wide(text));
    }
}

/// Changes what [`add`] gave.
///
/// # Safety
/// As [`add`].
pub unsafe fn rename(button: HWND, text: &str) {
    // SAFETY: as asked of the caller.
    unsafe { send(TTM_UPDATETIPTEXTW, button, &mut wide(text)) };
}

// `text` ends with a zero.
unsafe fn send(message: u32, button: HWND, text: &mut [u16]) {
    // SAFETY: `tool` and `text` outlive the call, which copies them.
    unsafe {
        let mut tool: TTTOOLINFOW = std::mem::zeroed();
        // Without the last field, which the older controls of Windows refuse.
        tool.cbSize = std::mem::offset_of!(TTTOOLINFOW, lpReserved) as u32;
        tool.uFlags = TTF_IDISHWND | TTF_SUBCLASS;
        tool.hwnd = GetParent(button);
        tool.uId = button as usize;
        tool.lpszText = text.as_mut_ptr();
        SendMessageW(TIPS.get(), message, 0, &raw const tool as LPARAM);
    }
}

#[cfg(test)]
pub mod tests {
    use windows_sys::Win32::UI::Controls::TTM_GETTEXTW;

    use super::*;

    /// What the mouse shows over `button`.
    pub fn name_of(button: HWND) -> String {
        let mut text = [0; 80];
        // SAFETY: `button` is open, and Windows writes 80 characters at most.
        unsafe { send(TTM_GETTEXTW, button, &mut text) };
        let end = text.iter().position(|&unit| unit == 0).unwrap();
        String::from_utf16_lossy(&text[..end])
    }
}

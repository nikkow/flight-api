//! A list to choose from, opened under its button. Drawn here: Windows' own would be white.

use std::ptr;

use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::{CreateSolidBrush, DeleteObject};
use windows_sys::Win32::UI::Controls::{DRAWITEMSTRUCT, MEASUREITEMSTRUCT};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreatePopupMenu, DestroyMenu, GetSystemMetrics, GetWindowRect, InsertMenuItemW, MENUINFO, MENUITEMINFOW, MFS_CHECKED, MFS_UNCHECKED, MFT_OWNERDRAW,
    MIIM_DATA, MIIM_FTYPE, MIIM_ID, MIIM_STATE, MIIM_STRING, MIM_BACKGROUND, SM_CXMENUCHECK, SetMenuInfo, TPM_RETURNCMD, TrackPopupMenu,
};

use super::{draw, wide};

// What Windows gives back with each line to draw.
struct Line {
    text: String,
    is_chosen: bool,
    width: i32,
}

/// Lets `texts` be chosen from, `chosen` being the one so far. Returns the new one, or `None` when it is given up.
///
/// `window` receives what [`measure`] and [`draw`] answer, before this returns.
pub fn pick(window: HWND, button: HWND, texts: Vec<String>, chosen: Option<usize>) -> Option<usize> {
    let mut place = RECT::default();
    // SAFETY: the lines and their texts outlive the menu, which is destroyed here with its brush.
    unsafe {
        GetWindowRect(button, &mut place);
        let lines: Vec<Line> = (0..)
            .zip(texts)
            .map(|(index, text)| Line {
                text,
                is_chosen: chosen == Some(index),
                width: place.right - place.left,
            })
            .collect();
        let menu = CreatePopupMenu();
        let brush = CreateSolidBrush(draw::PANEL);
        let about = MENUINFO {
            cbSize: size_of::<MENUINFO>() as u32,
            fMask: MIM_BACKGROUND,
            hbrBack: brush,
            ..MENUINFO::default()
        };
        SetMenuInfo(menu, &about);
        for (index, line) in (0..).zip(&lines) {
            // The text is not drawn from here, but read aloud and found by its first letter.
            let mut text = wide(&line.text);
            let about = MENUITEMINFOW {
                cbSize: size_of::<MENUITEMINFOW>() as u32,
                fMask: MIIM_FTYPE | MIIM_STRING | MIIM_ID | MIIM_STATE | MIIM_DATA,
                fType: MFT_OWNERDRAW,
                fState: if line.is_chosen { MFS_CHECKED } else { MFS_UNCHECKED },
                // Zero means that nothing was chosen.
                wID: index + 1,
                dwItemData: ptr::from_ref(line) as usize,
                dwTypeData: text.as_mut_ptr(),
                ..MENUITEMINFOW::default()
            };
            InsertMenuItemW(menu, index, 1, &about);
        }
        let picked = TrackPopupMenu(menu, TPM_RETURNCMD, place.left, place.bottom, 0, window, ptr::null());
        DestroyMenu(menu);
        DeleteObject(brush);
        usize::try_from(picked).ok()?.checked_sub(1)
    }
}

/// Answers `WM_MEASUREITEM` while a list opens.
///
/// # Safety
/// `item` is the one Windows gave.
pub unsafe fn measure(item: &mut MEASUREITEMSTRUCT) {
    // SAFETY: given by `pick`, which still waits.
    let line = unsafe { &*(item.itemData as *const Line) };
    // Windows adds the place of a tick by itself.
    // SAFETY: no precondition.
    item.itemWidth = (line.width - unsafe { GetSystemMetrics(SM_CXMENUCHECK) }).max(0) as u32;
    item.itemHeight = draw::scaled(30) as u32;
}

/// Answers `WM_DRAWITEM` for a line of an open list.
///
/// # Safety
/// `item` is the one Windows gave.
pub unsafe fn draw(item: &DRAWITEMSTRUCT) {
    // SAFETY: given by `pick`, which still waits.
    let line = unsafe { &*(item.itemData as *const Line) };
    draw::listed(item, &line.text, line.is_chosen);
}

#[cfg(test)]
pub mod tests {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_DOWN, VK_ESCAPE, VK_RETURN};
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, KillTimer, PostMessageW, SetTimer, WM_KEYDOWN};

    use std::cell::{Cell, RefCell};

    use super::super::tests::Camera;
    use super::*;

    const TIMER: usize = 90;

    thread_local! {
        static STEPS: Cell<usize> = const { Cell::new(0) };
        static CAMERA: RefCell<Option<(Camera, &'static str)>> = const { RefCell::new(None) };
    }

    /// Answers the next list opened by `window`: goes down `steps` lines and takes it, or gives up when `steps` is 0.
    pub fn answer(window: HWND, steps: usize, camera: &Camera, name: &'static str) {
        STEPS.set(steps);
        CAMERA.set(Some((camera.clone(), name)));
        // SAFETY: `window` is open.
        unsafe { SetTimer(window, TIMER, 200, Some(press)) };
    }

    // The list keeps its own loop: only a timer gets in.
    unsafe extern "system" fn press(window: HWND, _: u32, timer: usize, _: u32) {
        let class = wide("#32768");
        // SAFETY: `window` is open, and the text ends with a zero.
        unsafe {
            let list = FindWindowW(class.as_ptr(), ptr::null());
            if list.is_null() {
                return;
            }
            KillTimer(window, timer);
            if let Some((camera, name)) = CAMERA.take() {
                camera.take(list, name);
            }
            for _ in 0..STEPS.get() {
                PostMessageW(window, WM_KEYDOWN, VK_DOWN.into(), 0);
            }
            let end = if STEPS.get() == 0 { VK_ESCAPE } else { VK_RETURN };
            PostMessageW(window, WM_KEYDOWN, end.into(), 0);
        }
    }
}

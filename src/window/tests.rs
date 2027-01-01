//! Opens the real window. With `FLIGHTDECK_CAPTURES` set to a folder, keeps a picture of each state in it, by language.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use std::{env, fs};

use windows_sys::Win32::Foundation::SIZE;
use windows_sys::Win32::Graphics::Dwm::DwmFlush;
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleBitmap, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits,
    GetTextExtentPoint32W, ReleaseDC, SelectObject, UpdateWindow,
};
use windows_sys::Win32::Storage::Xps::PrintWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyWindow, GetWindowRect, PM_REMOVE, PeekMessageW};

use super::*;
use crate::derived::DERIVED;
use crate::details::columns;
use crate::live::Live;
use crate::summary::{spoken, thousands};
use crate::values::VALUES;

// PW_RENDERFULLCONTENT: the title bar too.
const WHOLE: u32 = 2;

fn pump() {
    // SAFETY: `message` is valid for the calls.
    unsafe {
        let mut message: MSG = std::mem::zeroed();
        while PeekMessageW(&mut message, ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

/// The pixels of the window, blue first, from the top.
fn picture(window: HWND) -> (i32, i32, Vec<u8>) {
    // SAFETY: every object is created, used and released here; `pixels` has the size asked for.
    unsafe {
        UpdateWindow(window);
        let mut area = draw::area(0, 0, 0, 0);
        GetWindowRect(window, &mut area);
        let (width, height) = (area.right - area.left, area.bottom - area.top);
        let desktop = GetDC(ptr::null_mut());
        let dc = CreateCompatibleDC(desktop);
        let bitmap = CreateCompatibleBitmap(desktop, width, height);
        let before = SelectObject(dc, bitmap);
        PrintWindow(window, dc, WHOLE);
        SelectObject(dc, before);
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = width;
        info.bmiHeader.biHeight = -height;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = BI_RGB;
        let mut pixels = vec![0; (width * height * 4) as usize];
        GetDIBits(dc, bitmap, 0, height as u32, pixels.as_mut_ptr().cast(), &mut info, DIB_RGB_COLORS);
        DeleteObject(bitmap);
        DeleteDC(dc);
        ReleaseDC(ptr::null_mut(), desktop);
        (width, height, pixels)
    }
}

/// Waits for the picture of a window just enlarged: Windows leaves it black where it grew when the
/// drawing comes before the new size is on screen.
fn wait_for_corner(window: HWND) {
    let is_drawn = || {
        let (width, height, pixels) = picture(window);
        // Inside the frame.
        let corner = (height - draw::scaled(20)) * width - draw::scaled(20);
        pixels.as_chunks::<4>().0[corner as usize][..3] == [0x32, 0x26, 0x0C]
    };
    for _ in 0..100 {
        pump();
        if is_drawn() {
            return;
        }
        // SAFETY: `window` is open.
        unsafe {
            DwmFlush();
            RedrawWindow(window, ptr::null(), ptr::null_mut(), RDW_INVALIDATE | RDW_ALLCHILDREN);
        }
    }
    panic!("the window stays black where it grew");
}

/// Waits until the arrow is as in `before`. Asks for no drawing: the program does.
fn wait_for_arrow(window: HWND, before: &(i32, i32, Vec<u8>)) {
    let arrow = |(width, _, pixels): &(i32, i32, Vec<u8>)| {
        // Beside the aircraft, under the title bar and inside the frame.
        let (left, top, side) = (width - draw::scaled(60), draw::scaled(165), draw::scaled(30));
        let rows = (top..top + side).map(|y| ((y * width + left) * 4) as usize);
        rows.flat_map(|start| pixels[start..start + (side * 4) as usize].to_vec()).collect::<Vec<u8>>()
    };
    for _ in 0..100 {
        pump();
        if arrow(&picture(window)) == arrow(before) {
            return;
        }
        // SAFETY: no precondition.
        unsafe { DwmFlush() };
    }
    panic!("the arrow stays as it was with the details");
}

fn save(path: &Path, (width, height, pixels): &(i32, i32, Vec<u8>)) {
    let mut file = b"BM".to_vec();
    file.extend((54 + pixels.len() as u32).to_le_bytes());
    file.extend([0; 4]);
    file.extend(54_u32.to_le_bytes());
    file.extend(40_u32.to_le_bytes());
    file.extend(width.to_le_bytes());
    file.extend((-height).to_le_bytes());
    file.extend([1, 0, 32, 0]);
    file.extend([0; 24]);
    file.extend(pixels);
    fs::write(path, file).unwrap();
}

fn flight(words: &Words) -> Summary {
    Summary {
        status: words.cruise.to_owned(),
        flight_number: (words.flight_number)("1252"),
        done: Some(460),
        aircraft: format!("Boeing 787-10   {} ft   450 kt", thousands(36_000, words)),
        ..Summary::message("LFPG → EGCC", &(words.arrival)(&spoken(26.0, words)))
    }
}

// A reading in cruise, in the order of the record. What is not named here was not received.
fn recorded() -> Vec<String> {
    let given = [
        ("latitude", "51.2034"),
        ("longitude", "-0.8712"),
        ("altitude_ft", "35987"),
        ("ground_speed_kt", "452.3"),
        ("vertical_speed_fpm", "-40"),
        ("heading_deg", "329.6"),
        ("engine_1", "1"),
        ("engine_2", "1"),
        ("sim_rate", "1"),
        ("sim_local_time", "14:18"),
        ("title", "Boeing 787-10 Asobo"),
        ("model", "B78X"),
        ("flight_number", "1252"),
        ("next_waypoint", "KOLIV"),
        ("next_waypoint_ete_s", "240"),
        ("plan_file", "LFPGEGCC.PLN"),
        ("plan_file_found", "yes"),
        ("plan_departure", "LFPG"),
        ("plan_destination", "EGCC"),
        ("plan_cruise_ft", "36000"),
        ("distance_left_nm", "148"),
        ("minutes_left", "26"),
    ];
    let names = VALUES.iter().map(|value| value.name).chain(DERIVED);
    names
        .map(|name| given.iter().find(|(column, _)| *column == name).map_or("", |(_, text)| text).to_owned())
        .collect()
}

static CUT: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Remembers a text wider than its place.
pub fn measure(dc: HDC, text: &[u16], width: i32) {
    let mut size = SIZE { cx: 0, cy: 0 };
    // SAFETY: `dc` is the one being drawn with, and the length given is the text's.
    unsafe { GetTextExtentPoint32W(dc, text.as_ptr(), text.len() as i32, &mut size) };
    if size.cx > width {
        CUT.lock().unwrap().push(format!("{} ({} in {width})", String::from_utf16_lossy(text), size.cx));
    }
}

/// Keeps the pictures, when asked to.
#[derive(Clone)]
pub struct Camera(Option<PathBuf>);

impl Camera {
    pub fn see(&self, window: HWND, name: &str) -> (i32, i32, Vec<u8>) {
        pump();
        self.take(window, name)
    }

    /// The same, while something else already handles the messages.
    pub fn take(&self, window: HWND, name: &str) -> (i32, i32, Vec<u8>) {
        let picture = picture(window);
        if let Some(folder) = &self.0 {
            save(&folder.join(format!("{name}.bmp")), &picture);
        }
        picture
    }
}

#[test]
fn draws_every_state_in_every_language() {
    let folder = env::var_os("FLIGHTDECK_CAPTURES").map(PathBuf::from);
    let window = open().expect("a window");
    for language in Language::ALL {
        let folder = folder.as_ref().map(|folder| folder.join(language.code()));
        if let Some(folder) = &folder {
            fs::create_dir_all(folder).unwrap();
        }
        show_address(window, Ok("http://192.168.1.50:47800".to_owned()));
        speak(window, language);
        draws_every_state(window, &Camera(folder), words());
    }
    assert_eq!(*CUT.lock().unwrap(), Vec::<String>::new(), "texts wider than their place");
    // SAFETY: `window` was opened here.
    unsafe { DestroyWindow(window) };
}

fn draws_every_state(window: HWND, camera: &Camera, words: &'static Words) {
    let see = |name: &str| camera.see(window, name);
    let show = |summary: Summary| {
        screen().summary = summary;
        refresh(window);
    };
    let update = |found: Update| {
        *updates() = found;
        show_updates(window);
    };
    // Less than the progress drawn, more than the amber text, whatever the scale.
    let bar = (draw::scaled(20) * draw::scaled(20)) as usize;
    let has_amber = |(_, _, pixels): &(i32, i32, Vec<u8>)| pixels.as_chunks::<4>().0.iter().filter(|pixel| pixel[..3] == [0x41, 0xA5, 0xF2]).count() > bar;

    PRERELEASES.store(false, Ordering::Relaxed);
    update(Update::Current);
    for (title, detail) in [
        (words.ready, words.ready_detail),
        (words.denied, words.denied_detail),
        (words.loading, words.loading_detail),
        (words.error, words.refused_detail),
        (words.waiting, words.waiting_detail),
    ] {
        show(Summary::message(title, detail));
        assert!(!has_amber(&see("waiting")));
    }
    for port_problem in [words.api_port_taken, words.off_network] {
        show_address(window, Err(port_problem("47800")));
        refresh_all(window);
    }
    see("no-address");
    for address in ["http://192.168.100.150:47800", "http://192.168.1.50:47800"] {
        show_address(window, Ok(address.to_owned()));
        refresh_all(window);
    }
    show(flight(words));
    assert!(has_amber(&see("flight")));
    for (view, name) in [
        (View::Last(14, 32), "message"),
        (
            View::Playing {
                since: Instant::now() - Duration::from_secs(5),
                length: Duration::from_secs(12),
            },
            "message-playing",
        ),
        (View::Empty, "no-message"),
        (View::Off, "flight"),
    ] {
        show_message(window, view);
        see(name);
    }
    clicked_keeps_its_colour(window);
    for (id, text, _) in BUTTONS {
        // SAFETY: `window` is open.
        assert_eq!(tips::tests::name_of(unsafe { GetDlgItem(window, id) }), text(words));
    }
    show_folder(window, false);
    see("no-records");
    show_folder(window, true);
    // The progress of the flight before leaves nothing behind.
    show(Summary {
        flight_number: String::new(),
        done: None,
        aircraft: format!("Robin DR400   {} ft   115 kt", thousands(2_400, words)),
        title: (words.flown)(&spoken(35.0, words)),
        detail: words.no_plan.to_owned(),
        ..flight(words)
    });
    assert!(!has_amber(&see("no-plan")));

    let small = see("no-plan");
    toggle_details(window);
    for found in [Update::Unasked, Update::Checking, Update::Unknown, Update::Current] {
        update(found);
        pump();
    }
    screen().columns = columns("vol-20261231-140000.csv", &recorded(), &Live::default(), words);
    refresh(window);
    PRERELEASES.store(true, Ordering::Relaxed);
    update(Update::Available("0.2.0-beta.1".to_owned()));
    wait_for_corner(window);
    let large = see("details");
    assert!(large.0 > small.0 && large.1 > small.1);
    toggle_details(window);
    screen().columns = Default::default();
    wait_for_arrow(window, &small);
    assert_eq!(see("update").0, small.0);
    preferences::tests::walk_through(window, camera);
}

// The button of the message stays amber once clicked, and only stands out for the keyboard.
fn clicked_keeps_its_colour(window: HWND) {
    let amber = || {
        refresh_all(window);
        let (_, _, pixels) = picture(window);
        pixels.as_chunks::<4>().0.iter().filter(|pixel| pixel[..3] == [0x41, 0xA5, 0xF2]).count()
    };
    show_message(window, View::Last(14, 32));
    let before = amber();
    // SAFETY: `window` is open.
    unsafe { SetFocus(GetDlgItem(window, MESSAGE_ID)) };
    assert_eq!(amber(), before);
    show_focus(window, true);
    // SAFETY: as above.
    unsafe { InvalidateRect(GetDlgItem(window, MESSAGE_ID), ptr::null(), 0) };
    assert!(amber() < before);
    show_focus(window, false);
    // SAFETY: no precondition.
    unsafe { SetFocus(ptr::null_mut()) };
    show_message(window, View::Off);
}

fn refresh_all(window: HWND) {
    // SAFETY: `window` is open.
    unsafe { InvalidateRect(window, ptr::null(), 0) };
    pump();
}

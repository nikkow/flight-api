//! Opens the real window. With `FLIGHTDECK_CAPTURES` set to a folder, keeps a picture of each state in it.

use std::path::{Path, PathBuf};
use std::{env, fs};

use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleBitmap, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC,
    SelectObject, UpdateWindow,
};
use windows_sys::Win32::Storage::Xps::PrintWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyWindow, GetWindowRect, PM_REMOVE, PeekMessageW};

use super::*;
use crate::derived::DERIVED;
use crate::details::columns;
use crate::live::Live;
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

fn flight(title: &str, detail: &str, done: Option<u16>, aircraft: &str) -> Summary {
    Summary {
        status: "En croisière".to_owned(),
        flight_number: "Vol 1252".to_owned(),
        done,
        aircraft: aircraft.to_owned(),
        ..Summary::message(title, detail)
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

/// Keeps the pictures, when asked to.
pub struct Camera(Option<PathBuf>);

impl Camera {
    pub fn see(&self, window: HWND, name: &str) -> (i32, i32, Vec<u8>) {
        pump();
        let picture = picture(window);
        if let Some(folder) = &self.0 {
            save(&folder.join(format!("{name}.bmp")), &picture);
        }
        picture
    }
}

#[test]
fn draws_every_state() {
    let camera = Camera(env::var_os("FLIGHTDECK_CAPTURES").map(PathBuf::from));
    ADDRESS.set("http://192.168.1.50:47800".to_owned());
    let window = open().expect("a window");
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

    update(Update::Current);
    show(Summary::message("En attente", "Lancez Flight Simulator et FSUIPC7."));
    assert!(!has_amber(&see("waiting")));
    show(flight(
        "LFPG → EGCC",
        "Arrivée dans 26 min",
        Some(460),
        "Boeing 787-10   36\u{a0}000 ft   450 kt",
    ));
    assert!(has_amber(&see("flight")));
    // The progress of the flight before leaves nothing behind.
    show(Summary {
        flight_number: String::new(),
        ..flight("35 min de vol", "Sans plan de vol", None, "Robin DR400   2\u{a0}400 ft   115 kt")
    });
    assert!(!has_amber(&see("no-plan")));

    let small = see("no-plan");
    toggle_details(window);
    screen().columns = columns("vol-20261231-140000.csv", &recorded(), &Live::default());
    refresh(window);
    PRERELEASES.store(true, Ordering::Relaxed);
    update(Update::Available("0.2.0-beta.1".to_owned()));
    let large = see("details");
    assert!(large.0 > small.0 && large.1 > small.1);
    toggle_details(window);
    assert_eq!(see("update").0, small.0);
    preferences::tests::walk_through(window, &camera);
    // SAFETY: `window` was opened here.
    unsafe { DestroyWindow(window) };
}

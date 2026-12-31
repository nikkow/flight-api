// No console window beside the program's own.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
fn main() {
    flightdeck_link::window::run();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("FSUIPC only exists on Windows.");
}

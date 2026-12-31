//! Puts the icon and the name in the Windows program. Its version comes from `Cargo.toml`.

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        winresource::WindowsResource::new()
            .set_icon("assets/icon.ico")
            // Shown by the task manager and the firewall.
            .set("FileDescription", "FlightDeck Link")
            .set("ProductName", "FlightDeck Link")
            .compile()
            .expect("the icon should compile");
    }
}

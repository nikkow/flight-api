# flight-api

A small Windows program that runs beside Microsoft Flight Simulator 2020 and tells about the
current flight. It will serve it over HTTP on the local network, for a wall display, a script or
a home automation system.

Early work: there is nothing to use yet.

## Build

```
cargo test
cargo build --release
```

From macOS or Linux, add `--target x86_64-pc-windows-gnu` to the build (needs mingw-w64).

## Licence

GPL-3.0

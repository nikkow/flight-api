# flight-api

A small Windows program that runs beside Microsoft Flight Simulator 2020 and tells about the
current flight. It will serve it over HTTP on the local network, for a wall display, a script or
a home automation system.

Early work: for now it only shows and records what FSUIPC gives during a flight, the flight plan
loaded in the simulator, and the time left it works out from both. There is no API yet.

## Record a flight

Needs [FSUIPC7](https://fsuipc.com/fsuipc7/), the free version is enough.

Open `flight-api.exe` and leave its window open during the flight. It writes a line per
second in `vol-<date>.csv`, next to the program, until the window is closed. The route of the
flight plan is recorded, its folder names are not.

## Build

```
cargo test
cargo build --release
```

From macOS or Linux, add `--target x86_64-pc-windows-gnu` to the build (needs mingw-w64).

## Licence

GPL-3.0

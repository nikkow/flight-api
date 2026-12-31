<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/brand/logo-on-dark.svg">
    <img src="docs/brand/logo-on-light.svg" alt="FlightDeck Link" width="400">
  </picture>
</h1>

A small Windows program that runs beside Microsoft Flight Simulator 2020 and tells about the
current flight over HTTP on the local network: position, phase, path, time left. For a wall
display, a script or a home automation system.

Early work, not yet proven over a whole flight.

## Use

Needs [FSUIPC7](https://fsuipc.com/fsuipc7/), the free version is enough.

Take `flightdeck-link-<version>.exe` from the [releases](https://github.com/nikkow/flightdeck-link/releases).

Open it beside the simulator. Its window sums up the flight and shows the
address of the API; its buttons open the settings and the folder of the records, and show
everything the program reads. The first time, Windows asks whether to let
it through the firewall: allow private networks only.

When it starts, the program asks GitHub whether a newer version is published, and shows a link to it.
It installs nothing by itself. The settings also offer the pre-releases, or turn this off.

## Settings

- **Access**: whether a token is asked, shown or copied, and a new one. Without it, anyone on the network can read the flight.
- **Network**: the port, and how often the flight is sent, from every second to every 10 seconds.
- **Records**: whether flights are recorded, and in which folder.
- **Updates**: whether to look for them at each start, pre-releases included or not.
- **Language**: French, English or German. At first, the language of Windows, or English when it is another one.

They apply at once.

The API is described in [docs/api.md](docs/api.md).

## Records

Leave the window open during the flight. The program writes a line per
second in `vol-<date>.csv`, next to the program or in the folder of the settings, until the window is closed. The route of the
flight plan is recorded, its folder names are not.

## Build

```
cargo test
cargo build --release
```

From macOS or Linux, add `--target x86_64-pc-windows-gnu` to the build (needs mingw-w64).

## Licence

GPL-3.0

The names of airports come from [OurAirports](https://ourairports.com/data/), in the public domain;
`data/airports.py` updates them.

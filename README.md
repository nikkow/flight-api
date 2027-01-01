<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/brand/logo-on-dark.svg">
    <img src="docs/brand/logo-on-light.svg" alt="FlightDeck Link" width="400">
  </picture>
</h1>

A small Windows program that runs beside Microsoft Flight Simulator 2020 and tells about the
current flight over HTTP on the local network: position, phase, path, time left. For a wall
display, a script or a home automation system. It can also play their audio messages in the cockpit.

Early work, not yet proven over a whole flight.

## Use

Needs [FSUIPC7](https://fsuipc.com/fsuipc7/), the free version is enough.

Take `flightdeck-link-<version>.exe` from the [releases](https://github.com/nikkow/flightdeck-link/releases).

Open it beside the simulator. Its window sums up the flight and shows the
address of the API; its icons open the settings and the folder of the recordings, and the
arrow beside the aircraft shows everything the program reads. The first time, Windows asks whether to let
it through the firewall: allow private networks only.

When it starts, the program asks GitHub whether a newer version is published, and shows a link to it.
It installs nothing by itself. The settings also offer the pre-releases, or turn this off.

## Settings

The token, the port, the recordings, the updates, the language and the audio messages are chosen in the window:
[docs/settings.md](docs/settings.md) describes them.

## Your app

[docs/start.md](docs/start.md) goes from a first try in a browser to a first program.
[docs/api.md](docs/api.md) describes everything the API gives.

The same pages exist in [French](docs/fr/start.md) and in [German](docs/de/start.md). The website shows all three: change them
together.

## Recordings

Leave the window open during the flight. The program writes a line per
second in `vol-<date>.csv`, next to the program or in the folder of the settings, until the window is closed. The route of
the flight plan is recorded, its folder names are not.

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

MP3 files are read by [Symphonia](https://github.com/pdeljanov/Symphonia), under the MPL-2.0.

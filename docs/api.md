# The API, version 1

This is the full list of what your app can ask, and of what it receives. If you have never used an API, begin with the
[first steps](start.md).

There are three addresses, all after the one shown in the window:

| Address | What it gives |
|---|---|
| `/v1/flight` | the flight now: position, phase, aircraft, airports, time left |
| `/v1/flight/track` | the path flown, and the rest of the flight plan, to draw them on a map |
| `/v1/events` | the same two, sent to you as they change |

To show the flight from time to time, ask for `/v1/flight`. To follow it live, use `/v1/events`.

FlightDeck Link only reads: nothing here can act on the simulator.

## Access

Send the token of the [settings](settings.md) with every request, in a header named `Authorization`. A header is a line of
information that goes with the request, beside its address:

```
Authorization: Bearer YOUR_TOKEN
```

The token never goes in the address itself: it would be refused there.

- **Web pages** cannot call the API. Browsers only allow it when the program agrees (with CORS headers), and FlightDeck Link
  does not, so that a site you visit cannot read your flight.
- **Without a token**, when "Ask for a token" is off in the settings, call the API by its IP address (`192.168.1.50`), by a
  name without a dot (`my-pc`), or by a name ending in `.local`, `.lan`, `.home`, `.internal` or `.home.arpa`. Any other name
  is refused.
- **Stay at home.** What is sent is not encrypted, and someone on your network could read the token. Never open the port on your
  router to reach the API from the Internet.

## The current flight

```
curl.exe -H "Authorization: Bearer YOUR_TOKEN" http://192.168.1.50:47800/v1/flight
```

```json
{
  "flight": {
    "id": "20261231-125035",
    "phase": "climb",
    "paused": false,
    "started_at": "2026-12-31T12:50:35Z",
    "departed_at": "2026-12-31T12:51:15Z",
    "position": {
      "lat": 48.99359,
      "lon": 2.514674,
      "altitude_ft": 2144,
      "ground_speed_kt": 192,
      "heading_deg": 264.6
    },
    "aircraft": "Boeing 787-10",
    "aircraft_type": "B78X",
    "airline": "AIRFRANCE",
    "flight_number": "1252",
    "departure": { "ident": "LFPG", "name": "Charles de Gaulle", "lat": 49.009722, "lon": 2.547778 },
    "destination": { "ident": "EGLL", "name": "London Heathrow", "lat": 51.4775, "lon": -0.461389 },
    "distance_left_nm": 172.5,
    "remaining_s": 2110
  }
}
```

Outside a flight, the answer is `{"flight": null}`. It is not an error: there is just no flight to tell about.

| Field | Content |
|---|---|
| `id` | the name of this flight: when it changes, another flight has begun |
| `phase` | see below |
| `paused` | the simulator is paused |
| `started_at` | when the aircraft was loaded, in universal time (UTC) |
| `departed_at` | when it first moved, in universal time, or `null` before that |
| `position` | latitude and longitude in degrees, altitude in feet, speed over the ground in knots, and heading in degrees from true north (not magnetic) |
| `aircraft` | the name of its type, or of its livery when the type is unknown, or `null` |
| `aircraft_type` | the short code of the type used in aviation (ICAO), such as `B78X`, or `null` when unknown |
| `airline`, `flight_number` | as the aircraft fills them, or `null` |
| `departure`, `destination` | from the flight plan loaded in the simulator, or `null`; `name` is `null` for an unknown airport |
| `distance_left_nm` | nautical miles left along the route, 0 once landed at the destination, or `null` |
| `remaining_s` | estimated seconds left, or `null`; if you speed up time in the simulator, it is taken into account |

`null` means "unknown". Your app must expect it: without a flight plan, for example, `destination` is `null`.

To show an arrival time, add `remaining_s` to the current time of your own device. The clock of the simulator may show another
time altogether.

The `phase` is one of these:

| Phase | Meaning |
|---|---|
| `gate` | loaded, not moved yet |
| `taxi` | on the ground, before take-off or after landing |
| `climb`, `cruise`, `descent` | in the air |
| `arrived` | landed, then parking brake set or engines off for 30 s |
| `interrupted` | back to the menu, or simulator closed |

Once a flight has arrived or was interrupted, you still receive it for 5 minutes. Then the answer is `null`.

## The path

```
curl.exe -H "Authorization: Bearer YOUR_TOKEN" http://192.168.1.50:47800/v1/flight/track
```

```json
{
  "id": "20261231-125035",
  "track": [[48.998458, 2.604232], [48.998392, 2.603166]],
  "ahead": [[49.785278, 2.368611], [51.4775, -0.461389]]
}
```

Each point is a pair, latitude then longitude. Join the points to draw a line on a map.

- `track` is the path already flown, from the first movement to now.
- `ahead` is the rest of the flight plan, up to the destination. It is empty without a plan, or after landing.

Outside a flight, the answer is the error `no_flight`, with the status 404.

## Events

With the two addresses above, your app has to ask again each time. Here it asks once, the connection stays open, and FlightDeck
Link sends the news as it comes. Try it: the lines keep coming until you press Ctrl+C.

```
curl.exe -N -H "Authorization: Bearer YOUR_TOKEN" http://192.168.1.50:47800/v1/events
```

Each piece of news is an event: a line with its name, a line with its data, then an empty line.

```
event: point
data: {"id":"20261231-125035","point":[48.998392,2.603166]}
```

This format is called [server-sent events](https://developer.mozilla.org/en-US/docs/Web/API/Server-sent_events). Many languages
have a library for it. In Python, this is enough:

```python
import json
import urllib.request

ADDRESS = "http://192.168.1.50:47800"
TOKEN = "YOUR_TOKEN"

question = urllib.request.Request(
    ADDRESS + "/v1/events",
    headers={"Authorization": "Bearer " + TOKEN},
)
with urllib.request.urlopen(question, timeout=15) as news:
    for line in news:
        name, _, value = line.decode().strip().partition(": ")
        if name == "event":
            event = value
        elif name == "data" and event == "flight":
            flight = json.loads(value)["flight"]
            print(flight["phase"] if flight else "No flight")
```

There are three events:

| Event | What it holds | What to do with it |
|---|---|---|
| `flight` | the same as `/v1/flight` | replace the flight you show |
| `track` | the same as `/v1/flight/track` | replace the whole path you show |
| `point` | one new point of the path | add it at the end of `track` |

You receive the whole state when you connect. In flight, news then comes every second, or at the pace chosen in the settings.
At other times, `flight` comes at least every 5 seconds, even when nothing changes, to show that the connection is alive.

Three rules make a reliable app:

- If nothing comes for 15 seconds, the connection is lost: open a new one. The example above stops with an error in this case.
- After a cut, do not look for what you missed: the new connection starts with the whole state again.
- When `flight` is `null`, erase the path too.

A change of the token, the port or the pace in the settings also closes the connection.

## Errors

When something is wrong, the answer has a status other than 200, and says why: `{"error": "bad_token"}`.

| Status | Error | What it means |
|---|---|---|
| 400 | `bad_request` | the request is not written as HTTP asks |
| 401 | `bad_token` | the token is missing or wrong: copy it again from the settings |
| 403 | `bad_host` | without a token, the API must be called by its IP address or a local name: see [Access](#access) |
| 404 | `no_flight` | there is no path to give outside a flight |
| 404 | `not_found` | this address does not exist: check its spelling |
| 405 | `bad_method` | only GET requests are answered |
| 431 | `too_long` | the headers of the request are too long |
| 503 | `too_many_clients` | 8 connections are already open: close one |

## Changes to come

Version 1 may receive new fields, new events and new phases. Write your app so that it ignores those it does not know, and it
will keep working. A change that could break it would get a new address, starting with `/v2`.

## Without the simulator

You can replay a recorded flight to work on your app, on any computer. This needs the source code of FlightDeck Link and
[Rust](https://www.rust-lang.org/tools/install), the language it is written in. In the folder of the source code, on a Mac or on
Linux:

```
FLIGHTDECK_TOKEN=test cargo run --example replay -- vol-20261231-110312.csv 10
```

In PowerShell, on Windows:

```
$env:FLIGHTDECK_TOKEN="test"; cargo run --example replay -- vol-20261231-110312.csv 10
```

The token is then `test`, and `10` replays the flight ten times faster.

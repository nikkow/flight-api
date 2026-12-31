# The API, version 1

FlightDeck Link tells about the current flight over HTTP on the local network, on port 47800 unless its
[settings](settings.md) say otherwise. It only reads: nothing here acts on the simulator.

## Access

Every request needs the token of the program, copied from its settings:

```
Authorization: Bearer <token>
```

The token is never accepted in the address, and no CORS header is sent: a web page cannot call the API.

When "Ask for a token" is off in the settings, the whole local network can read the flight. No token is then needed, and one
that is sent is ignored. The address called must be an IP address, a name without a dot, or a name ending in `.local`,
`.lan`, `.home`, `.internal` or `.home.arpa`: otherwise a web page could reach the API under its own name.

The link is not encrypted. Anyone already on the network could read the token, so never open the port on the router.

A change of the port, the token or the pace in the settings closes the connections: open them again.

## The current flight

```
curl -H "Authorization: Bearer $TOKEN" http://192.168.1.50:47800/v1/flight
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

Outside a flight, the answer is `{"flight": null}`, with the same status 200.

| Field | Content |
|---|---|
| `id` | changes with each flight |
| `phase` | see below |
| `paused` | the simulator is paused |
| `started_at` | when the aircraft was loaded, UTC |
| `departed_at` | when it first moved, UTC, or `null` |
| `position` | degrees, feet, knots; the heading is true, not magnetic |
| `aircraft` | the name of its type, or of its livery when the type is unknown, or `null` |
| `aircraft_type` | ICAO code, or `null` when unknown |
| `airline`, `flight_number` | as the aircraft fills them, or `null` |
| `departure`, `destination` | from the flight plan loaded in the simulator, or `null`; `name` is `null` for an unknown airport |
| `distance_left_nm` | along the route, 0 once landed at the destination, or `null` |
| `remaining_s` | an estimate in real seconds, the simulation rate included, or `null` |

What is unknown is `null`, never an empty text or 0. Time left is a duration because the simulator has its own clock:
add it to yours for an arrival time.

| Phase | Meaning |
|---|---|
| `gate` | loaded, not moved yet |
| `taxi` | on the ground, before take-off or after landing |
| `climb`, `cruise`, `descent` | in the air |
| `arrived` | landed, then parking brake set or engines off for 30 s |
| `interrupted` | back to the menu, or simulator closed |

A flight that has arrived or was interrupted is given for 5 more minutes, then `null`.

## The path

```
curl -H "Authorization: Bearer $TOKEN" http://192.168.1.50:47800/v1/flight/track
```

```json
{
  "id": "20261231-125035",
  "track": [[48.998458, 2.604232], [48.998392, 2.603166]],
  "ahead": [[49.785278, 2.368611], [51.4775, -0.461389]]
}
```

`track` is the path flown, the oldest point first, from the first movement. `ahead` is what is left of the plan, the
destination last, and is empty without a plan or after landing. Points are `[latitude, longitude]`. Outside a flight: 404
`no_flight`.

## Events

```
curl -N -H "Authorization: Bearer $TOKEN" http://192.168.1.50:47800/v1/events
```

The connection stays open and tells what changes, as
[server-sent events](https://html.spec.whatwg.org/multipage/server-sent-events.html):

| Event | Data | When |
|---|---|---|
| `flight` | as `/v1/flight` | on connection, in flight each second or at the pace of the settings (2, 5 or 10 s) and at each new `phase`, at least every 5 s otherwise |
| `track` | as `/v1/flight/track` | on connection in flight, and whenever it changes as a whole, at the same pace: replace yours |
| `point` | `{"id", "point": [lat, lon]}` | a point to add to `track`, at the same pace: several may come together |

- 15 seconds without any event: the connection is dead, open another one.
- Nothing missed is sent again. A new connection starts with the whole state.
- When `flight` is `null`, drop the track.

## Errors

The body is `{"error": "<reason>"}`.

| Status | Reason |
|---|---|
| 400 | `bad_request` |
| 401 | `bad_token` |
| 403 | `bad_host`: without a token, only for the local network |
| 404 | `no_flight`, `not_found` |
| 405 | `bad_method`: only GET |
| 431 | `too_long` |
| 503 | `too_many_clients`: 8 connections at most |

## Changes to come

Fields, events and phases may be added to version 1: ignore those you do not know. Anything else would become `/v2`.

## Without the simulator

A recorded flight can be served on any system, here ten times faster:

```
FLIGHTDECK_TOKEN=test cargo run --example replay -- vol-20261231-110312.csv 10
```

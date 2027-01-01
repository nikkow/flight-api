# Die API, Version 1

Dies ist die vollständige Liste dessen, was Ihre App fragen kann und was sie erhält. Wenn Sie noch nie eine API verwendet haben,
beginnen Sie mit den [ersten Schritten](start.md).

Es gibt vier Adressen, jeweils angehängt an die Adresse aus dem Fenster:

| Adresse | Was sie liefert |
|---|---|
| `/v1/flight` | den Flug in diesem Moment: Position, Phase, Flugzeug, Flughäfen, verbleibende Zeit |
| `/v1/flight/track` | die geflogene Strecke und den Rest des Flugplans, um sie auf einer Karte zu zeichnen |
| `/v1/events` | dieselben beiden, gesendet, sobald sie sich ändern |
| `/v1/messages` | spielt eine Audionachricht im Cockpit ab |

Um den Flug ab und zu anzuzeigen, fragen Sie `/v1/flight` ab. Um ihn live zu verfolgen, verwenden Sie `/v1/events`.

Nichts hier kann auf den Simulator einwirken: Der Flug wird nur gelesen, eine Nachricht nur gehört.

## Zugriff

Senden Sie das Token aus den [Einstellungen](settings.md) mit jeder Anfrage mit, in einem Header namens `Authorization`. Ein
Header ist eine Zeile mit Angaben, die die Anfrage neben ihrer Adresse begleitet:

```
Authorization: Bearer IHR_TOKEN
```

Das Token gehört nie in die Adresse selbst: Dort würde es abgelehnt.

- **Webseiten** können die API nicht aufrufen. Browser erlauben das nur, wenn das Programm zustimmt (mit CORS-Headern), und
  FlightDeck Link tut das nicht, damit keine Website, die Sie besuchen, Ihren Flug lesen kann.
- **Ohne Token**, wenn „Token verlangen“ in den Einstellungen aus ist, rufen Sie die API über ihre IP-Adresse (`192.168.1.50`)
  auf, über einen Namen ohne Punkt (`mein-pc`) oder über einen Namen, der auf `.local`, `.lan`, `.home`, `.internal` oder
  `.home.arpa` endet. Jeder andere Name wird abgelehnt.
- **Bleiben Sie zu Hause.** Die Übertragung ist nicht verschlüsselt, und jemand in Ihrem Netzwerk könnte das Token lesen. Öffnen
  Sie den Port nie in Ihrem Router, um die API aus dem Internet zu erreichen.

## Der aktuelle Flug

```
curl.exe -H "Authorization: Bearer IHR_TOKEN" http://192.168.1.50:47800/v1/flight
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

Außerhalb eines Fluges ist die Antwort `{"flight": null}`. Das ist kein Fehler: Es gibt nur keinen Flug, über den zu berichten
wäre.

| Feld | Inhalt |
|---|---|
| `id` | der Name dieses Fluges: Ändert er sich, hat ein anderer Flug begonnen |
| `phase` | siehe unten |
| `paused` | der Simulator ist pausiert |
| `started_at` | wann das Flugzeug geladen wurde, in Weltzeit (UTC) |
| `departed_at` | wann es sich zum ersten Mal bewegt hat, in Weltzeit, oder davor `null` |
| `position` | Breite und Länge in Grad, Höhe in Fuß, Geschwindigkeit über Grund in Knoten und Kurs in Grad ab dem geografischen (nicht magnetischen) Norden |
| `aircraft` | der Name des Flugzeugtyps, oder der Lackierung, wenn der Typ unbekannt ist, oder `null` |
| `aircraft_type` | das in der Luftfahrt übliche Kürzel des Typs (ICAO), etwa `B78X`, oder `null`, wenn unbekannt |
| `airline`, `flight_number` | Fluggesellschaft und Flugnummer, wie das Flugzeug sie angibt, oder `null` |
| `departure`, `destination` | Start und Ziel aus dem im Simulator geladenen Flugplan, oder `null`; `name` ist `null` bei einem unbekannten Flughafen |
| `distance_left_nm` | verbleibende Seemeilen entlang der Route, 0 nach der Landung am Ziel, oder `null` |
| `remaining_s` | geschätzte verbleibende Sekunden, oder `null`; wenn Sie die Zeit im Simulator beschleunigen, wird das berücksichtigt |

`null` bedeutet „unbekannt“. Ihre App muss damit rechnen: Ohne Flugplan ist zum Beispiel `destination` gleich `null`.

Um eine Ankunftszeit anzuzeigen, addieren Sie `remaining_s` zur aktuellen Uhrzeit Ihres eigenen Geräts. Die Uhr des Simulators
kann eine ganz andere Zeit zeigen.

Die `phase` ist eine von diesen:

| Phase | Bedeutung |
|---|---|
| `gate` | geladen, noch nicht bewegt |
| `taxi` | am Boden, vor dem Start oder nach der Landung |
| `climb`, `cruise`, `descent` | in der Luft: Steigflug, Reiseflug, Sinkflug |
| `arrived` | gelandet, danach Parkbremse gesetzt oder Triebwerke seit 30 s aus |
| `interrupted` | zurück im Menü, oder Simulator geschlossen |

Nach der Ankunft oder dem Abbruch eines Fluges erhalten Sie ihn noch 5 Minuten lang. Danach ist die Antwort `null`.

## Die Strecke

```
curl.exe -H "Authorization: Bearer IHR_TOKEN" http://192.168.1.50:47800/v1/flight/track
```

```json
{
  "id": "20261231-125035",
  "track": [[48.998458, 2.604232], [48.998392, 2.603166]],
  "ahead": [[49.785278, 2.368611], [51.4775, -0.461389]]
}
```

Jeder Punkt ist ein Paar, erst die Breite, dann die Länge. Verbinden Sie die Punkte, um eine Linie auf einer Karte zu zeichnen.

- `track` ist die bereits geflogene Strecke, von der ersten Bewegung bis jetzt.
- `ahead` ist der Rest des Flugplans bis zum Ziel. Ohne Flugplan oder nach der Landung ist er leer.

Außerhalb eines Fluges ist die Antwort der Fehler `no_flight` mit dem Status 404.

## Ereignisse

Bei den beiden vorigen Adressen muss Ihre App jedes Mal neu fragen. Hier fragt sie einmal, die Verbindung bleibt offen, und
FlightDeck Link sendet Neuigkeiten, sobald es sie gibt. Probieren Sie es aus: Die Zeilen laufen weiter, bis Sie Strg+C drücken.

```
curl.exe -N -H "Authorization: Bearer IHR_TOKEN" http://192.168.1.50:47800/v1/events
```

Jede Neuigkeit ist ein Ereignis: eine Zeile mit seinem Namen, eine Zeile mit seinen Daten, dann eine leere Zeile.

```
event: point
data: {"id":"20261231-125035","point":[48.998392,2.603166]}
```

Dieses Format heißt [Server-Sent Events](https://developer.mozilla.org/de/docs/Web/API/Server-sent_events). Viele Sprachen haben
eine Bibliothek dafür. In Python genügt dies:

```python
import json
import urllib.request

ADDRESS = "http://192.168.1.50:47800"
TOKEN = "IHR_TOKEN"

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
            print(flight["phase"] if flight else "Kein Flug")
```

Es gibt fünf Ereignisse:

| Ereignis | Was es enthält | Was damit zu tun ist |
|---|---|---|
| `flight` | dasselbe wie `/v1/flight` | den angezeigten Flug ersetzen |
| `track` | dasselbe wie `/v1/flight/track` | die ganze angezeigte Strecke ersetzen |
| `point` | einen neuen Punkt der Strecke | am Ende von `track` anfügen |
| `messages` | dasselbe wie `/v1/messages` | zeigen, ob eine Nachricht gesendet werden kann |
| `message` | wie eine [Audionachricht](#audionachrichten) geendet hat | es der Person sagen, die sie gesendet hat |

Beim Verbinden erhalten Sie den gesamten Stand. Im Flug kommen Neuigkeiten dann jede Sekunde, oder im Takt aus den Einstellungen.
Sonst kommt `flight` mindestens alle 5 Sekunden, auch wenn sich nichts ändert, um zu zeigen, dass die Verbindung lebt.

Drei Regeln machen eine App zuverlässig:

- Kommt 15 Sekunden lang nichts, ist die Verbindung verloren: Öffnen Sie eine neue. Das Beispiel oben endet in diesem Fall mit
  einem Fehler.
- Suchen Sie nach einer Unterbrechung nicht nach dem, was Sie verpasst haben: Die neue Verbindung beginnt wieder mit dem gesamten
  Stand.
- Wenn `flight` gleich `null` ist, löschen Sie auch die Strecke.

Auch eine Änderung des Tokens, des Ports oder des Takts in den Einstellungen schließt die Verbindung.

## Audionachrichten

Ihre App kann im Cockpit zu hören sein: Sie sendet eine kurze Aufnahme, und FlightDeck Link spielt sie nach einem Signalton auf dem
PC ab. Anfangs ist das aus: Schalten Sie es in den [Einstellungen](settings.md#nachrichten) ein, wo Sie auch Signalton,
Audioausgabe und Lautstärke wählen.

```
curl.exe -H "Authorization: Bearer IHR_TOKEN" --data-binary "@message.mp3" http://192.168.1.50:47800/v1/messages
```

```json
{ "id": "m-20270101-143205-1" }
```

Gesendet wird eine MP3-Datei oder eine WAV-Datei (PCM, 16 Bit), egal wie sie heißt:

- mono oder stereo, 8 bis 48 kHz; Stereo wird in Mono abgespielt;
- höchstens 30 Sekunden und 3 MB;
- in höchstens 10 Sekunden gesendet, mit ihrer Größe in einem Header `Content-Length`. `curl` und die meisten Bibliotheken fügen
  ihn selbst hinzu.

Die Antwort hat den Status 202 und kommt, wenn die Nachricht beginnt. Eine abgelehnte Nachricht wird nicht für später
aufgehoben: Senden Sie sie erneut, wenn sie noch wichtig ist.

Um vorher zu wissen, ob eine Nachricht angenommen würde, fragen Sie dieselbe Adresse ab, ohne etwas zu senden:

```json
{ "ready": false, "reason": "no_flight" }
```

`reason` ist `null`, wenn `ready` gleich `true` ist. Sonst ist es `messages_off`, `no_flight`, `no_output` oder `busy`, erklärt
bei den [Fehlern](#fehler). Das Ereignis `messages` meldet jede Änderung.

Wenn die Nachricht endet, sagt das Ereignis `message`, wie:

```
event: message
data: {"id":"m-20270101-143205-1","reason":null,"status":"played"}
```

`status` ist `played` (abgespielt) oder `failed` (gescheitert). Ist sie gescheitert, ist `reason` gleich `no_output`, wenn die
Ausgabe währenddessen getrennt wurde, oder `stopped`, wenn die Nachricht am PC gestoppt wurde. Wird eine Nachricht im Fenster
wiederholt, kommt kein Ereignis.

Nichts wird auf den Datenträger geschrieben. Die letzte Nachricht bleibt zum Wiederholen im Speicher, bis zur nächsten, bis zum
Ende des Fluges oder bis zum Schließen des Programms.

## Fehler

Wenn etwas nicht stimmt, hat die Antwort einen Status ab 400 und nennt den Grund: `{"error": "bad_token"}`.

| Status | Fehler | Was er bedeutet |
|---|---|---|
| 400 | `bad_request` | die Anfrage ist nicht so geschrieben, wie HTTP es verlangt, oder die Nachricht ist unvollständig |
| 401 | `bad_token` | das Token fehlt oder ist falsch: Kopieren Sie es noch einmal aus den Einstellungen |
| 403 | `bad_host` | ohne Token muss die API über ihre IP-Adresse oder einen lokalen Namen aufgerufen werden: siehe [Zugriff](#zugriff) |
| 403 | `messages_off` | Audionachrichten sind in den Einstellungen ausgeschaltet |
| 404 | `no_flight` | außerhalb eines Fluges gibt es keine Strecke |
| 404 | `not_found` | diese Adresse gibt es nicht: Prüfen Sie die Schreibweise |
| 405 | `bad_method` | diese Adresse beantwortet nur GET-Anfragen, und POST bei `/v1/messages` |
| 408 | `too_slow` | die Nachricht brauchte mehr als 10 Sekunden |
| 409 | `no_flight` | Nachrichten werden nur während eines Fluges abgespielt |
| 409 | `busy` | eine Nachricht wird schon abgespielt |
| 411 | `no_length` | der Header `Content-Length` fehlt |
| 413 | `message_too_long` | die Nachricht ist länger als 30 Sekunden oder größer als 3 MB |
| 415 | `bad_audio` | die Nachricht ist weder eine MP3- noch eine WAV-Datei der [erwarteten Art](#audionachrichten) |
| 431 | `too_long` | die Header der Anfrage sind zu lang |
| 503 | `no_output` | die für Nachrichten gewählte Ausgabe ist nicht angeschlossen |
| 503 | `too_many_clients` | 8 Verbindungen sind schon offen: Schließen Sie eine |

## Künftige Änderungen

Version 1 kann neue Felder, neue Ereignisse und neue Phasen erhalten. Schreiben Sie Ihre App so, dass sie Unbekanntes ignoriert,
dann funktioniert sie weiter. Eine Änderung, die sie stören könnte, bekäme eine neue Adresse, die mit `/v2` beginnt.

## Ohne den Simulator

Sie können einen aufgezeichneten Flug abspielen, um an Ihrer App zu arbeiten, auf jedem Computer. Dazu brauchen Sie den Quellcode
von FlightDeck Link und [Rust](https://www.rust-lang.org/tools/install), die Sprache, in der es geschrieben ist. Im Ordner des
Quellcodes, auf einem Mac oder unter Linux:

```
FLIGHTDECK_TOKEN=test cargo run --example replay -- vol-20261231-110312.csv 10
```

In PowerShell, unter Windows:

```
$env:FLIGHTDECK_TOKEN="test"; cargo run --example replay -- vol-20261231-110312.csv 10
```

Das Token ist dann `test`, und `10` spielt den Flug zehnmal schneller ab. Audionachrichten werden dort angenommen, aber nicht
abgespielt.

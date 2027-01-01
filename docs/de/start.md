# Erste Schritte

FlightDeck Link liest Ihren Flug im Simulator und gibt ihn an Ihre eigenen Apps weiter: ein Wanddisplay, ein Skript, eine
Hausautomation. Diese Seite führt Sie von einem ersten Versuch, ganz ohne Code, zu einem kleinen eigenen Programm.

## So funktioniert es

1. FlightDeck Link läuft auf dem PC des Simulators und verfolgt den Flug.
2. Ihre App, auf demselben PC oder auf einem anderen Gerät in Ihrem Heimnetz, stellt ihm eine Frage: „Wo ist der Flug?“
3. FlightDeck Link antwortet mit einem kurzen Text, den Programme leicht lesen können, in einem Format namens JSON.

Diese Art, einem Programm Fragen zu stellen, heißt API. Ihre hat eine **Adresse**, die im Fenster von FlightDeck Link steht, zum
Beispiel `http://192.168.1.50:47800`. Der erste Teil, `192.168.1.50`, ist Ihr PC im Netzwerk. Der zweite, `47800`, ist der
**Port**: die Tür des PCs, an der FlightDeck Link antwortet.

Ersetzen Sie in allen Beispielen `192.168.1.50:47800` durch die Adresse aus Ihrem Fenster.

## Im Browser ausprobieren

Ein Browser kann das Token nicht mitsenden, also das Passwort, das Ihren Flug schützt. Schalten Sie es nur für diesen Versuch
aus:

1. Öffnen Sie in FlightDeck Link die Einstellungen (das Zahnrad), entfernen Sie das Häkchen bei „Token verlangen“ und klicken Sie auf
   „Speichern“.
2. Öffnen Sie in einem Browser die Adresse aus Ihrem Fenster, gefolgt von `/v1/flight`: `http://192.168.1.50:47800/v1/flight`

Ohne laufenden Flug lesen Sie `{"flight":null}`: Es funktioniert, es gibt nur noch nichts zu berichten. Laden Sie einen Flug im
Simulator und laden Sie die Seite neu: Das Flugzeug, seine Position und seine Höhe sind da.

Setzen Sie danach das Häkchen bei „Token verlangen“ wieder und klicken Sie auf „Speichern“.

## Mit dem Token fragen

Das Token ist eine lange Folge aus Buchstaben und Ziffern, die FlightDeck Link erzeugt. Ihre App sendet es mit jeder Frage mit,
um zu zeigen, dass sie den Flug lesen darf. Um Ihres zu erhalten, öffnen Sie die Einstellungen (das Zahnrad) und klicken Sie auf „Token
kopieren“.

Windows hat ein Werkzeug, um Fragen über die Tastatur zu stellen: `curl.exe`. Öffnen Sie PowerShell über das Startmenü und geben
Sie dies in einer Zeile ein, mit Ihrer Adresse und mit Ihrem Token anstelle von `IHR_TOKEN`:

```
curl.exe -H "Authorization: Bearer IHR_TOKEN" http://192.168.1.50:47800/v1/flight
```

Sie erhalten dieselbe Antwort wie im Browser. Auf einem Mac oder unter Linux schreiben Sie `curl` statt `curl.exe`.

## Ihr erstes Programm

Dieses hier ist in [Python](https://www.python.org/) geschrieben und braucht sonst nichts. Speichern Sie es als `flight.py`, mit
Ihrer Adresse und Ihrem Token am Anfang. Öffnen Sie dann PowerShell im Ordner dieser Datei und starten Sie `python flight.py`:

```python
import json
import urllib.request

ADDRESS = "http://192.168.1.50:47800"
TOKEN = "IHR_TOKEN"

question = urllib.request.Request(
    ADDRESS + "/v1/flight",
    headers={"Authorization": "Bearer " + TOKEN},
)
with urllib.request.urlopen(question) as answer:
    flight = json.load(answer)["flight"]

if flight is None:
    print("Zurzeit kein Flug")
else:
    print("Phase:", flight["phase"])
    print("Höhe:", flight["position"]["altitude_ft"], "Fuß")
```

Jede andere Sprache, die eine Webadresse öffnen kann, eignet sich auch. Die Ausnahme ist der Code einer Webseite: Browser lassen
ihn die API nicht lesen. Lassen Sie ein eigenes Programm fragen und die Antwort an die Seite weitergeben.

## Wenn es nicht funktioniert

| Was Sie sehen | Was zu tun ist |
|---|---|
| Gar keine Antwort, von einem anderen Gerät aus | Prüfen Sie, ob es im selben Netzwerk ist wie der PC und ob die Windows-Firewall FlightDeck Link in privaten Netzwerken zulässt. |
| Gar keine Antwort, auch nicht auf dem PC | Prüfen Sie, ob FlightDeck Link geöffnet ist und ob die Adresse die aus seinem Fenster ist. |
| `bad_token` | Das Token fehlt oder ist falsch. Kopieren Sie es noch einmal aus den Einstellungen. |
| `bad_host` | Verwenden Sie die Adresse aus dem Fenster, mit ihren Ziffern. |
| `{"flight":null}` | Kein laufender Flug. Laden Sie einen im Simulator und prüfen Sie, ob das Fenster ihn anzeigt. |

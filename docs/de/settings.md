# Einstellungen

Klicken Sie im Fenster von FlightDeck Link auf das Zahnrad. Ihre Auswahl wird übernommen, wenn Sie auf „Speichern“ klicken,
und gilt sofort: Sie müssen nichts neu starten. Die Audionachrichten haben einen eigenen Reiter,
[Nachrichten](#nachrichten). Alles andere steht unter „Allgemein“.

Sie können alles so lassen, wie es ist. Das ist anfangs für Sie eingestellt:

| Einstellung | Anfangs |
|---|---|
| Token verlangen | ein |
| Port | 47800 |
| Flug senden alle | 1 s |
| Flüge aufzeichnen | ein, neben dem Programm |
| Beim Start prüfen | ein |
| Auch Vorabversionen erhalten | aus |
| Sprache | die von Windows |
| Audionachrichten aktivieren | aus |

## Zugriff

**Token verlangen.** Das Token ist ein Passwort für Ihre Apps: Wer es nicht mitsendet, erhält keine Antwort. Lassen Sie dies
eingeschaltet, außer Sie vertrauen jedem Gerät in Ihrem Netzwerk. Ist es aus, kann jedes davon Ihren Flug lesen.

FlightDeck Link erzeugt das Token selbst und zeigt nur dessen Anfang:

- das Auge zeigt es ganz;
- „Token kopieren“ kopiert es, bereit zum Einfügen in Ihre App;
- der runde Pfeil ersetzt es, zum Beispiel wenn jemand es gesehen hat. Ihre Apps erhalten den Flug dann nicht mehr, bis Sie
  ihnen das neue geben.

## Netzwerk

**Port.** Auf einem PC laufen viele Programme, die im Netzwerk antworten. Der Port ist die Nummer, die sie unterscheidet, und das
Ende der Adresse im Fenster. Ändern Sie ihn nur, wenn das Fenster meldet, dass er schon belegt ist: Wählen Sie eine andere Zahl
bis 65535, zum Beispiel 47801. Tragen Sie dann die neue Adresse in Ihren Apps ein.

**Flug senden alle.** Manche Apps bleiben verbunden und erhalten den Flug laufend, statt immer wieder zu fragen. Dies ist die
Zeit zwischen zwei Sendungen: 1, 2, 5 oder 10 Sekunden. Eine Sekunde ergibt die flüssigste Bewegung auf einer Karte. Wählen Sie
mehr für ein langsames Gerät. Eine neue Flugphase, etwa der Beginn des Sinkflugs, wird immer sofort gesendet.

Wenn Sie das Token, den Port oder diesen Takt ändern, werden verbundene Apps getrennt und müssen sich neu verbinden.

## Aufzeichnungen

**Flüge aufzeichnen.** FlightDeck Link schreibt alles, was es liest, einmal pro Sekunde in eine Datei namens `vol-<date>.csv`.
Sie können sie in einer Tabellenkalkulation wie Excel öffnen, um zum Beispiel die Höhe eines Fluges zu zeichnen. Vom Öffnen bis
zum Schließen des Programms entsteht eine einzige Datei.

Im Fenster öffnet ein Ordnersymbol ihren Speicherort. „Durchsuchen“ wählt einen anderen. Wenn Sie ihn ändern, beginnt dort eine neue Datei.

Ist der Datenträger voll oder getrennt, stoppt die Aufzeichnung, aber Ihre Apps erhalten den Flug weiterhin.

## Updates

**Beim Start prüfen.** FlightDeck Link fragt GitHub, die Website, auf der es veröffentlicht wird, ob es eine neuere Version gibt.
Wenn ja, erscheint ein Link im Fenster. Ohne Sie wird nichts heruntergeladen oder installiert. „Prüfen“ fragt sofort nach.

**Auch Vorabversionen erhalten.** Vorabversionen werden noch getestet. Sie erhalten Neues früher, aber sie können instabil sein:
Bevorzugen Sie für einen wichtigen Flug eine stabile Version.

## Sprache

Das Fenster gibt es auf Deutsch, Englisch und Französisch. Anfangs folgt es Windows, oder ist auf Englisch, wenn Windows eine
andere Sprache hat. Was Ihre Apps erhalten, ändert sich mit der Sprache nicht.

## Nachrichten

**Audionachrichten aktivieren.** Ihre Apps können eine kurze Audionachricht senden, die auf diesem PC zu hören ist, aber nur
während eines Fluges: Sonst, und wenn diese Wahl aus ist, werden Nachrichten abgelehnt. Dafür ist das Token nötig: Ohne es könnte jeder in Ihrem Netzwerk in Ihrem Cockpit zu hören sein. Schalten Sie das Token
aus, sind auch die Nachrichten aus.

**Signalton.** Was kurz vor einer Nachricht zu hören ist: nichts, ein Ton, zwei, oder eine kurze Melodie. Die Schaltfläche daneben
spielt ihn über die Ausgabe und in der Lautstärke ab, die Sie gewählt haben.

**Audioausgabe.** Das Headset oder die Lautsprecher, wo die Nachrichten zu hören sind. Anfangs ist es die Ausgabe, die Windows
verwendet. Ist die gewählte nicht angeschlossen, erscheint sie in Orange, und Nachrichten werden abgelehnt, bis sie wieder da
ist: Sie werden nie woanders abgespielt.

**Lautstärke.** Nur die des Signaltons und der Nachrichten. Leise und laute Aufnahmen werden zuerst auf etwa dasselbe Niveau
gebracht.

Im Hauptfenster zeigt eine Zeile, ob eine Nachricht läuft. Sie können sie dort stoppen und danach die letzte bis zum Ende des
Fluges wiederholen.

## Wenn die Einstellungen unlesbar sind

FlightDeck Link meldet dies beim Öffnen. Die Einstellungen stehen in dieser Datei:

```
%LOCALAPPDATA%\flightdeck-link\settings.json
```

Fügen Sie diese Zeile in die Adressleiste des Datei-Explorers ein, um sie zu finden. Löschen Sie die Datei und öffnen Sie
FlightDeck Link erneut: Alle Einstellungen haben wieder ihren Anfangswert, mit einem neuen Token zum Kopieren in Ihre Apps.

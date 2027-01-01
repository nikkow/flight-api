# Settings

Press the gear in the window of FlightDeck Link. Your choices are kept when you press "Save", and apply at once: there is
nothing to restart. The audio messages have their own tab, [Messages](#messages). Everything else is under "General".

You can leave everything as it is. These are the choices made for you at first:

| Setting | At first |
|---|---|
| Ask for a token | on |
| Port | 47800 |
| Send flight every | 1 s |
| Record the flights | on, next to the program |
| Check at startup | on |
| Also get pre-releases | off |
| Language | the one of Windows |
| Turn on audio messages | off |

## Access

**Ask for a token.** The token is a password for your apps: those that do not send it get no answer. Leave this on, unless you
trust every device on your network. When it is off, any of them can read your flight.

FlightDeck Link makes the token by itself, and shows only its beginning:

- the eye shows it whole;
- "Copy the token" copies it, ready to paste in your app;
- the round arrow replaces it, for example if someone saw it. Your apps then stop receiving the flight until you give them the
  new one.

## Network

**Port.** A PC runs many programs that answer on the network. The port is the number that tells them apart, and the last part
of the address in the window. Change it only when the window says that it is already in use: pick another number, up to 65535,
for example 47801. Then put the new address in your apps.

**Send flight every.** Some apps stay connected and receive the flight as it moves, instead of asking again and again. This is
the time between two updates: 1, 2, 5 or 10 seconds. One second gives the smoothest movement on a map. Choose more for a slow
device. A new phase of the flight, such as the start of the descent, is always sent at once.

When you change the token, the port or this pace, connected apps are cut off and have to connect again.

## Recordings

**Record the flights.** FlightDeck Link writes everything it reads, once a second, in a file named `vol-<date>.csv`. You can
open it in a spreadsheet such as Excel, for example to draw the altitude of a flight. There is one file from the moment you
open the program until you close it.

In the window, the folder icon opens the place where these files are. "Browse" chooses another. When you change it, a new file starts there.

If the disk is full or unplugged, the recording stops, but your apps still receive the flight.

## Updates

**Check at startup.** FlightDeck Link asks GitHub, the site where it is published, whether there is a newer version. If so, a
link shows in the window. Nothing is downloaded or installed without you. "Check" asks right now.

**Also get pre-releases.** Pre-releases are versions still being tested. You get what is new earlier, but they may be unstable:
for an important flight, prefer a stable version.

## Language

The window is in French, English or German. At first it follows Windows, or is in English when Windows is in another language.
What your apps receive does not change with the language.

## Messages

**Turn on audio messages.** Your apps can send a short audio message, heard on this PC. It is heard only during a flight: at any
other time, and when this is off, messages are refused. This needs the token:
without it, anyone on your network could be heard in your cockpit. When you turn the token off, the messages are off too.

**Chime.** What is heard just before a message: nothing, one tone, two, or a short melody. The button beside it plays the chime
through the output and at the volume chosen below.

**Audio output.** The headset or the speakers where the messages are heard. At first it is the output Windows uses. If the one
you chose is unplugged, it shows in orange and the messages are refused until it is back: they are never played elsewhere.

**Volume.** That of the chime and of the messages only. Quiet and loud recordings are brought to about the same level first.

In the main window, a line shows whether a message is playing. You can stop it there, then hear the last one again until the end
of the flight.

## If the settings cannot be read

FlightDeck Link says so when it opens. The settings are in this file:

```
%LOCALAPPDATA%\flightdeck-link\settings.json
```

Paste this line in the address bar of the File Explorer to find it. Delete the file, then open FlightDeck Link again: every
setting is back to its first value, with a new token to copy into your apps.

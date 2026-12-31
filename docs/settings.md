# Settings

The "Settings" button of the window opens them. Nothing changes before "Save"; everything then applies at once, without a
restart.

| Setting | At first |
|---|---|
| Ask for a token | on |
| Port | 47800 |
| Send flight every | 1 s |
| Record the flights | on, next to the program |
| Check at startup | on |
| Also get pre-releases | off |
| Language | the one of Windows |

## Access

**Ask for a token**: an app must show the token of the program to read the flight. Without it, any device on the network can
read your flight.

The token is made at the first start. It is hidden: the eye shows it, "Copy the token" copies it for your app. The round
arrow makes a new one, after a confirmation. Your connected displays then lose the flight until the new token is entered
there.

## Network

**Port**: from 1 to 65535. Choose another one when the window says that it is already in use, then enter it in your connected
displays.

**Send flight every**: 1, 2, 5 or 10 seconds. It sets how often the events of the API are sent. A new phase of the flight is
sent without waiting for its turn.

Changing the token, the port or this pace closes the connections: your displays have to connect again.

## Recordings

**Record the flights**: the program writes a line per second in `vol-<date>.csv`, from its start until it is closed. "Browse"
chooses the folder. A change here starts a new file.

When the file cannot be written, a full disk for example, the recording stops and the flight is still followed.

## Updates

**Check at startup**: the program asks GitHub whether a newer version is published, and shows a link to it. It downloads and
installs nothing by itself. "Check" asks at once.

**Also get pre-releases**: offers the versions still being tested too. They may be unstable: for an important flight, prefer a
stable version.

## Language

French, English or German. Until you choose one, the window follows Windows, or is in English when Windows is in another
language. The API and the CSV files stay the same in every language.

## Where they are kept

In `%LOCALAPPDATA%\flightdeck-link\settings.json`: a new version of the program finds them again. If the program says that
this file cannot be read, delete it and start the program again. Every setting is then back to its first value, with a new
token.

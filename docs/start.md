# First steps

FlightDeck Link reads your flight in the simulator and hands it to your own apps: a wall display, a script, a home automation
system. This page goes from a first try, without writing any code, to a small program of your own.

## How it works

1. FlightDeck Link runs on the PC of the simulator and follows the flight.
2. Your app, on the same PC or on another device of your home network, asks it a question: "where is the flight?"
3. FlightDeck Link answers with a short text that programs read easily, in a format called JSON.

This way of asking questions to a program is called an API. Yours is at an **address**, shown in the window of FlightDeck Link,
such as `http://192.168.1.50:47800`. The first part, `192.168.1.50`, is your PC on the network. The second, `47800`, is the
**port**: the door of the PC that FlightDeck Link listens at.

In all the examples, replace `192.168.1.50:47800` with the address your window shows.

## Try it in your browser

A browser cannot send the token, the password that protects your flight. So for this try only, turn it off:

1. In FlightDeck Link, open the settings (the gear), untick "Ask for a token", then "Save".
2. In a browser, open the address of your window followed by `/v1/flight`: `http://192.168.1.50:47800/v1/flight`

Without a flight in progress, you read `{"flight":null}`: it works, there is just nothing to tell yet. Load a flight in the
simulator, then reload the page: the aircraft, its position and its altitude are there.

Once done, tick "Ask for a token" again, then "Save".

## Ask with the token

The token is a long series of letters and digits, made by FlightDeck Link. Your app sends it with each question, to prove that
it may read the flight. To get yours, open the settings (the gear) and press "Copy the token".

Windows has a tool to ask questions from the keyboard, `curl.exe`. Open PowerShell from the Start menu and type this on one
line, with your address, and your token in place of `YOUR_TOKEN`:

```
curl.exe -H "Authorization: Bearer YOUR_TOKEN" http://192.168.1.50:47800/v1/flight
```

You get the same answer as in the browser. On a Mac or on Linux, write `curl` instead of `curl.exe`.

## Your first program

This one is in [Python](https://www.python.org/), and needs nothing else. Save it as `flight.py`, put your address and your
token at the top. Then open PowerShell in the folder of this file and run `python flight.py`:

```python
import json
import urllib.request

ADDRESS = "http://192.168.1.50:47800"
TOKEN = "YOUR_TOKEN"

question = urllib.request.Request(
    ADDRESS + "/v1/flight",
    headers={"Authorization": "Bearer " + TOKEN},
)
with urllib.request.urlopen(question) as answer:
    flight = json.load(answer)["flight"]

if flight is None:
    print("No flight at the moment")
else:
    print("Phase:", flight["phase"])
    print("Altitude:", flight["position"]["altitude_ft"], "ft")
```

Any other language that can open a web address will do. The exception is the code of a web page: browsers do not let it read the
API. Let a program on your side ask, and give the answer to the page.

## When it does not work

| What you see | What to do |
|---|---|
| No answer at all, from another device | Check that it is on the same network as the PC, and that the firewall of Windows allows FlightDeck Link on private networks. |
| No answer at all, even on the PC | Check that FlightDeck Link is open, and that the address is the one in its window. |
| `bad_token` | The token is missing or wrong. Copy it again from the settings. |
| `bad_host` | Use the address shown in the window, with its digits. |
| `{"flight":null}` | No flight in progress. Load one in the simulator, and check that the window shows it. |

"""Writes data/airports.txt from the airports.csv of OurAirports (public domain).

    curl -O https://davidmegginson.github.io/ourairports-data/airports.csv
    python3 data/airports.py airports.csv
"""

import csv
import re
import sys
from collections import Counter
from pathlib import Path

# OurAirports makes these up for the fields that have no code: FR-0123.
MADE_UP = re.compile(r"[A-Z]{2}-")
CODE = re.compile(r"[A-Z0-9]{2,8}")
SIZES = ["large_airport", "medium_airport", "small_airport", "seaplane_base", "heliport", "balloonport", "closed"]


def short(name):
    """The name without the "International Airport" that nearly all of them end with."""
    name = " ".join(name.split())
    return re.sub(r"( International)? Airport$", "", name)


with open(sys.argv[1], encoding="utf-8") as file:
    # A code used twice goes to the field in use, then to the largest.
    fields = sorted(csv.DictReader(file), key=lambda field: SIZES.index(field["type"]))

names = {}
for column in ("icao_code", "ident", "gps_code"):
    for field in fields:
        if CODE.fullmatch(field[column]) and not MADE_UP.match(field[column]):
            names.setdefault(field[column], short(field["name"]))

# Two countries can give the same local code: such a code names nothing.
uses = Counter(field["local_code"] for field in fields)
for field in fields:
    code = field["local_code"]
    if CODE.fullmatch(code) and len(code) > 2 and uses[code] == 1:
        names.setdefault(code, short(field["name"]))

lines = [f"{code} {name}\n" for code, name in sorted(names.items()) if name]
Path(__file__).with_name("airports.txt").write_text("".join(lines), encoding="utf-8", newline="\n")

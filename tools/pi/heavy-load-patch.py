#!/usr/bin/env python3
"""Turns a saved patch into the heavy load-study patch, in place.

    python3 tools/pi/heavy-load-patch.py <patch.json>

Every FX bus gets Delay, Chorus (Flanger on buses 2 and 4) and Reverb, labeled as Auto Label
would; every internal instrument routes to a bus, plays up to 64 voices, and the Synth, FM and
Plucked ones add 4 Unison copies, Vibrato and Glide. Slot types, samples, layers and System settings stay as they were, so starting
from the factory patch gives the same heavy patch every time. It is a study patch for the load
ramp (docs/workflows/pi-development-and-profiling.md), not a factory preset.
"""
import json
import sys

INTERNAL = {"synth", "fm", "pluck", "drum", "sampler"}
OSCILLATORS = {"synth", "fm", "pluck"}


def bus_fx(bus_index):
    modulation = "flanger" if bus_index % 2 else "chorus"
    return {
        "slot1": {"type": "delay", "delay": {"mixPct": 40, "feedback": 0.5}},
        "slot2": {"type": modulation, modulation: {"mixPct": 50}},
        "slot3": {"type": "reverb", "reverb": {"mixPct": 35, "decay": 0.9}},
        # The label Auto Label gives these slots, so the bus names what it plays.
        "name": f"Delay+{modulation.capitalize()}+Reverb",
        "autoName": True,
    }


def make_heavy(document):
    config = document["runtimeConfig"]
    for index, bus in enumerate(config["mixer"]["buses"]):
        bus.update(bus_fx(index))
    for index, instrument in enumerate(config["instruments"]):
        kind = instrument.get("type")
        if kind not in INTERNAL:
            continue
        instrument.setdefault("mixer", {})["route"] = f"fx_bus_{index % 4 + 1}"
        instrument["maxVoices"] = 64
        if kind in OSCILLATORS:
            instrument["unison"] = {"voices": 4, "detuneCents": 20}
            instrument.setdefault("vibrato", {})["enabled"] = True
            instrument["glide"] = {"timeMs": 200, "mode": "always"}
    return document


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    path = sys.argv[1]
    with open(path, encoding="utf-8") as source:
        document = json.load(source)
    with open(path, "w", encoding="utf-8") as target:
        json.dump(make_heavy(document), target, separators=(",", ":"))


if __name__ == "__main__":
    main()

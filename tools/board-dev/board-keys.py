"""Virtual uinput keyboard that drives the instrument menu on a board (run as root).

usage: board-keys.py <usb|bt> <mark-log> <label> "<steps>" [seconds]
steps: space-separated tokens: a key name with an optional *N repeat, wait:<s>, gap:<s> (pause after
each tap, default 0.12; taps within a *N repeat follow each other after at most 0.03), hold:<key>:<s> (holds one key down that long), or mark:<name> (writes
"<uptime> <label>_<name>" to the mark log), or random:<seed> (600 random taps seeded with seed + the repeat number: grid keys with
and without Alt, the dials, Back, Play, Shift and Fn chords and short holds). A key may be a chord like
alt+r: the modifiers are held around each tap. Grid keys use their US keycaps (4..0 -,
r..p [, f..l ; ', c..m , . /). With seconds, the steps repeat until that much time has passed.
"""
import fcntl
import os
import random
import struct
import sys
import time

KEYS = {"esc": 1, "enter": 28, "space": 57, "shift": 42, "ctrl": 29, "up": 103, "down": 108,
        "left": 105, "right": 106, "1": 2, "2": 3, "3": 4, "q": 16, "w": 17, "e": 18, "a": 30,
        "s": 31, "d": 32, "alt": 56, "backspace": 14, "rctrl": 97}
GRID_ROWS = {5: "4567890-", 19: "rtyuiop[", 33: "fghjkl;'", 46: "cvbnm,./"}
KEYS.update({key: first + column for first, row in GRID_ROWS.items() for column, key in enumerate(row)})
EV_SYN, EV_KEY = 0, 1
UI_SET_EVBIT, UI_SET_KEYBIT, UI_DEV_CREATE, UI_DEV_DESTROY = 0x40045564, 0x40045565, 0x5501, 0x5502
BUS = {"usb": 0x03, "bt": 0x05}


def random_taps(seed):
    rng = random.Random(seed)
    grid = [key for row in GRID_ROWS.values() for key in row]
    nav = ["up", "down", "left", "right", "enter", "esc"]

    def tap():
        roll = rng.random()
        if roll < 0.35:
            return rng.choice(grid) if rng.random() < 0.7 else f"alt+{rng.choice(grid)}"
        if roll < 0.7:
            return rng.choice(nav)
        if roll < 0.82:
            return rng.choice("123qweasd")
        if roll < 0.85:
            return "space"
        if roll < 0.95:
            return f"{rng.choice(['shift', 'ctrl', 'shift+ctrl'])}+{rng.choice(grid + nav)}"
        return f"hold:{rng.choice(grid)}:{rng.choice([0.2, 0.4, 0.8])}"
    return [tap() for _ in range(600)]


def emit(fd, kind, code, value):
    os.write(fd, struct.pack("llHHi", 0, 0, kind, code, value))


def main():
    bus, log, label, steps = sys.argv[1:5]
    seconds = float(sys.argv[5]) if len(sys.argv) > 5 else 0.0
    fd = os.open("/dev/uinput", os.O_WRONLY | os.O_NONBLOCK)
    fcntl.ioctl(fd, UI_SET_EVBIT, EV_KEY)
    for code in range(1, 256):
        fcntl.ioctl(fd, UI_SET_KEYBIT, code)
    name = b"Octessera Test Keyboard".ljust(80, b"\0")
    os.write(fd, name + struct.pack("HHHHi", BUS[bus], 0x1209, 0x0001, 1, 0) + b"\0" * (64 * 4 * 4))
    fcntl.ioctl(fd, UI_DEV_CREATE)
    time.sleep(3.0)
    gap = 0.12
    end = time.monotonic() + seconds
    for loop in range(1_000_000):
        tokens = [tap for token in steps.split()
                  for tap in (random_taps(int(token[7:]) + loop) if token.startswith("random:") else [token])]
        for token in tokens:
            kind, _, value = token.partition(":")
            if kind == "wait":
                time.sleep(float(value))
            elif kind == "gap":
                gap = float(value)
            elif kind == "hold":
                key, _, held_seconds = value.rpartition(":")
                emit(fd, EV_KEY, KEYS[key], 1)
                emit(fd, EV_SYN, 0, 0)
                time.sleep(float(held_seconds))
                emit(fd, EV_KEY, KEYS[key], 0)
                emit(fd, EV_SYN, 0, 0)
                time.sleep(gap)
            elif kind == "mark":
                with open(log, "a") as out:
                    out.write(f"{open('/proc/uptime').read().split()[0]} {label}_{value}\n")
            else:
                chord, _, count = token.partition("*")
                *held, key = chord.split("+")
                repeats = int(count or 1)
                for repeat in range(repeats):
                    for name in held:
                        emit(fd, EV_KEY, KEYS[name], 1)
                        emit(fd, EV_SYN, 0, 0)
                        time.sleep(0.03)
                    emit(fd, EV_KEY, KEYS[key], 1)
                    emit(fd, EV_SYN, 0, 0)
                    time.sleep(0.03)
                    emit(fd, EV_KEY, KEYS[key], 0)
                    emit(fd, EV_SYN, 0, 0)
                    for name in reversed(held):
                        time.sleep(0.03)
                        emit(fd, EV_KEY, KEYS[name], 0)
                        emit(fd, EV_SYN, 0, 0)
                    time.sleep(gap if repeat == repeats - 1 else min(gap, 0.03))
        if time.monotonic() >= end:
            break
    time.sleep(0.5)
    fcntl.ioctl(fd, UI_DEV_DESTROY)
    os.close(fd)


main()

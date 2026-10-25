#!/usr/bin/env python3
"""Capture the C++ pad on the wire, mode by mode, for the picopadii oracle.

For each input mode: start the usbmon recorder, switch the pad to the mode
with gamepadii (the reboot puts the enumeration in the capture), then ask
for a fixed list of button states. Each state has a timed window, so the
player only touches the pad: in keyboard mode the pad types into the
focused window, and the terminal echo is off for that reason.

Output, in OUT_DIR:
  <mode>.pcap      the usbmon capture of the bus (link type 220)
  markers.jsonl    one line per state: mode, label, GP2040-CE buttons, the
                   window start and end (wall clock, as usbmon uses)
  status-*.json    `gamepadii status --json` before and after

Run it in a terminal of its own:
  /usr/bin/python3 -I tools/oracle/capture_session.py OUT_DIR
"""

import argparse
import json
import os
import signal
import subprocess
import sys
import termios
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
GAMEPADII = Path.home() / "Projects/gamepadii/target/release/gamepadii"

# (label, GP2040-CE logical buttons held). Single buttons first, then the
# SOCD and diagonal cases. No S1+S2 combos: they are the default hotkeys.
STATES = [
    ("up", ["UP"]), ("down", ["DOWN"]), ("left", ["LEFT"]), ("right", ["RIGHT"]),
    ("b1", ["B1"]), ("b2", ["B2"]), ("b3", ["B3"]), ("b4", ["B4"]),
    ("l1", ["L1"]), ("r1", ["R1"]), ("l2", ["L2"]), ("r2", ["R2"]),
    ("s1", ["S1"]), ("s2", ["S2"]), ("l3", ["L3"]), ("r3", ["R3"]),
    ("a1", ["A1"]), ("a2", ["A2"]),
    ("up+left", ["UP", "LEFT"]), ("down+right", ["DOWN", "RIGHT"]),
    ("socd left+right", ["LEFT", "RIGHT"]), ("socd up+down", ["UP", "DOWN"]),
    ("b1+b2+b3+b4", ["B1", "B2", "B3", "B4"]),
]

# The labels printed on the pad: Xbox / PlayStation.
PAD_LABELS = {
    "B1": "A / Cross", "B2": "B / Circle", "B3": "X / Square", "B4": "Y / Triangle",
    "L1": "LB / L1", "R1": "RB / R1", "L2": "LT / L2", "R2": "RT / R2",
    "S1": "Back / Select", "S2": "Start", "L3": "LS / L3", "R3": "RS / R3",
    "A1": "Guide / PS", "A2": "A2 (Capture)",
}

LEAD = 2.0    # seconds to get the buttons down
WINDOW = 1.0   # seconds of steady state that the marker covers
RELEASE = 1.5  # seconds to let go; the last 0.5 s is a neutral window


def say(msg):
    print(msg, flush=True)


def countdown(text, seconds):
    end = time.monotonic() + seconds
    while (left := end - time.monotonic()) > 0:
        print(f"\r  {text} {left:3.1f}s ", end="", flush=True)
        time.sleep(min(0.1, left))
    print("\r" + " " * 60 + "\r", end="", flush=True)


def status():
    out = subprocess.run([GAMEPADII, "--json", "status"], capture_output=True, text=True, check=True)
    return json.loads(out.stdout)


def pad(st):
    devs = st.get("devices") or []
    if len(devs) != 1:
        sys.exit(f"expected one pad on USB, found {len(devs)}")
    return devs[0]


def wait_for_mode(mode, timeout=20.0):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        try:
            d = pad(status())
            if d.get("mode") == mode or (mode == "generic" and d.get("mode") in ("generic", "hid")):
                return d
        except (subprocess.CalledProcessError, SystemExit, json.JSONDecodeError):
            pass
        time.sleep(0.5)
    sys.exit(f"the pad did not come back in mode {mode}")


def capture_mode(mode, bus, out_dir, markers):
    pcap = out_dir / f"{mode}.pcap"
    rec = subprocess.Popen([sys.executable, "-I", str(HERE / "usbmon_record.py"), str(bus), str(pcap)],
                           stderr=subprocess.PIPE, text=True)
    rec.stderr.readline()  # "recording"
    try:
        say(f"\n== {mode}: switching the pad (it reboots) ==")
        subprocess.run([GAMEPADII, "mode", mode], check=True, stdout=subprocess.DEVNULL)
        wait_for_mode(mode)
        time.sleep(2.0)  # let the host driver finish its own requests
        for label, buttons in STATES:
            say(f"\nNEXT: hold {' + '.join(PAD_LABELS.get(b, b) for b in buttons)}  [{' + '.join(buttons)}]")
            countdown("press and hold in", LEAD)
            t0 = time.time()
            countdown("HOLD", WINDOW)
            t1 = time.time()
            say("  release")
            countdown("let go", RELEASE - 0.5)
            n0 = time.time()
            time.sleep(0.5)
            n1 = time.time()
            markers.write(json.dumps({"mode": mode, "label": label, "buttons": buttons, "t0": t0, "t1": t1}) + "\n")
            markers.write(json.dumps({"mode": mode, "label": "neutral", "buttons": [], "t0": n0, "t1": n1}) + "\n")
            markers.flush()
    finally:
        rec.send_signal(signal.SIGINT)
        say(f"  {mode}: {rec.communicate()[1].strip()} -> {pcap}")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("out_dir", type=Path)
    ap.add_argument("--modes", default="xinput,generic,keyboard")
    args = ap.parse_args()
    modes = args.modes.split(",")
    args.out_dir.mkdir(parents=True, exist_ok=True)

    before = status()
    first = pad(before)
    (args.out_dir / "status-before.json").write_text(json.dumps(before, indent=2) + "\n")
    bus = first["bus"]
    if not os.access(f"/dev/usbmon{bus}", os.R_OK):
        sys.exit(f"no read access to /dev/usbmon{bus}")

    say(f"Pad on bus {bus}, now in mode {first['mode']}. Modes to capture: {', '.join(modes)}.")
    say(f"{len(STATES)} states per mode, about {len(STATES) * (LEAD + WINDOW + RELEASE) / 60:.0f} min each.")
    say("Only touch the pad. Skip a button the pad does not have by holding nothing.")

    fd = sys.stdin.fileno() if sys.stdin.isatty() else None
    saved = termios.tcgetattr(fd) if fd is not None else None
    if fd is not None:
        quiet = termios.tcgetattr(fd)
        quiet[3] &= ~(termios.ECHO | termios.ICANON)
        termios.tcsetattr(fd, termios.TCSANOW, quiet)
    try:
        with open(args.out_dir / "markers.jsonl", "a") as markers:
            for mode in modes:
                capture_mode(mode, bus, args.out_dir, markers)
    finally:
        if fd is not None:
            termios.tcflush(fd, termios.TCIFLUSH)  # drop what the pad typed
            termios.tcsetattr(fd, termios.TCSANOW, saved)
        if first["mode"] not in modes[-1:]:
            say(f"\nputting the pad back in mode {first['mode']}")
            subprocess.run([GAMEPADII, "mode", first["mode"]], stdout=subprocess.DEVNULL)
        (args.out_dir / "status-after.json").write_text(json.dumps(status(), indent=2) + "\n")
    say("\ndone")


if __name__ == "__main__":
    main()

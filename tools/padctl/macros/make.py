#!/usr/bin/env python3
"""Writes the macro files of the macro round (M7 phase 2, docs/m7-plan.md)
for `padctl macros put`.

    python3 -I tools/padctl/macros/make.py

The files go next to this script. A file is a macros section
(configuration §7.1.1): `{0: 1, 1: [macro, ...]}`; a macro is
`{0: [step, ...], ?1: true (repeat), ?2: 1 (again: queue)}`; a step is
`[buttons, dpad, hold_ms]` or `[buttons, dpad, hold_ms, wait_ms]`. Bit n
of `buttons` is the Button code n (0 South, 2 West, 3 North); the dpad
bits are 1 up, 2 down, 4 left, 8 right.

- `round.cbor`, the round's macros:
  - macro-0, slow: South 300 ms, wait 300; Right 300, wait 300; a pause
    of 300; South + Right 300. Once. 1.8 s.
  - macro-1, repeat: Up 300 ms, wait 300. While held.
  - macro-2, queue: South 300 ms, wait 300; Down 300. Once; a press
    while it plays queues one more play. 0.9 s.
  - macro-3, fireball: Down, Down + Right, Right + West, 17 ms each
    (padii-proto's fixture `macros-fireball.cbor`). 51 ms.
  - macro-4, Right 1000 ms: the SOCD step.
  - macro-5, long: South 300 ms, wait 300, eight times. 4.8 s.
- `other.cbor`: macro-0 only, North 300 ms: the edit that stops a
  macro.
"""

import pathlib

OUT = pathlib.Path(__file__).resolve().parent

SOUTH, WEST, NORTH = 1 << 0, 1 << 2, 1 << 3
UP, DOWN, RIGHT = 1, 2, 8


def head(major, n):
    if n < 24:
        return bytes([major << 5 | n])
    if n < 0x100:
        return bytes([major << 5 | 24, n])
    if n < 0x10000:
        return bytes([major << 5 | 25]) + n.to_bytes(2, "big")
    raise ValueError(n)


def cbor(v):
    if v is True:
        return b"\xf5"
    if isinstance(v, int):
        return head(0, v)
    if isinstance(v, list):
        return head(4, len(v)) + b"".join(cbor(x) for x in v)
    if isinstance(v, dict):
        return head(5, len(v)) + b"".join(cbor(k) + cbor(x) for k, x in v.items())
    raise TypeError(v)


def step(buttons, dpad, hold, wait=0):
    return [buttons, dpad, hold] + ([wait] if wait else [])


def macro(steps, repeat=False, queue=False):
    m = {0: steps}
    if repeat:
        m[1] = True
    if queue:
        m[2] = 1
    return m


def section(macros):
    return cbor({0: 1, 1: macros})


ROUND = [
    macro([step(SOUTH, 0, 300, 300), step(0, RIGHT, 300, 300), step(0, 0, 300), step(SOUTH, RIGHT, 300)]),
    macro([step(0, UP, 300, 300)], repeat=True),
    macro([step(SOUTH, 0, 300, 300), step(0, DOWN, 300)], queue=True),
    macro([step(0, DOWN, 17), step(0, DOWN | RIGHT, 17), step(WEST, RIGHT, 17)]),
    macro([step(0, RIGHT, 1000)]),
    macro([step(SOUTH, 0, 300, 300)] * 8),
]

OTHER = [macro([step(NORTH, 0, 300)])]


def main():
    for name, macros in [("round.cbor", ROUND), ("other.cbor", OTHER)]:
        b = section(macros)
        assert len(b) <= 512, (name, len(b))
        (OUT / name).write_bytes(b)
        print(f"{name}: {len(b)} bytes")


if __name__ == "__main__":
    main()

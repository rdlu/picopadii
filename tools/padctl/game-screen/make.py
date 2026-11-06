#!/usr/bin/env python3
"""Writes the game screen's example files for `padctl image put`
(design §6.8.8, the hardware round of step 4, docs/m7-plan.md).

    python3 -I tools/padctl/game-screen/make.py

The files go next to this script. The art is original: a needle and a
thread, drawn here from lines and curves. The labels are the Silksong
example of the design (gamepadii's), and a fighting game with positions.

- `silksong-labels.cbor`: 7 actions in the flow, Map and Pause in the
  history only. The inputs are the Button codes: 0 South (A), 2 West
  (X), 7 R2, 3 North (Y), 5 R1, 6 L2, 4 L1, 8 Select, 9 Start.
- `fighter-labels.cbor`: Tiny8 at fixed places, Crouch on D-pad down.
- `needle-screen.cbor`: the 10 x 10 and 8 x 8 icons and the zen logo.
- `needle-splash.bin`: the 128 x 64 splash, raw (1024 bytes).
- `thread-splash.bin`: a second splash, for the "splash changes" step.
"""

import math
import pathlib

OUT = pathlib.Path(__file__).resolve().parent


# --- CBOR (the few types the sections use) ---------------------------------


def head(major, n):
    if n < 24:
        return bytes([major << 5 | n])
    if n < 0x100:
        return bytes([major << 5 | 24, n])
    if n < 0x10000:
        return bytes([major << 5 | 25]) + n.to_bytes(2, "big")
    raise ValueError(n)


def cbor(v):
    if v is None:
        return b"\xf6"
    if isinstance(v, int):
        return head(0, v)
    if isinstance(v, bytes):
        return head(2, len(v)) + v
    if isinstance(v, str):
        b = v.encode("ascii")
        return head(3, len(b)) + b
    if isinstance(v, list):
        return head(4, len(v)) + b"".join(cbor(x) for x in v)
    if isinstance(v, dict):
        return head(5, len(v)) + b"".join(cbor(k) + cbor(x) for k, x in v.items())
    raise TypeError(v)


HISTORY_ONLY = 255


def labels(font, actions):
    """`{0 schema, 1 font, 2 [[input, x, y, short, long]]}`; no font: the pad's choice."""
    m = {0: 1}
    if font is not None:
        m[1] = font
    m[2] = [list(a) for a in actions]
    return cbor(m)


# --- 1-bit images in the SSD1306 page layout --------------------------------


class Image:
    def __init__(self, w, h):
        self.w, self.h = w, h
        self.px = set()

    def set(self, x, y):
        if 0 <= x < self.w and 0 <= y < self.h:
            self.px.add((x, y))

    def line(self, x0, y0, x1, y1):
        n = max(abs(x1 - x0), abs(y1 - y0), 1)
        for i in range(n + 1):
            self.set(round(x0 + (x1 - x0) * i / n), round(y0 + (y1 - y0) * i / n))

    def ring(self, cx, cy, r):
        for i in range(64):
            a = 2 * math.pi * i / 64
            self.set(round(cx + r * math.cos(a)), round(cy + r * math.sin(a)))

    def rect(self, x0, y0, x1, y1):
        self.line(x0, y0, x1, y0)
        self.line(x1, y0, x1, y1)
        self.line(x1, y1, x0, y1)
        self.line(x0, y1, x0, y0)

    def pages(self):
        """A byte for each column of a page (bit 0 on top), page 0 first."""
        out = bytearray(self.w * ((self.h + 7) // 8))
        for x, y in self.px:
            out[y // 8 * self.w + x] |= 1 << (y % 8)
        return bytes(out)


def needle(img, x0, y0, x1, y1, eye):
    """A needle from its point (x0, y0) to its eye end (x1, y1)."""
    img.line(x0, y0, x1, y1)
    img.line(x0, y0 + 1, x1 - 1, y1 + 1) if eye > 1 else None
    img.ring(x1, y1, eye)


def thread(img, x0, x1, y, amp, waves):
    for x in range(x0, x1 + 1):
        t = (x - x0) / max(x1 - x0, 1)
        img.set(x, round(y + amp * math.sin(2 * math.pi * waves * t)))


def icon_10():
    img = Image(10, 10)
    img.line(0, 9, 7, 2)
    img.px |= {(7, 0), (8, 0), (9, 1), (9, 2), (8, 3), (7, 3), (6, 2), (6, 1)}
    return img.pages()


def icon_8():
    img = Image(8, 8)
    img.line(0, 7, 5, 2)
    img.px |= {(6, 0), (7, 1), (6, 2), (5, 1)}
    return img.pages()


def zen_logo():
    img = Image(64, 32)
    needle(img, 4, 28, 50, 6, 3)
    thread(img, 2, 61, 22, 5, 2)
    img.ring(53, 4, 2)
    return img.pages()


# A 5 x 7 font of our own, for the splash's word.
GLYPHS = {
    "S": ["01111", "10000", "10000", "01110", "00001", "00001", "11110"],
    "P": ["11110", "10001", "10001", "11110", "10000", "10000", "10000"],
    "L": ["10000", "10000", "10000", "10000", "10000", "10000", "11111"],
    "A": ["01110", "10001", "10001", "11111", "10001", "10001", "10001"],
    "H": ["10001", "10001", "10001", "11111", "10001", "10001", "10001"],
    "T": ["11111", "00100", "00100", "00100", "00100", "00100", "00100"],
    "R": ["11110", "10001", "10001", "11110", "10100", "10010", "10001"],
    "E": ["11111", "10000", "10000", "11110", "10000", "10000", "11111"],
    "D": ["11110", "10001", "10001", "10001", "10001", "10001", "11110"],
    " ": ["00000"] * 7,
}


def word(img, text, x, y, scale):
    for c in text:
        for r, row in enumerate(GLYPHS[c]):
            for k, bit in enumerate(row):
                if bit == "1":
                    for dy in range(scale):
                        for dx in range(scale):
                            img.set(x + k * scale + dx, y + r * scale + dy)
        x += 6 * scale


def splash(text, waves):
    img = Image(128, 64)
    img.rect(0, 0, 127, 63)
    img.rect(2, 2, 125, 61)
    needle(img, 10, 54, 116, 12, 3)
    thread(img, 6, 121, 46, 6, waves)
    width = len(text) * 6 * 2 - 2
    word(img, text, (128 - width) // 2, 16, 2)
    return img.pages()


def main():
    silksong = labels(
        None,
        [
            (0, None, None, "JUMP", "Jump"),
            (2, None, None, "ATK", "Attack"),
            (7, None, None, "DASH", "Dash / Sprint"),
            (3, None, None, "BIND", "Bind"),
            (5, None, None, "TOOL", "Tool/Silk Skill"),
            (6, None, None, "HARP", "Harpoon"),
            (4, None, None, "NDLN", "Needolin"),
            (8, HISTORY_ONLY, None, "", "Map"),
            (9, HISTORY_ONLY, None, "", "Pause"),
        ],
    )
    fighter = labels(
        1,
        [
            (2, 10, 5, "LP", "Light Punch"),
            (3, 37, 5, "MP", "Medium Punch"),
            (5, 64, 5, "HP", "Heavy Punch"),
            (0, 10, 17, "LK", "Light Kick"),
            (1, 37, 17, "MK", "Medium Kick"),
            (7, 64, 17, "HK", "Heavy Kick"),
            (None, 91, 11, "PARR", "Drive Parry"),
            (33, HISTORY_ONLY, None, "", "Crouch"),
        ],
    )
    screen = cbor({0: 1, 1: icon_10(), 2: icon_8(), 3: zen_logo()})
    files = {
        "silksong-labels.cbor": silksong,
        "fighter-labels.cbor": fighter,
        "needle-screen.cbor": screen,
        "needle-splash.bin": splash("SPLASH", 2),
        "thread-splash.bin": splash("THREAD", 3),
    }
    limits = {"labels": 1024, "screen": 320, "splash": 1024}
    for name, data in files.items():
        kind = next(k for k in limits if k in name)
        assert len(data) <= limits[kind], (name, len(data))
        assert kind != "splash" or len(data) == 1024, name
        (OUT / name).write_bytes(data)
        print(f"{name}: {len(data)} bytes")


if __name__ == "__main__":
    main()

#!/usr/bin/env python3
"""Writes the game screen's example files for `padctl image put`
(design §6.8.8, the hardware round of step 4, docs/m7-plan.md).

    python3 -I tools/padctl/game-screen/make.py

The files go next to this script. The art is original: a needle, a
thread and the sea, drawn here from lines and curves. The labels are
the Silksong example of the design (gamepadii's), and a fighting game
with positions. The art has the sea of the Sea of Sorrow expansion
(2026-12-11): the needle is a harpoon over the waves.

- `silksong-labels.cbor`: 7 actions in the flow, Map and Pause in the
  history only. The inputs are the Button codes: 0 South (A), 2 West
  (X), 7 R2, 3 North (Y), 5 R1, 6 L2, 4 L1, 8 Select, 9 Start.
- `silksong-key-colours.txt`: the LED key colours of the Silksong
  profile, for `padctl set profile SLOT "key_colours=$(cat FILE)"`.
  The keys follow the owner's Silksong key map (profile 2 on the S16):
  Jump on Up, Attack on B3, Dash on B4, Bind on R1, Tool on R2 and L3,
  Harpoon on B1, Needolin on B2.
- `fighter-labels.cbor`: Tiny8 at fixed places, Crouch on D-pad down.
- `needle-screen.cbor`: the 10 x 10 and 8 x 8 icons and the zen logo.
- `needle-splash.bin`: the 128 x 64 splash, raw (1024 bytes): the
  title, "SEA OF SORROW", the harpoon and the waves.
- `thread-splash.bin`: a second splash, for the "splash changes" step:
  the title, the needle and its thread.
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


def barbs(img, x0, y0, x1, y1, size):
    """Two barbs at the point (x0, y0) of a needle to (x1, y1): a harpoon."""
    n = math.hypot(x1 - x0, y1 - y0)
    ux, uy = (x1 - x0) / n, (y1 - y0) / n
    for side in (1, -1):
        bx = x0 + ux * size * 1.6 - uy * size * side
        by = y0 + uy * size * 1.6 + ux * size * side
        img.line(x0, y0, round(bx), round(by))


def thread(img, x0, x1, y, amp, waves, phase=0.0):
    for x in range(x0, x1 + 1):
        t = (x - x0) / max(x1 - x0, 1)
        img.set(x, round(y + amp * math.sin(2 * math.pi * waves * t + phase)))


def sea(img, x0, x1, y, amp, period, rows, gap):
    """Rolling waves: `rows` lines `gap` px apart, each one a sixth
    period after the last. The crests are 2 px thick."""
    for r in range(rows):
        for x in range(x0, x1 + 1):
            ph = 2 * math.pi * (x - x0) / period + r * math.pi / 3
            top = round(y + r * gap - amp * math.sin(ph))
            img.set(x, top)
            if math.sin(ph) > 0.5:
                img.set(x, top + 1)


def tail(img, x0, y0, x1, y1, sag):
    """The thread from the eye (x0, y0) to (x1, y1), hanging by `sag` px."""
    n = max(abs(x1 - x0), abs(y1 - y0)) * 2
    for i in range(n + 1):
        t = i / n
        img.set(round(x0 + (x1 - x0) * t), round(y0 + (y1 - y0) * t + sag * math.sin(math.pi * t)))


def rows_image(rows):
    img = Image(len(rows[0]), len(rows))
    for y, row in enumerate(rows):
        for x, c in enumerate(row):
            if c == "#":
                img.set(x, y)
    return img


# The icons: a harpoon needle over a wave (Sea of Sorrow, 2026-12-11).
ICON_10 = [
    ".......###",
    ".......#.#",
    "......###.",
    ".....##...",
    "....##....",
    ".#.##.....",
    ".###......",
    ".####.....",
    "##....##..",
    "..####..##",
]

ICON_8 = [
    ".....###",
    ".....#.#",
    "....##..",
    "#..##...",
    "#.##....",
    "###.....",
    "##...##.",
    "..###..#",
]


def icon_10():
    return rows_image(ICON_10).pages()


def icon_8():
    return rows_image(ICON_8).pages()


def zen_logo():
    img = Image(64, 32)
    # The harpoon: point at the bottom left, eye at the top right.
    needle(img, 8, 20, 54, 3, 2)
    barbs(img, 8, 20, 54, 3, 5)
    # The thread falls from the eye into the sea.
    tail(img, 56, 4, 62, 22, -4)
    sea(img, 0, 63, 25, 2, 16, 2, 5)
    return img.pages()


# A 5 x 7 font of our own, for the splash's words.
GLYPHS = {
    "A": ["01110", "10001", "10001", "11111", "10001", "10001", "10001"],
    "E": ["11111", "10000", "10000", "11110", "10000", "10000", "11111"],
    "F": ["11111", "10000", "10000", "11110", "10000", "10000", "10000"],
    "G": ["01111", "10000", "10000", "10011", "10001", "10001", "01111"],
    "I": ["11111", "00100", "00100", "00100", "00100", "00100", "11111"],
    "K": ["10001", "10010", "10100", "11000", "10100", "10010", "10001"],
    "L": ["10000", "10000", "10000", "10000", "10000", "10000", "11111"],
    "N": ["10001", "11001", "10101", "10011", "10001", "10001", "10001"],
    "O": ["01110", "10001", "10001", "10001", "10001", "10001", "01110"],
    "R": ["11110", "10001", "10001", "11110", "10100", "10010", "10001"],
    "S": ["01111", "10000", "10000", "01110", "00001", "00001", "11110"],
    "W": ["10001", "10001", "10001", "10101", "10101", "10101", "01010"],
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


def centred(img, text, y, scale):
    width = len(text) * 6 * scale - scale
    word(img, text, (img.w - width) // 2, y, scale)


def frame(img):
    """A thin frame with cut corners."""
    img.line(3, 0, 124, 0)
    img.line(3, 63, 124, 63)
    img.line(0, 3, 0, 60)
    img.line(127, 3, 127, 60)
    for x0, y0, dx, dy in ((0, 3, 1, -1), (127, 3, -1, -1), (0, 60, 1, 1), (127, 60, -1, 1)):
        img.line(x0, y0, x0 + 3 * dx, y0 + 3 * dy)


def sea_splash():
    """Sea of Sorrow: the title, the harpoon over the waves."""
    img = Image(128, 64)
    frame(img)
    centred(img, "SILKSONG", 4, 2)
    centred(img, "SEA OF SORROW", 21, 1)
    needle(img, 18, 47, 104, 32, 2)
    barbs(img, 18, 47, 104, 32, 6)
    tail(img, 106, 32, 122, 50, -6)
    sea(img, 2, 125, 52, 2, 24, 2, 6)
    return img.pages()


def thread_splash():
    """The base game: the title, the needle and its thread."""
    img = Image(128, 64)
    frame(img)
    centred(img, "SILKSONG", 8, 2)
    needle(img, 12, 52, 116, 32, 3)
    thread(img, 6, 121, 44, 6, 2.5)
    return img.pages()


# The key colours: each action has its own colour, the rest of the pad
# is the deep sea. A press is white, one brightness step up: the foam.
SEA = "#04141E"
SHORE = "#0A3A4A"
MENU = "#102838"
KEY_COLOURS = [
    ("default", f"{SEA},#FFFFFF/1"),
    ("up", "#9CE6FF"),  # Jump: the foam of the splash
    ("b3", "#D01828"),  # Attack: Hornet's red
    ("b4", "#10C8B0"),  # Dash: the sea's teal
    ("r1", "#FFE4C0"),  # Bind: silk
    ("r2", "#FF7010"),  # Tool: the red-orange glow of the expansion
    ("l3", "#FF7010"),  # Tool, the second key
    ("b1", "#2058FF"),  # Harpoon: deep water
    ("b2", "#7840FF"),  # Needolin: the song
    ("left", SHORE),
    ("down", SHORE),
    ("right", SHORE),
    ("up2", SHORE),
    ("l2", MENU),  # Map (Select)
    ("s1", MENU),  # Map (Select)
    ("s2", MENU),  # Pause
]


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
        "needle-splash.bin": sea_splash(),
        "thread-splash.bin": thread_splash(),
    }
    colours = ";".join(f"{k}:{v}" for k, v in KEY_COLOURS) + "\n"
    (OUT / "silksong-key-colours.txt").write_text(colours)
    print(f"silksong-key-colours.txt: {len(KEY_COLOURS)} keys")
    limits = {"labels": 1024, "screen": 320, "splash": 1024}
    for name, data in files.items():
        kind = next(k for k in limits if k in name)
        assert len(data) <= limits[kind], (name, len(data))
        assert kind != "splash" or len(data) == 1024, name
        (OUT / name).write_bytes(data)
        print(f"{name}: {len(data)} bytes")


if __name__ == "__main__":
    main()

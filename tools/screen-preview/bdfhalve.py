#!/usr/bin/env python3
"""Halve the height of a BDF font drawn with doubled rows.

Some 8x8 fonts are published at 8x16, each pixel row drawn twice (the
Amiga's 640x200 aspect). This keeps every other row, so the result is
the 8x8 font. A glyph whose row pairs differ was drawn at full height and
cannot be halved: it is left out (and counted), never squashed.

Run it with `python3 -I`: the input is untrusted data.

    bdfhalve.py IN.bdf OUT.bdf
"""

import sys


def halve(lines):
    out = []
    chars = []  # (start index in out) of each glyph block
    dropped = 0
    rows = None
    bbx = None
    for line in lines:
        words = line.split()
        key = words[0] if words else ""
        if rows is not None:
            if key == "ENDCHAR":
                w, h, x, y = bbx
                pairs = len(rows) % 2 == 0 and all(rows[i] == rows[i + 1] for i in range(0, len(rows), 2))
                if not pairs or y % 2:
                    del out[chars.pop() :]
                    dropped += 1
                    rows = None
                    continue
                out.append(f"BBX {w} {h // 2} {x} {y // 2}")
                out.append("BITMAP")
                out.extend(rows[::2])
                out.append("ENDCHAR")
                rows = None
            else:
                rows.append(key)
            continue
        if key == "STARTCHAR":
            chars.append(len(out))
        if key == "BBX":
            bbx = [int(v) for v in words[1:5]]
            continue
        if key == "BITMAP":
            rows = []
            continue
        if key in ("FONT_ASCENT", "FONT_DESCENT", "PIXEL_SIZE", "POINT_SIZE", "X_HEIGHT", "CAP_HEIGHT"):
            line = f"{key} {(int(words[1]) + 1) // 2}"
        elif key == "FONTBOUNDINGBOX":
            w, h, x, y = (int(v) for v in words[1:5])
            line = f"FONTBOUNDINGBOX {w} {h // 2} {x} {-((-y) // 2)}"
        elif key == "SIZE":
            line = f"SIZE {(int(words[1]) + 1) // 2} {words[2]} {words[3]}"
        out.append(line)
    out = [f"CHARS {len(chars)}" if line.startswith("CHARS ") else line for line in out]
    return out, dropped


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    with open(sys.argv[1], encoding="ascii") as f:
        lines = f.read().splitlines()
    out, dropped = halve(lines)
    with open(sys.argv[2], "w", encoding="ascii") as f:
        f.write("\n".join(out) + "\n")
    print(f"{sys.argv[2]}: halved, {dropped} full-height glyphs left out", file=sys.stderr)


if __name__ == "__main__":
    main()

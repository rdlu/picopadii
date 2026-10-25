#!/usr/bin/env python3
"""Convert the PICO-8 font sheet to BDF.

    p8sheet2bdf.py FONT.png SCALE OUT.bdf

FONT.png is the sheet from the PICO-8 FAQ (`pico-8_font_022.png`, CC0):
16×16 cells of 8×8 font pixels, each font pixel drawn as 4×4 image
pixels. Only printable ASCII is written; every glyph is at most 3×5, on
a 4 px advance. P8SCII draws the lowercase codes as the normal capitals
and the uppercase codes as small "puny" capitals; here both cases use
the normal capitals (the lowercase cells), so text looks as it does when
typed on PICO-8. SCALE draws each font pixel as SCALE×SCALE (2 for the
profile bar).

Run it with `python3 -I`: the input is untrusted data.
"""

import sys

from PIL import Image

ASCENT, DESCENT, ADVANCE, WIDTH = 5, 1, 4, 3


def glyphs(path):
    im = Image.open(path).convert("L")
    if im.size != (512, 512):
        raise SystemExit(f"{path}: {im.size}, expected a 512×512 sheet")
    out = []
    for cp in range(0x20, 0x7F):
        cell = cp + 0x20 if 0x41 <= cp <= 0x5A else cp
        cx, cy = (cell % 16) * 32, (cell // 16) * 32
        rows = []
        for y in range(8):
            bits = 0
            for x in range(8):
                if im.getpixel((cx + x * 4 + 1, cy + y * 4 + 1)) > 128:
                    bits |= 1 << (7 - x)
            rows.append(bits)
        if any(r & 0x1F for r in rows) or any(rows[ASCENT:]):
            raise SystemExit(f"U+{cp:04X}: ink outside the 3×5 box")
        out.append((cp, [r >> (8 - WIDTH) for r in rows[:ASCENT]]))
    return out


def write(out, glyphs, k):
    with open(out, "w", encoding="ascii") as f:
        f.write(f"STARTFONT 2.1\nFONT -lexaloffle-pico8-x{k}\nSIZE {8 * k} 72 72\n")
        f.write(f"FONTBOUNDINGBOX {WIDTH * k} {(ASCENT + DESCENT) * k} 0 {-DESCENT * k}\n")
        f.write("STARTPROPERTIES 3\n")
        f.write(f"FONT_ASCENT {ASCENT * k}\nFONT_DESCENT {DESCENT * k}\n")
        f.write('COPYRIGHT "PICO-8 font by Lexaloffle Games, CC0 1.0 (the PICO-8 FAQ)"\nENDPROPERTIES\n')
        f.write(f"CHARS {len(glyphs)}\n")
        w = WIDTH * k
        for cp, rows in glyphs:
            f.write(f"STARTCHAR U+{cp:04X}\nENCODING {cp}\nSWIDTH 500 0\nDWIDTH {ADVANCE * k} 0\n")
            f.write(f"BBX {w} {ASCENT * k} 0 0\nBITMAP\n")
            for r in rows:
                big = 0
                for x in range(WIDTH):
                    if r >> (WIDTH - 1 - x) & 1:
                        big |= ((1 << k) - 1) << ((WIDTH - 1 - x) * k)
                big <<= 8 - w if w <= 8 else 16 - w
                for _ in range(k):
                    f.write(f"{big:0{2 if w <= 8 else 4}X}\n")
            f.write("ENDCHAR\n")
        f.write("ENDFONT\n")
    print(f"{out}: {len(glyphs)} glyphs, ascent {ASCENT * k}, descent {DESCENT * k}", file=sys.stderr)


def main():
    if len(sys.argv) != 4:
        raise SystemExit(__doc__)
    write(sys.argv[3], glyphs(sys.argv[1]), int(sys.argv[2]))


if __name__ == "__main__":
    main()

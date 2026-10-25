#!/usr/bin/env python3
"""Convert a pixel font (TTF, OTB, WOFF) to BDF at one pixel size.

The font is rasterised by FreeType (through Pillow) with anti-aliasing
off, so a font drawn on a pixel grid comes out with its exact pixels when
`size` is its native pixel size; an OTB with a bitmap strike at that size
gives the strike itself. Only the characters that the font maps (cmap) are
written, so a missing glyph stays missing instead of becoming `.notdef`.

Run it with `python3 -I`: the input is untrusted data, and nothing is
imported from its directory.

    ttf2bdf.py FONT SIZE OUT.bdf [--name NAME] [--ascent N]
"""

import argparse
import sys

from fontTools.ttLib import TTFont
from PIL import ImageFont

# ASCII, Latin-1 punctuation and the arrows the history line uses.
WANTED = [*range(0x20, 0x7F), 0xB0, 0xB7, *range(0x2190, 0x219A), 0x25B2, 0x25BC, 0x25C0, 0x25B6]


def mapped_codepoints(path):
    font = TTFont(path, lazy=True)
    cmap = font.getBestCmap() or {}
    return set(cmap)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("font")
    ap.add_argument("size", type=int)
    ap.add_argument("out")
    ap.add_argument("--name", default=None)
    ap.add_argument("--ascent", type=int, default=None, help="override the font's ascent in pixels")
    args = ap.parse_args()

    mapped = mapped_codepoints(args.font)
    font = ImageFont.truetype(args.font, args.size)
    ascent, descent = font.getmetrics()
    if args.ascent is not None:
        descent = max(0, ascent + descent - args.ascent)
        ascent = args.ascent

    glyphs = []
    for cp in WANTED:
        if cp not in mapped:
            continue
        ch = chr(cp)
        mask = font.getmask(ch, mode="1")
        w, h = mask.size
        # getbbox is relative to the text origin at the top of the ascent.
        left, top, _, _ = font.getbbox(ch, mode="1")
        adv = round(font.getlength(ch, mode="1"))
        rows = []
        for y in range(h):
            bits = 0
            for x in range(w):
                if mask.getpixel((x, y)):
                    bits |= 1 << (w - 1 - x)
            rows.append(bits)
        # Trim blank rows and columns: bitmap strikes come back as full cells.
        while rows and rows[0] == 0:
            rows.pop(0)
            top += 1
        while rows and rows[-1] == 0:
            rows.pop()
        h = len(rows)
        if h:
            ink = 0
            for r in rows:
                ink |= r
            lead = w - ink.bit_length()  # blank columns on the left
            trail = (ink & -ink).bit_length() - 1  # blank columns on the right
            rows = [r >> trail for r in rows]
            left += lead
            w -= lead + trail
        if w == 0 or h == 0:
            w = h = 0
            rows = []
        # BDF: the bbox offset is from the baseline, y up.
        yoff = ascent - top - h
        glyphs.append((cp, adv, w, h, left, yoff, rows))

    if args.ascent is None:
        # Tight metrics from the ink of printable ASCII: FreeType's line
        # metrics of pixel fonts often carry extra leading.
        ascii_glyphs = [g for g in glyphs if 0x20 < g[0] < 0x7F and g[3] > 0]
        if ascii_glyphs:
            ascent = max(g[5] + g[3] for g in ascii_glyphs)
            descent = max(0, max(-g[5] for g in ascii_glyphs))

    name = args.name or args.font.rsplit("/", 1)[-1].rsplit(".", 1)[0]
    with open(args.out, "w", encoding="ascii") as f:
        f.write("STARTFONT 2.1\n")
        f.write(f"FONT -{name}-{args.size}\n")
        f.write(f"SIZE {args.size} 72 72\n")
        f.write(f"FONTBOUNDINGBOX {args.size * 2} {ascent + descent} 0 {-descent}\n")
        f.write("STARTPROPERTIES 2\n")
        f.write(f"FONT_ASCENT {ascent}\nFONT_DESCENT {descent}\n")
        f.write("ENDPROPERTIES\n")
        f.write(f"CHARS {len(glyphs)}\n")
        for cp, adv, w, h, xoff, yoff, rows in glyphs:
            f.write(f"STARTCHAR U+{cp:04X}\nENCODING {cp}\n")
            f.write(f"SWIDTH {adv * 1000 // max(args.size, 1)} 0\nDWIDTH {adv} 0\n")
            f.write(f"BBX {w} {h} {xoff} {yoff}\nBITMAP\n")
            nbytes = (w + 7) // 8
            for bits in rows:
                bits <<= nbytes * 8 - w
                f.write(f"{bits:0{nbytes * 2}X}\n")
            f.write("ENDCHAR\n")
        f.write("ENDFONT\n")
    print(f"{args.out}: {len(glyphs)} glyphs, ascent {ascent}, descent {descent}", file=sys.stderr)


if __name__ == "__main__":
    main()

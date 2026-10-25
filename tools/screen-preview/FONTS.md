# screen-preview fonts

The preview draws the §6.8.1 main screen in four font styles so we can
choose one by eye. The fonts are **not** in the repository:
`fetch-fonts.sh` downloads them into `fonts/` (gitignored), checks the
sha256 sums, and converts them to BDF. Nothing here clears a font for the
firmware; the last column is a first reading, not legal advice.

Arrows: when a small font lacks any of the eight history arrows
(`←↑→↓↖↗↘↙`), the preview draws all eight from built-in 5×5 bitmaps
(`src/bdf.rs`), so one line never mixes two arrow styles. Today that is
the case for FindersKeepers and IBM BIOS.

| Style | Font (use) | Source (pinned in `fetch-fonts.sh`) | Licence found | May it ship in an MIT firmware? |
|---|---|---|---|---|
| iPod / Mac | **ChiKareGo2** by Giles Booth (bar; Chicago 12 look) | BitFontMaker2 gallery, id 3780: `https://www.pentacom.jp/pentacom/bitfontmaker2/gallery/?action=dl&id=3780` | Gallery page: "license : (Creative Commons Attribution)" (no version given). No licence in the font's name table. | Probably yes with attribution (CC BY is permissive; credit Giles Booth and keep the notice). Open: which CC BY version, and the Chicago design is Susan Kare's for Apple; "Chicago" is not in the font's name, so the name risk is low. Confirm with the author before shipping. |
| iPod / Mac | **FindersKeepers** by Giles Booth (sidebar, history; Geneva 9 look) | system.css repository at commit `a0abaa3`: `https://raw.githubusercontent.com/sakofchit/system.css/a0abaa3bc5fe67dbb42afa5a7ae250e02869fe2d/fonts/FindersKeepers.woff` | None found for the font. system.css is MIT ("Copyright (c) 2022 Sakun Acharige"), and its README says: "The Chicago 12pt and Geneva 9pt fonts are recreations by @blogmywiki". The font's name table only says `GilesBooth`. Its sibling ChiKareGo is CC BY on BitFontMaker2, but I could not find FindersKeepers there. | **Unknown — do not ship** until Giles Booth confirms a licence. The system.css MIT licence is Sakun Acharige's, not the font author's. |
| DOS | **BmPlus IBM VGA 8x14** (bar) and **BmPlus IBM BIOS** 8×8 (rest), from The Ultimate Oldschool PC Font Pack v2.2 by VileR | `https://int10h.org/oldschool-pc-fonts/download/oldschool_pc_font_pack_v2.2_linux.zip` (the `.otb` bitmap files) | README.TXT: "The Ultimate Oldschool PC Font Pack is licensed under a Creative Commons Attribution-ShareAlike 4.0 International License. … (c) 2016-2020 VileR". The download page: "All fonts here are free for use under the CC BY-SA 4.0 license." | **Yes, with conditions:** the font data (converted to a Rust table) stays CC BY-SA 4.0: attribution, and the font file in the repo is under BY-SA, not MIT. The rest of the firmware can stay MIT (embedding a font is generally not considered making the whole binary an adaptation, but this is the debated point of BY-SA for fonts). Keep the font in its own file with its own licence notice. |
| Commodore | **Pet Me 64** (bar) and **Pet Me** (PET, rest) by Kreative Software (Rebecca Bettencourt) | `https://www.kreativekorp.com/swdownload/fonts/retro/petme.zip` | FreeLicense.txt, "KREATIVE SOFTWARE RELAY FONTS FREE USE LICENSE version 1.2f": "Permission is hereby granted … to utilize, display, embed, or redistribute the Software, subject to the following conditions: 1. The User may not sell copies of the Software for a fee. … 2. The User may not modify, reverse-engineer, or create any derivative works of the Software. … 5. Kreative Software reserves the right to change this license at any time without notice." | **No.** Converting the TTF to a bitmap table is likely a derivative work (clause 2), "may not sell" conflicts with MIT (anyone may sell the firmware), and the licence can change without notice. Also, the glyph shapes are Commodore's character ROM. Preview only. |
| Unix | **misc-fixed 6x13B** (bar) and **misc-fixed 5x8** (rest), X.Org font-misc-misc 1.1.3 | `https://www.x.org/releases/individual/font/font-misc-misc-1.1.3.tar.xz` (the BDF sources) | COPYING: "Public domain font.  Share and enjoy." The same line is the `COPYRIGHT` property of each BDF. | **Yes.** Public domain; credit is polite, not required. |

## Conversion

- misc-fixed: used as BDF, unchanged.
- The others: `ttf2bdf.py` (Python, fontTools for the cmap, Pillow/FreeType
  for the pixels, anti-aliasing off) at the native pixel size: 16 for
  ChiKareGo2, FindersKeepers and the VGA 8x14 `.otb` (its bitmap strike is
  16 ppem), 8 for IBM BIOS and Pet Me. Only mapped characters are written,
  and glyph boxes are trimmed to the ink. No new packages were needed
  (`python-fonttools` and `python-pillow` were already installed).
- Run it with `python3 -I`; the downloads are treated as data, and
  archives are extracted only by member name.

## Not used

- ChiKareGo (gallery id 3778): the first version; ChiKareGo2 has more glyphs.
- ChicagoFLF (public domain, in system.css): an outline font, not a pixel font.
- IBM VGA 8x8 does not exist in the pack; IBM BIOS is the 8×8 PC font
  (IBM EGA 8x8 is an alternative with the same licence).
- misc-fixed 5x7 lacks the diagonal arrows; 5x8 has all eight, so it is
  used instead. 6x10 is too wide for a 40 px sidebar ("LED 60%" = 42 px).

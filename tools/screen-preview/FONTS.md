# screen-preview fonts

The preview draws the §6.8.1 main screen in each §6.8.2 theme through
`crates/padii-screen`, the firmware's own drawing code. The fonts of the
shipping themes are in the repository as generated Rust tables
(`crates/padii-screen/src/fonts/`, each under its font's licence; see
`THIRD-PARTY-NOTICES.md` at the root and
`crates/padii-screen/fonts-licences/`), so `mise run screen-preview` needs
no download for them. The preview-only fonts are **not** in the
repository: `fetch-fonts.sh` downloads every font into `fonts/`
(gitignored), checks the sha256 sums, and converts them to BDF; the
preview reads the preview-only ones from there at run time, and
`mise run screen-fonts` regenerates the shipping tables from there.
Nothing here clears a font for the firmware; the verdicts are a first
reading, not legal advice.

`mise run screen-preview` writes `target/screen-preview/overview.png`
(the themes that ship), `overview-icons.png` (the same themes with the
icon sidebar) and `overview-preview-only.png` (the rest).

Arrows: when a small font lacks any of the eight history arrows
(`←↑→↓↖↗↘↙`), padii-screen draws all eight from built-in 5×5 bitmaps
(`crates/padii-screen/src/font.rs`), so one line never mixes two arrow
styles. Today that is the case for Pixel Operator 8, FindersKeepers, IBM
BIOS and Spleen 5x8. Tiny5 is stored without its arrows, so `modern-a`
uses the built-in ones too (owner feedback: Tiny5's look odd).

## Themes

| Theme | Bar / small font | Overview |
|---|---|---|
| `mac` | ChiKareGo2 / Pixel Operator 8 | ships (confirm the CC BY version of ChiKareGo2) |
| `dos` | BmPlus IBM VGA 8x14 / BmPlus IBM BIOS | ships (CC BY-SA, own file) |
| `unix` | misc-fixed 6x13B / 5x8 | ships |
| `modern-a` | Departure Mono / Tiny5 | ships |
| `modern-b` | Cozette / Spleen 5x8 | ships |
| `commodore` | BESCII Mono / BESCII Mono | ships (see the ROM note) |
| `tiny8` | PICO-8 ×2 / PICO-8 (3×5) | ships; icon sidebar by default |
| `arcade` | Arcade (derived from Press Start 2P) / PICO-8 | ships (OFL, renamed: see the licence row) |
| `mac-original` | ChiKareGo2 / FindersKeepers | preview only |
| `commodore-petme` | Pet Me 64 / Pet Me | preview only |

## Licences

| Font (use) | Source (pinned in `fetch-fonts.sh`) | Licence found | May it ship in an MIT firmware? |
|---|---|---|---|
| **ChiKareGo2** by Giles Booth (`mac` bar; Chicago 12 look) | BitFontMaker2 gallery, id 3780: `https://www.pentacom.jp/pentacom/bitfontmaker2/gallery/?action=dl&id=3780` | Gallery page: "license : (Creative Commons Attribution)" (no version given). No licence in the font's name table. | Probably yes with attribution (CC BY is permissive; credit Giles Booth and keep the notice). Open: which CC BY version, and the Chicago design is Susan Kare's for Apple; "Chicago" is not in the font's name, so the name risk is low. Confirm with the author before shipping. |
| **Pixel Operator 8** by Jayvee Enaguas (`mac` small; the closest licensed Geneva 9 lookalike found) | DaFont zip of the 2018 release: `https://dl.dafont.com/dl/?f=pixel_operator` (the author's NotABug repository, `notabug.org/HarvettFox96/ttf-pixeloperator`, is gone; the sha256 pins the file) | `LICENSE.txt` is the full "Creative Commons Legal Code / CC0 1.0 Universal". The font's name table: "Released by Jayvee Enaguas (HarvettFox96) …, licensed under a Creative Commons Zero (CC0) 1.0 <https://creativecommons.org/licenses/zero/1.0/>. (c) 2009-2018." | **Yes.** CC0: no conditions; credit is polite. It is a proportional sans like Geneva 9, not a copy of it. |
| **FindersKeepers** by Giles Booth (`mac-original` small; Geneva 9 look) | system.css repository at commit `a0abaa3`: `https://raw.githubusercontent.com/sakofchit/system.css/a0abaa3bc5fe67dbb42afa5a7ae250e02869fe2d/fonts/FindersKeepers.woff` | None found for the font. system.css is MIT ("Copyright (c) 2022 Sakun Acharige"), and its README says: "The Chicago 12pt and Geneva 9pt fonts are recreations by @blogmywiki". The font's name table only says `GilesBooth`. Its sibling ChiKareGo is CC BY on BitFontMaker2, but I could not find FindersKeepers there. | **Unknown: preview only** until Giles Booth confirms a licence. The system.css MIT licence is Sakun Acharige's, not the font author's. |
| **BmPlus IBM VGA 8x14** (`dos` bar) and **BmPlus IBM BIOS** 8×8 (`dos` small), The Ultimate Oldschool PC Font Pack v2.2 by VileR | `https://int10h.org/oldschool-pc-fonts/download/oldschool_pc_font_pack_v2.2_linux.zip` (the `.otb` bitmap files) | README.TXT: "The Ultimate Oldschool PC Font Pack is licensed under a Creative Commons Attribution-ShareAlike 4.0 International License. … (c) 2016-2020 VileR". The download page: "All fonts here are free for use under the CC BY-SA 4.0 license." | **Yes, with conditions:** the font data (converted to a Rust table) stays CC BY-SA 4.0: attribution, and the font file in the repo is under BY-SA, not MIT. The rest of the firmware can stay MIT (embedding a font is generally not considered making the whole binary an adaptation, but this is the debated point of BY-SA for fonts). Keep the font in its own file with its own licence notice. |
| **misc-fixed 6x13B** (`unix` bar) and **misc-fixed 5x8** (`unix` small), X.Org font-misc-misc 1.1.3 | `https://www.x.org/releases/individual/font/font-misc-misc-1.1.3.tar.xz` (the BDF sources) | COPYING: "Public domain font.  Share and enjoy." The same line is the `COPYRIGHT` property of each BDF. | **Yes.** Public domain; credit is polite, not required. |
| **Departure Mono** 1.500 by Helena Zhang (`modern-a` bar, 11 px) | `https://github.com/rektdeckard/departure-mono/releases/download/v1.500/DepartureMono-1.500.zip` | LICENSE: "Copyright 2022–2024 Helena Zhang (helenazhang.com). This Font Software is licensed under the SIL Open Font License, Version 1.1." (the full OFL 1.1 follows). No Reserved Font Name. | **Yes.** The OFL allows bundling and embedding with software under any licence ("The fonts, including any derivative works, can be bundled, embedded, redistributed and/or sold with any software provided that any reserved names are not used by derivative works"); the font table stays OFL in its own file, with the copyright and licence in the third-party notice. It may not be sold "by itself". |
| **Tiny5** (`modern-a` small, 8 px) | google/fonts at commit `e7db6ca`: `https://raw.githubusercontent.com/google/fonts/e7db6ca603fd4862010383ff17ffd6cc4ffac1c0/ofl/tiny5/Tiny5%5BBLED,JITT,ROND,wdth,wght%5D.ttf` and its `OFL.txt` | OFL.txt: "Copyright 2022-2024 The Tiny5 Project Authors (https://github.com/Gissio/font_tiny5) This Font Software is licensed under the SIL Open Font License, Version 1.1." No Reserved Font Name. | **Yes**, as Departure Mono. The smallest small font here (5 px capitals): check it on the panel. |
| **Cozette** 1.30.0 by Ines (`modern-b` bar, 6×13) | `https://github.com/the-moonwitch/Cozette/releases/download/v.1.30.0/cozette.bdf` and `…/LICENSE` | LICENSE: "MIT License / Copyright (c) 2020, Ines <ines@moonwit.ch> / Permission is hereby granted, free of charge, … subject to the following conditions: The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software." | **Yes.** Keep the notice. |
| **Spleen 5x8** 2.2.0 by Frederic Cambus (`modern-b` small) | `https://github.com/fcambus/spleen/releases/download/2.2.0/spleen-2.2.0.tar.gz` (the BDF) | LICENSE: "Copyright (c) 2018-2026, Frederic Cambus / All rights reserved. / Redistribution and use in source and binary forms, with or without modification, are permitted provided that the following conditions are met: … Redistributions in binary form must reproduce the above copyright notice, this list of conditions and the following disclaimer in the documentation and/or other materials provided with the distribution." (BSD 2-Clause) | **Yes.** The binary condition is met by the third-party notice. |
| **BESCII Mono** by Damian Vila (`commodore`, both sizes) | Codeberg at commit `fc8604e`: `https://codeberg.org/Dmian/font-bescii/raw/commit/fc8604e7147891d60c2b57ce70e2e4647905a382/fonts/Bescii-Mono.ttf` and `…/LICENCE` | LICENCE: the full "Creative Commons Legal Code / CC0 1.0 Universal". README: "This font was inspired by the Commodore 64 font (PETSCII), but with some modifications to correct a few flaws … This project is licensed under a CC0 1.0 Universal licence." Name table: "Copyright © 2025 by Damian Vila." / "CC0 1.0 Universal". | **Yes, with a residual risk.** CC0 from its author. But it is a C64 lookalike that keeps many ROM glyphs: 42 of the 94 printable ASCII glyphs are pixel-identical to the C64 character ROM (as drawn by Pet Me 64). See the ROM note. |
| **PICO-8 font** by Lexaloffle Games, Joseph White "zep" (`tiny8`, both sizes; `arcade` small) | The sheet the PICO-8 FAQ links: `https://www.lexaloffle.com/gfx/pico-8_font_022.png` (16×16 cells of 8×8 font pixels, each drawn 4×4) | The PICO-8 FAQ (<https://www.lexaloffle.com/pico-8.php?page=faq>), "Can I use the PICO-8 palette and/or font for something?": "Yes, please do. The palette and font are both available under a CC-0 license." (CC-0 links to CC0 1.0; the FAQ is signed "-- zep"). | **Yes.** CC0. The same FAQ, on the PICO-8 *name and logo*: "If you are making a separate software product … please write to me first." The theme id and title use the name to say whose font it is; whether that needs Lexaloffle's word is open. |
| **Press Start 2P** by CodeMan38 (`arcade` bar, renamed Arcade) | google/fonts at commit `e7db6ca`: `…/ofl/pressstart2p/PressStart2P-Regular.ttf` and its `OFL.txt` | OFL.txt: "Copyright 2012 The Press Start 2P Project Authors (cody@zone38.net), with Reserved Font Name "Press Start 2P". This Font Software is licensed under the SIL Open Font License, Version 1.1." The OFL: "\"Modified Version\" refers to any derivative made by adding to, deleting, or substituting -- in part or in whole -- any of the components of the Original Version, by changing formats or by porting the Font Software to a new environment." and "3) No Modified Version of the Font Software may use the Reserved Font Name(s) unless explicit written permission is granted by the corresponding Copyright Holder. This restriction only applies to the primary font name as presented to the users." | **Yes, renamed.** The 8 px table is a Modified Version (another format, ASCII only), so its name (in the table, the theme and the notices) is Arcade; Press Start 2P is named only as the source, which condition 4 allows ("to acknowledge the contribution(s) of the Copyright Holder(s) and the Author(s)"). The table stays OFL in its own file (`arcade.rs`) with the copyright and licence (`Arcade-OFL.txt`); it may not be sold by itself. The BDF is `arcade.bdf` too. |
| **Pet Me 64** (`commodore-petme` bar) and **Pet Me** (PET, small) by Kreative Software (Rebecca Bettencourt) | `https://www.kreativekorp.com/swdownload/fonts/retro/petme.zip` | FreeLicense.txt, "KREATIVE SOFTWARE RELAY FONTS FREE USE LICENSE version 1.2f": "Permission is hereby granted … to utilize, display, embed, or redistribute the Software, subject to the following conditions: 1. The User may not sell copies of the Software for a fee. … 2. The User may not modify, reverse-engineer, or create any derivative works of the Software. … 5. Kreative Software reserves the right to change this license at any time without notice." | **No.** Converting the TTF to a bitmap table is likely a derivative work (clause 2), "may not sell" conflicts with MIT (anyone may sell the firmware), and the licence can change without notice. Also, the glyph shapes are Commodore's character ROM. Preview only. |

### The ROM note (Commodore and Amiga)

- **Who owns the originals.** Topaz is in the Amiga Kickstart ROM, the
  C64 font in the C64 character ROM (both by Commodore). Amiga Inc. sold
  the copyrights of the classic Amiga systems up to 1993 to Cloanto in
  2012. Cloanto's knowledge base now says: "Amiga files, including Amiga
  OS files ("Kickstart", "Workbench", bootblock code, etc.) and the older
  CBM 8-bit system ROMs (PET/CBM, C64, etc.), are copyrighted works owned
  by Amiga Corporation, and may only be used or distributed under
  license" (<https://cloanto.com/kb/13-122>). Neither publishes a licence
  for the fonts; permission would have to be asked from Amiga
  Corporation.
- **Whether that reaches a bitmap font.** In the US, typeface designs are
  not protected by copyright (37 CFR 202.1(e)), and bitmap font data is
  widely treated as the design itself, which is also the reading of the
  Topaz Unicode author. Elsewhere it differs: the UK and the EU protect
  typefaces as artistic works or designs, but for a limited time (in the
  UK 25 years after marketing; registered designs at most 25 years),
  which a 1982 or 1985 font has passed. ScummVM, for example, declined
  to ship the original Topaz "because that could be a copyright
  violation" and uses a recreation.
- **So:** a font redrawn by someone who licenses it (BESCII) is a much
  smaller risk than a pixel copy. The Amiga theme was dropped
  (2026-10-25, owner's decision): the only free Topaz (Screwtapello's
  Topaz Unicode, ISC) keeps the Kickstart 1.3 glyphs pixel for pixel.

## Candidates not used

| Font | Licence | Why not |
|---|---|---|
| Amiga fonts by dMG (Topaz, TopazPlus, MicroKnight, P0T-NOoDLE, mO'sOul; `github.com/rewtnull/amigafonts`) | README: "These fonts are released under the GPL-FE license: http://www.gnu.org/licenses/gpl-faq.html#FontException", and "Topaz is © AmigaInc." | GPL with the font exception: the exception covers documents, not a firmware that embeds a converted font, so the firmware would fall under the GPL. And dMG cannot license Amiga's Topaz, nor (without their word) MicroKnight, P0T-NOoDLE and mO'sOul, which are credited to their original authors. |
| C64 Pro, C64 Pro Mono and the rest of Style's C64 TrueType (`style64.org/c64-truetype`) | "You MAY NOT: sell this font; include/redistribute this font in any font collection …; You MAY: … include this font without any modification and using the same filenames they were provided with as part of a software package but ONLY if said software package is freely provided to end users." | **No:** no modification (a bitmap table is one), and only in free packages. |
| Topaz Unicode (Screwtapello, `gitlab.com/Screwtapello/topaz-unicode`) | ISC, with "bitmap fonts cannot practically be copyrighted" | The ASCII glyphs are the Kickstart 1.3 Topaz, unmodified (its README); the Amiga theme was dropped. |
| BA67 (`github.com/KungPhoo/ba67-font`) | — | "a merge of the original CBM fonts from the Commodore C64/C128": a ROM copy. |
| DePixel (ingoFonts; a Geneva 9 lookalike) | EULA: "Such converted font software may be used for your own customary internal business or personal use exclusively and may not be distributed or transferred for any purpose." | **No.** |
| Silkscreen (OFL, google/fonts) | OFL 1.1 | Capitals only (lowercase are small capitals); wide. |
| Terminus 4.49.1 (OFL) | OFL 1.1 | Fine, but too close to the Unix theme. |
| Pixel Operator (16 px) and Pixel Operator Bold (CC0) | CC0 | Fine; a possible bar font for a later theme. |
| monogram (datagoblin) and m5x7 / m3x6 (Daniel Linssen) | itch.io pages: "Creative Commons Zero v1.0 Universal" | Not rendered: itch.io has no fixed download URL to pin. Worth a look by hand. |
| Spleen 6x12 / 8x16 | BSD 2-Clause | 5x8 fits the sidebar better; 6x12 is close to Cozette. |
| ChiKareGo (gallery id 3778) | CC BY | The first version; ChiKareGo2 has more glyphs. |
| ChicagoFLF (public domain, in system.css) | public domain | An outline font, not a pixel font. |
| misc-fixed 5x7 / 6x10 | public domain | 5x7 lacks the diagonal arrows; 6x10 is too wide for a 40 px sidebar ("LED 60%" = 42 px). |

## Conversion

- misc-fixed, Cozette, Spleen: used as BDF, unchanged.
- The others: `ttf2bdf.py` (Python, fontTools for the cmap, Pillow/FreeType
  for the pixels, anti-aliasing off) at the native pixel size: 16 for
  ChiKareGo2, FindersKeepers and the VGA 8x14 `.otb` (its bitmap strike is
  16 ppem), 11 for Departure Mono, 8 for IBM BIOS, Pet Me, Tiny5, Pixel
  Operator 8, BESCII and Press Start 2P (written as `arcade.bdf`, named
  Arcade). Only mapped characters are written, and glyph
  boxes are trimmed to the ink. No new packages were needed
  (`python-fonttools` and `python-pillow` were already installed).
- The PICO-8 sheet: `p8sheet2bdf.py` (Pillow) reads each cell's 3×5
  glyph on a 4 px advance, at ×1 (`pico8.bdf`) and with each pixel drawn
  2×2 (`pico8-x2.bdf`). Both cases use the lowercase cells, the normal
  PICO-8 capitals (P8SCII draws its uppercase codes as small "puny"
  capitals), so text looks as typed on PICO-8; in the tables the two
  cases share their bits.
- Run them with `python3 -I`; the downloads are treated as data, each in
  its own directory, and archives are extracted only by member name.
- `tools/screen-fonts` (`mise run screen-fonts`) turns the BDF files of
  the shipping themes into `crates/padii-screen/src/fonts/<font>.rs`: only
  printable ASCII (and, for misc-fixed 5x8 and BESCII, their arrows),
  glyph boxes trimmed to the ink, 1 bit per pixel; a glyph a font lacks
  is stored as its `?`. Each file's header names the source, the author,
  the licence and the changes. It also copies each licence text to
  `crates/padii-screen/fonts-licences/`. A preview-only font must never be
  added there.

## The held history entry

The first mockups drew a held entry inverted with the box tight on the
ink, which is hard to read in every font. Each theme now has a
`<theme>-held.png` sheet with four ways: `tight` (the old one), `pad`
(inverted, one lit pixel around the ink), `frame` (normal text in a one
pixel frame, one pixel away) and `line` (underlined). The main-screen
mockups use `frame`: the text stays as legible as the other entries, and
the mark is clear even with 5 px fonts, where inverted text is still
cramped. It costs two rows more than `tight`; all themes keep four
sidebar lines (`mac-original` three) and the compact key shapes with a
pixel gap between keys.

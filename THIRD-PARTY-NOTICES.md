# Third-party notices

The firmware is MIT (see `LICENSE`), except the bitmap fonts of the
screen themes. Each font is a table in its own file under
`crates/padii-screen/src/fonts/`, stays under its own licence (named in
the file's header), and is built only when a theme that uses it is on
(a cargo feature of `padii-screen`). The full licence texts are in
`crates/padii-screen/fonts-licences/`.

Each table was converted from the font: rendered or read at its native
pixel size, only the printable ASCII glyphs (and, for some, the eight
history arrows) kept, each glyph box trimmed to its ink, packed to 1 bit
per pixel (`tools/screen-fonts`).

| Font | Author, copyright | Licence | Theme | File | Licence text |
|---|---|---|---|---|---|
| ChiKareGo2 | Giles Booth | Creative Commons Attribution (version not stated by the source; to confirm with the author) | `mac` (bar) | `chikarego2.rs` | `ChiKareGo2-NOTICE.txt` |
| Pixel Operator 8 | Jayvee Enaguas (HarvettFox96), (c) 2009-2018 | CC0 1.0 Universal | `mac` (small) | `pixel_operator_8.rs` | `PixelOperator-LICENSE.txt` |
| BmPlus IBM VGA 8x14, BmPlus IBM BIOS 8x8 (The Ultimate Oldschool PC Font Pack v2.2) | VileR, (c) 2016-2020 VileR, <https://int10h.org/oldschool-pc-fonts/> | CC BY-SA 4.0. Share-alike: the two tables are adaptations under CC BY-SA 4.0, in their own files; the rest of the firmware stays MIT | `dos` | `ibm_vga_8x14.rs`, `ibm_bios_8x8.rs` | `OldschoolPCFontPack-LICENSE.txt` |
| misc-fixed 6x13B, 5x8 (X.Org font-misc-misc 1.1.3) | the misc-fixed authors | public domain ("Public domain font. Share and enjoy.") | `unix` | `misc_fixed_6x13b.rs`, `misc_fixed_5x8.rs` | `misc-fixed-COPYING.txt` |
| Departure Mono 1.500 | Copyright 2022-2024 Helena Zhang (helenazhang.com) | SIL Open Font License 1.1, no Reserved Font Name. The table stays under the OFL in its own file; it may be bundled with software, not sold by itself | `modern-a` (bar) | `departure_mono_11.rs` | `DepartureMono-OFL.txt` |
| Tiny5 | Copyright 2022-2024 The Tiny5 Project Authors (<https://github.com/Gissio/font_tiny5>) | SIL Open Font License 1.1, no Reserved Font Name; as Departure Mono | `modern-a` (small) | `tiny5.rs` | `Tiny5-OFL.txt` |
| Cozette 1.30.0 | Copyright (c) 2020, Ines <ines@moonwit.ch> | MIT | `modern-b` (bar) | `cozette.rs` | `Cozette-LICENSE.txt` |
| Spleen 5x8 2.2.0 | Copyright (c) 2018-2026, Frederic Cambus | BSD 2-Clause (the notice, the conditions and the disclaimer are reproduced in `Spleen-LICENSE.txt`) | `modern-b` (small) | `spleen_5x8.rs` | `Spleen-LICENSE.txt` |
| BESCII Mono | Copyright (c) 2025 by Damian Vila | CC0 1.0 Universal | `commodore` | `bescii_mono.rs` | `BESCII-LICENCE.txt` |
| PICO-8 font (×1 and drawn ×2) | Lexaloffle Games (Joseph White, "zep"), from PICO-8 | CC0 1.0 Universal, per the PICO-8 FAQ (<https://www.lexaloffle.com/pico-8.php?page=faq>): "The palette and font are both available under a CC-0 license. -- zep". Lowercase is stored as the capitals, as on PICO-8. The PICO-8 name and logo are not covered | `pico8` (both), `arcade` (small) | `pico8_x2.rs`, `pico8.rs` | `PICO-8-NOTICE.txt` |
| Arcade, derived from Press Start 2P (OFL, Reserved Font Name: Press Start 2P) | Copyright 2012 The Press Start 2P Project Authors (cody@zone38.net); font by CodeMan38 | SIL Open Font License 1.1, with the Reserved Font Name "Press Start 2P". The table is a Modified Version (converted format, ASCII only), so it does not use the Reserved Font Name: it is called Arcade, and Press Start 2P is named only to credit its authors. It stays under the OFL in its own file; it may be bundled with software, not sold by itself | `arcade` (bar) | `arcade.rs` | `Arcade-OFL.txt` |

The preview-only fonts (FindersKeepers, Pet Me) are not in the
repository and not in the firmware; see `tools/screen-preview/FONTS.md`.

## Notices that must travel with a binary

### Cozette (MIT)

```text
MIT License

Copyright (c) 2020, Ines <ines@moonwit.ch>

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

### Spleen (BSD 2-Clause)

```text
Copyright (c) 2018-2026, Frederic Cambus
All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

  * Redistributions of source code must retain the above copyright
    notice, this list of conditions and the following disclaimer.

  * Redistributions in binary form must reproduce the above copyright
    notice, this list of conditions and the following disclaimer in the
    documentation and/or other materials provided with the distribution.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS
BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR
CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF
SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS
INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN
CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE)
ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE
POSSIBILITY OF SUCH DAMAGE.
```

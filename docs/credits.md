---
title: "Credits"
weight: 5
---

The work of other people that picopadii is built on. The pad shows the
short form of this page on its Credits page (in the menu's
Maintenance list,
[§6.8.3](design/screen.md#683-the-fn-keys-layers-the-menu-and-the-status-marks)):
the fonts, the main libraries and the thanks. This page also lists
every crate that the firmware links.

`tools/credits.py` makes the tables between the `credits:` marks
(`mise run credits`). `mise run check:changed` runs `tools/credits.py
--check` when the firmware changes: the check fails when a table is not
current, or when a library of the Credits page has a different version or
licence in `cargo metadata`. Do not edit the tables by hand.

## Special thanks

**[GP2040-CE](https://github.com/OpenStickCommunity/GP2040-CE)** was
the inspiration for picopadii: the idea of an open firmware for arcade
pads on the RP2040, and a reference for what each console expects on
the wire. picopadii has none of its code (see
[the fork assessment](fork-assessment.md) and `CLAUDE.md`: a reference
for console quirks only).

The board data in `crates/padii-boards/boards/` names its source: the
GPIO map, the LED order and the key positions of each Haute42 board
come from GP2040-CE's `configs/*/BoardConfig.h` (MIT licence), and the
S16's data was checked on the pad. The XInput descriptors are the bytes
that a GP2040-CE S16 sends (a capture; they are the descriptors of a
real Xbox 360 pad). These are facts about the hardware and the wire, not
code.

## Fonts

The fonts of the screen themes. Each font file in
`crates/padii-screen/src/fonts/` is under its own licence; the full texts
are in `crates/padii-screen/fonts-licences/`, and `THIRD-PARTY-NOTICES.md`
has a summary. CC-BY and CC-BY-SA ask for credit: the Credits page and
this page give it.

<!-- credits:fonts -->
| Font file | Credit | Licence | Source | Licence text |
|---|---|---|---|---|
| `arcade` | Arcade (derived from Press Start 2P, OFL, Reserved Font Name: Press Start 2P) by CodeMan38 (Copyright 2012 The Press Start 2P Project Authors, cody@zone38.net) | `OFL-1.1-RFN` | <https://github.com/google/fonts/tree/e7db6ca603fd4862010383ff17ffd6cc4ffac1c0/ofl/pressstart2p> | `crates/padii-screen/fonts-licences/Arcade-OFL.txt` |
| `bescii_mono` | BESCII Mono by Damian Vila (Copyright (c) 2025 by Damian Vila) | `CC0-1.0` | <https://codeberg.org/Dmian/font-bescii/src/commit/fc8604e7147891d60c2b57ce70e2e4647905a382> | `crates/padii-screen/fonts-licences/BESCII-LICENCE.txt` |
| `chikarego2` | ChiKareGo2 by Giles Booth | `LicenseRef-CC-BY-ChiKareGo2` | <https://www.pentacom.jp/pentacom/bitfontmaker2/gallery/?action=dl&id=3780> | `crates/padii-screen/fonts-licences/ChiKareGo2-NOTICE.txt` |
| `cozette` | Cozette 1.30.0 by Ines (Copyright (c) 2020, Ines <ines@moonwit.ch>) | `MIT` | <https://github.com/the-moonwitch/Cozette/releases/download/v.1.30.0/cozette.bdf> | `crates/padii-screen/fonts-licences/Cozette-LICENSE.txt` |
| `departure_mono_11` | Departure Mono 1.500 by Helena Zhang (Copyright 2022-2024 Helena Zhang, helenazhang.com) | `OFL-1.1` | <https://github.com/rektdeckard/departure-mono/releases/download/v1.500/DepartureMono-1.500.zip> | `crates/padii-screen/fonts-licences/DepartureMono-OFL.txt` |
| `ibm_bios_8x8` | BmPlus IBM BIOS 8x8 by VileR (The Ultimate Oldschool PC Font Pack v2.2, (c) 2016-2020 VileR) | `CC-BY-SA-4.0` | <https://int10h.org/oldschool-pc-fonts/download/oldschool_pc_font_pack_v2.2_linux.zip> | `crates/padii-screen/fonts-licences/OldschoolPCFontPack-LICENSE.txt` |
| `ibm_vga_8x14` | BmPlus IBM VGA 8x14 by VileR (The Ultimate Oldschool PC Font Pack v2.2, (c) 2016-2020 VileR) | `CC-BY-SA-4.0` | <https://int10h.org/oldschool-pc-fonts/download/oldschool_pc_font_pack_v2.2_linux.zip> | `crates/padii-screen/fonts-licences/OldschoolPCFontPack-LICENSE.txt` |
| `misc_fixed_5x8` | misc-fixed 5x8 by the X.Org misc-fixed authors (font-misc-misc 1.1.3) | `LicenseRef-misc-fixed-public-domain` | <https://www.x.org/releases/individual/font/font-misc-misc-1.1.3.tar.xz> | `crates/padii-screen/fonts-licences/misc-fixed-COPYING.txt` |
| `misc_fixed_6x13b` | misc-fixed 6x13B by the X.Org misc-fixed authors (font-misc-misc 1.1.3) | `LicenseRef-misc-fixed-public-domain` | <https://www.x.org/releases/individual/font/font-misc-misc-1.1.3.tar.xz> | `crates/padii-screen/fonts-licences/misc-fixed-COPYING.txt` |
| `pixel_operator_8` | Pixel Operator 8 by Jayvee Enaguas (HarvettFox96) | `CC0-1.0` | <https://dl.dafont.com/dl/?f=pixel_operator> | `crates/padii-screen/fonts-licences/PixelOperator-LICENSE.txt` |
| `spleen_5x8` | Spleen 5x8 2.2.0 by Frederic Cambus (Copyright (c) 2018-2026, Frederic Cambus) | `BSD-2-Clause` | <https://github.com/fcambus/spleen/releases/download/2.2.0/spleen-2.2.0.tar.gz> | `crates/padii-screen/fonts-licences/Spleen-LICENSE.txt` |
| `tiny5` | Tiny5 by The Tiny5 Project Authors (Copyright 2022-2024, https://github.com/Gissio/font_tiny5) | `OFL-1.1` | <https://github.com/google/fonts/tree/e7db6ca603fd4862010383ff17ffd6cc4ffac1c0/ofl/tiny5> | `crates/padii-screen/fonts-licences/Tiny5-OFL.txt` |
| `tiny8` | Tiny8 (the PICO-8 font) by Lexaloffle Games (Joseph White, "zep"), the PICO-8 font | `CC0-1.0` | <https://www.lexaloffle.com/gfx/pico-8_font_022.png> | `crates/padii-screen/fonts-licences/PICO-8-NOTICE.txt` |
| `tiny8_x2` | Tiny8 x2 (the PICO-8 font, each pixel drawn 2x2) by Lexaloffle Games (Joseph White, "zep"), the PICO-8 font | `CC0-1.0` | <https://www.lexaloffle.com/gfx/pico-8_font_022.png> | `crates/padii-screen/fonts-licences/PICO-8-NOTICE.txt` |
<!-- /credits:fonts -->

## Main libraries

The libraries that the Credits page names (`pad-rp/src/about.rs`). The
embassy crates are the base of the firmware. The firmware builds a
patched copy of embassy-rp (`pad-rp/vendor/embassy-rp`, one fix in the
USB control pipe; [decisions](decisions.md), 2026-11-02). It also
builds a copy of embedded-graphics and embedded-graphics-core
(`vendor/`): their only change lets cargo take `az` 1.3
([decisions](decisions.md), 2026-12-11).

<!-- credits:main -->
| Crate | Version | Licence | Note |
|---|---|---|---|
| embassy-executor | 0.10.0 | `MIT OR Apache-2.0` |  |
| embassy-rp | 0.10.0 | `MIT OR Apache-2.0` | patched copy |
| embassy-usb | 0.6.0 | `MIT OR Apache-2.0` |  |
| embassy-time | 0.5.2 | `MIT OR Apache-2.0` |  |
| embassy-sync | 0.8.0 | `MIT OR Apache-2.0` |  |
| embassy-futures | 0.1.2 | `MIT OR Apache-2.0` |  |
| embedded-graphics | 0.8.2 | `MIT OR Apache-2.0` | patched copy |
| heapless | 0.9.4 | `MIT OR Apache-2.0` |  |
| minicbor | 2.3.1 | `BlueOak-1.0.0` |  |
| cortex-m | 0.7.10 | `MIT OR Apache-2.0` |  |
| cortex-m-rt | 0.7.7 | `MIT OR Apache-2.0` |  |
| defmt | 1.2.0 | `MIT OR Apache-2.0` |  |
| portable-atomic | 1.15.0 | `Apache-2.0 OR MIT` |  |
| smart-leds | 0.4.0 | `MIT OR Apache-2.0` |  |
<!-- /credits:main -->

## Every crate in the firmware

Every crate that the firmware links, in the RP2040 build, the RP2350
build or both (`cargo metadata` of `pad-rp`, the normal dependencies,
as cargo resolves them for each target: a crate here can be one that
the linker then removes).
The build scripts and the procedural macros run on the PC only; their
own dependencies are not in this list. "This project" is a crate of
this repository (MIT).

<!-- credits:crates -->
| Crate | Version | Licence | Builds | From |
|---|---|---|---|---|
| aes | 0.9.4 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| arrayvec | 0.7.9 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| az | 1.3.0 | `MIT/Apache-2.0` | RP2040, RP2350 | crates.io |
| bare-metal | 0.2.5 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| bitfield | 0.13.2 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| bitflags | 1.3.2 | `MIT/Apache-2.0` | RP2040, RP2350 | crates.io |
| bitflags | 2.13.2 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| bytemuck | 1.25.2 | `Zlib OR Apache-2.0 OR MIT` | RP2040, RP2350 | crates.io |
| byteorder | 1.5.1 | `Unlicense OR MIT` | RP2040, RP2350 | crates.io |
| cfg-if | 1.0.5 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| cipher | 0.5.2 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| cordyceps | 0.3.5 | `MIT` | RP2040, RP2350 | crates.io |
| cortex-m | 0.7.10 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| cortex-m-rt | 0.7.7 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| cpubits | 0.1.1 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| critical-section | 1.2.0 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| crypto-common | 0.2.2 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| defmt | 1.2.0 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| defmt-rtt | 1.3.1 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| embassy-embedded-hal | 0.6.0 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| embassy-executor | 0.10.0 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| embassy-executor-timer-queue | 0.1.0 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| embassy-futures | 0.1.2 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| embassy-hal-internal | 0.4.0 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| embassy-hal-internal | 0.5.0 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| embassy-net-driver | 0.2.0 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| embassy-net-driver-channel | 0.4.0 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| embassy-rp | 0.10.0 | `MIT OR Apache-2.0` | RP2040, RP2350 | vendored, patched (`pad-rp/vendor`) |
| embassy-sync | 0.8.0 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| embassy-time | 0.5.2 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| embassy-time-driver | 0.2.3 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| embassy-time-queue-utils | 0.3.2 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| embassy-usb | 0.6.0 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| embassy-usb-driver | 0.2.2 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| embedded-graphics | 0.8.2 | `MIT OR Apache-2.0` | RP2040, RP2350 | vendored, patched (`vendor`) |
| embedded-graphics-core | 0.4.1 | `MIT OR Apache-2.0` | RP2040, RP2350 | vendored, patched (`vendor`) |
| embedded-hal | 0.2.7 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| embedded-hal | 1.0.0 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| embedded-hal-async | 1.0.0 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| embedded-hal-nb | 1.0.0 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| embedded-io | 0.6.1 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| embedded-io | 0.7.1 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| embedded-io-async | 0.6.1 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| embedded-io-async | 0.7.0 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| embedded-storage | 0.3.2 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| embedded-storage-async | 0.4.2 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| encode_unicode | 0.3.6 | `MIT/Apache-2.0` | RP2040, RP2350 | crates.io |
| fixed | 1.31.0 | `MIT/Apache-2.0` | RP2040, RP2350 | crates.io |
| float-cmp | 0.9.0 | `MIT` | RP2040, RP2350 | crates.io |
| futures-core | 0.3.34 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| futures-sink | 0.3.34 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| half | 2.7.1 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| hash32 | 0.3.1 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| heapless | 0.9.4 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| hybrid-array | 0.4.16 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| inout | 0.2.6 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| micromath | 2.2.0 | `Apache-2.0 OR MIT` | RP2040, RP2350 | crates.io |
| minicbor | 2.3.1 | `BlueOak-1.0.0` | RP2040, RP2350 | crates.io |
| nb | 0.1.3 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| nb | 1.1.0 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| num-traits | 0.2.19 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| num_enum | 0.7.6 | `BSD-3-Clause OR MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| pad-rp | 2026.48.0 | `MIT` | RP2040, RP2350 | this project |
| padii-boards | 2026.48.0 | `MIT` | RP2040, RP2350 | this project |
| padii-config | 2026.48.0 | `MIT` | RP2040, RP2350 | this project |
| padii-core | 2026.48.0 | `MIT` | RP2040, RP2350 | this project |
| padii-identity | 2026.48.0 | `MIT` | RP2040, RP2350 | this project |
| padii-lights | 2026.48.0 | `MIT` | RP2040, RP2350 | this project |
| padii-proto | 2026.48.0 | `MIT` | RP2040, RP2350 | this project |
| padii-screen | 2026.48.0 | `MIT AND CC-BY-SA-4.0 AND OFL-1.1 AND OFL-1.1-RFN AND BSD-2-Clause AND CC0-1.0 AND LicenseRef-CC-BY-ChiKareGo2 AND LicenseRef-misc-fixed-public-domain` | RP2040, RP2350 | this project |
| padii-store | 2026.48.0 | `MIT` | RP2040, RP2350 | this project |
| pio | 0.3.0 | `MIT` | RP2040, RP2350 | crates.io |
| pio-core | 0.3.0 | `MIT` | RP2040, RP2350 | crates.io |
| portable-atomic | 1.15.0 | `Apache-2.0 OR MIT` | RP2040, RP2350 | crates.io |
| rand_core | 0.6.4 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| rand_core | 0.9.5 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| rgb | 0.8.53 | `MIT` | RP2040, RP2350 | crates.io |
| rp-binary-info | 0.1.2 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| rp-pac | 7.0.0 | `BSD-3-Clause` | RP2040, RP2350 | crates.io |
| rp-pio-usb-host | 0.1.0 | `MIT` | RP2040, RP2350 | vendored, patched (`pad-rp/vendor`) |
| rp2040-boot2 | 0.3.0 | `BSD-3-Clause` | RP2040, RP2350 | crates.io |
| sequential-storage | 8.0.2 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| serde | 1.0.230 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| serde_core | 1.0.230 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| sha2-const-stable | 0.1.0 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| smart-leds | 0.4.0 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| smart-leds-trait | 0.3.2 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| ssmarshal | 1.0.0 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| stable_deref_trait | 1.2.1 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| static_cell | 2.1.1 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| typenum | 1.20.1 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| usb-device | 0.3.3 | `MIT` | RP2040, RP2350 | crates.io |
| usbd-hid | 0.10.2 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| vcell | 0.1.3 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| void | 1.0.2 | `MIT` | RP2040, RP2350 | crates.io |
| volatile-register | 0.2.2 | `MIT OR Apache-2.0` | RP2040, RP2350 | crates.io |
| zerocopy | 0.8.66 | `BSD-2-Clause OR Apache-2.0 OR MIT` | RP2040, RP2350 | crates.io |
<!-- /credits:crates -->

## The docs site

The site of these pages (`site/`) is built with
[Hugo](https://gohugo.io/). It uses these files of other people. None
of them is in the firmware. The licence text of each is next to its
files.

| Part | Credit | Licence | Files |
|---|---|---|---|
| Theme | [Hextra](https://github.com/imfing/hextra) v0.13.0 by Xin and the Hextra contributors (a trimmed copy) | `MIT` | `site/themes/hextra/` (`LICENSE`) |
| Search | [FlexSearch](https://github.com/nextapps-de/flexsearch) v0.8.143 by Thomas Wilkerling (hosted by Nextapps GmbH) | `Apache-2.0` | `site/assets/lib/flexsearch/` (`LICENSE`) |
| Text font | [iA Writer Duo](https://github.com/iaolo/iA-Fonts) by Information Architects Inc. (Reserved Font Name "iA Writer"), based on IBM Plex by IBM Corp. (Reserved Font Name "Plex"); the official webfonts, not changed | `OFL-1.1-RFN` | `site/static/fonts/ia-writer-duo/` (`LICENSE.md`) |
| Code font | [0xProto](https://github.com/0xType/0xProto) by the 0xType Project Authors; a subset (Latin, punctuation, box drawing) | `OFL-1.1` | `site/static/fonts/0xproto/` (`LICENSE`) |

The look of the site (the colours, the fonts, the `whoami` footer, the
typed headline) is the owner's, copied from the owner's site of sofleii.

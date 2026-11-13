//! Writes padii-screen's font tables (`crates/padii-screen/src/fonts/<font>.rs`)
//! from the BDF files of the shipping themes, and copies each font's
//! licence text to `crates/padii-screen/fonts-licences/`.
//!
//! `mise run screen-fonts` (after `mise run screen-preview:fonts`, which
//! downloads the fonts and makes the BDF files). Only the fonts of the
//! shipping themes are here: a preview-only font (FindersKeepers, Pet Me)
//! must never be added.

use std::fmt::Write as _;
use std::path::Path;
use std::process::ExitCode;

use padii_screen::bdf::BdfFont;

struct Spec {
    /// In `tools/screen-preview/fonts/bdf/`.
    bdf: &'static str,
    /// The Rust module (and file) name.
    module: &'static str,
    /// The font's name in the table (`Font::name`) and the header.
    name: &'static str,
    /// For a renamed derivative (an OFL Reserved Font Name): what it is
    /// derived from, said after the name in the header only.
    derived_from: Option<&'static str>,
    author: &'static str,
    /// Which theme uses it, and how.
    used: &'static str,
    /// The download URL only (`Font::source`).
    source: &'static str,
    /// More about the source, in brackets after the URL in the header only.
    source_note: Option<&'static str>,
    /// The original format, for the "changes" line.
    format: &'static str,
    /// The licence in words, for the header.
    licence: &'static str,
    /// The SPDX licence ID (`Font::licence`). A `LicenseRef-` ID when no
    /// SPDX ID fits; each such ID is also in padii-screen's `license` field.
    spdx: &'static str,
    /// The licence text in `fonts-licences/` (`Font::licence_file`):
    /// copied from `tools/screen-preview/fonts/<licence_from>`, or kept
    /// by hand when `licence_from` is `None`.
    licence_file: &'static str,
    licence_from: Option<&'static str>,
    /// What the licence asks of this file (one paragraph).
    terms: &'static str,
    /// Keep the font's own arrows (only for small fonts that have all eight).
    arrows: bool,
    /// Glyphs drawn alike share their bits (both cases of PICO-8).
    share: bool,
}

const PERMISSIVE: &str = "This file is under that licence, not under the MIT licence of the rest of the firmware.";
const SHARE_ALIKE: &str = "This file is an adaptation of the font and stays under CC BY-SA 4.0 (attribution, \
share-alike), not under the MIT licence of the rest of the firmware: keep it in its own file, keep this \
notice, and share any change to it under the same licence.";
const OFL: &str = "This file is a derivative of the font and stays under the SIL Open Font License 1.1, not \
under the MIT licence of the rest of the firmware: it may be bundled and embedded with any software, but not \
sold by itself; keep it in its own file with the copyright and the licence.";

const SPECS: [Spec; 14] = [
    Spec {
        bdf: "chikarego2.bdf",
        module: "chikarego2",
        derived_from: None,
        name: "ChiKareGo2",
        author: "Giles Booth",
        used: "the profile bar of the `mac` theme",
        source: "https://www.pentacom.jp/pentacom/bitfontmaker2/gallery/?action=dl&id=3780",
        source_note: Some("BitFontMaker2 gallery, id 3780"),
        format: "the TTF (rendered at 16 px by tools/screen-preview/ttf2bdf.py)",
        licence: "Creative Commons Attribution (the gallery page; no version given)",
        // No SPDX ID fits: the gallery page names "Creative Commons Attribution" with no version
        // (fonts-licences/ChiKareGo2-NOTICE.txt). The ID is the one in padii-screen's Cargo.toml.
        spdx: "LicenseRef-CC-BY-ChiKareGo2",
        licence_file: "ChiKareGo2-NOTICE.txt",
        licence_from: None,
        terms: "This file is under that licence, not under the MIT licence of the rest of the firmware. \
Credit: ChiKareGo2 by Giles Booth. Open: which CC BY version (confirm with the author before shipping).",
        arrows: false,
        share: false,
    },
    Spec {
        bdf: "pixel-operator-8.bdf",
        module: "pixel_operator_8",
        derived_from: None,
        name: "Pixel Operator 8",
        author: "Jayvee Enaguas (HarvettFox96)",
        used: "the sidebar and history of the `mac` theme",
        source: "https://dl.dafont.com/dl/?f=pixel_operator",
        source_note: Some("the 2018 release"),
        format: "the TTF (rendered at 8 px by tools/screen-preview/ttf2bdf.py)",
        licence: "CC0 1.0 Universal",
        spdx: "CC0-1.0",
        licence_file: "PixelOperator-LICENSE.txt",
        licence_from: Some("src/pixel-operator/LICENSE.txt"),
        terms: PERMISSIVE,
        arrows: true,
        share: false,
    },
    Spec {
        bdf: "ibm-vga-8x14.bdf",
        module: "ibm_vga_8x14",
        derived_from: None,
        name: "BmPlus IBM VGA 8x14",
        author: "VileR (The Ultimate Oldschool PC Font Pack v2.2, (c) 2016-2020 VileR)",
        used: "the profile bar of the `dos` theme",
        source: "https://int10h.org/oldschool-pc-fonts/download/oldschool_pc_font_pack_v2.2_linux.zip",
        source_note: None,
        format: "the .otb bitmap font (its 16 ppem strike, by tools/screen-preview/ttf2bdf.py)",
        licence: "Creative Commons Attribution-ShareAlike 4.0 International (CC BY-SA 4.0)",
        spdx: "CC-BY-SA-4.0",
        licence_file: "OldschoolPCFontPack-LICENSE.txt",
        licence_from: Some("src/oldschool/LICENSE.TXT"),
        terms: SHARE_ALIKE,
        arrows: false,
        share: false,
    },
    Spec {
        bdf: "ibm-bios-8x8.bdf",
        module: "ibm_bios_8x8",
        derived_from: None,
        name: "BmPlus IBM BIOS 8x8",
        author: "VileR (The Ultimate Oldschool PC Font Pack v2.2, (c) 2016-2020 VileR)",
        used: "the sidebar and history of the `dos` theme",
        source: "https://int10h.org/oldschool-pc-fonts/download/oldschool_pc_font_pack_v2.2_linux.zip",
        source_note: None,
        format: "the .otb bitmap font (its 8 ppem strike, by tools/screen-preview/ttf2bdf.py)",
        licence: "Creative Commons Attribution-ShareAlike 4.0 International (CC BY-SA 4.0)",
        spdx: "CC-BY-SA-4.0",
        licence_file: "OldschoolPCFontPack-LICENSE.txt",
        licence_from: Some("src/oldschool/LICENSE.TXT"),
        terms: SHARE_ALIKE,
        arrows: true,
        share: false,
    },
    Spec {
        bdf: "misc-fixed-6x13B.bdf",
        module: "misc_fixed_6x13b",
        derived_from: None,
        name: "misc-fixed 6x13B",
        author: "the X.Org misc-fixed authors (font-misc-misc 1.1.3)",
        used: "the profile bar of the `unix` theme",
        source: "https://www.x.org/releases/individual/font/font-misc-misc-1.1.3.tar.xz",
        source_note: None,
        format: "the BDF",
        licence: "public domain (\"Public domain font.  Share and enjoy.\")",
        // No SPDX ID fits: the notice is one line ("Public domain font.  Share and enjoy."), with no
        // licence text (fonts-licences/misc-fixed-COPYING.txt).
        spdx: "LicenseRef-misc-fixed-public-domain",
        licence_file: "misc-fixed-COPYING.txt",
        licence_from: Some("src/misc-fixed/COPYING"),
        terms: "Public domain: no conditions.",
        arrows: false,
        share: false,
    },
    Spec {
        bdf: "misc-fixed-5x8.bdf",
        module: "misc_fixed_5x8",
        derived_from: None,
        name: "misc-fixed 5x8",
        author: "the X.Org misc-fixed authors (font-misc-misc 1.1.3)",
        used: "the sidebar and history of the `unix` theme",
        source: "https://www.x.org/releases/individual/font/font-misc-misc-1.1.3.tar.xz",
        source_note: None,
        format: "the BDF",
        licence: "public domain (\"Public domain font.  Share and enjoy.\")",
        // No SPDX ID fits: see misc-fixed 6x13B.
        spdx: "LicenseRef-misc-fixed-public-domain",
        licence_file: "misc-fixed-COPYING.txt",
        licence_from: Some("src/misc-fixed/COPYING"),
        terms: "Public domain: no conditions.",
        arrows: true,
        share: false,
    },
    Spec {
        bdf: "departure-mono-11.bdf",
        module: "departure_mono_11",
        derived_from: None,
        name: "Departure Mono 1.500",
        author: "Helena Zhang (Copyright 2022-2024 Helena Zhang, helenazhang.com)",
        used: "the profile bar of the `modern-a` theme",
        source: "https://github.com/rektdeckard/departure-mono/releases/download/v1.500/DepartureMono-1.500.zip",
        source_note: None,
        format: "the OTF (rendered at 11 px by tools/screen-preview/ttf2bdf.py)",
        licence: "SIL Open Font License 1.1 (no Reserved Font Name)",
        spdx: "OFL-1.1",
        licence_file: "DepartureMono-OFL.txt",
        licence_from: Some("src/departure-mono/LICENSE"),
        terms: OFL,
        arrows: false,
        share: false,
    },
    Spec {
        bdf: "tiny5.bdf",
        module: "tiny5",
        derived_from: None,
        name: "Tiny5",
        author: "The Tiny5 Project Authors (Copyright 2022-2024, https://github.com/Gissio/font_tiny5)",
        used: "the sidebar and history of the `modern-a` theme (without its arrows: the theme uses the built-in ones)",
        source: "https://github.com/google/fonts/tree/e7db6ca603fd4862010383ff17ffd6cc4ffac1c0/ofl/tiny5",
        source_note: None,
        format: "the TTF (rendered at 8 px by tools/screen-preview/ttf2bdf.py)",
        licence: "SIL Open Font License 1.1 (no Reserved Font Name)",
        spdx: "OFL-1.1",
        licence_file: "Tiny5-OFL.txt",
        licence_from: Some("download/tiny5/OFL.txt"),
        terms: OFL,
        arrows: false,
        share: false,
    },
    Spec {
        bdf: "cozette.bdf",
        module: "cozette",
        derived_from: None,
        name: "Cozette 1.30.0",
        author: "Ines (Copyright (c) 2020, Ines <ines@moonwit.ch>)",
        used: "the profile bar of the `modern-b` theme",
        source: "https://github.com/the-moonwitch/Cozette/releases/download/v.1.30.0/cozette.bdf",
        source_note: None,
        format: "the BDF",
        licence: "MIT",
        spdx: "MIT",
        licence_file: "Cozette-LICENSE.txt",
        licence_from: Some("download/cozette/LICENSE"),
        terms: "This file is under that licence (Cozette's copyright notice and permission notice must stay \
with it), not under the MIT licence of the rest of the firmware.",
        arrows: false,
        share: false,
    },
    Spec {
        bdf: "spleen-5x8.bdf",
        module: "spleen_5x8",
        derived_from: None,
        name: "Spleen 5x8 2.2.0",
        author: "Frederic Cambus (Copyright (c) 2018-2026, Frederic Cambus)",
        used: "the sidebar and history of the `modern-b` theme",
        source: "https://github.com/fcambus/spleen/releases/download/2.2.0/spleen-2.2.0.tar.gz",
        source_note: None,
        format: "the BDF",
        licence: "BSD 2-Clause",
        spdx: "BSD-2-Clause",
        licence_file: "Spleen-LICENSE.txt",
        licence_from: Some("src/spleen/LICENSE"),
        terms: "This file is under that licence, not under the MIT licence of the rest of the firmware. A \
binary that contains it must reproduce the copyright notice, the conditions and the disclaimer in its \
documentation (THIRD-PARTY-NOTICES.md).",
        arrows: true,
        share: false,
    },
    Spec {
        bdf: "bescii-mono.bdf",
        module: "bescii_mono",
        derived_from: None,
        name: "BESCII Mono",
        author: "Damian Vila (Copyright (c) 2025 by Damian Vila)",
        used: "both fonts of the `commodore` theme",
        source: "https://codeberg.org/Dmian/font-bescii/src/commit/fc8604e7147891d60c2b57ce70e2e4647905a382",
        source_note: None,
        format: "the TTF (rendered at 8 px by tools/screen-preview/ttf2bdf.py)",
        licence: "CC0 1.0 Universal",
        spdx: "CC0-1.0",
        licence_file: "BESCII-LICENCE.txt",
        licence_from: Some("download/bescii/LICENCE"),
        terms: "This file is under that licence, not under the MIT licence of the rest of the firmware. A C64 \
lookalike that keeps about half of the ROM glyphs (see tools/screen-preview/FONTS.md, the ROM note).",
        arrows: true,
        share: false,
    },
    Spec {
        bdf: "pico8-x2.bdf",
        module: "tiny8_x2",
        derived_from: None,
        name: "Tiny8 x2 (the PICO-8 font, each pixel drawn 2x2)",
        author: "Lexaloffle Games (Joseph White, \"zep\"), the PICO-8 font",
        used: "the profile bar of the `tiny8` theme",
        source: "https://www.lexaloffle.com/gfx/pico-8_font_022.png",
        source_note: Some("the font sheet of the PICO-8 FAQ"),
        format: "the PICO-8 font sheet (read by tools/screen-preview/p8sheet2bdf.py, each font pixel drawn as \
2x2; the uppercase codes use the lowercase glyphs, the normal PICO-8 capitals, as on PICO-8)",
        licence: "CC0 1.0 Universal (the PICO-8 FAQ: \"The palette and font are both available under a CC-0 \
license. -- zep\")",
        spdx: "CC0-1.0",
        licence_file: "PICO-8-NOTICE.txt",
        licence_from: None,
        terms: PERMISSIVE,
        arrows: false,
        share: true,
    },
    Spec {
        bdf: "pico8.bdf",
        module: "tiny8",
        derived_from: None,
        name: "Tiny8 (the PICO-8 font)",
        author: "Lexaloffle Games (Joseph White, \"zep\"), the PICO-8 font",
        used: "the sidebar and history of the `tiny8` and `arcade` themes",
        source: "https://www.lexaloffle.com/gfx/pico-8_font_022.png",
        source_note: Some("the font sheet of the PICO-8 FAQ"),
        format: "the PICO-8 font sheet (read by tools/screen-preview/p8sheet2bdf.py; the uppercase codes use the \
lowercase glyphs, the normal PICO-8 capitals, as on PICO-8)",
        licence: "CC0 1.0 Universal (the PICO-8 FAQ: \"The palette and font are both available under a CC-0 \
license. -- zep\")",
        spdx: "CC0-1.0",
        licence_file: "PICO-8-NOTICE.txt",
        licence_from: None,
        terms: PERMISSIVE,
        arrows: false,
        share: true,
    },
    Spec {
        bdf: "arcade.bdf",
        module: "arcade",
        name: "Arcade",
        derived_from: Some("derived from Press Start 2P, OFL, Reserved Font Name: Press Start 2P"),
        author: "CodeMan38 (Copyright 2012 The Press Start 2P Project Authors, cody@zone38.net)",
        used: "the profile bar of the `arcade` theme",
        source: "https://github.com/google/fonts/tree/e7db6ca603fd4862010383ff17ffd6cc4ffac1c0/ofl/pressstart2p",
        source_note: None,
        format: "the TTF (rendered at 8 px by tools/screen-preview/ttf2bdf.py)",
        licence: "SIL Open Font License 1.1, with the Reserved Font Name \"Press Start 2P\"",
        spdx: "OFL-1.1-RFN",
        licence_file: "Arcade-OFL.txt",
        licence_from: Some("download/press-start-2p/OFL.txt"),
        terms: "This file is a Modified Version of the font and stays under the SIL Open Font License 1.1, not \
under the MIT licence of the rest of the firmware: it may be bundled and embedded with any software, but not \
sold by itself; keep it in its own file with the copyright and the licence. As a Modified Version it must not \
use the Reserved Font Name: it is called Arcade, and Press Start 2P is named only to credit its authors.",
        arrows: false,
        share: false,
    },
];

/// Wraps `text` into `//!` lines of at most 100 columns.
fn doc(out: &mut String, text: &str) {
    let mut line = String::from("//!");
    for word in text.split_whitespace() {
        if line.len() + 1 + word.len() > 100 && line.len() > 3 {
            out.push_str(&line);
            out.push('\n');
            line = String::from("//!");
        }
        line.push(' ');
        line.push_str(word);
    }
    out.push_str(&line);
    out.push('\n');
}

fn generate(spec: &Spec, fonts: &Path, out_dir: &Path) -> Result<(usize, usize), String> {
    let path = fonts.join("bdf").join(spec.bdf);
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let font = BdfFont::parse(spec.bdf, &text)?;
    let arrows = spec.arrows && font.has_arrows();
    let p = font.pack_sharing(arrows, spec.share)?;
    let table = BdfFont::table_chars(arrows);
    let glyph_bytes = p.glyphs.len() * size_of::<padii_screen::font::Glyph>();

    let mut s = String::new();
    doc(&mut s, &format!("{}: {}.", spec.name, spec.used));
    s.push_str("//!\n");
    doc(
        &mut s,
        &format!(
            "GENERATED by tools/screen-fonts (`mise run screen-fonts`) from \
             tools/screen-preview/fonts/bdf/{}. Do not edit.",
            spec.bdf
        ),
    );
    s.push_str("//!\n");
    let font_name = match spec.derived_from {
        Some(from) => format!("{} ({from})", spec.name),
        None => spec.name.to_string(),
    };
    // The "Font:" line is `Font::credit` and a period; `fonts::tests` checks that the lines agree with the fields.
    let credit = format!("{font_name} by {}", spec.author);
    doc(&mut s, &format!("Font: {credit}."));
    match spec.source_note {
        Some(note) => doc(&mut s, &format!("Source: {} ({note}).", spec.source)),
        None => doc(&mut s, &format!("Source: {}.", spec.source)),
    }
    doc(
        &mut s,
        &format!(
            "Licence: {} (SPDX ID: {}); the text is in crates/padii-screen/fonts-licences/{}.",
            spec.licence, spec.spdx, spec.licence_file
        ),
    );
    s.push_str("//!\n");
    doc(&mut s, spec.terms);
    s.push_str("//!\n");
    let kept = if arrows {
        "printable ASCII and the font's eight arrows"
    } else {
        "printable ASCII (the screen draws the built-in arrows)"
    };
    let mut changes = format!(
        "Changes: converted from {} to a packed 1-bpp table; only {} are kept; each glyph box is trimmed to its ink.",
        spec.format, kept
    );
    if spec.share {
        changes.push_str(" Glyphs drawn alike share their bits.");
    }
    if !p.missing.is_empty() {
        let list: String = p.missing.iter().map(|c| format!("{c:?} ")).collect();
        let _ = write!(changes, " Not in the font, drawn as '?': {}.", list.trim_end());
    }
    doc(&mut s, &changes);
    doc(
        &mut s,
        &format!(
            "Size: {} glyphs, {} bytes of glyph table and {} bytes of bitmap.",
            p.glyphs.len(),
            glyph_bytes,
            p.bitmap.len()
        ),
    );
    s.push('\n');
    s.push_str("use crate::font::{Font, Glyph, g};\n\n");
    // One field on each line, as rustfmt writes a long struct literal.
    let _ = writeln!(
        s,
        "pub static FONT: Font = Font {{\n    name: {:?},\n    ascent: {},\n    descent: {},\n    \
         glyphs: &GLYPHS,\n    bitmap: &BITMAP,\n    licence: {:?},\n    credit: {:?},\n    source: {:?},\n    \
         licence_file: {:?},\n}};\n",
        spec.name, p.ascent, p.descent, spec.spdx, credit, spec.source, spec.licence_file
    );
    s.push_str("/// advance, width, height, x offset, y offset (bottom above the baseline), bit offset\n");
    s.push_str("#[rustfmt::skip]\n");
    let _ = writeln!(s, "static GLYPHS: [Glyph; {}] = [", p.glyphs.len());
    for (g, c) in p.glyphs.iter().zip(&table) {
        let _ = writeln!(
            s,
            "    g({}, {}, {}, {}, {}, {}), // {:?}",
            g.advance,
            g.width(),
            g.height(),
            g.x_off,
            g.y_off,
            g.bits,
            c
        );
    }
    s.push_str("];\n\n#[rustfmt::skip]\n");
    let _ = writeln!(s, "static BITMAP: [u8; {}] = [", p.bitmap.len());
    for chunk in p.bitmap.chunks(16) {
        let row: Vec<String> = chunk.iter().map(|b| format!("0x{b:02X}")).collect();
        let _ = writeln!(s, "    {},", row.join(", "));
    }
    s.push_str("];\n");

    let file = out_dir.join(format!("{}.rs", spec.module));
    std::fs::write(&file, s).map_err(|e| format!("{}: {e}", file.display()))?;
    Ok((glyph_bytes, p.bitmap.len()))
}

fn run() -> Result<(), String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).ok_or("no repository root")?;
    let fonts = root.join("tools/screen-preview/fonts");
    let crate_dir = root.join("crates/padii-screen");
    if !fonts.join("bdf").is_dir() {
        return Err("no BDF fonts; run `mise run screen-preview:fonts` first".into());
    }
    for spec in &SPECS {
        let (glyphs, bitmap) = generate(spec, &fonts, &crate_dir.join("src/fonts"))?;
        println!("{:<20} {:>5} B glyph table + {:>5} B bitmap = {:>5} B", spec.module, glyphs, bitmap, glyphs + bitmap);
        if let Some(from) = spec.licence_from {
            let src = fonts.join(from);
            let dst = crate_dir.join("fonts-licences").join(spec.licence_file);
            std::fs::copy(&src, &dst).map_err(|e| format!("{} -> {}: {e}", src.display(), dst.display()))?;
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("screen-fonts: {e}");
            ExitCode::FAILURE
        }
    }
}

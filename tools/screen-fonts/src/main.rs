//! Writes pad-screen's font tables (`crates/pad-screen/src/fonts/<font>.rs`)
//! from the BDF files of the shipping themes, and copies each font's
//! licence text to `crates/pad-screen/fonts-licences/`.
//!
//! `mise run screen-fonts` (after `mise run screen-preview:fonts`, which
//! downloads the fonts and makes the BDF files). Only the fonts of the
//! shipping themes are here: a preview-only font (FindersKeepers, Pet Me)
//! must never be added.

use std::fmt::Write as _;
use std::path::Path;
use std::process::ExitCode;

use pad_screen::bdf::BdfFont;

struct Spec {
    /// In `tools/screen-preview/fonts/bdf/`.
    bdf: &'static str,
    /// The Rust module (and file) name.
    module: &'static str,
    name: &'static str,
    author: &'static str,
    /// Which theme uses it, and how.
    used: &'static str,
    source: &'static str,
    /// The original format, for the "changes" line.
    format: &'static str,
    licence: &'static str,
    /// The licence text: copied from `tools/screen-preview/fonts/<from>`,
    /// or `None` for a notice kept by hand in `fonts-licences/`.
    licence_file: &'static str,
    licence_from: Option<&'static str>,
    /// What the licence asks of this file (one paragraph).
    terms: &'static str,
    /// Keep the font's own arrows (only for small fonts that have all eight).
    arrows: bool,
}

const PERMISSIVE: &str = "This file is under that licence, not under the MIT licence of the rest of the firmware.";
const SHARE_ALIKE: &str = "This file is an adaptation of the font and stays under CC BY-SA 4.0 (attribution, \
share-alike), not under the MIT licence of the rest of the firmware: keep it in its own file, keep this \
notice, and share any change to it under the same licence.";
const OFL: &str = "This file is a derivative of the font and stays under the SIL Open Font License 1.1, not \
under the MIT licence of the rest of the firmware: it may be bundled and embedded with any software, but not \
sold by itself; keep it in its own file with the copyright and the licence.";

const SPECS: [Spec; 11] = [
    Spec {
        bdf: "chikarego2.bdf",
        module: "chikarego2",
        name: "ChiKareGo2",
        author: "Giles Booth",
        used: "the profile bar of the `mac` theme",
        source: "https://www.pentacom.jp/pentacom/bitfontmaker2/gallery/?action=dl&id=3780 (BitFontMaker2 gallery, id 3780)",
        format: "the TTF (rendered at 16 px by tools/screen-preview/ttf2bdf.py)",
        licence: "Creative Commons Attribution (the gallery page; no version given)",
        licence_file: "ChiKareGo2-NOTICE.txt",
        licence_from: None,
        terms: "This file is under that licence, not under the MIT licence of the rest of the firmware. \
Credit: ChiKareGo2 by Giles Booth. Open: which CC BY version (confirm with the author before shipping).",
        arrows: false,
    },
    Spec {
        bdf: "pixel-operator-8.bdf",
        module: "pixel_operator_8",
        name: "Pixel Operator 8",
        author: "Jayvee Enaguas (HarvettFox96)",
        used: "the sidebar and history of the `mac` theme",
        source: "https://dl.dafont.com/dl/?f=pixel_operator (the 2018 release)",
        format: "the TTF (rendered at 8 px by tools/screen-preview/ttf2bdf.py)",
        licence: "CC0 1.0 Universal",
        licence_file: "PixelOperator-LICENSE.txt",
        licence_from: Some("src/pixel-operator/LICENSE.txt"),
        terms: PERMISSIVE,
        arrows: true,
    },
    Spec {
        bdf: "ibm-vga-8x14.bdf",
        module: "ibm_vga_8x14",
        name: "BmPlus IBM VGA 8x14",
        author: "VileR (The Ultimate Oldschool PC Font Pack v2.2, (c) 2016-2020 VileR)",
        used: "the profile bar of the `dos` theme",
        source: "https://int10h.org/oldschool-pc-fonts/download/oldschool_pc_font_pack_v2.2_linux.zip",
        format: "the .otb bitmap font (its 16 ppem strike, by tools/screen-preview/ttf2bdf.py)",
        licence: "Creative Commons Attribution-ShareAlike 4.0 International (CC BY-SA 4.0)",
        licence_file: "OldschoolPCFontPack-LICENSE.txt",
        licence_from: Some("src/oldschool/LICENSE.TXT"),
        terms: SHARE_ALIKE,
        arrows: false,
    },
    Spec {
        bdf: "ibm-bios-8x8.bdf",
        module: "ibm_bios_8x8",
        name: "BmPlus IBM BIOS 8x8",
        author: "VileR (The Ultimate Oldschool PC Font Pack v2.2, (c) 2016-2020 VileR)",
        used: "the sidebar and history of the `dos` theme",
        source: "https://int10h.org/oldschool-pc-fonts/download/oldschool_pc_font_pack_v2.2_linux.zip",
        format: "the .otb bitmap font (its 8 ppem strike, by tools/screen-preview/ttf2bdf.py)",
        licence: "Creative Commons Attribution-ShareAlike 4.0 International (CC BY-SA 4.0)",
        licence_file: "OldschoolPCFontPack-LICENSE.txt",
        licence_from: Some("src/oldschool/LICENSE.TXT"),
        terms: SHARE_ALIKE,
        arrows: true,
    },
    Spec {
        bdf: "misc-fixed-6x13B.bdf",
        module: "misc_fixed_6x13b",
        name: "misc-fixed 6x13B",
        author: "the X.Org misc-fixed authors (font-misc-misc 1.1.3)",
        used: "the profile bar of the `unix` theme",
        source: "https://www.x.org/releases/individual/font/font-misc-misc-1.1.3.tar.xz",
        format: "the BDF",
        licence: "public domain (\"Public domain font.  Share and enjoy.\")",
        licence_file: "misc-fixed-COPYING.txt",
        licence_from: Some("src/misc-fixed/COPYING"),
        terms: "Public domain: no conditions.",
        arrows: false,
    },
    Spec {
        bdf: "misc-fixed-5x8.bdf",
        module: "misc_fixed_5x8",
        name: "misc-fixed 5x8",
        author: "the X.Org misc-fixed authors (font-misc-misc 1.1.3)",
        used: "the sidebar and history of the `unix` theme",
        source: "https://www.x.org/releases/individual/font/font-misc-misc-1.1.3.tar.xz",
        format: "the BDF",
        licence: "public domain (\"Public domain font.  Share and enjoy.\")",
        licence_file: "misc-fixed-COPYING.txt",
        licence_from: Some("src/misc-fixed/COPYING"),
        terms: "Public domain: no conditions.",
        arrows: true,
    },
    Spec {
        bdf: "departure-mono-11.bdf",
        module: "departure_mono_11",
        name: "Departure Mono 1.500",
        author: "Helena Zhang (Copyright 2022-2024 Helena Zhang, helenazhang.com)",
        used: "the profile bar of the `modern-a` theme",
        source: "https://github.com/rektdeckard/departure-mono/releases/download/v1.500/DepartureMono-1.500.zip",
        format: "the OTF (rendered at 11 px by tools/screen-preview/ttf2bdf.py)",
        licence: "SIL Open Font License 1.1 (no Reserved Font Name)",
        licence_file: "DepartureMono-OFL.txt",
        licence_from: Some("src/departure-mono/LICENSE"),
        terms: OFL,
        arrows: false,
    },
    Spec {
        bdf: "tiny5.bdf",
        module: "tiny5",
        name: "Tiny5",
        author: "The Tiny5 Project Authors (Copyright 2022-2024, https://github.com/Gissio/font_tiny5)",
        used: "the sidebar and history of the `modern-a` theme (without its arrows: the theme uses the built-in ones)",
        source: "https://github.com/google/fonts/tree/e7db6ca603fd4862010383ff17ffd6cc4ffac1c0/ofl/tiny5",
        format: "the TTF (rendered at 8 px by tools/screen-preview/ttf2bdf.py)",
        licence: "SIL Open Font License 1.1 (no Reserved Font Name)",
        licence_file: "Tiny5-OFL.txt",
        licence_from: Some("download/tiny5/OFL.txt"),
        terms: OFL,
        arrows: false,
    },
    Spec {
        bdf: "cozette.bdf",
        module: "cozette",
        name: "Cozette 1.30.0",
        author: "Ines (Copyright (c) 2020, Ines <ines@moonwit.ch>)",
        used: "the profile bar of the `modern-b` theme",
        source: "https://github.com/the-moonwitch/Cozette/releases/download/v.1.30.0/cozette.bdf",
        format: "the BDF",
        licence: "MIT",
        licence_file: "Cozette-LICENSE.txt",
        licence_from: Some("download/cozette/LICENSE"),
        terms: "This file is under that licence (Cozette's copyright notice and permission notice must stay \
with it), not under the MIT licence of the rest of the firmware.",
        arrows: false,
    },
    Spec {
        bdf: "spleen-5x8.bdf",
        module: "spleen_5x8",
        name: "Spleen 5x8 2.2.0",
        author: "Frederic Cambus (Copyright (c) 2018-2026, Frederic Cambus)",
        used: "the sidebar and history of the `modern-b` theme",
        source: "https://github.com/fcambus/spleen/releases/download/2.2.0/spleen-2.2.0.tar.gz",
        format: "the BDF",
        licence: "BSD 2-Clause",
        licence_file: "Spleen-LICENSE.txt",
        licence_from: Some("src/spleen/LICENSE"),
        terms: "This file is under that licence, not under the MIT licence of the rest of the firmware. A \
binary that contains it must reproduce the copyright notice, the conditions and the disclaimer in its \
documentation (THIRD-PARTY-NOTICES.md).",
        arrows: true,
    },
    Spec {
        bdf: "bescii-mono.bdf",
        module: "bescii_mono",
        name: "BESCII Mono",
        author: "Damian Vila (Copyright (c) 2025 by Damian Vila)",
        used: "both fonts of the `commodore` theme",
        source: "https://codeberg.org/Dmian/font-bescii/src/commit/fc8604e7147891d60c2b57ce70e2e4647905a382",
        format: "the TTF (rendered at 8 px by tools/screen-preview/ttf2bdf.py)",
        licence: "CC0 1.0 Universal",
        licence_file: "BESCII-LICENCE.txt",
        licence_from: Some("download/bescii/LICENCE"),
        terms: "This file is under that licence, not under the MIT licence of the rest of the firmware. A C64 \
lookalike that keeps about half of the ROM glyphs (see tools/screen-preview/FONTS.md, the ROM note).",
        arrows: true,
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
    let p = font.pack_with(arrows)?;
    let table = BdfFont::table_chars(arrows);
    let glyph_bytes = p.glyphs.len() * size_of::<pad_screen::font::Glyph>();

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
    doc(&mut s, &format!("Font: {} by {}.", spec.name, spec.author));
    doc(&mut s, &format!("Source: {}.", spec.source));
    doc(
        &mut s,
        &format!("Licence: {}; the text is in crates/pad-screen/fonts-licences/{}.", spec.licence, spec.licence_file),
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
    let _ = writeln!(
        s,
        "pub static FONT: Font = Font {{ name: {:?}, ascent: {}, descent: {}, glyphs: &GLYPHS, bitmap: &BITMAP }};\n",
        spec.name, p.ascent, p.descent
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
    let crate_dir = root.join("crates/pad-screen");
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

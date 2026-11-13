//! The guide's drawings: each one has every key of its model once; the
//! boot keys and the BOOTSEL keys match the firmware's tables; the files
//! in `docs/guide/images/layout/` are the tool's output now.

use pad_layout::figures::{self, guide, short_id};
use pad_layout::svg::render;
use pad_rp_host_tests::board::{BOARD, MODEL, keys};
use pad_rp_host_tests::config::input_mode_of;
use pad_rp_host_tests::profile::BOOT_KEYS;
use padii_boards::KEY_NAMES;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// The value of attribute `name` in `tag`.
fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let start = tag.find(&format!(" {name}=\""))? + name.len() + 3;
    let len = tag[start..].find('"')?;
    Some(&tag[start..start + len])
}

/// The keys of an SVG: input name → (tint, text), in file order.
fn keys_of(svg: &str) -> Vec<(String, Option<(String, String)>)> {
    svg.lines()
        .filter(|l| l.starts_with("<g class=\"key "))
        .map(|l| {
            let key = attr(l, "data-key").expect("each key group names its key").to_string();
            let mark = attr(l, "data-tint").map(|t| (t.to_string(), attr(l, "data-text").unwrap_or("").to_string()));
            (key, mark)
        })
        .collect()
}

fn marks(svg: &str, tint: &str) -> BTreeMap<String, String> {
    keys_of(svg)
        .into_iter()
        .filter_map(|(k, m)| m.filter(|(t, _)| t == tint).map(|(_, text)| (k, text.replace("&amp;", "&"))))
        .collect()
}

#[test]
fn each_drawing_has_every_key_of_its_model_once() {
    for o in guide() {
        let svg = render(&o.figure);
        let mut got: Vec<String> = keys_of(&svg).into_iter().map(|(k, _)| k).collect();
        let mut want: Vec<String> =
            o.figure.model.keys.iter().map(|k| KEY_NAMES[usize::from(k.id.0)].to_string()).collect();
        got.sort();
        want.sort();
        assert_eq!(got, want, "{}", o.file);
    }
}

#[test]
fn every_model_has_a_plain_layout() {
    let files: Vec<String> = guide().into_iter().map(|o| o.file).collect();
    for m in figures::models() {
        let f = format!("{}-layout.svg", short_id(m));
        assert!(files.contains(&f), "{f}");
    }
    assert_eq!(short_id(&MODEL), "s16");
}

fn s16(file: &str) -> String {
    let o = guide().into_iter().find(|o| o.file == file).expect("the guide has the file");
    render(&o.figure)
}

/// The firmware's boot key table (`pad-rp/src/profile.rs`) is the one
/// drawn: the tool reads the factory global settings, which the firmware
/// uses; this compares both.
#[test]
fn the_boot_keys_are_the_firmwares() {
    let svg = s16("s16-boot-keys.svg");
    let want: BTreeMap<String, String> = BOOT_KEYS
        .iter()
        .map(|(k, m)| (KEY_NAMES[usize::from(k.0)].to_string(), input_mode_of(*m).name().to_string()))
        .collect();
    assert_eq!(marks(&svg, "held"), want);
    let bootsel: BTreeMap<String, String> = BOARD
        .bootsel
        .at_boot
        .iter()
        .map(|k| (KEY_NAMES[usize::from(k.0)].to_string(), "BOOTSEL".to_string()))
        .collect();
    assert_eq!(marks(&svg, "combo"), bootsel);
    // CLAUDE.md, "Hardware": Back + Start (S1 + S2) at plug-in.
    assert_eq!(BOARD.bootsel.at_boot, [keys::S1, keys::S2]);
}

/// The menu's directions: `menu::dir` (private) reads Up and the second
/// Up as Up, and Down, Left, Right. The drawing takes them from the
/// factory profile's D-pad keys; this list is a copy of `menu::dir`.
#[test]
fn the_menu_directions_are_the_menus() {
    let svg = s16("s16-menu-keys.svg");
    let got = marks(&svg, "held");
    for (k, d) in
        [(keys::UP, "Up"), (keys::UP2, "Up"), (keys::DOWN, "Down"), (keys::LEFT, "Left"), (keys::RIGHT, "Right")]
    {
        assert_eq!(got.get(KEY_NAMES[usize::from(k.0)]).map(String::as_str), Some(d));
    }
    assert_eq!(marks(&svg, "accent").get("turbo").map(String::as_str), Some("Fn 3 s"));
}

#[test]
fn the_fn_layer_opens_the_pages_from_their_keys() {
    let svg = s16("s16-fn-layer.svg");
    let combo = marks(&svg, "combo");
    let want: BTreeMap<String, String> =
        [("s2", "Quick settings"), ("a1", "Menu"), ("s1", "Variants"), ("a2", "Profiles")]
            .into_iter()
            .map(|(k, t)| (k.to_string(), t.to_string()))
            .collect();
    assert_eq!(combo, want);
}

fn guide_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..").join(pad_layout::GUIDE_DIR)
}

/// The committed drawings are the output of the tool now: after a change
/// to a model file or the firmware's tables, `mise run docs:layouts`.
#[test]
fn the_committed_files_are_current() {
    let dir = guide_dir();
    let outputs = guide();
    for o in &outputs {
        let path = dir.join(&o.file);
        let on_disk = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(on_disk == render(&o.figure), "{} is old: run `mise run docs:layouts`", path.display());
    }
    for entry in std::fs::read_dir(&dir).expect("the guide's layout directory exists") {
        let name = entry.expect("a directory entry").file_name().to_string_lossy().to_string();
        if name.ends_with(".svg") {
            assert!(outputs.iter().any(|o| o.file == name), "{name}: no model or drawing makes it");
        }
    }
}

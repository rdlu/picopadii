//! `FIELDS.md` agrees with the code: each record's field indexes and
//! names, the defaults in backticks that this test knows, and the codes
//! and names of the enums. A new field or code fails here until the page
//! has it.

use minicbor::encode::write::Cursor;
use minicbor::{Decode, Decoder, Encode};
use padii_boards::haute42_cosmox::S16;
use padii_config::*;
use std::collections::BTreeMap;
use std::fmt::Debug;

fn page() -> String {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/FIELDS.md");
    std::fs::read_to_string(path).unwrap()
}

/// The rows of the first table after the heading `heading` (the whole
/// line), without the header row; each cell trimmed.
fn table(page: &str, heading: &str) -> Vec<Vec<String>> {
    let mut lines = page.lines().skip_while(|l| *l != heading);
    assert!(lines.next().is_some(), "FIELDS.md has no heading {heading:?}");
    lines
        .skip_while(|l| !l.starts_with('|'))
        .take_while(|l| l.starts_with('|'))
        .skip(2)
        .map(|l| l.trim_matches('|').split('|').map(|c| c.trim().to_string()).collect())
        .collect()
}

/// The text of the first backtick span of a cell.
fn span(cell: &str) -> Option<&str> {
    let start = cell.find('`')? + 1;
    let len = cell[start..].find('`')?;
    Some(&cell[start..start + len])
}

fn encode<T: Encode<()> + ?Sized>(v: &T) -> Vec<u8> {
    let mut buf = [0u8; 2048];
    let mut c = Cursor::new(&mut buf[..]);
    minicbor::encode(v, &mut c).unwrap();
    let n = c.position();
    buf[..n].to_vec()
}

/// A short CBOR diagnostic text of one value: numbers, booleans, text
/// and arrays (the shapes of the defaults on the page).
fn diag(d: &mut Decoder<'_>) -> String {
    use minicbor::data::Type;
    match d.datatype().unwrap() {
        Type::Bool => d.bool().unwrap().to_string(),
        Type::String => format!("{:?}", d.str().unwrap()),
        Type::Array => {
            let n = d.array().unwrap().unwrap();
            let items: Vec<String> = (0..n).map(|_| diag(d)).collect();
            format!("[{}]", items.join(", "))
        }
        _ => d.u64().unwrap().to_string(),
    }
}

fn diag_of<T: Encode<()>>(v: &T) -> String {
    diag(&mut Decoder::new(&encode(v)))
}

/// The field indexes of a record with every field set, in the order
/// they are encoded, with the field names in the order `Debug` gives
/// them. Both are the order of the struct's declaration.
fn fields<R: Encode<()> + Debug>(full: &R) -> Vec<(u64, String)> {
    let bytes = encode(full);
    let mut d = Decoder::new(&bytes);
    let n = d.map().unwrap().unwrap();
    let mut idx = Vec::new();
    for _ in 0..n {
        idx.push(d.u64().unwrap());
        d.skip().unwrap();
    }
    let dbg = format!("{full:#?}");
    let names: Vec<String> = dbg
        .lines()
        .filter_map(|l| l.strip_prefix("    "))
        .filter(|l| !l.starts_with(' '))
        .filter_map(|l| l.split_once(':').map(|(n, _)| n.to_string()))
        .collect();
    assert_eq!(idx.len(), names.len(), "every field must be set in the full record: {dbg}");
    idx.into_iter().zip(names).collect()
}

/// Checks one record table: the same indexes and names as the code, and
/// each default that `defaults` has.
fn check_record(heading: &str, fields: Vec<(u64, String)>, defaults: &[(u64, String)]) {
    let page = page();
    let rows = table(&page, heading);
    let doc: Vec<(u64, String)> =
        rows.iter().map(|r| (r[0].parse().unwrap(), r[1].trim_matches('`').to_string())).collect();
    assert_eq!(doc, fields, "{heading}: the indexes and the names");
    let cells: BTreeMap<u64, &str> = rows.iter().map(|r| (r[0].parse().unwrap(), r[4].as_str())).collect();
    for (i, want) in defaults {
        assert_eq!(span(cells[i]), Some(want.as_str()), "{heading}: the default of field {i}");
    }
}

fn text<const N: usize>() -> Option<WireText<N>> {
    WireText::new("x")
}

fn full_global() -> GlobalRecord {
    GlobalRecord {
        schema: Some(1),
        default_profile: Some(0),
        theme: text(),
        inverted_bar: Some(true),
        sidebar: Some(Sidebar::Icons),
        led_brightness: Some(1),
        fn_hold_ms: Some(1000),
        keep_layer_open: Some(true),
        quick: Some(KeyMap::new()),
        default_mode: Some(InputMode::Hid),
        boot_keys: Some(KeyMap::new()),
        leds: Some(OldLedSetting::FromProfile),
        led_fallback: Some(OldLedRef::Custom(0)),
        turbo_rate: Some(10),
        zen_tap: Some(true),
        led_effect: Some(EffectSpeed::DEFAULT),
        led_colours: Some(LedColours::Default),
        effect_fallback: Some(EffectSpeed::DEFAULT),
        colours_fallback: Some(LedColours::Default),
        name: text(),
        added: Some(Added::Relay),
    }
}

fn full_profile() -> ProfileRecord {
    ProfileRecord {
        schema: Some(1),
        map: Some(KeyMap::new()),
        socd: Some(SocdCode::Off),
        dpad_mode: Some(DpadModeCode::Digital),
        four_way: Some(true),
        invert_x: Some(true),
        invert_y: Some(true),
        fn_tap: Some(KeyAction::Turbo),
        shift: Some(KeyMap::new()),
        mode: Some(InputMode::Hid),
        leds: Some(OldLedRef::Custom(0)),
        turbo: Some(KeySet::new()),
        rumble_leds: Some(RumbleLeds::Off),
        led_effect: Some(EffectSpeed::DEFAULT),
        led_colours: Some(LedColours::Default),
        rumble_speed: Some(50),
        rumble: Some(RumbleRecord::default()),
        key_colours: Some(KeyColours::default()),
        variants: Some(IdList::new()),
        favourites: Some(IdList::new()),
        added_buttons: Some(true),
        added_sticks: Some(AddedSticks::On),
        added_dead_zone: Some(10),
        added_gyro: Some(true),
        added_rumble: Some(true),
    }
}

#[test]
fn global() {
    let g = GlobalRecord::default().resolve(&S16).unwrap();
    let fallback = match g.effect_fallback {
        EffectChoice::Effect(e) => e,
        EffectChoice::OfPreset(_) => panic!("the factory fallback is an effect"),
    };
    let defaults = [
        (0, diag_of(&SCHEMA_VERSION)),
        (1, diag_of(&g.default_profile)),
        (2, diag_of(&g.theme.as_str())),
        (5, diag_of(&g.led_brightness)),
        (6, diag_of(&g.fn_hold_ms)),
        (7, diag_of(&g.keep_layer_open)),
        (9, diag_of(&g.default_mode)),
        (13, diag_of(&g.turbo_rate)),
        (14, diag_of(&g.zen_tap)),
        (17, diag_of(&fallback)),
        (18, diag_of(&g.colours_fallback)),
        (20, diag_of(&g.added)),
    ];
    check_record("## Global", fields(&full_global()), &defaults);
}

#[test]
fn profile() {
    let p = ProfileRecord::default().resolve(Slot::Stored(0), &S16).unwrap();
    let defaults = [
        (0, diag_of(&SCHEMA_VERSION)),
        (2, diag_of(&SocdCode::from(p.settings.socd))),
        (3, diag_of(&DpadModeCode::from(p.settings.dpad_mode))),
        (4, diag_of(&p.settings.four_way)),
        (5, diag_of(&p.settings.invert_x)),
        (6, diag_of(&p.settings.invert_y)),
        (7, diag_of(&p.fn_tap)),
        (15, diag_of(&p.rumble_speed)),
        (20, diag_of(&p.added.buttons)),
        (21, diag_of(&p.added.sticks)),
        (22, diag_of(&p.added.dead_zone)),
        (23, diag_of(&p.added.gyro)),
        (24, diag_of(&p.added.rumble)),
    ];
    check_record("## Profile", fields(&full_profile()), &defaults);
}

#[test]
fn profile_meta() {
    let m = ProfileMetaRecord::default().resolve(0).unwrap();
    let full = ProfileMetaRecord { schema: Some(1), name: text(), enabled: Some(true) };
    let defaults = [(0, diag_of(&SCHEMA_VERSION)), (2, diag_of(&m.enabled))];
    check_record("## Profile meta", fields(&full), &defaults);
}

#[test]
fn led_preset() {
    let effect_only = LedPresetRecord { effect: Some(LedEffect::Ripple), ..Default::default() };
    let speed_only = LedPresetRecord { speed: Some(7), ..Default::default() };
    let old = |r: &LedPresetRecord| r.resolve(0, &S16).unwrap().old_effect.unwrap();
    let full = LedPresetRecord {
        schema: Some(1),
        name: text(),
        colours: Some(KeyMap::new()),
        effect: Some(LedEffect::Static),
        speed: Some(50),
        pressed: Some(Rgb(0)),
    };
    let defaults =
        [(0, diag_of(&SCHEMA_VERSION)), (3, diag_of(&old(&speed_only).effect)), (4, diag_of(&old(&effect_only).speed))];
    check_record("## LED preset", fields(&full), &defaults);
}

/// The parts of the profile's field 16 (owner, 2026-10-29).
#[test]
fn rumble_parts() {
    let full = RumbleRecord { effect: Some(9), colour: Some(1), rgb: Some(Rgb(0)), blink_by: Some(BlinkBy::Rate) };
    let d = Rumble::DEFAULT;
    let defaults = [(0, diag_of(&d.effect)), (3, diag_of(&d.blink_by))];
    check_record("## Profile field 16: rumble", fields(&full), &defaults);
}

/// The parts of the profile's field 17 and of each entry (owner,
/// 2026-10-29).
#[test]
fn key_colour_parts() {
    let led = KeyLed::new(Some(Rgb(0)), Some(0), Some(Rgb(0)), Some(0));
    check_record(
        "## Profile field 17: key_colours",
        fields(&KeyColours { default: Some(led), keys: Some(KeyMap::new()) }),
        &[],
    );
    check_record("## A key colour entry", fields(&led), &[]);
}

#[test]
fn model_id() {
    let full = ModelRecord { schema: Some(1), model_id: text() };
    check_record("## Model ID", fields(&full), &[(0, diag_of(&SCHEMA_VERSION))]);
}

/// The field indexes of a CBOR map, in order.
fn keys_at(d: &mut Decoder<'_>) -> Vec<u64> {
    let n = d.map().unwrap().unwrap();
    (0..n)
        .map(|_| {
            let k = d.u64().unwrap();
            d.skip().unwrap();
            k
        })
        .collect()
}

/// The macros (2026-11-10): not a derived record, so the names come from
/// this list and the indexes from a full record's bytes.
#[test]
fn macros() {
    let steps = [Step { hold_ms: 1, wait_ms: 1, ..Step::default() }];
    let mut r = MacrosRecord::new();
    r.push(Some(Macro { repeat: true, again: Again::Queue.code(), name: "x", ..Macro::once(&steps) })).unwrap();
    let bytes = encode(&r);
    let mut d = Decoder::new(&bytes);
    assert_eq!(keys_at(&mut d), [0, 1]);
    let page = page();
    let rows = |h| table(&page, h).into_iter().map(|r| (r[0].clone(), r[1].clone())).collect::<Vec<_>>();
    let want = |v: &[(&str, &str)]| v.iter().map(|(i, n)| (i.to_string(), format!("`{n}`"))).collect::<Vec<_>>();
    assert_eq!(rows("## Macros"), want(&[("0", "schema"), ("1", "macros")]));
    // The macro map: skip to it.
    let mut d = Decoder::new(&bytes);
    d.map().unwrap();
    d.skip().unwrap();
    d.skip().unwrap();
    d.u64().unwrap();
    d.array().unwrap();
    assert_eq!(keys_at(&mut d), [0, 1, 2, 3]);
    assert_eq!(rows("## A macro"), want(&[("0", "steps"), ("1", "repeat"), ("2", "again"), ("3", "name")]));
    // The step array: 4 items with a wait.
    assert_eq!(rows("## A step"), want(&[("0", "buttons"), ("1", "dpad"), ("2", "hold"), ("3", "wait")]));
    let mut buf = [0u8; 16];
    let mut e = minicbor::Encoder::new(Cursor::new(&mut buf[..]));
    steps[0].encode(&mut e).unwrap();
    assert_eq!(buf[0], 0x84);
    // The default of `again` and `repeat`.
    let cells: Vec<String> = table(&page, "## A macro").into_iter().map(|r| r[4].clone()).collect();
    assert_eq!(span(&cells[1]), Some("false"));
    assert_eq!(span(&cells[2]), Some(diag_of(&Again::default().code()).as_str()));
    assert_eq!(span(&table(&page, "## Macros")[0][4]), Some(diag_of(&SCHEMA_VERSION).as_str()));
}

/// A variant (2026-11-11): not a derived record, as the macros.
#[test]
fn variant_record() {
    let mut rec =
        VariantRecord { name: WireText::new("x").unwrap(), short: WireText::new("x"), ..VariantRecord::new() };
    // The overlay (2026-11-24): one key in each field, so both encode.
    rec.map.set(padii_boards::KeyId(4), KeyAction::None).unwrap();
    rec.shift.set(padii_boards::KeyId(5), KeyAction::None).unwrap();
    let bytes = encode(&rec);
    assert_eq!(keys_at(&mut Decoder::new(&bytes)), [0, 1, 2, 3, 4, 5]);
    let page = page();
    let rows: Vec<(String, String)> =
        table(&page, "## Variant").into_iter().map(|r| (r[0].clone(), r[1].clone())).collect();
    let want: Vec<(String, String)> =
        [("0", "schema"), ("1", "name"), ("2", "short"), ("3", "macros"), ("4", "map"), ("5", "shift")]
            .iter()
            .map(|(i, n)| (i.to_string(), format!("`{n}`")))
            .collect();
    assert_eq!(rows, want);
}

/// The name of a value as `Debug` gives it, without its arguments.
fn variant<T: Debug>(v: &T) -> String {
    let s = format!("{v:?}");
    s.split(['(', ' ']).next().unwrap().to_string()
}

/// The value of `bytes`, if it decodes as a `T`.
fn decode<T: for<'b> Decode<'b, ()>>(bytes: &[u8]) -> Option<T> {
    minicbor::decode(bytes).ok()
}

/// Checks an enum of plain codes: each row decodes to the variant of
/// that name, a retired row does not decode, and the code after the
/// last row does not decode (so the page lists every code).
fn check_codes<T: for<'b> Decode<'b, ()> + Debug>(heading: &str) {
    let page = page();
    let rows = table(&page, heading);
    let mut last = 0;
    for r in &rows {
        let code: u64 = r[0].parse().unwrap();
        last = last.max(code);
        let got = decode::<T>(&encode(&code)).map(|v| variant(&v));
        let name = r[1].trim_matches('`');
        if name.starts_with('(') {
            assert_eq!(got, None, "{heading}: code {code} is retired");
        } else {
            assert_eq!(got.as_deref(), Some(name), "{heading}: code {code}");
        }
    }
    assert!(decode::<T>(&encode(&(last + 1))).is_none(), "{heading}: code {} is not on the page", last + 1);
}

/// Checks an enum of `[code]` or `[code, args]` arrays: each row decodes
/// (with small arguments) to the variant of that name, and the code
/// after the last row does not decode with any of them.
fn check_arrays<T: for<'b> Decode<'b, ()> + Debug>(heading: &str) {
    // Each argument: 0 (a slot, a colour, the first code) or 16 (the
    // first colour set).
    let tries = |code: u64| {
        let mut out: Vec<Vec<u64>> = vec![vec![code]];
        for a in [0, 16] {
            out.push(vec![code, a]);
            for b in [0, 16] {
                out.push(vec![code, a, b]);
            }
        }
        out
    };
    let first = |code: u64| tries(code).into_iter().find_map(|v| decode::<T>(&encode(&v[..])));
    let page = page();
    let rows = table(&page, heading);
    let mut last = 0;
    for r in &rows {
        let code: u64 = r[0].parse().unwrap();
        last = last.max(code);
        assert_eq!(first(code).map(|v| variant(&v)).as_deref(), Some(r[1].trim_matches('`')), "{heading}: {code}");
    }
    assert!(first(last + 1).is_none(), "{heading}: code {} is not on the page", last + 1);
}

#[test]
fn enums() {
    check_codes::<InputMode>("### InputMode");
    check_codes::<SocdCode>("### SocdCode");
    check_codes::<DpadModeCode>("### DpadModeCode");
    check_codes::<Sidebar>("### Sidebar");
    check_codes::<Added>("### Added");
    check_codes::<AddedSticks>("### AddedSticks");
    check_codes::<Button>("### Button");
    check_codes::<Direction>("### Direction");
    check_codes::<LedEffect>("### LedEffect");
    check_codes::<ColourSet>("### ColourSet");
    check_codes::<BlinkBy>("### BlinkBy");
    check_arrays::<KeyAction>("### KeyAction");
    check_arrays::<QuickFn>("### QuickFn");
    check_arrays::<RumbleLeds>("### RumbleLeds");
    check_codes::<RumbleEffect>("### RumbleEffect");
    check_codes::<SolidColour>("### SolidColour");
    check_codes::<Again>("### Again");
}

/// The text of the last backtick span of a cell.
fn last_span(cell: &str) -> Option<&str> {
    let end = cell.rfind('`')?;
    let start = cell[..end].rfind('`')? + 1;
    Some(&cell[start..end])
}

/// Checks the Key column (the last) of an enum's table (2026-10-29):
/// the last backtick span of each row is the key of the row's first
/// value (`[code]`, else `[code, 0]`), and a retired row has none. Each
/// key of the enum is on the page, or comes from a row with an
/// argument.
fn check_keys<T: for<'b> Decode<'b, ()> + Keyed + Debug>(heading: &str) {
    let first = |code: u64| {
        decode::<T>(&encode(&code))
            .or_else(|| decode::<T>(&encode(&[code])))
            .or_else(|| decode::<T>(&encode(&[code, 0])))
    };
    let page = page();
    let rows = table(&page, heading);
    let mut on_page = Vec::new();
    for r in &rows {
        let code: u64 = r[0].parse().unwrap();
        let cell = r.last().unwrap();
        match first(code) {
            Some(v) => {
                assert_eq!(last_span(cell), Some(v.key()), "{heading}: the key of code {code}");
                on_page.push(v.key());
            }
            None => assert_eq!(cell, "none", "{heading}: code {code} is retired and has no key"),
        }
    }
    for v in T::ALL {
        let with_arg = format!("{v:?}").contains('(');
        assert!(with_arg || on_page.contains(&v.key()), "{heading}: {v:?} has no row with its key");
    }
}

#[test]
fn keys() {
    check_keys::<InputMode>("### InputMode");
    check_keys::<SocdCode>("### SocdCode");
    check_keys::<DpadModeCode>("### DpadModeCode");
    check_keys::<Sidebar>("### Sidebar");
    check_keys::<Added>("### Added");
    check_keys::<AddedSticks>("### AddedSticks");
    check_keys::<Button>("### Button");
    check_keys::<Direction>("### Direction");
    check_keys::<KeyAction>("### KeyAction");
    check_keys::<QuickFn>("### QuickFn");
    check_keys::<LedEffect>("### LedEffect");
    check_keys::<ColourSet>("### ColourSet");
    check_keys::<BlinkBy>("### BlinkBy");
    check_keys::<RumbleEffect>("### RumbleEffect");
    check_keys::<SolidColour>("### SolidColour");
    check_keys::<Again>("### Again");
}

/// Every colour set is on the page (a gap in the codes would hide one
/// from `check_codes`).
#[test]
fn every_colour_set() {
    let page = page();
    let rows = table(&page, "### ColourSet");
    for s in ColourSet::ALL {
        assert!(rows.iter().any(|r| r[0] == s.code().to_string()), "{s:?} is not on the page");
    }
    for e in LedEffect::ALL {
        assert!(table(&page, "### LedEffect").iter().any(|r| r[0] == e.code().to_string()), "{e:?}");
    }
}

/// The InputMode table's Text, Short and Host columns are the mode's
/// `name`, `short_name` and `host().name()`.
#[test]
fn mode_texts() {
    let page = page();
    let rows = table(&page, "### InputMode");
    assert_eq!(rows.len(), InputMode::ALL.len());
    for (r, m) in rows.iter().zip(InputMode::ALL) {
        let got = [r[3].as_str(), r[4].as_str(), r[5].as_str()];
        assert_eq!(got, [m.name(), m.short_name(), m.host().name()], "{m:?}");
    }
}

/// The game screen's sections (2026-11-06): the labels and screen tables
/// against the records, the font codes and keys, the largest sizes.
#[test]
fn game_screen_sections() {
    use padii_config::images::*;
    let names = |heading: &str| -> Vec<(u64, String)> {
        table(&page(), heading).iter().map(|r| (r[0].parse().unwrap(), r[1].trim_matches('`').to_string())).collect()
    };
    let mut buf = [0u8; 2048];
    let mut actions = heapless::Vec::new();
    actions.push(ActionRecord::default()).unwrap();
    let labels = LabelsRecord { schema: Some(1), font: Some(1), actions };
    let n = encode_labels(&labels, &mut buf).unwrap();
    let want: Vec<(u64, String)> =
        map_keys(&buf[..n]).into_iter().zip(["schema", "font", "actions"].map(String::from)).collect();
    assert_eq!(names("## Labels"), want);
    let dbg = format!("{labels:?}");
    for (_, name) in &want {
        assert!(dbg.contains(&format!("{name}:")), "{name}");
    }
    let (a, b, c) = ([0u8; ICON_10_LEN], [0u8; ICON_8_LEN], [0u8; ZEN_LOGO_LEN]);
    let screen = ScreenRecord { schema: Some(1), icon_10: Some(&a), icon_8: Some(&b), zen_logo: Some(&c) };
    let n = encode_screen(&screen, &mut buf).unwrap();
    let want: Vec<(u64, String)> =
        map_keys(&buf[..n]).into_iter().zip(["schema", "icon_10", "icon_8", "zen_logo"].map(String::from)).collect();
    assert_eq!(names("## Screen"), want);
    let dbg = format!("{screen:?}");
    for (_, name) in &want {
        assert!(dbg.contains(&format!("{name}:")), "{name}");
    }
    let action: Vec<(u64, String)> =
        ["input", "x", "y", "short", "long"].iter().enumerate().map(|(i, n)| (i as u64, n.to_string())).collect();
    assert_eq!(names("## A label action"), action);
    let dbg = format!("{:?}", ActionRecord::default());
    for (_, name) in &action {
        assert!(dbg.contains(&format!("{name}:")), "{name}");
    }
    let fonts: Vec<Vec<String>> = LabelFontCode::ALL
        .iter()
        .map(|f| vec![f.code().to_string(), format!("`{f:?}`"), format!("`{}`", f.key())])
        .collect();
    let rows: Vec<Vec<String>> = table(&page(), "### LabelFont").iter().map(|r| r[..3].to_vec()).collect();
    assert_eq!(rows, fonts);
    let sizes: Vec<String> = table(&page(), "## Game screen sections").iter().map(|r| r[4].clone()).collect();
    let want: Vec<String> = [MAX_LABELS_LEN, MAX_LABELS_LEN, MAX_SCREEN_LEN, MAX_SCREEN_LEN, SPLASH_LEN, SPLASH_LEN]
        .iter()
        .map(|n| format!("{n} B"))
        .collect();
    assert_eq!(sizes, want);
}

/// The keys of a CBOR map, in order.
fn map_keys(bytes: &[u8]) -> Vec<u64> {
    let mut d = Decoder::new(bytes);
    let n = d.map().unwrap().unwrap();
    (0..n)
        .map(|_| {
            let k = d.u64().unwrap();
            d.skip().unwrap();
            k
        })
        .collect()
}

//! A profile's content (padii-config's `ProfileRecord`, the section
//! `[2, slot]`) for `padctl get profile` and `padctl set profile`.
//!
//! **The slot** is 0-based, as on the wire and in the global
//! `default_profile`; the screen shows slot + 1 ("profile 1" is slot 0).
//!
//! **Set or default.** `GetSection(Profile(n))` gives the full record of
//! a slot that holds a profile (the pad resolves a stored sparse record),
//! and nothing (total 0) for an empty slot. A field is *set* when the
//! sparse record has it: it differs from the model's factory profile, and
//! a save keeps it (as for the global fields, round 9). `led_effect`,
//! `led_colours` and `mode` not set mean "the global fallback" and "the
//! global default mode".
//!
//! **An edit** changes one field of the record read from the pad;
//! `field=default` clears it. padctl sets every field that is not read
//! only (2026-11-11): `socd`, `dpad_mode`, `four_way`, `invert_x`,
//! `invert_y`, `fn_tap`, `mode` and `turbo` by their wire keys, and
//! `led_effect`, `led_colours`
//! (M3 round 18), `rumble_speed` (round 20), and the rumble's effect,
//! colour and blink by (field 16, 2026-10-29: each part an edit), and
//! the key colours (field 17, 2026-10-29: the text form of
//! [`crate::key_colours`]), and one key of the map or of the shift
//! layer (`key=b1:macro-0`, `shift=b2:south`, `shift=b2:default`; M7
//! phase 2, for the macro round); it shows every field, and the map's and
//! the shift layer's entries.
//!
//! **The name** (2026-11-11) is not in the profile record: it is in the
//! slot's meta record (`[1, n]`, with the cycle flag). `name=TEXT` reads
//! that record and writes it again with the new name, in the same
//! transaction as the profile record (one `Apply`). `name=` and
//! `name=default` clear it. The limit comes from `Hello`
//! ([`name_limit`]); padctl refuses a longer name before it sends
//! anything.

use crate::global::{Line, Saved, SetOptions, bool_of, explain, model_of, stored_mode, write_all_and_save};
use crate::leds;
use padii_boards::{Board, Model};
use padii_client::{Client, Ep0, PadInfo};
use padii_proto::NameLimit;
use padii_proto::msg::SectionRef;
use padii_proto::padii_config::{
    AddedSticks, DpadModeCode, KeyAction, MAX_ADDED_DEAD_ZONE, MAX_PROFILE_LEN, MAX_PROFILES, MAX_RUMBLE_SPEED,
    Profile, ProfileRecord, Rumble, SocdCode, decode_section, encode_section, factory_default,
};
use padii_proto::padii_config::{IdList, KeySet, MAX_MAP_KEYS};
use padii_proto::padii_config::{MAX_META_LEN, PROFILE_NAME_CHARS, PROFILE_NAME_LEN, ProfileMeta, ProfileMetaRecord};
use padii_proto::padii_config::{OldLedRef, SectionId, Slot, WireText, char_count};
use padii_proto::session::Seq;

/// The fields `set profile` changes. `name` is in the meta record, the
/// others in the profile record.
pub const FIELDS: [&str; 25] = [
    "name",
    "socd",
    "dpad_mode",
    "four_way",
    "invert_x",
    "invert_y",
    "fn_tap",
    "mode",
    "turbo",
    "led_effect",
    "led_colours",
    "rumble_effect",
    "rumble_colour",
    "rumble_blink_by",
    "rumble_speed",
    "key_colours",
    "key",
    "shift",
    "variants",
    "favourites",
    "added_buttons",
    "added_sticks",
    "added_dead_zone",
    "added_gyro",
    "added_rumble",
];

/// A profile slot, 0-based.
pub fn slot(v: &str) -> Result<u8, String> {
    let n: u8 = v.trim().parse().map_err(|_| format!("{v:?}: not a profile slot number"))?;
    if n as usize >= MAX_PROFILES {
        return Err(format!("{v:?}: a profile slot is 0 to {} (0-based; the screen shows slot + 1)", MAX_PROFILES - 1));
    }
    Ok(n)
}

pub fn decode(bytes: &[u8]) -> Result<ProfileRecord, String> {
    decode_section(bytes).map_err(|e| format!("the Profile section does not decode: {e}"))
}

pub fn encode(rec: &ProfileRecord) -> Result<Vec<u8>, String> {
    let mut b = [0u8; MAX_PROFILE_LEN];
    let n = encode_section(rec, &mut b).map_err(|e| format!("the Profile record does not encode: {e}"))?;
    Ok(b[..n].to_vec())
}

/// padii-config's validation, as the pad's `Apply` does it (the LED preset
/// slots aside: those `Apply` checks against the pad's presets).
pub fn validate(rec: &ProfileRecord, n: u8, board: &Board, model: &Model) -> Result<Profile, String> {
    rec.resolve(Slot::Stored(n), model).map_err(|e| format!("{}", e.named(board)))
}

/// The profile's fields as `get global`'s lines.
pub fn lines(rec: &ProfileRecord, n: u8, board: &Board, model: &Model) -> Result<Vec<crate::global::Line>, String> {
    let p = validate(rec, n, board, model)?;
    let d = factory_default(model);
    let sparse = p.to_sparse_record(model);
    let keys = |k: usize| format!("{k} keys");
    let socd = |p: &Profile| SocdCode::from(p.settings.socd).key().to_string();
    let dpad = |p: &Profile| DpadModeCode::from(p.settings.dpad_mode).key().to_string();
    let action = |a: KeyAction| a.key().to_string();
    let mode =
        |p: &Profile| p.mode.map_or_else(|| "global default".to_string(), |m| crate::global::mode_name(m).into());
    let effect = |p: &Profile| p.led_effect.map_or_else(|| "global fallback".to_string(), leds::show_choice);
    let colours = |p: &Profile| p.led_colours.map_or_else(|| "global fallback".to_string(), leds::show_colours);
    let turbo = |p: &Profile| {
        let names: Vec<_> = p.turbo.iter().map(|k| leds::key_name(k, board)).collect();
        if names.is_empty() { "none".to_string() } else { names.join(" ") }
    };
    let line = |field, value: String, is_set: bool, default: String| crate::global::Line {
        field,
        value,
        set: is_set.then_some(default),
    };
    let s = &p.settings;
    let ds = &d.settings;
    let (a, da) = (&p.added, &d.added);
    let pct = |v: u8| format!("{v} %");
    Ok(vec![
        line("map", keys(p.map.len()), sparse.map.is_some(), keys(d.map.len())),
        line("socd", socd(&p), sparse.socd.is_some(), socd(&d)),
        line("dpad_mode", dpad(&p), sparse.dpad_mode.is_some(), dpad(&d)),
        line("four_way", s.four_way.to_string(), sparse.four_way.is_some(), ds.four_way.to_string()),
        line("invert_x", s.invert_x.to_string(), sparse.invert_x.is_some(), ds.invert_x.to_string()),
        line("invert_y", s.invert_y.to_string(), sparse.invert_y.is_some(), ds.invert_y.to_string()),
        line("fn_tap", action(p.fn_tap), sparse.fn_tap.is_some(), action(d.fn_tap)),
        line("shift", keys(p.shift.len()), sparse.shift.is_some(), keys(d.shift.len())),
        line("mode", mode(&p), sparse.mode.is_some(), mode(&d)),
        line("led_effect", effect(&p), sparse.led_effect.is_some() || sparse.leds.is_some(), effect(&d)),
        line("led_colours", colours(&p), sparse.led_colours.is_some(), colours(&d)),
        line("turbo", turbo(&p), sparse.turbo.is_some(), turbo(&d)),
        line(
            "rumble_effect",
            leds::show_rumble_effect(p.rumble.effect),
            p.rumble.effect != d.rumble.effect,
            leds::show_rumble_effect(d.rumble.effect),
        ),
        line(
            "rumble_colour",
            leds::show_rumble_colour(p.rumble.colour),
            p.rumble.colour != d.rumble.colour,
            leds::show_rumble_colour(d.rumble.colour),
        ),
        line(
            "rumble_blink_by",
            leds::show_blink_by(p.rumble.blink_by),
            p.rumble.blink_by != d.rumble.blink_by,
            leds::show_blink_by(d.rumble.blink_by),
        ),
        line("rumble_speed", p.rumble_speed.to_string(), sparse.rumble_speed.is_some(), d.rumble_speed.to_string()),
        line(
            "key_colours",
            p.key_colours.as_ref().map_or_else(|| "not set".to_string(), crate::key_colours::show),
            sparse.key_colours.is_some(),
            "not set".to_string(),
        ),
        line("variants", ids(&p.variants), sparse.variants.is_some(), ids(&d.variants)),
        line("favourites", ids(&p.favourites), sparse.favourites.is_some(), ids(&d.favourites)),
        // The merge (2026-11-13): with the global `added` at merge.
        line("added_buttons", (a.buttons).to_string(), sparse.added_buttons.is_some(), da.buttons.to_string()),
        line("added_sticks", a.sticks.key().into(), sparse.added_sticks.is_some(), da.sticks.key().into()),
        line("added_dead_zone", pct(a.dead_zone), sparse.added_dead_zone.is_some(), pct(da.dead_zone)),
        line("added_gyro", a.gyro.to_string(), sparse.added_gyro.is_some(), da.gyro.to_string()),
        line("added_rumble", a.rumble.to_string(), sparse.added_rumble.is_some(), da.rumble.to_string()),
    ])
}

/// A list of variant IDs as `get profile` shows it: `1, 2, 3`, or `none`.
fn ids(list: &[u8]) -> String {
    if list.is_empty() {
        return "none".to_string();
    }
    list.iter().map(u8::to_string).collect::<Vec<_>>().join(", ")
}

/// A `variants` or `favourites` list: `7,9`; `none` or `default`: no
/// list (2026-11-11).
fn id_list<const N: usize>(value: &str, clear: bool) -> Result<Option<IdList<N>>, String> {
    let ids = if clear { Vec::new() } else { crate::variant::ids(value)? };
    if ids.is_empty() {
        return Ok(None);
    }
    IdList::of(&ids).map(Some).ok_or_else(|| format!("{} IDs: at most {N}", ids.len()))
}

/// Applies one `field=value` edit to `rec`. `value` `default` clears the
/// field.
pub fn set(rec: &mut ProfileRecord, assignment: &str) -> Result<(), String> {
    let (field, value) = assignment.split_once('=').ok_or_else(|| format!("{assignment:?}: not field=value"))?;
    let (field, value) = (field.trim(), value.trim());
    let clear = value == "default";
    let bad = |e: String| format!("{field}: {e}");
    match field {
        "socd" => rec.socd = if clear { None } else { Some(socd(value).map_err(bad)?) },
        "dpad_mode" => rec.dpad_mode = if clear { None } else { Some(dpad_mode(value).map_err(bad)?) },
        "four_way" => rec.four_way = if clear { None } else { Some(bool_of(value).map_err(bad)?) },
        "invert_x" => rec.invert_x = if clear { None } else { Some(bool_of(value).map_err(bad)?) },
        "invert_y" => rec.invert_y = if clear { None } else { Some(bool_of(value).map_err(bad)?) },
        "fn_tap" => {
            rec.fn_tap = if clear {
                None
            } else {
                Some(KeyAction::from_key(value).ok_or_else(|| bad(format!("{value:?}: not an action key")))?)
            }
        }
        // Not set: the global default mode.
        "mode" => rec.mode = if clear { None } else { Some(stored_mode(value).map_err(bad)?) },
        // `none` and `default` are the same: no field is no turbo keys.
        "turbo" => rec.turbo = if clear || value == "none" { None } else { Some(turbo(value).map_err(bad)?) },
        "led_effect" => {
            let old_colours = |o: OldLedRef| o.split(SectionId::Profile(0), "leds").ok().map(|(_, c)| c);
            leds::edit_effect(&mut rec.leds, &mut rec.led_colours, old_colours);
            rec.led_effect = if clear { None } else { Some(leds::effect_speed(value).map_err(bad)?) };
        }
        "led_colours" => {
            rec.led_colours = if clear {
                leds::clear_colours(&rec.leds, "led_effect").map_err(bad)?;
                None
            } else {
                Some(leds::colours(value).map_err(bad)?)
            };
        }
        "rumble_effect" | "rumble_colour" | "rumble_blink_by" => {
            let mut r = rumble_of(rec).map_err(bad)?;
            let d = Rumble::DEFAULT;
            match field {
                "rumble_effect" => r.effect = if clear { d.effect } else { leds::rumble_effect(value).map_err(bad)? },
                "rumble_colour" => r.colour = if clear { d.colour } else { leds::rumble_colour(value).map_err(bad)? },
                _ => r.blink_by = if clear { d.blink_by } else { leds::blink_by(value).map_err(bad)? },
            }
            // Field 16 only: the old field 12 goes (field 16 wins over it).
            rec.rumble_leds = None;
            rec.rumble = (r != d).then(|| r.to_record());
        }
        "rumble_speed" => rec.rumble_speed = if clear { None } else { Some(rumble_speed(value).map_err(bad)?) },
        "key_colours" => {
            rec.key_colours = if clear { None } else { Some(crate::key_colours::parse(value).map_err(bad)?) };
        }
        "key" | "shift" => {
            let (name, action) =
                value.split_once(':').ok_or_else(|| bad(format!("{value:?}: not KEY:ACTION (b1:macro-0)")))?;
            let id = crate::key_colours::key_id(name.trim()).map_err(bad)?;
            let action = action.trim();
            let full = || bad(format!("{name}: the map is full"));
            if field == "key" {
                let a = KeyAction::from_key(action).ok_or_else(|| bad(format!("{action:?}: not an action key")))?;
                rec.map.get_or_insert_with(Default::default).set(id, a).map_err(|_| full())?;
            } else if action == "default" {
                // No entry: the key toggles its turbo (or keeps its map
                // action, for a key without turbo).
                if let Some(m) = rec.shift.as_mut() {
                    m.0.retain(|(k, _)| *k != id);
                }
            } else {
                let a = KeyAction::from_key(action).ok_or_else(|| bad(format!("{action:?}: not an action key")))?;
                rec.shift.get_or_insert_with(Default::default).set(id, a).map_err(|_| full())?;
            }
        }
        // The variants (2026-11-11): `none` and `default` are the same, no
        // list.
        "variants" => rec.variants = id_list(value, clear).map_err(bad)?,
        "favourites" => rec.favourites = id_list(value, clear).map_err(bad)?,
        // The merge (2026-11-13).
        "added_buttons" => rec.added_buttons = if clear { None } else { Some(bool_of(value).map_err(bad)?) },
        "added_sticks" => {
            rec.added_sticks = if clear {
                None
            } else {
                Some(AddedSticks::from_key(value).ok_or_else(|| bad(format!("{value:?}: on, off, swap or default")))?)
            }
        }
        "added_dead_zone" => rec.added_dead_zone = if clear { None } else { Some(dead_zone(value).map_err(bad)?) },
        "added_gyro" => rec.added_gyro = if clear { None } else { Some(bool_of(value).map_err(bad)?) },
        "added_rumble" => rec.added_rumble = if clear { None } else { Some(bool_of(value).map_err(bad)?) },
        "name" => return Err(bad("not in the profile record: set_profile writes it to the meta record".into())),
        _ => return Err(format!("{field:?}: not a profile field padctl sets ({})", FIELDS.join(", "))),
    }
    Ok(())
}

/// `ListProfiles`' entries, one line each: the slot, the name, the
/// cycle flag, the content hash and the hashes of the images and the
/// macros (`-`: none).
pub fn show_list(entries: &[padii_proto::msg::ProfileEntry]) -> String {
    use padii_proto::padii_config::WireText;
    let mut out = String::new();
    let h = |v: Option<u32>| v.map_or_else(|| "-".to_string(), |h| format!("{h:#010x}"));
    for e in entries {
        let name = match &e.name {
            WireText::Ok(n) if !n.is_empty() => n.as_str().to_string(),
            WireText::Ok(_) => "(no name)".into(),
            WireText::TooLong(n) => format!("(a name of {n} bytes: too long)"),
        };
        let cycle = if e.enabled { "in cycle" } else { "not in cycle" };
        out.push_str(&format!(
            "slot {:>2}  {name:<24}  {cycle:<12}  hash {:#010x}  labels {}  screen {}  splash {}  macros {}\n",
            e.slot,
            e.hash,
            h(e.labels_hash),
            h(e.screen_hash),
            h(e.splash_hash),
            h(e.macros_hash)
        ));
    }
    if entries.is_empty() {
        out.push_str("no profiles\n");
    }
    out
}

/// The map's and the shift layer's entries, one line each:
/// `map: b1=south b2=east ...`.
pub fn key_lines(rec: &ProfileRecord) -> Vec<String> {
    let entries = |m: &mut dyn Iterator<Item = (padii_boards::KeyId, &KeyAction)>| {
        let v: Vec<String> = m.map(|(k, a)| format!("{}={}", crate::key_colours::key_name(k), a.key())).collect();
        if v.is_empty() { "none".to_string() } else { v.join(" ") }
    };
    let map = rec.map.as_ref().map_or_else(|| "none".to_string(), |m| entries(&mut m.iter()));
    let shift = rec.shift.as_ref().map_or_else(|| "none".to_string(), |m| entries(&mut m.iter()));
    vec![format!("map: {map}"), format!("shift: {shift}")]
}

/// The record's rumble, as the pad resolves it: field 16, else the old
/// field 12 (a record from an older firmware), else the default.
fn rumble_of(rec: &ProfileRecord) -> Result<Rumble, String> {
    let s = SectionId::Profile(0);
    if let Some(r) = &rec.rumble {
        return r.resolve(s, "rumble").map_err(|e| e.to_string());
    }
    match rec.rumble_leds {
        // `validate` checks the old value before the write.
        Some(old) => Ok(old.to_rumble()),
        None => Ok(Rumble::DEFAULT),
    }
}

/// A SOCD mode by its wire key.
fn socd(v: &str) -> Result<SocdCode, String> {
    SocdCode::from_key(v).ok_or_else(|| format!("{v:?}: {} or default", SocdCode::ALL.map(SocdCode::key).join(", ")))
}

/// A D-pad mode by its wire key.
fn dpad_mode(v: &str) -> Result<DpadModeCode, String> {
    DpadModeCode::from_key(v)
        .ok_or_else(|| format!("{v:?}: {} or default", DpadModeCode::ALL.map(DpadModeCode::key).join(", ")))
}

/// The turbo keys: key names with spaces or commas between them, in any
/// order (the set sorts them). The validation checks the keys against
/// the model.
fn turbo(v: &str) -> Result<KeySet<MAX_MAP_KEYS>, String> {
    let mut set = KeySet::new();
    for name in v.split([' ', ',']).filter(|n| !n.is_empty()) {
        let id = crate::key_colours::key_id(name)?;
        set.insert(id).map_err(|_| format!("more than {MAX_MAP_KEYS} keys"))?;
    }
    Ok(set)
}

/// A rumble speed: 0 to 100 percent.
fn rumble_speed(v: &str) -> Result<u8, String> {
    let n: u8 = v.parse().map_err(|_| format!("{v:?}: not a number (0-{MAX_RUMBLE_SPEED})"))?;
    if n > MAX_RUMBLE_SPEED {
        return Err(format!("{n}: the rumble speed is 0 to {MAX_RUMBLE_SPEED}"));
    }
    Ok(n)
}

/// The merge's dead zone, in percent (a `%` after it is fine).
fn dead_zone(v: &str) -> Result<u8, String> {
    let t = v.trim_end_matches('%').trim();
    let n: u8 = t.parse().map_err(|_| format!("{v:?}: not a number (0-{MAX_ADDED_DEAD_ZONE})"))?;
    if n > MAX_ADDED_DEAD_ZONE {
        return Err(format!("{n}: the dead zone is 0 to {MAX_ADDED_DEAD_ZONE} %"));
    }
    Ok(n)
}

/// The edits parse: run before anything goes to the pad.
pub fn check_edits(edits: &[String]) -> Result<(), String> {
    if edits.is_empty() {
        return Err(format!("nothing to set: give field=value (fields: {})", FIELDS.join(", ")));
    }
    let mut probe = ProfileRecord::default();
    // padctl's own limit here; `set_profile` checks the pad's.
    edits.iter().try_for_each(|e| match name_of(e) {
        Some(name) => check_name(name, OWN_LIMIT),
        None => set(&mut probe, e),
    })
}

/// The value of a `name=` edit; `None` for another field. `name=` and
/// `name=default` give `""`: no name. The value is trimmed, so a name
/// never starts or ends with a space.
pub fn name_of(assignment: &str) -> Option<&str> {
    let (field, value) = assignment.split_once('=')?;
    if field.trim() != "name" {
        return None;
    }
    let value = value.trim();
    Some(if value == "default" { "" } else { value })
}

/// The longest profile name of the pad: `Hello` field 21 (characters and
/// bytes), else field 15 (`name_len`, bytes, an older pad: 16). Never
/// more than padctl's own record holds.
pub fn name_limit(info: &PadInfo) -> NameLimit {
    let l = info.profile_name.unwrap_or(NameLimit { chars: info.name_len, bytes: info.name_len });
    NameLimit { chars: l.chars.min(OWN_LIMIT.chars), bytes: l.bytes.min(OWN_LIMIT.bytes) }
}

/// padctl's own limit: what its meta record holds (24 characters, 96
/// bytes).
#[allow(clippy::cast_possible_truncation, reason = "PROFILE_NAME_CHARS is 24 and PROFILE_NAME_LEN is 96")]
pub const OWN_LIMIT: NameLimit = NameLimit { chars: PROFILE_NAME_CHARS as u8, bytes: PROFILE_NAME_LEN as u8 };

/// Refuses a name over `limit`. The characters are counted as the pad
/// counts them (`char_count`).
pub fn check_name(name: &str, limit: NameLimit) -> Result<(), String> {
    let max = format!("a profile name is at most {} characters ({} bytes of UTF-8)", limit.chars, limit.bytes);
    let chars = char_count(name);
    if chars > usize::from(limit.chars) {
        return Err(format!("name: {name:?} has {chars} characters: {max}. Nothing sent"));
    }
    if name.len() > usize::from(limit.bytes) {
        return Err(format!("name: {name:?} has {} bytes of UTF-8: {max}. Nothing sent", name.len()));
    }
    Ok(())
}

/// The last `name=` edit of `edits`, and the other edits.
fn split_name(edits: &[String]) -> (Option<&str>, Vec<&str>) {
    let name = edits.iter().filter_map(|e| name_of(e)).next_back();
    let rest = edits.iter().map(String::as_str).filter(|e| name_of(e).is_none()).collect();
    (name, rest)
}

/// The slot's name as `get profile` shows it, from the meta record
/// (`None`: no record, no name).
pub fn name_line(meta: Option<&ProfileMetaRecord>) -> Line {
    let none = "no name".to_string();
    let (value, set) = match meta.and_then(|m| m.name.as_ref()) {
        None => (none, false),
        Some(WireText::Ok(n)) if n.is_empty() => (none, false),
        Some(WireText::Ok(n)) => (format!("{:?}", n.as_str()), true),
        Some(WireText::TooLong(n)) => (format!("(a name of {n} bytes: too long)"), true),
    };
    Line { field: "name", value, set: set.then(|| "no name".to_string()) }
}

/// The text of the meta record's name: `""` for no record or no name,
/// `None` for a name that came in too long.
fn name_text(meta: Option<&ProfileMetaRecord>) -> Option<&str> {
    match meta.and_then(|m| m.name.as_ref()) {
        None => Some(""),
        Some(t) => t.as_str(),
    }
}

/// Slot `n`'s meta record (`[1, n]`) and the `config_gen` it was read at;
/// `None` for an empty slot.
pub fn read_meta<T: Ep0>(
    c: &mut Client<T>,
    info: &PadInfo,
    seq: &mut Seq,
    n: u8,
) -> Result<(Option<ProfileMetaRecord>, u32), String> {
    let s = c
        .get_section(info, seq, SectionRef::ProfileMeta(n))
        .map_err(|e| format!("GetSection(ProfileMeta({n})): {}", explain(&e)))?;
    if s.bytes.is_empty() {
        return Ok((None, s.config_gen));
    }
    let rec = decode_section(&s.bytes).map_err(|e| format!("the ProfileMeta section does not decode: {e}"))?;
    Ok((Some(rec), s.config_gen))
}

/// The meta record with `name`: the full record (the pad resolves it
/// over no name and in the cycle), so the cycle flag of `old` stays.
fn meta_with(old: Option<&ProfileMetaRecord>, name: &str) -> Result<Vec<u8>, String> {
    let name = name.try_into().map_err(|_| format!("name: {name:?} is longer than {PROFILE_NAME_LEN} bytes"))?;
    let enabled = old.and_then(|m| m.enabled).unwrap_or(ProfileMeta::default().enabled);
    let rec = ProfileMeta { name, enabled }.to_record();
    let mut b = [0u8; MAX_META_LEN];
    let n = encode_section(&rec, &mut b).map_err(|e| format!("the ProfileMeta record does not encode: {e}"))?;
    Ok(b[..n].to_vec())
}

/// Slot `n`'s record and the `config_gen` it was read at; `None` for an
/// empty slot.
pub fn read<T: Ep0>(
    c: &mut Client<T>,
    info: &PadInfo,
    seq: &mut Seq,
    n: u8,
) -> Result<(Option<ProfileRecord>, u32), String> {
    let s = c
        .get_section(info, seq, SectionRef::Profile(n))
        .map_err(|e| format!("GetSection(Profile({n})): {}", explain(&e)))?;
    if s.bytes.is_empty() {
        return Ok((None, s.config_gen));
    }
    Ok((Some(decode(&s.bytes)?), s.config_gen))
}

/// What `set profile` did.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SetOutcome {
    pub before: ProfileRecord,
    pub after: ProfileRecord,
    pub written: bool,
    /// The slot was empty: it holds a profile now.
    pub created: bool,
    pub saved: Saved,
    /// The name edit: `None` when the edits have no `name=`.
    pub name: Option<NameOutcome>,
}

/// What a `name=` edit did: the meta record before and after (`None`:
/// no record).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct NameOutcome {
    pub before: Option<ProfileMetaRecord>,
    pub after: Option<ProfileMetaRecord>,
    /// The name changed: the meta record was written.
    pub written: bool,
}

/// `set profile`: read slot `n`, apply `edits`, validate with padii-config,
/// write it in one transaction, save (per `opts`), read it back. Nothing
/// is sent when an edit or the validation fails. An empty slot is
/// refused unless `create` (`--new`): then the model's factory profile
/// with the edits goes into it, and the slot holds a profile from then
/// on (the menu's list shows it). A `name=` edit reads and writes the
/// slot's meta record too, in the same transaction.
#[allow(clippy::too_many_arguments, reason = "the flow's inputs, as set_global's plus the slot and --new")]
pub fn set_profile<T: Ep0>(
    c: &mut Client<T>,
    info: &PadInfo,
    seq: &mut Seq,
    n: u8,
    edits: &[String],
    opts: SetOptions,
    create: bool,
    log: &mut dyn FnMut(String),
) -> Result<SetOutcome, String> {
    check_edits(edits)?;
    let (name, fields) = split_name(edits);
    if let Some(name) = name {
        check_name(name, name_limit(info))?;
    }
    let (board, model) = model_of(&info.board, &info.model_id)?;
    let (before, config_gen) = read(c, info, seq, n)?;
    let created = before.is_none();
    let before = match before {
        Some(b) => b,
        None if create => {
            log(format!("slot {n} is empty: a new profile, the factory one with these changes (--new)"));
            factory_default(model).to_record()
        }
        None => {
            return Err(format!(
                "slot {n} holds no profile (profile {} on the screen): nothing sent. --new puts the factory \
                 profile with these changes into it",
                n + 1
            ));
        }
    };
    // The meta record, read at the same config_gen: else the write could
    // drop a change made between the two reads.
    let meta = match name {
        Some(_) => {
            let (m, g) = read_meta(c, info, seq, n)?;
            if g != config_gen {
                return Err(format!("the config changed while padctl read slot {n}: nothing sent. Try again"));
            }
            Some(m)
        }
        None => None,
    };
    let mut rec = before.clone();
    for e in fields {
        set(&mut rec, e)?;
    }
    let new = validate(&rec, n, board, model).map_err(|e| format!("not sent: {e}"))?;
    let written = created || validate(&before, n, board, model).ok() != Some(new);
    let bytes = if written { Some(encode(&rec)?) } else { None };
    let meta_bytes = match (name, &meta) {
        (Some(name), Some(old)) if name_text(old.as_ref()) != Some(name) => Some(meta_with(old.as_ref(), name)?),
        (Some(_) | None, _) => None,
    };
    let mut write = Vec::new();
    if let Some(b) = &bytes {
        write.push((SectionRef::Profile(n), b.as_slice()));
    }
    if let Some(b) = &meta_bytes {
        write.push((SectionRef::ProfileMeta(n), b.as_slice()));
    }
    let saved = write_all_and_save(c, info, seq, config_gen, &write, opts, log)?;
    let (after, _) = read(c, info, seq, n)?;
    let after = after.ok_or_else(|| format!("slot {n} reads empty after the write"))?;
    let name = match meta {
        Some(before) => {
            let (after, _) = read_meta(c, info, seq, n)?;
            Some(NameOutcome { before, after, written: meta_bytes.is_some() })
        }
        None => None,
    };
    Ok(SetOutcome { before, after, written, created, saved, name })
}

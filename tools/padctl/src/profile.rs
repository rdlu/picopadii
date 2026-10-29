//! A profile's content (pad-config's `ProfileRecord`, the section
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
//! `field=default` clears it. padctl sets `led_effect`, `led_colours`
//! (M3 round 18), `rumble_speed` (round 20), and the rumble's effect,
//! colour and blink by (field 16, 2026-10-29: each part an edit); it
//! shows every field.

use crate::global::{Saved, SetOptions, explain, model_of, write_and_save};
use crate::leds;
use pad_boards::{Board, Model};
use pad_client::{Client, Ep0, PadInfo};
use pad_proto::msg::SectionRef;
use pad_proto::pad_config::{
    DpadModeCode, KeyAction, MAX_PROFILE_LEN, MAX_PROFILES, MAX_RUMBLE_SPEED, Profile, ProfileRecord, Rumble, SocdCode,
    decode_section, encode_section, factory_default,
};
use pad_proto::pad_config::{OldLedRef, SectionId, Slot};
use pad_proto::session::Seq;

/// The fields `set profile` changes.
pub const FIELDS: [&str; 6] =
    ["led_effect", "led_colours", "rumble_effect", "rumble_colour", "rumble_blink_by", "rumble_speed"];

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

/// pad-config's validation, as the pad's `Apply` does it (the LED preset
/// slots aside: those `Apply` checks against the pad's presets).
pub fn validate(rec: &ProfileRecord, n: u8, board: &Board, model: &Model) -> Result<Profile, String> {
    rec.resolve(Slot::Stored(n), model).map_err(|e| format!("{}", e.named(board)))
}

/// `LastWins` as `last-wins`.
fn kebab(debug: String) -> String {
    let mut out = String::new();
    for (i, c) in debug.chars().enumerate() {
        if c.is_ascii_uppercase() && i > 0 {
            out.push('-');
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}

/// A key action: `south`, `dpad-up`, `turbo`, `socd-cycle`.
fn action(a: KeyAction) -> String {
    match a {
        KeyAction::Button(b) => b.name().into(),
        KeyAction::Dpad(d) => format!("dpad-{}", kebab(format!("{d:?}"))),
        KeyAction::None
        | KeyAction::Turbo
        | KeyAction::SocdCycle
        | KeyAction::DpadCycle
        | KeyAction::BrightnessDown
        | KeyAction::BrightnessUp
        | KeyAction::LedEffectCycle
        | KeyAction::ProfilePrev
        | KeyAction::ProfileNext => kebab(format!("{a:?}")),
    }
}

/// The profile's fields as `get global`'s lines.
pub fn lines(rec: &ProfileRecord, n: u8, board: &Board, model: &Model) -> Result<Vec<crate::global::Line>, String> {
    let p = validate(rec, n, board, model)?;
    let d = factory_default(model);
    let sparse = p.to_sparse_record(model);
    let keys = |k: usize| format!("{k} keys");
    let socd = |p: &Profile| kebab(format!("{:?}", SocdCode::from(p.settings.socd)));
    let dpad = |p: &Profile| kebab(format!("{:?}", DpadModeCode::from(p.settings.dpad_mode)));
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
    ])
}

/// Applies one `field=value` edit to `rec`. `value` `default` clears the
/// field.
pub fn set(rec: &mut ProfileRecord, assignment: &str) -> Result<(), String> {
    let (field, value) = assignment.split_once('=').ok_or_else(|| format!("{assignment:?}: not field=value"))?;
    let (field, value) = (field.trim(), value.trim());
    let clear = value == "default";
    let bad = |e: String| format!("{field}: {e}");
    match field {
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
        _ => return Err(format!("{field:?}: not a profile field padctl sets ({})", FIELDS.join(", "))),
    }
    Ok(())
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

/// A rumble speed: 0 to 100 percent.
fn rumble_speed(v: &str) -> Result<u8, String> {
    let n: u8 = v.parse().map_err(|_| format!("{v:?}: not a number (0-{MAX_RUMBLE_SPEED})"))?;
    if n > MAX_RUMBLE_SPEED {
        return Err(format!("{n}: the rumble speed is 0 to {MAX_RUMBLE_SPEED}"));
    }
    Ok(n)
}

/// The edits parse: run before anything goes to the pad.
pub fn check_edits(edits: &[String]) -> Result<(), String> {
    if edits.is_empty() {
        return Err(format!("nothing to set: give field=value (fields: {})", FIELDS.join(", ")));
    }
    let mut probe = ProfileRecord::default();
    edits.iter().try_for_each(|e| set(&mut probe, e))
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
}

/// `set profile`: read slot `n`, apply `edits`, validate with pad-config,
/// write it in one transaction, save (per `opts`), read it back. Nothing
/// is sent when an edit or the validation fails. An empty slot is
/// refused unless `create` (`--new`): then the model's factory profile
/// with the edits goes into it, and the slot holds a profile from then
/// on (the menu's list shows it).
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
    let mut rec = before.clone();
    for e in edits {
        set(&mut rec, e)?;
    }
    let new = validate(&rec, n, board, model).map_err(|e| format!("not sent: {e}"))?;
    let written = created || validate(&before, n, board, model).ok() != Some(new);
    let bytes = if written { Some(encode(&rec)?) } else { None };
    let write = bytes.as_deref().map(|b| (SectionRef::Profile(n), b));
    let saved = write_and_save(c, info, seq, config_gen, write, opts, log)?;
    let (after, _) = read(c, info, seq, n)?;
    let after = after.ok_or_else(|| format!("slot {n} reads empty after the write"))?;
    Ok(SetOutcome { before, after, written, created, saved })
}

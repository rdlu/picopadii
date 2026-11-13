//! The custom LED presets (padii-config's `LedPresetRecord`, the section
//! `[6, slot]`) for `padctl preset list|get|put|clear`.
//!
//! - `list` is the EP0 direct read `ListLedPresets`: the slots that hold
//!   a preset, with the name and the hash.
//! - `get` reads one slot (`GetSection(LedPreset(n))`; an empty slot
//!   reads with total 0).
//! - `put` edits the slot's record (an empty slot starts from a record
//!   with no fields: no name, every key dark), checks it with
//!   padii-config, writes it in one transaction and saves. A preset holds
//!   colours only (round 18): the effect is a profile's or the global
//!   `led_effect`. A preset from before keeps its old effect and speed
//!   (`effect=default` drops them).
//! - `clear` is `ClearLedPreset`, then the save. The pad refuses a slot
//!   that a profile or the global LED setting still names (`216`).
//!
//! The slot is 0-based (0–15). A key is named by the board's input name
//! (`b1`, `left`, `turbo`).

use crate::global::{Saved, SetOptions, explain, model_of, save_per, write_and_save};
use crate::leds;
use padii_boards::{Board, Model};
use padii_client::{Client, Ep0, PadInfo};
use padii_proto::msg::{LedPresetList, SectionRef};
use padii_proto::padii_config::{
    KeyMap, LedPreset, LedPresetRecord, MAX_LED_PRESET_LEN, MAX_MAP_KEYS, NAME_LEN, Rgb, WireText, decode_section,
    encode_section,
};
use padii_proto::session::Seq;

/// The fields `preset put` changes.
pub const FIELDS: [&str; 3] = ["name", "pressed", "colours"];

pub fn decode(bytes: &[u8]) -> Result<LedPresetRecord, String> {
    decode_section(bytes).map_err(|e| format!("the LedPreset section does not decode: {e}"))
}

pub fn encode(rec: &LedPresetRecord) -> Result<Vec<u8>, String> {
    let mut b = [0u8; MAX_LED_PRESET_LEN];
    let n = encode_section(rec, &mut b).map_err(|e| format!("the LedPreset record does not encode: {e}"))?;
    Ok(b[..n].to_vec())
}

pub fn validate(rec: &LedPresetRecord, slot: u8, board: &Board, model: &Model) -> Result<LedPreset, String> {
    rec.resolve(slot, model).map_err(|e| format!("{}", e.named(board)))
}

/// `colours=`: `key:#rgb` entries, comma-separated. `all:#rgb` gives every
/// key of the model that colour; a later entry overrides an earlier one
/// (`all:#202020,b1:#FF0000`). `none` (or nothing): every key dark.
fn colours(value: &str, board: &Board, model: &Model, map: &mut KeyMap<Rgb, MAX_MAP_KEYS>) -> Result<(), String> {
    map.0.clear();
    if value.is_empty() || value.eq_ignore_ascii_case("none") {
        return Ok(());
    }
    for entry in value.split(',') {
        let (key, colour) =
            entry.split_once(':').ok_or_else(|| format!("{entry:?}: not key:#RRGGBB (or all:#RRGGBB)"))?;
        let c = leds::rgb(colour)?;
        if key.trim().eq_ignore_ascii_case("all") {
            for k in model.keys {
                map.set(k.id, c).map_err(|_| "more keys than a colour map holds".to_string())?;
            }
        } else {
            let k = leds::key(key, board, model)?;
            map.set(k, c).map_err(|_| "more keys than a colour map holds".to_string())?;
        }
    }
    Ok(())
}

/// Applies one `field=value` edit to `rec`. `value` `default` clears the
/// field (`pressed=default`: a tint of each key's colour).
pub fn set(rec: &mut LedPresetRecord, assignment: &str, board: &Board, model: &Model) -> Result<(), String> {
    let (field, value) = assignment.split_once('=').ok_or_else(|| format!("{assignment:?}: not field=value"))?;
    let (field, value) = (field.trim(), value.trim());
    let clear = value == "default";
    let bad = |e: String| format!("{field}: {e}");
    match field {
        "name" => {
            rec.name = if clear {
                None
            } else {
                Some(WireText::new(value).ok_or_else(|| bad(format!("longer than {NAME_LEN} bytes")))?)
            }
        }
        // The old effect and speed (from before round 18): only a clear.
        "effect" | "speed" if clear => {
            rec.effect = None;
            rec.speed = None;
        }
        "effect" | "speed" => {
            return Err(bad(
                "a preset holds colours only; set the effect with led_effect (a profile's or the global one)".into(),
            ));
        }
        "pressed" => rec.pressed = if clear { None } else { Some(leds::rgb(value).map_err(bad)?) },
        "colours" | "colors" => {
            let mut m = rec.colours.clone().unwrap_or_default();
            colours(value, board, model, &mut m).map_err(bad)?;
            rec.colours = Some(m);
        }
        _ => return Err(format!("{field:?}: not a preset field ({})", FIELDS.join(", "))),
    }
    Ok(())
}

/// The edits parse against the model: run before anything goes to the
/// pad but `Hello`.
pub fn check_edits(edits: &[String], board: &Board, model: &Model) -> Result<(), String> {
    if edits.is_empty() {
        return Err(format!("nothing to put: give field=value (fields: {})", FIELDS.join(", ")));
    }
    let mut probe = LedPresetRecord::default();
    edits.iter().try_for_each(|e| set(&mut probe, e, board, model))
}

/// A preset as text, one field a line.
pub fn show(p: &LedPreset, board: &Board, model: &Model) -> String {
    let mut out = String::new();
    let name = if p.name.is_empty() { "(none)" } else { p.name.as_str() };
    out.push_str(&format!("name     {name}\n"));
    if let Some(e) = p.old_effect {
        out.push_str(&format!(
            "old effect {} (from before round 18: runs where a setting names this preset)\n",
            leds::show_effect(e)
        ));
    }
    out.push_str(&format!(
        "pressed  {}\n",
        p.pressed.map_or_else(|| "a tint of the key's colour".to_string(), leds::show_rgb)
    ));
    out.push_str("colours  (a key not named is dark)\n");
    for k in model.keys {
        let c = p.colours.get(k.id).map_or_else(|| "dark".to_string(), |c| leds::show_rgb(*c));
        out.push_str(&format!("  {:<8} {c}\n", leds::key_name(k.id, board)));
    }
    out
}

/// The list as text.
pub fn show_list(l: &LedPresetList) -> String {
    if l.entries.is_empty() {
        return "no custom presets\n".into();
    }
    let mut out = String::new();
    for e in l.entries.iter() {
        let name = match &e.name {
            WireText::Ok(n) if !n.is_empty() => n.as_str().to_string(),
            WireText::Ok(_) => "(no name)".into(),
            WireText::TooLong(n) => format!("(a name of {n} bytes: too long)"),
        };
        out.push_str(&format!("slot {:>2}  {name:<16}  hash {:#010x}\n", e.slot, e.hash));
    }
    out
}

/// Slot `n`'s record and the `config_gen` it was read at; `None` for an
/// empty slot.
pub fn read<T: Ep0>(
    c: &mut Client<T>,
    info: &PadInfo,
    seq: &mut Seq,
    n: u8,
) -> Result<(Option<LedPresetRecord>, u32), String> {
    let s = c
        .get_section(info, seq, SectionRef::LedPreset(n))
        .map_err(|e| format!("GetSection(LedPreset({n})): {}", explain(&e)))?;
    if s.bytes.is_empty() {
        return Ok((None, s.config_gen));
    }
    Ok((Some(decode(&s.bytes)?), s.config_gen))
}

/// What `preset put` did.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PutOutcome {
    /// `None`: the slot was empty.
    pub before: Option<LedPreset>,
    pub after: LedPreset,
    pub written: bool,
    pub saved: Saved,
}

/// `preset put`: read slot `n`, apply `edits`, validate with padii-config,
/// write it in one transaction, save (per `opts`), read it back.
pub fn put<T: Ep0>(
    c: &mut Client<T>,
    info: &PadInfo,
    seq: &mut Seq,
    n: u8,
    edits: &[String],
    opts: SetOptions,
    log: &mut dyn FnMut(String),
) -> Result<PutOutcome, String> {
    let (board, model) = model_of(&info.board, &info.model_id)?;
    check_edits(edits, board, model)?;
    let (before, config_gen) = read(c, info, seq, n)?;
    let before = before.map(|r| validate(&r, n, board, model)).transpose()?;
    let mut rec = before.as_ref().map_or_else(LedPresetRecord::default, LedPreset::to_record);
    for e in edits {
        set(&mut rec, e, board, model)?;
    }
    let new = validate(&rec, n, board, model).map_err(|e| format!("not sent: {e}"))?;
    let written = before.as_ref() != Some(&new);
    let bytes = if written { Some(encode(&new.to_record())?) } else { None };
    let write = bytes.as_deref().map(|b| (SectionRef::LedPreset(n), b));
    let saved = write_and_save(c, info, seq, config_gen, write, opts, log)?;
    let (after, _) = read(c, info, seq, n)?;
    let after = after.ok_or_else(|| format!("preset slot {n} reads empty after the write"))?;
    let after = validate(&after, n, board, model)?;
    Ok(PutOutcome { before, after, written, saved })
}

/// `preset clear`: `ClearLedPreset`, then the save (per `opts`). An
/// empty slot sends nothing.
pub fn clear<T: Ep0>(
    c: &mut Client<T>,
    info: &PadInfo,
    seq: &mut Seq,
    n: u8,
    opts: SetOptions,
    log: &mut dyn FnMut(String),
) -> Result<Saved, String> {
    let list = c.list_led_presets(info, 0).map_err(|e| format!("ListLedPresets: {}", explain(&e)))?;
    if !list.entries.iter().any(|e| e.slot == n) {
        return Err(format!("preset slot {n} is empty: nothing to clear"));
    }
    c.clear_led_preset(info, seq, n).map_err(|e| format!("ClearLedPreset({n}): {}", explain(&e)))?;
    log(format!("preset slot {n} cleared: live in RAM"));
    save_per(c, info, seq, opts, log)
}

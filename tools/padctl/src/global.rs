//! The global settings (pad-config's `GlobalRecord`) for `padctl get
//! global` and `padctl set global`: the field names, the values as text,
//! and the edits.
//!
//! **Set or default.** `GetSection(Global)` gives the full record (every
//! field set, `turbo_rate` only when it is not 10 and `zen_tap` only when
//! it is off), so the wire does not
//! say which values the user chose. padctl calls a field *set* when the
//! sparse record has it: the value differs from the model's factory
//! default, and a `Save` keeps it in the flash (round 9). `inverted_bar`
//! and `sidebar` unset are "the theme's own choice".
//!
//! **An edit** changes one field of the record read from the pad;
//! `field=default` clears it (`None`), and the pad lays the record over
//! the factory defaults (`GlobalRecord::resolve`), so the field gets the
//! firmware's default and a save no longer writes it. The record is
//! validated here with the same `resolve` before anything is sent.

use crate::leds;
use pad_boards::{BOARDS, Board, Model};
use pad_client::{Client, ClientError, Ep0, PadInfo};
use pad_proto::msg::SectionRef;
use pad_proto::pad_config::{
    Added, Global, GlobalRecord, ID_LEN, InputMode, MAX_GLOBAL_LEN, PAD_NAME_LEN, SectionId, Sidebar, WireText,
    decode_section, encode_section, factory_global,
};
use pad_proto::session::Seq;
use pad_proto::{Code, Group};

/// The fields `set global` changes, in record order.
pub const FIELDS: [&str; 16] = [
    "default_profile",
    "theme",
    "inverted_bar",
    "sidebar",
    "led_brightness",
    "fn_hold_ms",
    "keep_layer_open",
    "default_mode",
    "turbo_rate",
    "zen_tap",
    "led_effect",
    "led_colours",
    "effect_fallback",
    "colours_fallback",
    "name",
    "added",
];

/// The board and model of a pad, from `Hello`'s board and model IDs.
pub fn model_of(board: &str, model: &str) -> Result<(&'static Board, &'static Model), String> {
    let b = BOARDS
        .iter()
        .copied()
        .find(|b| b.id == board)
        .ok_or_else(|| format!("board {board:?}: not in this padctl build's board data"))?;
    let m = b.model(model).ok_or_else(|| format!("model {model:?}: not a model of {board} in this padctl build"))?;
    Ok((b, m))
}

pub fn decode(bytes: &[u8]) -> Result<GlobalRecord, String> {
    decode_section(bytes).map_err(|e| format!("the Global section does not decode: {e}"))
}

pub fn encode(rec: &GlobalRecord) -> Result<Vec<u8>, String> {
    let mut b = [0u8; MAX_GLOBAL_LEN];
    let n = encode_section(rec, &mut b).map_err(|e| format!("the Global record does not encode: {e}"))?;
    Ok(b[..n].to_vec())
}

/// pad-config's validation, as the pad's `Apply` does it (the LED preset
/// slots aside: those `Apply` checks against the pad's presets).
pub fn validate(rec: &GlobalRecord, board: &Board, model: &Model) -> Result<Global, String> {
    rec.resolve(model).map_err(|e| format!("{}", e.named(board)))
}

pub fn mode_name(m: InputMode) -> &'static str {
    pad_client::mode_name(Some(m))
}

/// The keys of the modes in the menu order (`InputMode::MENU_ORDER`,
/// owner, 2026-10-30), with commas: `xinput-plus, switch-pro, ...`.
pub fn mode_keys() -> String {
    InputMode::MENU_ORDER.map(InputMode::key).join(", ")
}

/// One line of `get global`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Line {
    pub field: &'static str,
    pub value: String,
    /// `None`: at the default. `Some(d)`: set; the default is `d`.
    pub set: Option<String>,
}

/// The fields of `rec` (resolved over the model's factory defaults), and
/// which ones are set.
pub fn lines(rec: &GlobalRecord, board: &Board, model: &Model) -> Result<Vec<Line>, String> {
    let g = validate(rec, board, model)?;
    let d = factory_global(model);
    let sparse = g.to_sparse_record(model);
    let theme_own = || "theme's own".to_string();
    let opt_bool = |v: Option<bool>| v.map_or_else(theme_own, |b| b.to_string());
    let opt_side = |v: Option<Sidebar>| v.map_or_else(theme_own, |s| s.key().to_string());
    let keys = |n: usize| format!("{n} keys");
    let line =
        |field, value: String, is_set: bool, default: String| Line { field, value, set: is_set.then_some(default) };
    Ok(vec![
        line(
            "default_profile",
            g.default_profile.to_string(),
            sparse.default_profile.is_some(),
            d.default_profile.to_string(),
        ),
        line("theme", g.theme.to_string(), sparse.theme.is_some(), d.theme.to_string()),
        line("inverted_bar", opt_bool(g.inverted_bar), sparse.inverted_bar.is_some(), opt_bool(d.inverted_bar)),
        line("sidebar", opt_side(g.sidebar), sparse.sidebar.is_some(), opt_side(d.sidebar)),
        line(
            "led_brightness",
            g.led_brightness.to_string(),
            sparse.led_brightness.is_some(),
            d.led_brightness.to_string(),
        ),
        line("fn_hold_ms", g.fn_hold_ms.to_string(), sparse.fn_hold_ms.is_some(), d.fn_hold_ms.to_string()),
        line(
            "keep_layer_open",
            g.keep_layer_open.to_string(),
            sparse.keep_layer_open.is_some(),
            d.keep_layer_open.to_string(),
        ),
        line(
            "default_mode",
            mode_name(g.default_mode).into(),
            sparse.default_mode.is_some(),
            mode_name(d.default_mode).into(),
        ),
        line("turbo_rate", g.turbo_rate.to_string(), sparse.turbo_rate.is_some(), d.turbo_rate.to_string()),
        line("zen_tap", g.zen_tap.to_string(), sparse.zen_tap.is_some(), d.zen_tap.to_string()),
        line("quick", keys(g.quick.len()), sparse.quick.is_some(), keys(d.quick.len())),
        line("boot_keys", keys(g.boot_keys.len()), sparse.boot_keys.is_some(), keys(d.boot_keys.len())),
        line("led_effect", effect(g.led_effect), sparse.led_effect.is_some(), effect(d.led_effect)),
        line("led_colours", colours(g.led_colours), sparse.led_colours.is_some(), colours(d.led_colours)),
        line(
            "effect_fallback",
            leds::show_choice(g.effect_fallback),
            sparse.effect_fallback.is_some() || sparse.led_fallback.is_some(),
            leds::show_choice(d.effect_fallback),
        ),
        line(
            "colours_fallback",
            leds::show_colours(g.colours_fallback),
            sparse.colours_fallback.is_some(),
            leds::show_colours(d.colours_fallback),
        ),
        line("name", show_name(&g.name), sparse.name.is_some(), show_name(&d.name)),
        line("added", show_added(g.added), sparse.added.is_some(), show_added(d.added)),
    ])
}

/// The host port's controller setting (2026-11-08). Merge is stored but
/// does nothing yet: the line says so.
fn show_added(a: Added) -> String {
    match a {
        Added::Off | Added::Relay => a.key().to_string(),
        Added::Merge => "merge (stored; it does nothing yet)".to_string(),
    }
}

/// The pad's name: not set is the default name (model + short serial,
/// which `hello` shows).
fn show_name(n: &str) -> String {
    if n.is_empty() { "not set (model + short serial)".to_string() } else { format!("{n:?}") }
}

/// A global effect setting: not set is "from profile".
fn effect(e: Option<pad_proto::pad_config::EffectChoice>) -> String {
    e.map_or_else(|| "from-profile".to_string(), leds::show_choice)
}

/// A global colours setting: not set is "from profile".
fn colours(c: Option<pad_proto::pad_config::LedColours>) -> String {
    c.map_or_else(|| "from-profile".to_string(), leds::show_colours)
}

/// The lines as a table.
pub fn show(lines: &[Line]) -> String {
    let w = lines.iter().map(|l| l.value.len()).max().unwrap_or(0).max(5);
    let mut out = String::new();
    for l in lines {
        let state = match &l.set {
            None => "default".to_string(),
            Some(d) => format!("set (default {d})"),
        };
        out.push_str(&format!("{:<16} {:<w$}  {state}\n", l.field, l.value));
    }
    out
}

/// A mode that a setting can store: every input mode except learn.
/// Learn mode has no control channel: the PC could not set it back.
pub fn stored_mode(value: &str) -> Result<InputMode, String> {
    match InputMode::from_key(value) {
        Some(InputMode::Learn) => Err("learn is not a stored mode (it has no control channel)".into()),
        Some(
            m @ (InputMode::XInputPlus
            | InputMode::SwitchPro
            | InputMode::Switch2Pro
            | InputMode::XInput
            | InputMode::Hid
            | InputMode::Keyboard
            | InputMode::Switch
            | InputMode::Ps3),
        ) => Ok(m),
        None => Err(format!("{value:?}: {} or default", mode_keys())),
    }
}

/// A `bool` value: true, on, yes, 1 or false, off, no, 0.
pub fn bool_of(v: &str) -> Result<bool, String> {
    match v {
        "true" | "on" | "yes" | "1" => Ok(true),
        "false" | "off" | "no" | "0" => Ok(false),
        _ => Err(format!("{v:?} is not true or false")),
    }
}

fn num<T: std::str::FromStr>(v: &str) -> Result<T, String> {
    v.parse().map_err(|_| format!("{v:?} is not a number in range"))
}

/// Applies one `field=value` edit to `rec`. `value` `default` clears the
/// field. Ranges are checked by [`validate`], not here.
pub fn set(rec: &mut GlobalRecord, assignment: &str) -> Result<(), String> {
    let (field, value) = assignment.split_once('=').ok_or_else(|| format!("{assignment:?}: not field=value"))?;
    let (field, value) = (field.trim(), value.trim());
    let clear = value == "default";
    let bad = |e: String| format!("{field}: {e}");
    match field {
        "default_profile" => rec.default_profile = if clear { None } else { Some(num(value).map_err(bad)?) },
        "theme" => {
            rec.theme = if clear {
                None
            } else {
                if value.is_empty() {
                    return Err(bad("empty".into()));
                }
                Some(WireText::new(value).ok_or_else(|| bad(format!("longer than {ID_LEN} bytes")))?)
            }
        }
        "inverted_bar" => rec.inverted_bar = if clear { None } else { Some(bool_of(value).map_err(bad)?) },
        "sidebar" => {
            rec.sidebar = match value {
                "default" => None,
                _ => Some(Sidebar::from_key(value).ok_or_else(|| bad(format!("{value:?}: text, icons or default")))?),
            }
        }
        "led_brightness" => rec.led_brightness = if clear { None } else { Some(num(value).map_err(bad)?) },
        "fn_hold_ms" => rec.fn_hold_ms = if clear { None } else { Some(num(value).map_err(bad)?) },
        "keep_layer_open" => rec.keep_layer_open = if clear { None } else { Some(bool_of(value).map_err(bad)?) },
        "default_mode" => rec.default_mode = if clear { None } else { Some(stored_mode(value).map_err(bad)?) },
        "turbo_rate" => rec.turbo_rate = if clear { None } else { Some(num(value).map_err(bad)?) },
        "zen_tap" => rec.zen_tap = if clear { None } else { Some(bool_of(value).map_err(bad)?) },
        // Round 18: the effect and the colours are two settings. Not set
        // (`default`, or `from-profile`): each profile's own.
        "led_effect" => {
            let old_colours = |o: pad_proto::pad_config::OldLedSetting| {
                o.split(SectionId::Global, "leds").ok().flatten().map(|(_, c)| c)
            };
            leds::edit_effect(&mut rec.leds, &mut rec.led_colours, old_colours);
            rec.led_effect =
                if clear || is_from_profile(value) { None } else { Some(leds::effect_speed(value).map_err(bad)?) };
        }
        "led_colours" => {
            rec.led_colours = if clear || is_from_profile(value) {
                leds::clear_colours(&rec.leds, "led_effect").map_err(bad)?;
                None
            } else {
                Some(leds::colours(value).map_err(bad)?)
            };
        }
        "effect_fallback" => {
            let old_colours =
                |o: pad_proto::pad_config::OldLedRef| o.split(SectionId::Global, "led_fallback").ok().map(|(_, c)| c);
            leds::edit_effect(&mut rec.led_fallback, &mut rec.colours_fallback, old_colours);
            rec.effect_fallback = if clear { None } else { Some(leds::effect_speed(value).map_err(bad)?) };
        }
        "colours_fallback" => {
            rec.colours_fallback = if clear {
                leds::clear_colours(&rec.led_fallback, "effect_fallback").map_err(bad)?;
                None
            } else {
                Some(leds::colours(value).map_err(bad)?)
            };
        }
        // 2026-11-02: `name=` (empty) clears it too. The value is
        // trimmed, so a name never starts or ends with a space.
        "name" => {
            rec.name = if clear || value.is_empty() {
                None
            } else {
                Some(WireText::new(value).ok_or_else(|| bad(format!("longer than {PAD_NAME_LEN} bytes")))?)
            }
        }
        // 2026-11-08 (M6 part 3): relay restarts the pad as a Switch Pro
        // for that boot; off goes back to the boot mode.
        "added" => {
            rec.added = match value {
                "default" => None,
                _ => Some(
                    Added::from_key(value).ok_or_else(|| bad(format!("{value:?}: off, merge, relay or default")))?,
                ),
            }
        }
        _ => return Err(format!("{field:?}: not a field padctl sets ({})", FIELDS.join(", "))),
    }
    Ok(())
}

/// `from-profile` (any case, `-` or `_`): a global LED setting not set.
fn is_from_profile(v: &str) -> bool {
    v.chars().filter(char::is_ascii_alphanumeric).collect::<String>().eq_ignore_ascii_case("fromprofile")
}

/// The model's factory record, as `GetSection(Global)` gives it on a pad
/// with no global record saved.
pub fn factory_record(model: &Model) -> GlobalRecord {
    factory_global(model).to_record()
}

// --- the flows on the pad -------------------------------------------------------

/// What a refusal means for the user, and what to do.
pub fn explain(e: &ClientError) -> String {
    let ClientError::Refused(err) = e else { return e.to_string() };
    let hint = match err.code() {
        Some(Code::ConfigChanged) => {
            "the config on the pad changed between the read and the write (a key on the pad, or another \
             program): run the command again"
        }
        Some(Code::NewerConfig) => {
            "the flash holds a record written by a newer firmware; saving over it drops the fields this \
             firmware does not know. The change is live in RAM, not saved. To overwrite: the same command \
             with --force (or `padctl save --force`); to drop the change: `padctl revert`"
        }
        Some(Code::Busy) => "the pad stayed busy with another request: try again",
        Some(Code::ReplyEvicted) => {
            "another program's requests pushed this reply out: the result is unknown; read the pad again \
             (`padctl get global`) before you resend"
        }
        Some(Code::NoTransaction) => "the pad dropped the transaction (a Revert or a restart in between): run it again",
        Some(Code::NoPreset) => {
            "the field named above names a custom LED preset slot: a slot with no preset, or (for `preset \
             clear`) a slot that the field still uses. Write the preset first (`padctl preset put`), or change \
             the field (`padctl set profile N led_colours=...`, `padctl set global led_colours=...`); nothing \
             changed"
        }
        Some(Code::BadToken | Code::NoSession) => {
            "the session ended (the pad restarted or was re-plugged): run it again"
        }
        _ => match err.group() {
            Group::Validation => "the pad refused the value; nothing changed",
            Group::Storage => "the flash write failed: the change is live in RAM, not saved",
            Group::Capability => "this firmware or mode cannot do it",
            _ => "",
        },
    };
    if hint.is_empty() { e.to_string() } else { format!("{e}\n  {hint}") }
}

/// The pad's Global record, decoded, and the `config_gen` it was read at.
pub fn read<T: Ep0>(c: &mut Client<T>, info: &PadInfo, seq: &mut Seq) -> Result<(GlobalRecord, u32), String> {
    let s = c.get_section(info, seq, SectionRef::Global).map_err(|e| format!("GetSection(Global): {}", explain(&e)))?;
    Ok((decode(&s.bytes)?, s.config_gen))
}

/// What `set global` does after the write.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SetOptions {
    /// `Save` after the `Apply` (`--no-save` clears it).
    pub save: bool,
    /// Over `302`, save again with its confirm token (`--force`).
    pub force: bool,
}

/// How a `Save` went.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Saved {
    Saved,
    /// Over a newer firmware's record, with the user's `--force`.
    Forced,
    /// `--no-save`: RAM only.
    NotAsked,
}

/// `Save`; over `302` with `force`, `Save { force: token }` with the
/// error's confirm token.
pub fn save<T: Ep0>(
    c: &mut Client<T>,
    info: &PadInfo,
    seq: &mut Seq,
    force: bool,
    log: &mut dyn FnMut(String),
) -> Result<Saved, String> {
    match c.save(info, seq, None) {
        Ok(_) => Ok(Saved::Saved),
        Err(ClientError::Refused(e)) if force && e.code() == Some(Code::NewerConfig) => {
            let Some(t) = e.confirm_token else {
                return Err("Save: 302 with no confirm token".into());
            };
            log(format!("the flash holds a newer firmware's record: overwriting it (--force, token {t:#010x})"));
            c.save(info, seq, Some(t)).map(|_| Saved::Forced).map_err(|e| format!("Save {{ force }}: {}", explain(&e)))
        }
        Err(e) => Err(format!("Save: {}", explain(&e))),
    }
}

/// What `set global` did.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SetOutcome {
    pub before: GlobalRecord,
    /// Read back after the write (and the save).
    pub after: GlobalRecord,
    /// The edits changed the record: it was written.
    pub written: bool,
    pub saved: Saved,
}

/// The tail of every `set`: the one transaction that writes `write` (one
/// section and its bytes; `None`: nothing to write), then `Save` per
/// `opts`. One `Apply` for the whole change, so the pad's "unsaved" mark
/// stays right. The save runs with nothing written too (so a change made
/// earlier with `--no-save` is saved).
pub fn write_and_save<T: Ep0>(
    c: &mut Client<T>,
    info: &PadInfo,
    seq: &mut Seq,
    config_gen: u32,
    write: Option<(SectionRef, &[u8])>,
    opts: SetOptions,
    log: &mut dyn FnMut(String),
) -> Result<Saved, String> {
    write_all_and_save(c, info, seq, config_gen, write.as_slice(), opts, log)
}

/// [`write_and_save`] for zero or more sections. All of them go in one
/// transaction (one `Apply`): the pad takes all or none (`set profile`
/// with a name: the profile record and the meta record).
pub fn write_all_and_save<T: Ep0>(
    c: &mut Client<T>,
    info: &PadInfo,
    seq: &mut Seq,
    config_gen: u32,
    write: &[(SectionRef, &[u8])],
    opts: SetOptions,
    log: &mut dyn FnMut(String),
) -> Result<Saved, String> {
    if write.is_empty() {
        log("the pad already has these values: nothing to write".into());
    } else {
        let done = c
            .write(info, seq, config_gen, write)
            .map_err(|e| format!("the write (Begin, Put, Apply): {}", explain(&e)))?;
        let g = done.config_gen.map_or("?".into(), |g| g.to_string());
        let len: usize = write.iter().map(|(_, b)| b.len()).sum();
        let parts = if write.len() > 1 { format!(" in {} sections", write.len()) } else { String::new() };
        log(format!("applied ({len} bytes{parts}, config_gen {g}): live in RAM"));
        if let Some(paths) = &done.ignored {
            let p: Vec<String> = paths.iter().map(|p| format!("{p:?}")).collect();
            log(format!("the pad ignored fields it does not know: {}", p.join(", ")));
        }
    }
    save_per(c, info, seq, opts, log)
}

/// `Save` per `opts`, with the log line.
pub fn save_per<T: Ep0>(
    c: &mut Client<T>,
    info: &PadInfo,
    seq: &mut Seq,
    opts: SetOptions,
    log: &mut dyn FnMut(String),
) -> Result<Saved, String> {
    if opts.save {
        let s = save(c, info, seq, opts.force, log)?;
        log("saved to flash".into());
        Ok(s)
    } else {
        log("not saved (--no-save): the pad's save key or `padctl save` keeps it, `padctl revert` drops it".into());
        Ok(Saved::NotAsked)
    }
}

/// The edits parse (names and value syntax; the ranges are checked
/// against the model later): run before anything goes to the pad.
pub fn check_edits(edits: &[String]) -> Result<(), String> {
    if edits.is_empty() {
        return Err(format!("nothing to set: give field=value (fields: {})", FIELDS.join(", ")));
    }
    let mut probe = GlobalRecord::default();
    edits.iter().try_for_each(|e| set(&mut probe, e))
}

/// `set global`: read the record, apply `edits` (`field=value`), validate
/// with pad-config, write it in one transaction, save (per `opts`), read
/// it back. Nothing is sent when an edit or the validation fails. With
/// no change to write, the save still runs (so a change made earlier
/// with `--no-save` is saved).
pub fn set_global<T: Ep0>(
    c: &mut Client<T>,
    info: &PadInfo,
    seq: &mut Seq,
    edits: &[String],
    opts: SetOptions,
    log: &mut dyn FnMut(String),
) -> Result<SetOutcome, String> {
    check_edits(edits)?;
    let (board, model) = model_of(&info.board, &info.model_id)?;
    let (before, config_gen) = read(c, info, seq)?;
    let mut rec = before.clone();
    for e in edits {
        set(&mut rec, e)?;
    }
    let new = validate(&rec, board, model).map_err(|e| format!("not sent: {e}"))?;
    // `default` over a value at the default changes the record, not the
    // settings: nothing to write then.
    let written = validate(&before, board, model).ok() != Some(new);
    let bytes = if written { Some(encode(&rec)?) } else { None };
    if written && rec.default_mode != before.default_mode {
        log("default_mode takes effect at the next plug-in or restart".into());
    }
    // 2026-11-09: the pad restarts when the relay goes on or off, once
    // the channel has had no request for 300 ms (after this command).
    if written && rec.added != before.added {
        log("added: if the relay goes on or off, the pad restarts about 0.3 s after this command".into());
    }
    let write = bytes.as_deref().map(|b| (SectionRef::Global, b));
    let saved = write_and_save(c, info, seq, config_gen, write, opts, log)?;
    let (after, _) = read(c, info, seq)?;
    Ok(SetOutcome { before, after, written, saved })
}

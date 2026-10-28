//! The LED values as text, both ways: the effects, a profile's `leds`
//! and `rumble_leds`, the global `leds` and `led_fallback`, colours, and
//! the keys of a preset's colour map.
//!
//! - An effect: its name ([`LedEffect::name`]) with case, spaces, `-`
//!   and `_` ignored (`four-colours`, `FourColours`), or its code (`18`).
//! - A custom preset slot: `custom:<slot>` (0-based, below 16).
//! - A colour: `#RRGGBB`, `0xRRGGBB` or `RRGGBB`.
//! - A key: the board's input name (`b1`, `left`, `turbo`), case
//!   ignored, as pad-config's errors name keys.

use pad_boards::{Board, KeyId, Model};
use pad_proto::pad_config::{DEFAULT_RUMBLE_COLOUR, LedEffect, LedRef, LedSetting, MAX_LED_PRESETS, Rgb, RumbleLeds};

/// The effect name without case, spaces, `-` or `_`.
fn squash(s: &str) -> String {
    s.chars().filter(|c| !matches!(c, ' ' | '-' | '_')).flat_map(char::to_lowercase).collect()
}

/// An effect name as padctl writes it: `four-colours`.
pub fn cli_name(e: LedEffect) -> String {
    e.name().to_lowercase().replace(' ', "-")
}

/// Every effect name, for an error message.
fn effect_names() -> String {
    LedEffect::ALL.into_iter().map(cli_name).collect::<Vec<_>>().join(", ")
}

/// An effect by name or code.
pub fn effect(v: &str) -> Result<LedEffect, String> {
    let s = squash(v);
    if let Ok(code) = s.parse::<u8>() {
        return LedEffect::ALL
            .into_iter()
            .find(|e| e.code() == code)
            .ok_or_else(|| format!("{v:?}: no effect has the code {code}"));
    }
    LedEffect::ALL
        .into_iter()
        .find(|e| squash(e.name()) == s)
        .ok_or_else(|| format!("{v:?}: not an effect ({})", effect_names()))
}

/// An animation (codes 0–15): what a custom preset can run.
pub fn animation(v: &str) -> Result<LedEffect, String> {
    let e = effect(v)?;
    if !e.is_animation() {
        let names: Vec<_> = LedEffect::ALL.iter().filter(|e| e.is_animation()).map(|e| cli_name(*e)).collect();
        return Err(format!("{v:?}: a colour set, not an animation ({})", names.join(", ")));
    }
    Ok(e)
}

/// A preset slot, 0-based.
pub fn slot(v: &str) -> Result<u8, String> {
    let n: u8 = v.trim().parse().map_err(|_| format!("{v:?}: not a slot number"))?;
    if n as usize >= MAX_LED_PRESETS {
        return Err(format!("{v:?}: a preset slot is 0 to {}", MAX_LED_PRESETS - 1));
    }
    Ok(n)
}

/// `custom:<slot>`: `Some(slot)`; any other text: `None`.
fn custom(v: &str) -> Option<Result<u8, String>> {
    let (head, n) = v.split_once(':')?;
    head.trim().eq_ignore_ascii_case("custom").then(|| slot(n))
}

/// A profile's `leds` or the global `led_fallback`: an effect or
/// `custom:<slot>`. (`default` is the caller's.)
pub fn led_ref(v: &str) -> Result<LedRef, String> {
    match custom(v) {
        Some(n) => n.map(LedRef::Custom),
        None => effect(v).map(LedRef::Builtin),
    }
}

/// The global `leds`: `from-profile`, an effect or `custom:<slot>`.
pub fn led_setting(v: &str) -> Result<LedSetting, String> {
    if squash(v) == "fromprofile" {
        return Ok(LedSetting::FromProfile);
    }
    Ok(match led_ref(v)? {
        LedRef::Builtin(e) => LedSetting::Builtin(e),
        LedRef::Custom(n) => LedSetting::Custom(n),
    })
}

/// A colour: `#RRGGBB`, `0xRRGGBB` or `RRGGBB`.
pub fn rgb(v: &str) -> Result<Rgb, String> {
    let t = v.trim();
    let hex = t.strip_prefix('#').or_else(|| t.strip_prefix("0x")).or_else(|| t.strip_prefix("0X")).unwrap_or(t);
    if hex.len() != 6 {
        return Err(format!("{v:?}: not a colour (#RRGGBB or 0xRRGGBB)"));
    }
    u32::from_str_radix(hex, 16).map(Rgb).map_err(|_| format!("{v:?}: not a colour (#RRGGBB or 0xRRGGBB)"))
}

/// A profile's `rumble_leds`: `off`, `dim`, `colour` (the default teal)
/// or `colour:<rgb>`. (`default` is the caller's.)
pub fn rumble(v: &str) -> Result<RumbleLeds, String> {
    let (head, colour) = match v.split_once(':') {
        Some((h, c)) => (h.trim().to_lowercase(), Some(c)),
        None => (v.trim().to_lowercase(), None),
    };
    match (head.as_str(), colour) {
        ("off", None) => Ok(RumbleLeds::Off),
        ("dim", None) => Ok(RumbleLeds::Dim),
        ("colour" | "color", None) => Ok(RumbleLeds::Colour(DEFAULT_RUMBLE_COLOUR)),
        ("colour" | "color", Some(c)) => rgb(c).map(RumbleLeds::Colour),
        _ => Err(format!("{v:?}: off, dim, colour or colour:#RRGGBB")),
    }
}

/// A key of `model` by the board's input name.
pub fn key(name: &str, board: &Board, model: &Model) -> Result<KeyId, String> {
    let n = name.trim().to_lowercase();
    let names = || model.keys.iter().filter_map(|k| board.input(k.id)).map(|i| i.name).collect::<Vec<_>>().join(" ");
    let input = board.input_by_name(&n).ok_or_else(|| format!("{name:?}: not a key ({})", names()))?;
    model.key(input.id).map(|k| k.id).ok_or_else(|| format!("{name:?}: not a key of {} ({})", model.name, names()))
}

/// A key's name for the output.
pub fn key_name(id: KeyId, board: &Board) -> String {
    board.input(id).map_or_else(|| format!("key {}", id.0), |i| i.name.to_string())
}

// --- the values as text -----------------------------------------------------

pub fn show_rgb(c: Rgb) -> String {
    format!("#{:06X}", c.0)
}

/// An effect: its name and code (`Four Colours (16)`).
pub fn show_effect(e: LedEffect) -> String {
    format!("{} ({})", e.name(), e.code())
}

pub fn show_ref(r: LedRef) -> String {
    match r {
        LedRef::Builtin(e) => show_effect(e),
        LedRef::Custom(n) => format!("custom:{n}"),
    }
}

pub fn show_setting(s: LedSetting) -> String {
    match s {
        LedSetting::FromProfile => "from-profile".into(),
        LedSetting::Builtin(e) => show_effect(e),
        LedSetting::Custom(n) => format!("custom:{n}"),
    }
}

pub fn show_rumble(r: RumbleLeds) -> String {
    match r {
        RumbleLeds::Off => "off".into(),
        RumbleLeds::Dim => "dim".into(),
        RumbleLeds::Colour(c) => format!("colour:{}", show_rgb(c)),
    }
}

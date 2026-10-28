//! The LED values as text, both ways: the effects with their speed, the
//! colours, a profile's `rumble_leds`, colours as RGB, and the keys of a
//! preset's colour map. Round 18: the effect and the colours are two
//! settings.
//!
//! - An effect: its name ([`LedEffect::name`]) with case, spaces, `-`
//!   and `_` ignored (`ripple`), or its code (`4`); a speed after a colon
//!   (`chase:80`, percent; 50 if not given).
//! - Colours: `default-colours` (the idle blue and the white press), a
//!   colour set by name (`four-colours`, `Lavender`) or code (`18`), or
//!   `custom:<slot>` (a preset, 0-based, below 16).
//! - A colour: `#RRGGBB`, `0xRRGGBB` or `RRGGBB`.
//! - A key: the board's input name (`b1`, `left`, `turbo`), case
//!   ignored, as pad-config's errors name keys.

use pad_boards::{Board, KeyId, Model};
use pad_proto::pad_config::{
    BlinkBy, ColourSet, DEFAULT_LED_SPEED, DEFAULT_RUMBLE_COLOUR, EffectChoice, EffectSpeed, LedColours, LedEffect,
    MAX_LED_PRESETS, Rgb, RumbleLeds,
};

/// The name without case, spaces, `-` or `_`.
fn squash(s: &str) -> String {
    s.chars().filter(|c| !matches!(c, ' ' | '-' | '_')).flat_map(char::to_lowercase).collect()
}

/// A name as padctl writes it: `four-colours`.
pub fn cli(name: &str) -> String {
    name.to_lowercase().replace(' ', "-")
}

fn effect_names() -> String {
    LedEffect::ALL.into_iter().map(|e| cli(e.name())).collect::<Vec<_>>().join(", ")
}

fn set_names() -> String {
    ColourSet::ALL.into_iter().map(|s| cli(s.name())).collect::<Vec<_>>().join(", ")
}

/// An effect by name or code, without a speed.
pub fn effect(v: &str) -> Result<LedEffect, String> {
    let s = squash(v);
    if let Ok(code) = s.parse::<u8>() {
        return LedEffect::ALL
            .into_iter()
            .find(|e| e.code() == code)
            .ok_or_else(|| format!("{v:?}: no effect has the code {code}"));
    }
    if ColourSet::ALL.into_iter().any(|c| squash(c.name()) == s) {
        return Err(format!("{v:?}: a colour set, not an effect (set it as the colours)"));
    }
    LedEffect::ALL
        .into_iter()
        .find(|e| squash(e.name()) == s)
        .ok_or_else(|| format!("{v:?}: not an effect ({})", effect_names()))
}

/// An effect with its speed: `NAME` (speed 50) or `NAME:SPEED`. The
/// range of the speed is pad-config's check.
pub fn effect_speed(v: &str) -> Result<EffectSpeed, String> {
    let (name, speed) = match v.split_once(':') {
        Some((n, s)) => (n, s.trim().parse::<u8>().map_err(|_| format!("{v:?}: the speed is a number from 0 to 100"))?),
        None => (v, DEFAULT_LED_SPEED),
    };
    Ok(EffectSpeed { effect: effect(name)?, speed })
}

/// A colour set by name or code.
pub fn colour_set(v: &str) -> Result<ColourSet, String> {
    let s = squash(v);
    if let Ok(code) = s.parse::<u8>() {
        return ColourSet::ALL
            .into_iter()
            .find(|c| c.code() == code)
            .ok_or_else(|| format!("{v:?}: no colour set has the code {code}"));
    }
    ColourSet::ALL
        .into_iter()
        .find(|c| squash(c.name()) == s)
        .ok_or_else(|| format!("{v:?}: not a colour set ({})", set_names()))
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

/// Colours: `default-colours`, a colour set, or `custom:<slot>`.
pub fn colours(v: &str) -> Result<LedColours, String> {
    if let Some(n) = custom(v) {
        return n.map(LedColours::Custom);
    }
    if squash(v) == "defaultcolours" || squash(v) == "defaultcolors" {
        return Ok(LedColours::Default);
    }
    colour_set(v)
        .map(LedColours::Set)
        .map_err(|_| format!("{v:?}: not colours (default-colours, custom:SLOT, or a colour set: {})", set_names()))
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

const RUMBLE_FORMS: &str = "off, dim, colour[:#RRGGBB], blink-off[:BY], blink-dim[:BY], blink-colour[:#RRGGBB][:BY], \
                            blink-set:SET[:BY], fast:EFFECT (BY: both, rate or depth)";

/// What the strength changes in a blink: `both`, `rate` or `depth`.
fn blink_by(v: &str) -> Result<BlinkBy, String> {
    BlinkBy::ALL
        .into_iter()
        .find(|b| b.name().eq_ignore_ascii_case(v.trim()))
        .ok_or_else(|| format!("{v:?}: both, rate or depth"))
}

/// A profile's `rumble_leds` (round 18: the blinks and the fast effect):
/// `off`, `dim`, `colour[:#RRGGBB]` (the default teal alone),
/// `blink-off[:BY]`, `blink-dim[:BY]`, `blink-colour[:#RRGGBB][:BY]`,
/// `blink-set:SET[:BY]`, `fast:EFFECT`. BY is what the strength changes
/// (`both` if not given). (`default` is the caller's: blink off.)
pub fn rumble(v: &str) -> Result<RumbleLeds, String> {
    let parts: Vec<&str> = v.split(':').map(str::trim).collect();
    let head = squash(parts[0]);
    let bad = || format!("{v:?}: {RUMBLE_FORMS}");
    // The optional BY at the end, after `n` other parts.
    let by_at = |n: usize| match parts.len() {
        l if l == n => Ok(BlinkBy::Both),
        l if l == n + 1 => blink_by(parts[n]),
        _ => Err(bad()),
    };
    match head.as_str() {
        "off" if parts.len() == 1 => Ok(RumbleLeds::Off),
        "dim" if parts.len() == 1 => Ok(RumbleLeds::Dim),
        "colour" | "color" => match parts.len() {
            1 => Ok(RumbleLeds::Colour(DEFAULT_RUMBLE_COLOUR)),
            2 => rgb(parts[1]).map(RumbleLeds::Colour),
            _ => Err(bad()),
        },
        "blinkoff" => by_at(1).map(RumbleLeds::BlinkOff),
        "blinkdim" => by_at(1).map(RumbleLeds::BlinkDim),
        "blinkcolour" | "blinkcolor" => {
            // A colour, a BY, both or neither.
            match parts.get(1).map(|p| rgb(p)) {
                Some(Ok(c)) => Ok(RumbleLeds::BlinkColour(by_at(2)?, c)),
                Some(Err(_)) if parts.len() == 2 => Ok(RumbleLeds::BlinkColour(by_at(1)?, DEFAULT_RUMBLE_COLOUR)),
                Some(Err(e)) => Err(e),
                None => Ok(RumbleLeds::BlinkColour(BlinkBy::Both, DEFAULT_RUMBLE_COLOUR)),
            }
        }
        "blinkset" => {
            let set = colour_set(parts.get(1).ok_or_else(bad)?)?;
            Ok(RumbleLeds::BlinkSet(by_at(2)?, set))
        }
        "fast" if parts.len() == 2 => effect(parts[1]).map(RumbleLeds::Fast),
        _ => Err(bad()),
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

/// An effect and its speed: `chase:80`, as `set` takes it.
pub fn show_effect(e: EffectSpeed) -> String {
    format!("{}:{}", cli(e.effect.name()), e.speed)
}

/// An effect setting: `chase:80`, or `custom:3 (the preset's old
/// effect)`.
pub fn show_choice(e: EffectChoice) -> String {
    match e {
        EffectChoice::Effect(e) => show_effect(e),
        EffectChoice::OfPreset(n) => format!("custom:{n} (the preset's old effect)"),
    }
}

/// Colours: `default-colours`, `lavender`, `custom:3`, as `set` takes
/// them.
pub fn show_colours(c: LedColours) -> String {
    match c {
        LedColours::Default => "default-colours".into(),
        LedColours::Set(s) => cli(s.name()),
        LedColours::Custom(n) => format!("custom:{n}"),
    }
}

/// `rumble_leds` as `set` takes it.
pub fn show_rumble(r: RumbleLeds) -> String {
    let by = |b: BlinkBy| match b {
        BlinkBy::Both => String::new(),
        BlinkBy::Rate | BlinkBy::Depth => format!(":{}", b.name().to_lowercase()),
    };
    match r {
        RumbleLeds::Off => "off".into(),
        RumbleLeds::Dim => "dim".into(),
        RumbleLeds::Colour(c) => format!("colour:{}", show_rgb(c)),
        RumbleLeds::BlinkOff(b) => format!("blink-off{}", by(b)),
        RumbleLeds::BlinkDim(b) => format!("blink-dim{}", by(b)),
        RumbleLeds::BlinkColour(b, c) => format!("blink-colour:{}{}", show_rgb(c), by(b)),
        RumbleLeds::BlinkSet(b, s) => format!("blink-set:{}{}", cli(s.name()), by(b)),
        RumbleLeds::Fast(e) => format!("fast:{}", cli(e.name())),
    }
}

/// An edit of an effect field. A record from the pad has an old LED
/// field (from before round 18) only for a preset's old effect: the
/// edit drops it, and its colours go to the new colours field when that
/// is not set (`old_colours`: the old value's colours).
pub fn edit_effect<T: Copy>(
    old: &mut Option<T>,
    colours: &mut Option<LedColours>,
    old_colours: impl Fn(T) -> Option<LedColours>,
) {
    if let Some(o) = old.take()
        && colours.is_none()
    {
        *colours = old_colours(o);
    }
}

/// A colours field can be cleared only when no old LED field gives the
/// colours too: else the old field's colours stay.
pub fn clear_colours<T>(old: &Option<T>, effect_field: &str) -> Result<(), String> {
    if old.is_some() {
        return Err(format!(
            "the effect is a preset's old effect (from before round 18), which keeps its colours: set {effect_field} \
             first"
        ));
    }
    Ok(())
}

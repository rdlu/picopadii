//! A profile's key colours (field 17, owner 2026-10-29) as text, for
//! `padctl get profile` and `padctl set profile … key_colours=…`.
//!
//! The form: entries split by `;`. An entry is `NAME:REST` or
//! `NAME:REST,PRESSED`. `NAME` is `default` (every key that is not
//! listed) or a key name of `padii_boards::KEY_NAMES` (`b1`, `l3b`, …). A
//! part is a colour and an optional brightness step after `/`:
//!
//! - the colour: `#RRGGBB` (or `0xRRGGBB`), `off` (`#000000`: the key is
//!   dark), or `-` (or nothing): not set, it falls back;
//! - the step: `-3` to `3`, steps of the brightness ladder from the
//!   global brightness.
//!
//! ```text
//! key_colours=default:#203040/0,#FFFFFF/-1;b1:#FF2020,-/-2;b2:off
//! ```
//!
//! The default entry is `#203040` at the global brightness, white one
//! step darker when pressed; B1 is red, two steps darker when pressed
//! (white from the default entry); B2 is dark at rest.

use padii_boards::{KEY_NAMES, KeyId};
use padii_proto::padii_config::leds::keys::{MAX_STEP, OFF};
use padii_proto::padii_config::{KeyColours, KeyLed, KeyMap, MAX_KEY_COLOURS, Rgb};

/// The field 17 value of `text`.
pub fn parse(text: &str) -> Result<KeyColours, String> {
    let mut out = KeyColours::default();
    let mut keys: KeyMap<KeyLed, MAX_KEY_COLOURS> = KeyMap::new();
    for entry in text.split(';').map(str::trim).filter(|e| !e.is_empty()) {
        let (name, parts) = entry.split_once(':').ok_or_else(|| format!("{entry:?}: not NAME:REST[,PRESSED]"))?;
        let (rest, pressed) = match parts.split_once(',') {
            Some((r, p)) => (r, p),
            None => (parts, ""),
        };
        let (rest, rest_step) = part(rest)?;
        let (pressed, pressed_step) = part(pressed)?;
        let led = KeyLed::new(rest, rest_step, pressed, pressed_step);
        match name.trim() {
            "default" => {
                if out.default.is_some() {
                    return Err("`default` is there twice".into());
                }
                out.default = Some(led);
            }
            n => {
                let id = key_id(n)?;
                if keys.get(id).is_some() {
                    return Err(format!("{n:?} is there twice"));
                }
                keys.set(id, led).map_err(|_| format!("more than {MAX_KEY_COLOURS} keys"))?;
            }
        }
    }
    out.keys = (!keys.is_empty()).then_some(keys);
    Ok(out)
}

/// The text of a field 17 value, as `parse` takes it.
pub fn show(k: &KeyColours) -> String {
    let mut entries = Vec::new();
    if let Some(d) = k.default {
        entries.push(format!("default:{}", entry(d)));
    }
    for (id, led) in k.keys.iter().flat_map(KeyMap::iter) {
        entries.push(format!("{}:{}", key_name(id), entry(*led)));
    }
    entries.join(";")
}

fn entry(led: KeyLed) -> String {
    let rest = show_part(led.rest(), led.rest_brightness());
    if led.pressed().is_none() && led.pressed_brightness().is_none() {
        return rest;
    }
    format!("{rest},{}", show_part(led.pressed(), led.pressed_brightness()))
}

fn show_part(c: Option<Rgb>, step: Option<i8>) -> String {
    let colour = match c {
        None => "-".to_string(),
        Some(OFF) => "off".to_string(),
        Some(c) => crate::leds::show_rgb(c),
    };
    match step {
        Some(s) => format!("{colour}/{s}"),
        None => colour,
    }
}

/// A part: `[COLOUR][/STEP]`.
fn part(text: &str) -> Result<(Option<Rgb>, Option<i8>), String> {
    let (colour, step) = match text.split_once('/') {
        Some((c, s)) => (c.trim(), Some(s.trim())),
        None => (text.trim(), None),
    };
    let colour = match colour {
        "" | "-" => None,
        "off" => Some(OFF),
        c => Some(crate::leds::rgb(c)?),
    };
    let step = match step {
        None => None,
        Some(s) => {
            let n: i8 = s.trim_start_matches('+').parse().map_err(|_| format!("{s:?}: not a step (-3 to 3)"))?;
            if !(-MAX_STEP..=MAX_STEP).contains(&n) {
                return Err(format!("{n}: a brightness step is -{MAX_STEP} to {MAX_STEP}"));
            }
            Some(n)
        }
    };
    Ok((colour, step))
}

/// A key's ID by its name in `KEY_NAMES`.
pub fn key_id(name: &str) -> Result<KeyId, String> {
    let at = KEY_NAMES
        .iter()
        .position(|n| *n == name)
        .ok_or_else(|| format!("{name:?}: not a key name ({}) or `default`", KEY_NAMES.join(" ")))?;
    u8::try_from(at).map(KeyId).map_err(|_| format!("{name:?}: a key ID over 255"))
}

pub fn key_name(id: KeyId) -> String {
    KEY_NAMES.get(usize::from(id.0)).map_or_else(|| id.0.to_string(), |n| (*n).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn led(rest: Option<u32>, rest_b: Option<i8>, pressed: Option<u32>, pressed_b: Option<i8>) -> KeyLed {
        KeyLed::new(rest.map(Rgb), rest_b, pressed.map(Rgb), pressed_b)
    }

    #[test]
    fn the_example() {
        let k = parse("default:#203040/0,#FFFFFF/-1;b1:#FF2020,-/-2;b2:off").unwrap();
        assert_eq!(k.default, Some(led(Some(0x203040), Some(0), Some(0xFFFFFF), Some(-1))));
        let keys = k.keys.as_ref().unwrap();
        // b1 and b2 are key IDs 4 and 5.
        assert_eq!(keys.get(KeyId(4)), Some(&led(Some(0xFF2020), None, None, Some(-2))));
        assert_eq!(keys.get(KeyId(5)), Some(&led(Some(0), None, None, None)));
        assert_eq!(show(&k), "default:#203040/0,#FFFFFF/-1;b1:#FF2020,-/-2;b2:off");
    }

    #[test]
    fn parts() {
        let k = parse("l3b:/1,off/+3").unwrap();
        assert_eq!(k.keys.unwrap().get(KeyId(18)), Some(&led(None, Some(1), Some(0), Some(3))));
        assert_eq!(show(&parse("up:-/1").unwrap()), "up:-/1");
        assert_eq!(show(&parse("up:-,off").unwrap()), "up:-,off");
        assert_eq!(show(&parse("").unwrap()), "");
    }

    /// The Silksong example (`game-screen/silksong-key-colours.txt`)
    /// parses, and prints back the same.
    #[test]
    fn the_silksong_example() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/game-screen/silksong-key-colours.txt");
        let text = std::fs::read_to_string(path).unwrap();
        let k = parse(&text).unwrap();
        // up and b3 are key IDs 3 and 8: Jump and Attack.
        let keys = k.keys.as_ref().unwrap();
        assert_eq!(keys.get(KeyId(3)), Some(&led(Some(0x9CE6FF), None, None, None)));
        assert_eq!(keys.get(KeyId(8)), Some(&led(Some(0xD01828), None, None, None)));
        assert_eq!(k.default, Some(led(Some(0x04141E), None, Some(0xFFFFFF), Some(1))));
        assert_eq!(show(&parse(&show(&k)).unwrap()), show(&k));
    }

    #[test]
    fn refused() {
        assert!(parse("b1:#FF2020/4").unwrap_err().contains("-3 to 3"));
        assert!(parse("b1:#FF2020/-4").is_err());
        assert!(parse("south:#FF2020").unwrap_err().contains("not a key name"));
        assert!(parse("b1:#FF20").is_err());
        assert!(parse("b1:#FF2020;b1:off").unwrap_err().contains("twice"));
        assert!(parse("default:off;default:off").is_err());
        assert!(parse("b1").is_err());
    }
}

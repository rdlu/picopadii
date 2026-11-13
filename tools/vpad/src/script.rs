//! The input source: what the virtual pad holds, and when.
//!
//! A state is a `+` list of names: `south+dpad-up`. `none` (or an empty
//! state) releases all. The names:
//!
//! - The USB buttons (`south`, `dpad-up`, the aliases `a`, `lb`, `l3`):
//!   they go to the report as they are, past the firmware's input pass.
//! - The pad's own keys: `key-` and the model's key name (`key-b1`,
//!   `key-s2`, `key-l3`, `key-turbo`; the S16's model file in padii-boards),
//!   and `key-fn` for the model's Fn key (the S16's `turbo`). The key's pin
//!   is held. The firmware's input pass takes the pins (the debounce, the
//!   Fn key and its layers, the pin map, SOCD), and core 1's part runs the
//!   layers' keys on the config, as on the pad ([`crate::pad`]). The
//!   prefix keeps them apart from the USB names: `l3` is the USB button,
//!   `key-l3` the pad's L3 key.
//! - `gpioN` (N from 0 to 47) holds a pin by number: for the learn
//!   identity, which sends the pins and no frame; on the other identities
//!   it is the key on that GPIO, as `key-…` is.
//!
//! A script is a `,` list of steps `state@time`:
//! hold the state for that time, then go to the next step. After the last
//! step all is released. `south@100ms,none@50ms,dpad-up@200ms` presses
//! south for 100 ms, releases for 50 ms, then holds up for 200 ms.
//!
//! The stdin protocol takes one state per line and holds it until the
//! next line. `quit` (or end of input) stops the pad.

use pad_rp_host_tests::board::{BOARD, MODEL};
use padii_core::{Buttons, Dpad, Frame, PinSample};
use std::time::Duration;

/// What the pad holds: buttons and D-pad directions, all digital, and
/// pins (for the learn identity).
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Held {
    pub buttons: Buttons,
    pub dpad: Dpad,
    pub pins: u64,
}

impl Held {
    pub fn frame(&self) -> Frame {
        Frame { buttons: self.buttons, dpad: self.dpad, ..Frame::default() }
    }

    pub fn pins(&self) -> PinSample {
        PinSample(self.pins)
    }
}

/// The pins `gpioN` can name: the learn identity's 48.
const PINS: u32 = padii_identity::learn::PINS as u32;

/// The prefix of the pad's own keys: `key-b1`.
pub const KEY_PREFIX: &str = "key-";

/// The pin of the pad's key `name` (the model's key name, or `fn` for the
/// model's Fn key), lower case.
fn key_pin(name: &str) -> Option<u64> {
    let key = match name {
        "fn" => MODEL.key(MODEL.fn_key?),
        _ => MODEL.key(BOARD.input_by_name(name)?.id),
    }?;
    Some(1 << key.gpio)
}

/// One step of a script.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Step {
    pub held: Held,
    pub hold: Duration,
}

/// The names, in the neutral Linux gamepad names first (design §8.4),
/// then Xbox and arcade aliases. Xbox X and Y are at the West and North
/// positions.
const NAMES: &[(&str, Buttons)] = &[
    ("south", Buttons::SOUTH),
    ("east", Buttons::EAST),
    ("west", Buttons::WEST),
    ("north", Buttons::NORTH),
    ("tl", Buttons::TL),
    ("tr", Buttons::TR),
    ("tl2", Buttons::TL2),
    ("tr2", Buttons::TR2),
    ("select", Buttons::SELECT),
    ("start", Buttons::START),
    ("thumbl", Buttons::THUMBL),
    ("thumbr", Buttons::THUMBR),
    ("mode", Buttons::MODE),
    ("misc1", Buttons::MISC1),
    ("a", Buttons::SOUTH),
    ("b", Buttons::EAST),
    ("x", Buttons::WEST),
    ("y", Buttons::NORTH),
    ("lb", Buttons::TL),
    ("rb", Buttons::TR),
    ("lt", Buttons::TL2),
    ("rt", Buttons::TR2),
    ("back", Buttons::SELECT),
    ("l3", Buttons::THUMBL),
    ("r3", Buttons::THUMBR),
    ("guide", Buttons::MODE),
];

const DIRECTIONS: &[(&str, Dpad)] =
    &[("dpad-up", Dpad::UP), ("dpad-down", Dpad::DOWN), ("dpad-left", Dpad::LEFT), ("dpad-right", Dpad::RIGHT)];

/// Parses a state: `south+dpad-up`, `none` or empty.
pub fn parse_held(s: &str) -> Result<Held, String> {
    let mut held = Held::default();
    let s = s.trim();
    if s.is_empty() || s == "none" {
        return Ok(held);
    }
    for name in s.split('+').map(str::trim) {
        let lower = name.to_ascii_lowercase();
        if let Some((_, b)) = NAMES.iter().find(|(n, _)| *n == lower) {
            held.buttons |= *b;
        } else if let Some((_, d)) = DIRECTIONS.iter().find(|(n, _)| *n == lower) {
            held.dpad |= *d;
        } else if let Some(key) = lower.strip_prefix(KEY_PREFIX) {
            held.pins |=
                key_pin(key).ok_or_else(|| format!("no pad key `{name}` (the S16's keys: {})", key_names()))?;
        } else if let Some(pin) = lower.strip_prefix("gpio").and_then(|n| n.parse::<u32>().ok()).filter(|n| *n < PINS) {
            held.pins |= 1 << pin;
        } else {
            return Err(format!("unknown input `{name}`"));
        }
    }
    Ok(held)
}

/// The names of the pad's keys, for a message: `key-fn`, then the model's.
pub fn key_names() -> String {
    let mut v = vec![format!("{KEY_PREFIX}fn")];
    v.extend(MODEL.keys.iter().filter_map(|k| BOARD.input(k.id)).map(|i| format!("{KEY_PREFIX}{}", i.name)));
    v.join(" ")
}

/// Parses a time: `100ms`, `2s` or a bare number of milliseconds.
pub fn parse_duration(s: &str) -> Result<Duration, String> {
    let s = s.trim();
    let (number, scale) = if let Some(n) = s.strip_suffix("ms") {
        (n, 1)
    } else if let Some(n) = s.strip_suffix('s') {
        (n, 1000)
    } else {
        (s, 1)
    };
    let n: u64 = number.trim().parse().map_err(|_| format!("bad time `{s}`"))?;
    Ok(Duration::from_millis(n * scale))
}

/// Parses a script: `south@100ms,none@50ms,dpad-up@200ms`.
pub fn parse_script(s: &str) -> Result<Vec<Step>, String> {
    s.split(',')
        .map(str::trim)
        .filter(|step| !step.is_empty())
        .map(|step| {
            let (state, time) = step.split_once('@').ok_or_else(|| format!("step `{step}` has no `@time`"))?;
            Ok(Step { held: parse_held(state)?, hold: parse_duration(time)? })
        })
        .collect()
}

/// One line of the stdin protocol.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Line {
    Hold(Held),
    Quit,
    /// A comment line (`#`): no change.
    Nothing,
}

pub fn parse_line(s: &str) -> Result<Line, String> {
    let s = s.trim();
    if s.starts_with('#') {
        Ok(Line::Nothing)
    } else if s == "quit" {
        Ok(Line::Quit)
    } else {
        parse_held(s).map(Line::Hold)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn states() {
        assert_eq!(parse_held("none").unwrap(), Held::default());
        assert_eq!(parse_held("  ").unwrap(), Held::default());
        let h = parse_held("south + dpad-up+TR2").unwrap();
        assert_eq!(h.buttons, Buttons::SOUTH | Buttons::TR2);
        assert_eq!(h.dpad, Dpad::UP);
        assert_eq!(parse_held("x").unwrap().buttons, Buttons::WEST);
        assert_eq!(parse_held("y").unwrap().buttons, Buttons::NORTH);
        assert!(parse_held("south+nope").unwrap_err().contains("nope"));
        let h = parse_held("gpio0+gpio47+south").unwrap();
        assert_eq!((h.pins, h.buttons), (1 | 1 << 47, Buttons::SOUTH));
        assert!(parse_held("gpio48").is_err());
        assert!(parse_held("gpio").is_err());
    }

    /// The pad's keys by the model's names, `key-fn` for the Fn key; the
    /// USB names keep their meaning (`l3` is the thumb button).
    #[test]
    fn pad_keys() {
        let gpio = |name: &str| 1u64 << BOARD.input_by_name(name).unwrap().gpio;
        let h = parse_held("key-fn+key-s2").unwrap();
        assert_eq!(h.pins, gpio("turbo") | gpio("s2"));
        assert_eq!((h.buttons, h.dpad), (Buttons::NONE, Dpad::NONE));
        assert_eq!(parse_held("KEY-Turbo").unwrap().pins, gpio("turbo"));
        // The S16's B1 is GPIO 6 (board.toml): the same pin as `gpio6`.
        assert_eq!(parse_held("key-b1").unwrap().pins, 1 << 6);
        assert_eq!(parse_held("key-b1").unwrap(), parse_held("gpio6").unwrap());
        let h = parse_held("l3+key-l3+key-left+dpad-left").unwrap();
        assert_eq!(h.buttons, Buttons::THUMBL);
        assert_eq!(h.dpad, Dpad::LEFT);
        assert_eq!(h.pins, gpio("l3") | gpio("left"));
        // Every key of the model has its name.
        for k in MODEL.keys {
            let name = BOARD.input(k.id).unwrap().name;
            assert_eq!(parse_held(&format!("key-{name}")).unwrap().pins, 1 << k.gpio, "{name}");
        }
        let e = parse_held("key-b9").unwrap_err();
        assert!(e.contains("key-b9") && e.contains("key-fn") && e.contains("key-l3b"), "{e}");
        assert!(parse_held("key-").is_err());
        let s = parse_script("key-fn+key-s2@100ms,none@50ms,key-left@100ms").unwrap();
        assert_eq!(s[2], Step { held: parse_held("key-left").unwrap(), hold: Duration::from_millis(100) });
    }

    #[test]
    fn durations() {
        assert_eq!(parse_duration("100ms").unwrap(), Duration::from_millis(100));
        assert_eq!(parse_duration("2s").unwrap(), Duration::from_secs(2));
        assert_eq!(parse_duration("15").unwrap(), Duration::from_millis(15));
        assert!(parse_duration("fast").is_err());
        assert!(parse_duration("-1ms").is_err());
    }

    #[test]
    fn scripts() {
        let s = parse_script("south@100ms, none@50ms,dpad-up+dpad-left@1s,").unwrap();
        assert_eq!(s.len(), 3);
        assert_eq!(s[0], Step { held: parse_held("south").unwrap(), hold: Duration::from_millis(100) });
        assert_eq!(s[1].held, Held::default());
        assert_eq!(s[2].held.dpad.0, Dpad::UP.0 | Dpad::LEFT.0);
        assert_eq!(s[2].hold, Duration::from_secs(1));
        assert!(parse_script("south").is_err());
        assert!(parse_script("south@later").is_err());
        assert_eq!(parse_script("").unwrap(), []);
    }

    #[test]
    fn lines() {
        assert_eq!(parse_line("quit").unwrap(), Line::Quit);
        assert_eq!(parse_line("# a comment").unwrap(), Line::Nothing);
        assert_eq!(parse_line("").unwrap(), Line::Hold(Held::default()));
        assert_eq!(parse_line("start").unwrap(), Line::Hold(parse_held("start").unwrap()));
    }

    #[test]
    fn frame_is_digital_only() {
        let f = parse_held("tl2+mode").unwrap().frame();
        assert_eq!(f.buttons, Buttons::TL2 | Buttons::MODE);
        assert_eq!((f.left_trigger, f.right_trigger), (0, 0));
        assert_eq!(f.left, Frame::default().left);
    }
}

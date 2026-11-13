//! Boards and models (design §6.7): the hardware data, as Rust consts.
//!
//! The data lives in TOML files under `boards/<board>/`: `board.toml` for
//! the PCB (the GPIO of each input, the LED chain, the screen bus, the
//! BOOTSEL keys) and `models/<model>.toml` for each case (which keys
//! exist, where, their size, their printed labels and their LEDs).
//! `build.rs` checks the files and turns them into the consts below; a
//! broken file fails the build. No allocation, no hardware types.
//!
//! Each board is a module named after its directory (`haute42_cosmox`)
//! with a `BOARD` const and one const per model (`S16`, `S13`).

#![no_std]
#![warn(clippy::unwrap_used)]
#![cfg_attr(not(test), warn(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_possible_wrap))]

// `format!` and `vec!` for the spec module.
#[cfg(feature = "spec")]
#[macro_use]
extern crate std;

/// The file format and its checks: the code that `build.rs` runs, for
/// host tools that read or write board and model files (feature `spec`,
/// std only).
#[cfg(feature = "spec")]
#[path = "../build/spec.rs"]
pub mod spec;

/// The directory of the board files in this source tree:
/// `boards/<board>/board.toml` and `boards/<board>/models/<model>.toml`
/// (feature `spec`).
#[cfg(feature = "spec")]
pub const BOARDS_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/boards");

/// How far a piece of data is checked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    /// Measured on a real pad with the learn wizard.
    Measured,
    /// Checked on a real pad in a hardware round.
    Verified,
    /// From photos, product pages or GP2040-CE data; not checked.
    Unverified,
}

impl Status {
    /// The weaker of two statuses.
    pub const fn weakest(self, other: Status) -> Status {
        if other as u8 > self as u8 { other } else { self }
    }
}

/// The key names of every board, in key ID order: the input with the
/// name `KEY_NAMES[n]` has the key ID `n` on each board (owner,
/// 2026-10-29). So one profile works on every model, and a key keeps its
/// name and its ID across boards. A board leaves out the keys it does not
/// have. A new kind of key gets a new name at the end of this list; an
/// old name never gets a new meaning, and no name is removed.
///
/// A name is the key's GP2040-CE default action, with a letter or a
/// digit for the second or third key of that action: `l3b` and `r3b`
/// are the second L3 and R3, `up2` and `up3` the second and third Up
/// (the C-AT has three Up keys; 2026-10-30).
pub const KEY_NAMES: &[&str] = &[
    "left", "down", "right", "up", "b1", "b2", "r2", "l2", "b3", "b4", "r1", "l1", "s1", "s2", "l3", "r3", "a1", "a2",
    "l3b", "up2", "turbo", "r3b", "up3",
];

/// A key ID: the index of the key's name in [`KEY_NAMES`], the same on
/// every board and the same switch input in every model. On the wire and
/// in the gamepadii library, keys are named by this, not by GPIO.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct KeyId(pub u8);

/// One key input of the board.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Input {
    pub id: KeyId,
    pub name: &'static str,
    pub gpio: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorOrder {
    Grb,
    Rgb,
}

/// The WS2812 chain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Leds {
    pub pin: u8,
    pub count: u8,
    pub order: ColorOrder,
}

/// The OLED bus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Screen {
    /// The I2C block: 0 or 1.
    pub i2c: u8,
    pub sda: u8,
    pub scl: u8,
    /// The addresses to try, in order.
    pub addresses: &'static [u8],
}

/// The BOOTSEL key combos. All their keys are common keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bootsel {
    /// Held at plug-in.
    pub at_boot: &'static [KeyId],
    /// Held for `hold_ms` while running.
    pub hotkey: &'static [KeyId],
    pub hold_ms: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoardStatus {
    pub inputs: Status,
    pub leds: Status,
    pub screen: Status,
    pub bootsel: Status,
    pub reserved: Status,
    /// `None` when the board has no analog stick.
    pub sticks: Option<Status>,
}

/// The stick that an analog stick gives to the host.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StickSide {
    Left,
    Right,
}

/// One axis of an analog stick: an ADC pin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StickAxis {
    pub gpio: u8,
    /// The ADC channel of the GPIO (GPIO 26 is channel 0 on the RP2040).
    pub channel: u8,
    /// True when the ADC value goes down as the stick moves right (x)
    /// or down (y).
    pub invert: bool,
}

/// An analog stick on ADC pins (design §6.7). `padii_core::analog` turns
/// its ADC values into a stick of the frame (design §6.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stick {
    pub side: StickSide,
    pub x: StickAxis,
    pub y: StickAxis,
}

/// A PCB: the electrical facts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Board {
    pub id: &'static str,
    pub name: &'static str,
    pub chip: &'static str,
    pub flash_bytes: u32,
    pub status: BoardStatus,
    /// In key ID order.
    pub inputs: &'static [Input],
    /// The analog sticks, in file order. Empty on most boards.
    pub sticks: &'static [Stick],
    /// GPIOs that no input may take.
    pub reserved: &'static [u8],
    pub leds: Leds,
    pub screen: Screen,
    pub bootsel: Bootsel,
    /// The keys that every model of this board has.
    pub common_keys: &'static [KeyId],
    pub models: &'static [&'static Model],
    pub default_model: &'static Model,
}

impl Board {
    pub const fn input(&self, id: KeyId) -> Option<&Input> {
        let mut i = 0;
        while i < self.inputs.len() {
            if self.inputs[i].id.0 == id.0 {
                return Some(&self.inputs[i]);
            }
            i += 1;
        }
        None
    }

    pub fn input_by_name(&self, name: &str) -> Option<&Input> {
        self.inputs.iter().find(|i| i.name == name)
    }

    pub const fn input_by_gpio(&self, gpio: u8) -> Option<&Input> {
        let mut i = 0;
        while i < self.inputs.len() {
            if self.inputs[i].gpio == gpio {
                return Some(&self.inputs[i]);
            }
            i += 1;
        }
        None
    }

    /// The GPIO mask of some keys, as a pin sample sees them. Unknown
    /// keys are left out.
    pub const fn mask(&self, keys: &[KeyId]) -> u64 {
        let mut mask = 0;
        let mut i = 0;
        while i < keys.len() {
            if let Some(input) = self.input(keys[i]) {
                mask |= 1 << input.gpio;
            }
            i += 1;
        }
        mask
    }

    /// The GPIO mask of every input.
    pub const fn input_mask(&self) -> u64 {
        let mut mask = 0;
        let mut i = 0;
        while i < self.inputs.len() {
            mask |= 1 << self.inputs[i].gpio;
            i += 1;
        }
        mask
    }

    pub const fn bootsel_at_boot_mask(&self) -> u64 {
        self.mask(self.bootsel.at_boot)
    }

    pub const fn bootsel_hotkey_mask(&self) -> u64 {
        self.mask(self.bootsel.hotkey)
    }

    pub fn model(&self, id: &str) -> Option<&'static Model> {
        self.models.iter().copied().find(|m| m.id == id)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    Large,
    Small,
    /// Bigger than large: the S16's thumb Up key.
    Jumbo,
}

/// The outline of a key on its face. The size stays the diameter; for a
/// pill it is the width.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Round,
    /// Two half circles joined by straight sides (a capsule).
    Pill {
        /// From end to end along the long axis, in tenths of a mm. More
        /// than the diameter.
        length: u16,
        /// The long axis, in degrees from the x axis (0 to 179),
        /// clockwise as seen from above (y goes down).
        angle: u16,
    },
}

/// The face of the case a key is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    Top,
    Front,
    Side,
}

/// A family of button names: the labels on a plate, and the names that
/// a mode gives its actions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    Xbox,
    /// PlayStation, with the PS4 names (Share, Options).
    Ps,
    Switch,
    /// The DualShock 3: the PlayStation names, but Select and Start for
    /// S1 and S2. A model has no labels of its own for it: it uses the
    /// `ps` labels.
    Ps3,
}

/// The labels printed on the plate, per platform. `None`: no print; the
/// screen and gamepadii show the current action instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Labels {
    pub xbox: Option<&'static str>,
    pub ps: Option<&'static str>,
    pub switch: Option<&'static str>,
}

impl Labels {
    /// The label for `platform`. [`Platform::Ps3`] reads the `ps`
    /// labels: a plate prints the PlayStation shapes, the same on both.
    pub const fn get(&self, platform: Platform) -> Option<&'static str> {
        match platform {
            Platform::Xbox => self.xbox,
            Platform::Ps | Platform::Ps3 => self.ps,
            Platform::Switch => self.switch,
        }
    }
}

/// One key of a model. Positions are the key centre in tenths of a mm
/// on its face; origin top left, x to the right, y down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    pub id: KeyId,
    /// The board's GPIO for this key, copied here for convenience.
    pub gpio: u8,
    pub face: Face,
    pub x: u16,
    pub y: u16,
    pub size: Size,
    pub shape: Shape,
    /// The LED indexes under the key.
    pub leds: &'static [u8],
    pub labels: Labels,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModelStatus {
    pub keys: Status,
    pub leds: Status,
    pub positions: Status,
    pub labels: Status,
}

impl ModelStatus {
    /// The weakest status of the file: what design §6.7 calls `source`.
    pub const fn overall(&self) -> Status {
        self.keys.weakest(self.leds).weakest(self.positions).weakest(self.labels)
    }
}

/// A case: which keys exist, and where.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Model {
    pub id: &'static str,
    pub name: &'static str,
    pub status: ModelStatus,
    /// The top face, in tenths of a mm.
    pub plate_width: u16,
    pub plate_height: u16,
    /// Key diameters, in tenths of a mm.
    pub large: u16,
    pub small: u16,
    /// `None` when no key is jumbo.
    pub jumbo: Option<u16>,
    /// The Fn key (configuration §7.4): a key of this model. `None`: the
    /// menu opens with the fallback combo.
    pub fn_key: Option<KeyId>,
    /// In file order.
    pub keys: &'static [Key],
}

impl Model {
    pub const fn key(&self, id: KeyId) -> Option<&Key> {
        let mut i = 0;
        while i < self.keys.len() {
            if self.keys[i].id.0 == id.0 {
                return Some(&self.keys[i]);
            }
            i += 1;
        }
        None
    }

    pub const fn key_by_gpio(&self, gpio: u8) -> Option<&Key> {
        let mut i = 0;
        while i < self.keys.len() {
            if self.keys[i].gpio == gpio {
                return Some(&self.keys[i]);
            }
            i += 1;
        }
        None
    }

    /// The GPIO mask of the keys this model has.
    pub const fn mask(&self) -> u64 {
        let mut mask = 0;
        let mut i = 0;
        while i < self.keys.len() {
            mask |= 1 << self.keys[i].gpio;
            i += 1;
        }
        mask
    }

    /// The key above LED `index` of the chain, if any.
    pub const fn led_key(&self, index: u8) -> Option<&Key> {
        let mut i = 0;
        while i < self.keys.len() {
            let leds = self.keys[i].leds;
            let mut j = 0;
            while j < leds.len() {
                if leds[j] == index {
                    return Some(&self.keys[i]);
                }
                j += 1;
            }
            i += 1;
        }
        None
    }

    /// The GPIO of the key above LED `index`, if any.
    pub const fn led_gpio(&self, index: u8) -> Option<u8> {
        match self.led_key(index) {
            Some(key) => Some(key.gpio),
            None => None,
        }
    }

    /// The diameter of a key size, in tenths of a mm.
    pub const fn diameter(&self, size: Size) -> u16 {
        match size {
            Size::Large => self.large,
            Size::Small => self.small,
            // The build checks that a model with a jumbo key has the size.
            Size::Jumbo => match self.jumbo {
                Some(d) => d,
                None => self.large,
            },
        }
    }
}

include!(concat!(env!("OUT_DIR"), "/boards.rs"));

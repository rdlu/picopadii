//! The Fn key's layers (configuration §7.4): what each key does while
//! one is open, and the labels the OLED shows on the keys (the
//! which-key view).
//!
//! Core 0's [`padii_core::SystemKeys`] opens a layer, sends the neutral
//! report and reports each key pressed; core 1's config service runs
//! [`Layer::press`] on the RAM config and carries out the [`Outcome`]
//! (a save, a profile switch, a restart in another mode, the close).
//! This struct is all of them: the entry point picks the first page
//! ([`Open`], owner 2026-10-26):
//!
//! | Entry | Opens |
//! |---|---|
//! | Fn held alone ([`padii_config::DEFAULT_FN_HOLD_MS`]), Fn + Home, the fallback combo | the menu ([`crate::menu`]) |
//! | Fn + Start | the **quick settings** layer: LEDs, SOCD, D-pad, the input mode, the theme |
//! | Fn + Select (S1) | the **variant layer** (2026-11-11, configuration §7.1.2; it replaced the user layer): the favourite and recent variants, the Variant page |
//! | Fn + Capture (A2) | the **profiles** layer: P1–P16, one slot per key ([`PROFILE_KEYS`]), and the Profiles page |
//!
//! Pages:
//!
//! - **Keys** of a layer ([`Which`]): the fixed keys (owner, 2026-10-26):
//!   Start (S2) opens the menu, Home (A1) exits, Back (S1) goes back a
//!   level (to the menu when the layer came from it; else it exits),
//!   Capture (A2) saves. In the quick settings layer the other keys are
//!   the quick functions of the global settings; in the profiles layer
//!   the keys of [`PROFILE_KEYS`] are the slots P1–P16 (round 9; the
//!   quick table's favourites are ignored since); in the variant layer
//!   the keys of [`FAVOURITE_KEYS`] pick the profile's favourite
//!   variants, the keys of [`RECENT_KEYS`] the two recent ones. In the
//!   profiles and the variant layer, [`LIST_KEY`] opens the menu's page
//!   of the same items (the Profiles page, the Variant page;
//!   2026-11-11), and Back on that page goes back to the layer. The *adjust* keys
//!   (brightness, colour, the SOCD, D-pad, LED effect and theme cycles,
//!   the LEDs on/off) keep the layer open, the banner showing the new
//!   value; the *go* keys (a profile, a mode in the picker, save) close
//!   it, unless the global "keep open" setting is on. The ZEN key (round
//!   15) always closes it: the zen state shows only with the layer
//!   closed.
//! - **Idle**: the layer closes by itself [`IDLE_CLOSE_MS`] after the
//!   last key, from any page ([`Layer::idle`]).
//! - **Picker** (the input mode key): one mode on each boot key's key
//!   (B1 Switch, B2 XInput, B3 HID, R2 keyboard: the keys a player holds
//!   at plug-in for the same modes). A mode other than the running one
//!   restarts the pad in it; the running one becomes the default mode
//!   in RAM. With a pending mode (the active profile's), the input mode
//!   key itself is "apply now".
//! - **Prompt** (a profile switch that would drop unsaved changes): A2
//!   saves and switches, the same switch again (the slot's key, or the
//!   menu's confirm key) discards and switches, any other key cancels.
//! - **Menu** (Start in a layer, or an entry point): the small menu
//!   ([`crate::menu`], part G).
//!
//! Pure: no hardware types. The host tests include this file.

use crate::board::keys;
use crate::config::{self, Config};
use crate::menu::Menu;
use crate::mode::Mode;
use crate::suspend::Sign;
use crate::zen::Calm;
use core::fmt::Write as _;
use heapless::String;
use padii_boards::{KeyId, Model};
use padii_config::{
    DEFAULT_LED_BRIGHTNESS, EffectChoice, InputMode, LedColours, MAX_LED_BRIGHTNESS, MAX_PROFILES, QuickFn,
};
use padii_core::{DpadMode, SocdMode};

/// The most keys a model may have (padii-screen's masks are `u32`).
pub const MAX_KEYS: usize = 32;

/// The brightness steps, in percent (perceived), of the brightness keys
/// and the menu's brightness row: the brightness ladder
/// (`padii_lights::LADDER`, owner round 18: finer at the low end). A
/// profile's key colours (field 17) step along the same ladder.
pub const BRIGHTNESS_STEPS: [u8; 14] = padii_lights::LADDER;

/// The OLED marks a brightness below this (percent) with a warning
/// (owner, 2026-10-29): "the colors start to use only the basic RGB,
/// losing fidelity" there, but a low level is still useful, so it is a
/// mark, not a limit. 0 is off: no mark. The zen mode's own 10 %
/// ([`crate::zen::ZEN_LED_LEVEL`]) is on purpose: no mark in zen.
pub const DIM_WARNING_BELOW: u8 = 20;

/// The dim warning shows for brightness `p` while the zen state `shown`
/// shows: a level from 1 to [`DIM_WARNING_BELOW`] - 1, in the normal
/// state only.
pub const fn dim_warning(p: u8, shown: Calm) -> bool {
    match shown {
        Calm::Normal => p > 0 && p < DIM_WARNING_BELOW,
        Calm::Zen | Calm::Off => false,
    }
}

/// How long a message shows on the OLED, in ms.
pub const MESSAGE_MS: u32 = 1500;

/// The fixed keys of the layer (not configurable; owner, 2026-10-26).
/// Start confirms: on the keys page it opens the menu, in the menu it
/// opens an entry and keeps a choice, and its hold confirms BOOTSEL.
pub const OK: KeyId = keys::S2;
/// Home exits the layer from any page, dropping a choice not kept.
pub const EXIT: KeyId = keys::A1;
/// Back goes back one level (an entry, the list, the keys page, out).
pub const BACK: KeyId = keys::S1;
/// Capture saves the RAM config to flash.
pub const SAVE: KeyId = keys::A2;

/// The BOOTSEL hotkey's keys (S1 + S2 + A1 held 2 s, core 0's check on
/// the raw sample, from anywhere). In the layer, a press of one of them
/// while another is held is the hotkey on its way, not a fixed key:
/// [`in_hotkey`].
pub const HOTKEY: [KeyId; 3] = [keys::S1, keys::S2, keys::A1];

/// The profiles layer's keys (round 9, owner: P1–P16 on the 16 keys
/// that are not Start, Back, Home, Capture or Fn), slot 0 first, in a
/// reading order of the pad: the right hand's top row left to right
/// (P1–P4), its bottom row (P5–P8), the left hand's Left, Down, Right
/// (P9–P11), then L3, R3 (P13, P14), the second Up (P15) and the S16's
/// second L3 (P16). A model without one of them skips that slot: the
/// S13, with no second L3, has no key for P16.
///
/// P12 has no key (2026-11-11): the thumb Up is [`LIST_KEY`], and P12 is
/// on the Profiles page only. The other slots keep their keys (no shift).
pub const PROFILE_KEYS: [Option<KeyId>; MAX_PROFILES] = [
    Some(keys::B3),
    Some(keys::B4),
    Some(keys::R1),
    Some(keys::L1),
    Some(keys::B1),
    Some(keys::B2),
    Some(keys::R2),
    Some(keys::L2),
    Some(keys::LEFT),
    Some(keys::DOWN),
    Some(keys::RIGHT),
    None,
    Some(keys::L3),
    Some(keys::R3),
    Some(keys::UP2),
    Some(keys::L3B),
];

/// The variant layer's favourite keys (2026-11-11, configuration
/// §7.1.2: the face buttons and R1, L1), favourite 1 first, in the
/// profiles layer's reading order: the right hand's top row (B3, B4,
/// R1, L1), then B1, B2.
pub const FAVOURITE_KEYS: [KeyId; padii_config::MAX_FAVOURITES] =
    [keys::B3, keys::B4, keys::R1, keys::L1, keys::B1, keys::B2];

/// The variant layer's recent keys: R2 the last variant before the
/// active one, L2 the one before it.
pub const RECENT_KEYS: [KeyId; 2] = [keys::R2, keys::L2];

/// The list key of the profiles and the variant layer (2026-11-11): the
/// big thumb Up, labelled "List". It opens the menu's page of the same
/// items: the Profiles page, the Variant page. Back on that page goes
/// back to the layer (configuration §7.4).
pub const LIST_KEY: KeyId = keys::UP;

/// The running profile's variants, as the variant layer and the
/// Variant page use them (2026-11-11). The config service sets them
/// from the channel's service before each key ([`Layer::variants`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct VariantKeys {
    /// The profile's `variants` list, in its order: `ids[..count]`.
    pub ids: [u8; padii_config::MAX_PROFILE_VARIANTS],
    pub count: u8,
    pub favourites: [Option<u8>; padii_config::MAX_FAVOURITES],
    /// The recent variants, the last one first.
    pub recent: [Option<u8>; 2],
    pub active: Option<u8>,
    /// The game slot runs: its favourites are not the menu's to change.
    pub game: bool,
}

impl VariantKeys {
    pub const NONE: Self = Self {
        ids: [0; padii_config::MAX_PROFILE_VARIANTS],
        count: 0,
        favourites: [None; padii_config::MAX_FAVOURITES],
        recent: [None; 2],
        active: None,
        game: false,
    };

    /// The profile's list.
    pub fn list(&self) -> &[u8] {
        &self.ids[..usize::from(self.count).min(self.ids.len())]
    }

    /// `id` is one of the profile's favourites.
    pub fn is_favourite(&self, id: u8) -> bool {
        self.favourites.contains(&Some(id))
    }

    /// The variant on `key` in the variant layer: a favourite or a
    /// recent one.
    pub fn on_key(&self, key: KeyId) -> Option<u8> {
        let fav = FAVOURITE_KEYS.iter().position(|k| *k == key).and_then(|i| self.favourites[i]);
        fav.or_else(|| RECENT_KEYS.iter().position(|k| *k == key).and_then(|i| self.recent[i]))
    }
}

/// The slot of a key in the profiles layer, on `model`.
pub fn profile_slot(model: &Model, key: KeyId) -> Option<u8> {
    model.key(key)?;
    // At most MAX_PROFILES (16): the index fits in a u8.
    PROFILE_KEYS.iter().position(|k| *k == Some(key)).map(|i| i as u8)
}

/// The layer closes by itself this long after the last key (owner,
/// 2026-10-26), from any page.
pub const IDLE_CLOSE_MS: u64 = 10_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    /// The which-key page of a layer.
    Keys(Which),
    /// The quick settings layer's input mode picker.
    Picker,
    Menu,
    /// A switch to `slot` waits: unsaved changes. `from_menu`: asked on
    /// the menu's profile list (the confirm key is "again"; a cancel goes
    /// back there).
    Prompt {
        slot: u8,
        from_menu: bool,
    },
}

/// The layers with a which-key page.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Which {
    /// Fn + Start: the quick functions but the favourites (LEDs, SOCD,
    /// D-pad, the mode picker, the theme).
    Quick,
    /// Fn + Select: the variant layer (2026-11-11, configuration
    /// §7.1.2; it replaced the user layer, "to be defined"): the
    /// favourite and recent variants, and the Variant page.
    Variants,
    /// Fn + Capture: P1–P16, a profile switch per key.
    Profiles,
}

impl Which {
    /// The title in the which-key page's bar.
    pub const fn title(self) -> &'static str {
        match self {
            Which::Quick => "Quick settings",
            Which::Variants => "Variants",
            Which::Profiles => "Profiles",
        }
    }
}

/// Where a layer opens.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Open {
    Menu,
    Layer(Which),
}

impl Open {
    /// The page of each of core 0's entry points.
    pub const fn of(how: padii_core::Opened) -> Self {
        use padii_core::Opened as O;
        match how {
            O::LongHold | O::FnHome | O::Combo => Open::Menu,
            O::FnStart => Open::Layer(Which::Quick),
            O::FnSelect => Open::Layer(Which::Variants),
            O::FnCapture => Open::Layer(Which::Profiles),
        }
    }
    /// A byte for the hand-off from core 0 (0 is none).
    pub const fn code(self) -> u8 {
        match self {
            Open::Menu => 1,
            Open::Layer(Which::Quick) => 2,
            Open::Layer(Which::Variants) => 3,
            Open::Layer(Which::Profiles) => 4,
        }
    }

    pub const fn from_code(c: u8) -> Option<Self> {
        match c {
            1 => Some(Open::Menu),
            2 => Some(Open::Layer(Which::Quick)),
            3 => Some(Open::Layer(Which::Variants)),
            4 => Some(Open::Layer(Which::Profiles)),
            _ => None,
        }
    }
}

/// A change that a host made over the control channel (owner,
/// 2026-10-27): the banner names it, so a change from gamepadii or padctl
/// shows on the pad, in the zen states too. [`crate::channel`] picks it
/// from a request that succeeded ([`crate::channel::pc_change`]); the
/// reads, `Begin` and `Put` (staged, not live) and the restarts have none.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pc {
    /// A transaction made its sections live (`Apply`).
    Applied,
    Saved,
    Reverted,
    /// `SetProfile`: the slot is the active profile.
    Profile(u8),
    /// `SetMode`: the next plug-in's mode (one boot or the default).
    Mode(Mode),
    /// `SetProfileMeta` of a slot.
    Renamed(u8),
    /// `ClearProfile` of a slot.
    Cleared(u8),
    PresetCleared,
    GameSlotOff,
    /// `SelectVariant` (2026-11-11): the screen shows the variant's name.
    Variant(Option<u8>),
}

/// What the OLED shows for a moment after a key, or after a host's
/// change ([`Pc`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Message {
    Socd(SocdMode),
    Dpad(DpadMode),
    Brightness(u8),
    Leds(bool),
    /// The colour keys (round 18): the new global colours setting, "LED
    /// colours / Lavender".
    Colour(Option<LedColours>),
    /// The effect key (`LedEffectCycle`, M3 part C): the new global
    /// effect setting, "LED effect / Rainbow".
    Effect(Option<EffectChoice>),
    Theme(&'static str),
    /// The running mode was picked: it is the default mode now (in RAM).
    DefaultMode(Mode),
    Saved,
    /// The save left a section out (a newer firmware's record, or the
    /// flash failed); the log says which.
    NotSaved,
    /// Profile next/prev in the shift layer did not switch: the active
    /// profile has unsaved changes (save them in the layer first).
    Unsaved,
    /// A profile key (or the menu's line) of a slot with no profile.
    Empty(u8),
    /// Fn + a key toggled the key's turbo (round 12): "Turbo / B1: on".
    Turbo(KeyId, bool),
    /// The ZEN key set the zen state (round 15): "Zen / on".
    Zen(Calm),
    /// A host's change (2026-10-27): "PC / saved".
    Pc(Pc),
    /// The wake sign (2026-11-04, `suspend.rs`): "Wake / sent". The
    /// screen shows it from the counters, not from the config service.
    Wake(Sign),
    /// The menu's factory reset (owner, 2026-11-05): "Factory reset /
    /// erasing" while the storage is erased, "failed" if it was not.
    FactoryReset {
        failed: bool,
    },
    /// A variant pick on the pad (2026-11-11): "Variant / Scorpion". The
    /// screen shows the active variant's name; the text here is the ID.
    Variant(Option<u8>),
    /// The favourite mark of a variant changed on the Variant page
    /// (`None`: no change, the list has 6 already).
    Favourite(Option<bool>),
}

impl Message {
    /// The banner has the dim warning before its value: a brightness
    /// key's level below [`DIM_WARNING_BELOW`] ([`dim_warning`]).
    pub const fn warns(self, shown: Calm) -> bool {
        match self {
            Message::Brightness(p) => dim_warning(p, shown),
            Message::Socd(_)
            | Message::Dpad(_)
            | Message::Leds(_)
            | Message::Colour(_)
            | Message::Effect(_)
            | Message::Theme(_)
            | Message::DefaultMode(_)
            | Message::Saved
            | Message::NotSaved
            | Message::Unsaved
            | Message::Empty(_)
            | Message::Turbo(..)
            | Message::Zen(_)
            | Message::Pc(_)
            | Message::Wake(_)
            | Message::FactoryReset { .. }
            | Message::Variant(_)
            | Message::Favourite(_) => false,
        }
    }

    /// The two lines: a title and the value.
    pub fn text(self) -> (&'static str, String<20>) {
        let mut v = String::new();
        let title = match self {
            Message::Socd(m) => {
                let _ = v.push_str(socd_name(m));
                "SOCD"
            }
            Message::Dpad(m) => {
                let _ = v.push_str(match m {
                    DpadMode::Digital => "D-pad",
                    DpadMode::LeftStick => "left stick",
                    DpadMode::RightStick => "right stick",
                });
                "D-pad as"
            }
            Message::Brightness(p) => {
                if p == 0 {
                    let _ = v.push_str("off");
                } else {
                    let _ = write!(v, "{p}%");
                }
                "LED brightness"
            }
            Message::Leds(on) => {
                let _ = v.push_str(if on { "on" } else { "off" });
                "LEDs"
            }
            Message::Colour(s) => {
                let _ = v.push_str(&crate::menu::colours_name(s));
                "LED colours"
            }
            Message::Effect(s) => {
                let _ = v.push_str(&crate::menu::effect_name(s));
                "LED effect"
            }
            Message::Theme(id) => {
                let _ = v.push_str(id);
                "Theme"
            }
            Message::DefaultMode(m) => {
                let _ = v.push_str(m.name());
                "Default mode"
            }
            Message::Saved => {
                let _ = v.push_str("done");
                "Save"
            }
            Message::NotSaved => {
                let _ = v.push_str("failed");
                "Save"
            }
            Message::Unsaved => {
                let _ = v.push_str("save first");
                "Unsaved changes"
            }
            Message::Empty(slot) => {
                let _ = write!(v, "{}: empty", slot_label(slot));
                "Profiles"
            }
            Message::Turbo(key, on) => {
                let name = crate::board::BOARD.input(key).map_or("?", |i| i.name);
                for c in name.chars() {
                    let _ = v.push(c.to_ascii_uppercase());
                }
                let _ = v.push_str(if on { ": on" } else { ": off" });
                "Turbo"
            }
            Message::Zen(c) => {
                let _ = v.push_str(match c {
                    Calm::Normal => "normal",
                    Calm::Zen => "on",
                    Calm::Off => "off",
                });
                "Zen"
            }
            Message::Pc(pc) => {
                let _ = match pc {
                    Pc::Applied => write!(v, "applied"),
                    Pc::Saved => write!(v, "saved"),
                    Pc::Reverted => write!(v, "reverted"),
                    Pc::Profile(slot) => write!(v, "profile {}", slot_label(slot)),
                    Pc::Mode(m) => write!(v, "mode {}", m.name()),
                    Pc::Renamed(slot) => write!(v, "{} renamed", slot_label(slot)),
                    Pc::Cleared(slot) => write!(v, "{} cleared", slot_label(slot)),
                    Pc::PresetCleared => write!(v, "preset cleared"),
                    Pc::GameSlotOff => write!(v, "game slot off"),
                    Pc::Variant(Some(id)) => write!(v, "variant {id}"),
                    Pc::Variant(None) => write!(v, "no variant"),
                };
                "PC"
            }
            Message::Wake(s) => {
                let _ = v.push_str(match s {
                    Sign::Sent => "sent",
                    Sign::Refused => "refused",
                    Sign::Off => "off",
                });
                "Wake"
            }
            Message::FactoryReset { failed } => {
                let _ = v.push_str(if failed { "failed" } else { "erasing" });
                "Factory reset"
            }
            Message::Variant(id) => {
                let _ = match id {
                    Some(id) => write!(v, "{id}"),
                    None => write!(v, "none"),
                };
                "Variant"
            }
            Message::Favourite(on) => {
                let _ = v.push_str(match on {
                    Some(true) => "added",
                    Some(false) => "removed",
                    None => "6 already",
                });
                "Favourite"
            }
        };
        (title, v)
    }
}

/// The message on the OLED and until when (`Instant` ms): core 1's
/// config service sets it, the screen draws it while it lasts. The
/// screen wakes the panel for it in zen off ([`crate::zen::Panel::dark`])
/// and draws it over the zen screen; the zen state does not change.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Banner {
    message: Option<Message>,
    until_ms: u64,
}

impl Banner {
    pub const NONE: Self = Self { message: None, until_ms: 0 };

    /// Shows `m` from `now_ms` for [`MESSAGE_MS`] (over the one before).
    pub fn show(&mut self, m: Message, now_ms: u64) {
        *self = Self { message: Some(m), until_ms: now_ms + u64::from(MESSAGE_MS) };
    }

    /// The message that shows at `now_ms`.
    pub fn at(&self, now_ms: u64) -> Option<Message> {
        self.message.filter(|_| now_ms < self.until_ms)
    }
}

/// The name of a SOCD mode on the OLED.
pub const fn socd_name(m: SocdMode) -> &'static str {
    match m {
        SocdMode::Neutral => "neutral",
        SocdMode::LastWins => "last wins",
        SocdMode::UpPriority => "up priority",
        SocdMode::FirstWins => "first wins",
        SocdMode::Off => "off",
    }
}

/// A restart in another input mode (a watchdog reset with the hand-off).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Restart {
    pub mode: Mode,
    /// Picked in the picker (it becomes the default), not "apply now".
    pub picked: bool,
}

/// What a key in the layer asks the config service to do, in this order:
/// save, switch, restart, BOOTSEL, the factory reset, close.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Outcome {
    pub save: bool,
    pub switch: Option<u8>,
    pub restart: Option<Restart>,
    /// Restart into the ROM's USB bootloader (the menu's BOOTSEL entry).
    pub bootsel: bool,
    /// The factory reset (the menu's entry, owner 2026-11-05): the
    /// channel's `FactoryReset` path, then a reset with no hand-off.
    pub factory_reset: bool,
    pub close: bool,
    pub message: Option<Message>,
    /// The RAM config changed: a new runtime for the input loop.
    pub changed: bool,
    /// Set the zen state (round 15: the menu's Zen page, the ZEN key):
    /// core 0 applies it; it shows once the layer is closed.
    pub zen: Option<Calm>,
    /// Buzz the added controller (the menu's Controller Test page, owner
    /// 2026-11-08): the host task's `SwitchHost::buzz`, on core 1.
    pub buzz: bool,
    /// Write the capture's arm marker (the menu's Capture page,
    /// 2026-11-11): the next plug-in records a capture.
    pub arm_capture: bool,
    /// Pick this variant of the running profile (the variant layer and
    /// the Variant page, 2026-11-11): RAM only, as `SelectVariant`.
    pub variant: Option<u8>,
}

/// What the layer needs besides the config.
#[derive(Clone, Copy)]
pub struct Ctx<'a> {
    pub model: &'static Model,
    /// The mode of this boot.
    pub running: Mode,
    /// The theme IDs of this build, in settings order (the theme key).
    pub themes: &'a [&'static str],
    /// The slots that hold a profile (bit *n*: slot *n*; the active one
    /// always): the profiles layer and the menu's list draw the others
    /// dim and do not switch to them.
    pub present: u16,
    /// The zen state as asked ([`crate::zen::wanted`]): the Zen page opens
    /// on it, the ZEN key cycles from it.
    pub zen: Calm,
    /// The last first row of the Stats or the Credits page, the one
    /// shown: the screen counts the rows (they depend on the theme's
    /// font), and the page scrolls no further.
    /// `u8::MAX` before the page was drawn.
    pub about_last: u8,
}

impl Ctx<'_> {
    pub const fn has_profile(&self, slot: u8) -> bool {
        slot < 16 && self.present >> slot & 1 == 1
    }
}

/// The labels of the which-key view, by model key index, the keys drawn
/// marked (the active profile, the running mode) and the keys drawn dim
/// (an empty profile slot).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Labels {
    pub text: [&'static str; MAX_KEYS],
    pub marked: u32,
    pub dim: u32,
}

impl Labels {
    pub const NONE: Self = Self { text: [""; MAX_KEYS], marked: 0, dim: 0 };
}

/// The layer's state on core 1.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Layer {
    /// `None`: closed.
    pub page: Option<Page>,
    /// The brightness before the LEDs key turned them off.
    leds_level: u8,
    /// The menu's page and cursor (`Page::Menu`).
    pub menu: Menu,
    /// The time of the opening or the last key (ms), for [`Layer::idle`].
    last_ms: u64,
    /// The layer the menu came from (Back goes there); `None`: the menu
    /// was the entry point (Back exits).
    pub(crate) menu_from: Option<Which>,
    /// The layer came from the menu (the menu's layer entries, on a
    /// model with no Fn key): Back goes back to the menu.
    pub(crate) from_menu: bool,
    /// The layer whose [`LIST_KEY`] opened the menu's page (the Profiles
    /// or the Variant page): Back on that page goes back to the layer,
    /// not to the menu's list (2026-11-11).
    pub(crate) page_from: Option<Which>,
    /// The menu key that repeats while held ([`crate::menu::Repeat`]).
    pub(crate) repeat: Option<crate::menu::Repeat>,
    /// The running profile's variants (2026-11-11): the config service
    /// sets them before each key.
    pub variants: VariantKeys,
}

impl Default for Layer {
    fn default() -> Self {
        Self::new()
    }
}

impl Layer {
    pub const fn new() -> Self {
        Self {
            page: None,
            leds_level: DEFAULT_LED_BRIGHTNESS,
            menu: Menu::new(),
            last_ms: 0,
            menu_from: None,
            from_menu: false,
            page_from: None,
            repeat: None,
            variants: VariantKeys::NONE,
        }
    }

    /// Opens at `to`, at `now_ms` (the idle close counts from it).
    pub fn open(&mut self, to: Open, now_ms: u64) {
        self.page = Some(match to {
            Open::Menu => Page::Menu,
            Open::Layer(w) => Page::Keys(w),
        });
        self.menu.back_to_list();
        self.menu_from = None;
        self.from_menu = false;
        self.page_from = None;
        self.repeat = None;
        self.last_ms = now_ms;
    }

    pub const fn is_open(&self) -> bool {
        self.page.is_some()
    }

    /// The layer opened, or a key went down in it, at `now_ms`.
    pub fn touch(&mut self, now_ms: u64) {
        self.last_ms = now_ms;
    }

    /// A key that core 0 saw go down while the layer is open, at
    /// `now_ms`, as the config service takes it: the idle close counts
    /// from it, and a press that is the BOOTSEL hotkey on its way
    /// ([`in_hotkey`]; `held` reads the keys held now) does nothing.
    pub fn key_down(
        &mut self,
        key: KeyId,
        now_ms: u64,
        held: impl Fn(KeyId) -> bool,
        cfg: &mut Config,
        ctx: &Ctx,
    ) -> Outcome {
        self.touch(now_ms);
        if in_hotkey(key, held) {
            return Outcome::default();
        }
        self.press(key, cfg, ctx)
    }

    /// When the layer closes by itself if no key comes: `None` while
    /// closed, while Start is held on a hold page (BOOTSEL, the factory
    /// reset), or on the Stats and Credits pages and the Controller's
    /// live pages (they stay open until Back).
    pub fn deadline(&self) -> Option<u64> {
        let stays = self.holding() || self.on_about() || self.on_live_page();
        (self.is_open() && !stays).then(|| self.last_ms.saturating_add(IDLE_CLOSE_MS))
    }

    /// Closes the layer [`IDLE_CLOSE_MS`] after the last key, as Home
    /// does (a choice not kept is dropped).
    pub fn idle(&mut self, now_ms: u64) -> Outcome {
        match self.deadline() {
            Some(t) if now_ms >= t => {
                self.close();
                Outcome { close: true, ..Outcome::default() }
            }
            _ => Outcome::default(),
        }
    }

    fn close(&mut self) {
        self.page = None;
        self.menu.back_to_list();
        self.repeat = None;
    }

    /// The key `key` was pressed while the layer is open. Closed: nothing.
    pub fn press(&mut self, key: KeyId, cfg: &mut Config, ctx: &Ctx) -> Outcome {
        // A new key ends a repeat; the menu arms its own (menu.rs).
        self.repeat = None;
        let out = match self.page {
            None => return Outcome::default(),
            Some(Page::Keys(w)) => self.on_keys(w, key, cfg, ctx),
            Some(Page::Picker) => self.on_picker(key, cfg, ctx),
            Some(Page::Menu) => self.on_menu(key, cfg, ctx),
            Some(Page::Prompt { slot, from_menu }) => {
                let again =
                    if from_menu { crate::menu::confirms(key) } else { profile_slot(ctx.model, key) == Some(slot) };
                if key == EXIT {
                    Outcome { close: true, ..Outcome::default() }
                } else if key == SAVE || again {
                    self.go(cfg, Outcome { save: key == SAVE, switch: Some(slot), ..Outcome::default() })
                } else if from_menu {
                    self.page = Some(Page::Menu);
                    Outcome::default()
                } else {
                    self.page = Some(Page::Keys(Which::Profiles));
                    Outcome::default()
                }
            }
        };
        if out.close || out.restart.is_some() || out.bootsel || out.factory_reset {
            self.close();
        }
        out
    }

    /// After a go key (a profile, a mode, save): close, unless the
    /// global "keep open" setting is on. The adjust keys never close.
    pub(crate) fn go(&mut self, cfg: &Config, out: Outcome) -> Outcome {
        if cfg.global.keep_layer_open {
            self.page = match self.page {
                Some(Page::Prompt { from_menu: true, .. }) => Some(Page::Menu),
                Some(Page::Prompt { .. }) => Some(Page::Keys(Which::Profiles)),
                Some(Page::Picker) => Some(Page::Keys(Which::Quick)),
                page => page,
            };
            out
        } else {
            Outcome { close: true, ..out }
        }
    }

    fn on_keys(&mut self, which: Which, key: KeyId, cfg: &mut Config, ctx: &Ctx) -> Outcome {
        match key {
            EXIT => return Outcome { close: true, ..Outcome::default() },
            BACK if self.from_menu => {
                self.page = Some(Page::Menu);
                self.menu.back_to_list();
                self.from_menu = false;
                return Outcome::default();
            }
            BACK => return Outcome { close: true, ..Outcome::default() },
            OK => {
                self.page = Some(Page::Menu);
                self.menu.back_to_list();
                self.menu_from = Some(which);
                self.from_menu = false;
                self.page_from = None;
                return Outcome::default();
            }
            SAVE => return self.go(cfg, Outcome { save: true, ..Outcome::default() }),
            _ => {}
        }
        // The profiles layer: a slot per key and the Profiles page; the
        // variant layer: a variant per key and the Variant page; the
        // quick settings layer: the quick functions.
        match which {
            Which::Variants => return self.on_variant_key(key, cfg, ctx),
            Which::Profiles => {
                if key == LIST_KEY {
                    self.open_from_layer(Which::Profiles, crate::menu::Entry::Profiles, cfg, ctx);
                    return Outcome::default();
                }
                return match profile_slot(ctx.model, key) {
                    Some(slot) => self.switch_to(slot, false, cfg, ctx),
                    None => Outcome::default(),
                };
            }
            Which::Quick => {}
        }
        let msg = |m| Outcome { message: Some(m), ..Outcome::default() };
        // The go keys close through `go`; the adjust keys leave the layer
        // open, the banner showing the new value.
        match quick(cfg, key) {
            // A favourite of the quick table: ignored since round 9 (the
            // profiles layer has every slot).
            QuickFn::None | QuickFn::Favorite(_) => Outcome::default(),
            QuickFn::ColourPrev => colour_step(cfg, false),
            QuickFn::ColourNext => colour_step(cfg, true),
            QuickFn::LedEffectCycle => effect_cycle(cfg),
            QuickFn::BrightnessDown | QuickFn::BrightnessUp => {
                let up = quick(cfg, key) == QuickFn::BrightnessUp;
                let p = step_brightness(cfg.global.led_brightness, up);
                cfg.edit_global(|g| g.led_brightness = p);
                Outcome { changed: true, ..msg(Message::Brightness(p)) }
            }
            QuickFn::LedsToggle => {
                let now = cfg.global.led_brightness;
                let (p, on) = if now > 0 {
                    self.leds_level = now;
                    (0, false)
                } else {
                    (if self.leds_level > 0 { self.leds_level } else { DEFAULT_LED_BRIGHTNESS }, true)
                };
                cfg.edit_global(|g| g.led_brightness = p);
                Outcome { changed: true, ..msg(Message::Leds(on)) }
            }
            QuickFn::SocdCycle => {
                let m = cfg.profile.settings.socd.next();
                cfg.edit_profile(|p| p.settings.socd = m);
                Outcome { changed: true, ..msg(Message::Socd(m)) }
            }
            QuickFn::DpadCycle => {
                let m = cfg.profile.settings.dpad_mode.next();
                cfg.edit_profile(|p| p.settings.dpad_mode = m);
                Outcome { changed: true, ..msg(Message::Dpad(m)) }
            }
            QuickFn::ThemeCycle => {
                let at = ctx.themes.iter().position(|t| *t == cfg.global.theme.as_str());
                let Some(&next) = ctx.themes.get(at.map_or(0, |i| (i + 1) % ctx.themes.len())) else {
                    return Outcome::default();
                };
                cfg.edit_global(|g| g.theme = String::try_from(next).unwrap_or_default());
                Outcome { changed: true, ..msg(Message::Theme(next)) }
            }
            QuickFn::InputMode => {
                self.page = Some(Page::Picker);
                Outcome::default()
            }
            // Round 15: zen, off, normal, as a Fn tap (also with the tap's
            // cycle off). It closes the layer, whatever "keep open" says:
            // the state shows only with the layer closed; the banner says
            // which.
            QuickFn::ZenCycle => {
                let next = ctx.zen.next();
                Outcome { zen: Some(next), close: true, ..msg(Message::Zen(next)) }
            }
        }
    }

    /// A switch to `slot` from the profiles layer or the menu's list: the
    /// active one closes (a go key), an empty one says so, unsaved
    /// changes of the active profile ask first.
    pub(crate) fn switch_to(&mut self, slot: u8, from_menu: bool, cfg: &Config, ctx: &Ctx) -> Outcome {
        if slot == cfg.slot {
            return self.go(cfg, Outcome::default());
        }
        if !ctx.has_profile(slot) {
            return Outcome { message: Some(Message::Empty(slot)), ..Outcome::default() };
        }
        if cfg.switch_loses_changes() {
            self.page = Some(Page::Prompt { slot, from_menu });
            return Outcome::default();
        }
        self.go(cfg, Outcome { switch: Some(slot), ..Outcome::default() })
    }

    fn on_picker(&mut self, key: KeyId, cfg: &mut Config, ctx: &Ctx) -> Outcome {
        match key {
            EXIT => return Outcome { close: true, ..Outcome::default() },
            BACK => {
                self.page = Some(Page::Keys(Which::Quick));
                return Outcome::default();
            }
            _ => {}
        }
        if quick(cfg, key) == QuickFn::InputMode {
            return match config::pending_mode(&cfg.profile, ctx.running) {
                Some(mode) => Outcome { restart: Some(Restart { mode, picked: false }), ..Outcome::default() },
                None => Outcome::default(),
            };
        }
        let Some(mode) = picker_mode(cfg, key) else { return Outcome::default() };
        if mode != ctx.running {
            return Outcome { restart: Some(Restart { mode, picked: true }), ..Outcome::default() };
        }
        cfg.edit_global(|g| g.default_mode = config::input_mode_of(mode));
        self.go(cfg, Outcome { changed: true, message: Some(Message::DefaultMode(mode)), ..Outcome::default() })
    }

    /// The labels of the open page; none for the menu and the prompt
    /// (text pages) and when closed.
    pub fn labels(&self, cfg: &Config, ctx: &Ctx) -> Labels {
        let mut l = Labels::NONE;
        let fixed = |l: &mut Labels, back: &'static str| {
            for (k, t) in [(EXIT, "Exit"), (BACK, back)] {
                set(l, ctx.model, k, t);
            }
        };
        match self.page {
            Some(Page::Keys(Which::Quick)) => {
                for (k, f) in cfg.global.quick.iter() {
                    set(&mut l, ctx.model, k, quick_label(*f));
                }
                fixed(&mut l, "Back");
                set(&mut l, ctx.model, OK, "Menu");
                set(&mut l, ctx.model, SAVE, "Save");
            }
            Some(Page::Keys(Which::Profiles)) => {
                for (slot, k) in PROFILE_KEYS.iter().enumerate() {
                    let Some(k) = *k else { continue };
                    // At most MAX_PROFILES (16): the slot fits in a u8.
                    let slot = slot as u8;
                    set(&mut l, ctx.model, k, slot_label(slot));
                    if slot == cfg.slot {
                        mark(&mut l, ctx.model, k);
                    } else if !ctx.has_profile(slot)
                        && let Some(i) = index(ctx.model, k)
                    {
                        l.dim |= 1 << i;
                    }
                }
                set(&mut l, ctx.model, LIST_KEY, "List");
                fixed(&mut l, "Back");
                set(&mut l, ctx.model, OK, "Menu");
                set(&mut l, ctx.model, SAVE, "Save");
            }
            Some(Page::Keys(Which::Variants)) => {
                // The screen shows each variant's short name in place of
                // these labels when it has it.
                let v = &self.variants;
                let keys = FAVOURITE_KEYS.iter().zip(v.favourites).chain(RECENT_KEYS.iter().zip(v.recent));
                for (i, (k, id)) in keys.enumerate() {
                    if let Some(id) = id {
                        set(&mut l, ctx.model, *k, VARIANT_KEY_LABELS[i]);
                        if Some(id) == v.active {
                            mark(&mut l, ctx.model, *k);
                        }
                    }
                }
                if v.count > 0 {
                    set(&mut l, ctx.model, LIST_KEY, "List");
                }
                fixed(&mut l, "Back");
                set(&mut l, ctx.model, OK, "Menu");
                set(&mut l, ctx.model, SAVE, "Save");
            }
            Some(Page::Picker) => {
                for (k, _) in cfg.global.boot_keys.iter() {
                    if let Some(m) = picker_mode(cfg, k) {
                        set(&mut l, ctx.model, k, m.name());
                        if m == ctx.running {
                            mark(&mut l, ctx.model, k);
                        }
                    }
                }
                if config::pending_mode(&cfg.profile, ctx.running).is_some() {
                    for (k, f) in cfg.global.quick.iter() {
                        if *f == QuickFn::InputMode {
                            set(&mut l, ctx.model, k, "Now");
                        }
                    }
                }
                fixed(&mut l, "Back");
            }
            Some(Page::Menu) | Some(Page::Prompt { .. }) | None => {}
        }
        l
    }
}

/// The variant layer's labels before the screen has the names: the
/// favourites F1–F6, then the two recent ones.
pub const VARIANT_KEY_LABELS: [&str; 8] = ["F1", "F2", "F3", "F4", "F5", "F6", "Last", "Prev"];

impl Layer {
    /// A key of the variant layer (2026-11-11): a favourite or a recent
    /// variant is a pick (a go key), [`LIST_KEY`] opens the menu's
    /// Variant page. Other keys, and keys with no variant, do nothing.
    fn on_variant_key(&mut self, key: KeyId, cfg: &Config, ctx: &Ctx) -> Outcome {
        if key == LIST_KEY && self.variants.count > 0 {
            self.open_from_layer(Which::Variants, crate::menu::Entry::Variants, cfg, ctx);
            return Outcome::default();
        }
        match self.variants.on_key(key) {
            Some(id) => self.pick_variant(id, cfg),
            None => Outcome::default(),
        }
    }

    /// A pick of the variant `id`: a go key, with its banner.
    pub(crate) fn pick_variant(&mut self, id: u8, cfg: &Config) -> Outcome {
        self.go(cfg, Outcome { variant: Some(id), message: Some(Message::Variant(Some(id))), ..Outcome::default() })
    }
}

/// A press of `key` in the layer that belongs to the BOOTSEL hotkey: one
/// of its keys while another one is `held`. The config service drops it,
/// so the hotkey's keys pressed one after the other do no more than the
/// first one does alone (core 0 still restarts into BOOTSEL after 2 s).
pub fn in_hotkey(key: KeyId, held: impl Fn(KeyId) -> bool) -> bool {
    HOTKEY.contains(&key) && HOTKEY.iter().any(|&k| k != key && held(k))
}

/// The quick function of `key` (none for a key with none).
fn quick(cfg: &Config, key: KeyId) -> QuickFn {
    cfg.global.quick.get(key).copied().unwrap_or_default()
}

/// The mode a key picks in the picker: its boot key mode, not learn
/// mode (a tool mode, with no Fn layer to leave it).
fn picker_mode(cfg: &Config, key: KeyId) -> Option<Mode> {
    match cfg.global.boot_keys.get(key) {
        Some(Some(m)) if *m != InputMode::Learn => Some(config::mode_of(*m)),
        _ => None,
    }
}

fn index(model: &Model, key: KeyId) -> Option<usize> {
    model.keys.iter().position(|k| k.id == key).filter(|i| *i < MAX_KEYS)
}

fn set(l: &mut Labels, model: &Model, key: KeyId, text: &'static str) {
    if let Some(i) = index(model, key) {
        l.text[i] = text;
    }
}

fn mark(l: &mut Labels, model: &Model, key: KeyId) {
    if let Some(i) = index(model, key) {
        l.marked |= 1 << i;
    }
}

/// The next brightness: the next of [`BRIGHTNESS_STEPS`] up or down,
/// from 0 (off) to 100. A value off the list (set from the PC) goes to
/// the step next to it in that direction.
pub fn step_brightness(p: u8, up: bool) -> u8 {
    let p = p.min(MAX_LED_BRIGHTNESS);
    if up {
        BRIGHTNESS_STEPS.iter().copied().find(|s| *s > p).unwrap_or(MAX_LED_BRIGHTNESS)
    } else {
        BRIGHTNESS_STEPS.iter().copied().rev().find(|s| *s < p).unwrap_or(0)
    }
}

/// A slot's name on the pad: `P1` … `P16`.
pub fn slot_label(slot: u8) -> &'static str {
    const P: [&str; MAX_PROFILES] =
        ["P1", "P2", "P3", "P4", "P5", "P6", "P7", "P8", "P9", "P10", "P11", "P12", "P13", "P14", "P15", "P16"];
    P.get(slot as usize).copied().unwrap_or("P?")
}

/// The label of a quick function on its key: at most 4 characters. A
/// favourite has none: the firmware ignores it (round 9).
pub fn quick_label(f: QuickFn) -> &'static str {
    match f {
        QuickFn::None | QuickFn::Favorite(_) => "",
        QuickFn::ColourPrev => "Col-",
        QuickFn::ColourNext => "Col+",
        QuickFn::BrightnessDown => "Bri-",
        QuickFn::BrightnessUp => "Bri+",
        QuickFn::InputMode => "Mode",
        QuickFn::SocdCycle => "SOCD",
        QuickFn::DpadCycle => "Dpad",
        QuickFn::LedsToggle => "LED",
        QuickFn::LedEffectCycle => "Efx",
        QuickFn::ThemeCycle => "Thm",
        QuickFn::ZenCycle => "ZEN",
    }
}

/// The prompt's lines (owner, 2026-10-26: "unsaved changes: A2 save ·
/// switch again to discard"), naming the slot's key (`P3`), or Start on
/// the menu's list.
pub fn prompt_lines(slot: u8, from_menu: bool) -> [String<24>; 3] {
    let mut again = String::new();
    let _ = write!(again, "{} again: discard", if from_menu { "Start" } else { slot_label(slot) });
    [String::try_from("Unsaved changes").unwrap_or_default(), String::try_from("A2: save").unwrap_or_default(), again]
}

/// Fn + `key` toggled the key's turbo in the active profile (round 12):
/// RAM only (the unsaved icon) until the save key; the banner says
/// "Turbo / B1: on". Nothing for a key that cannot have turbo.
pub fn toggle_turbo(cfg: &mut Config, model: &Model, key: KeyId) -> Outcome {
    let mut on = None;
    cfg.edit_profile(|p| on = p.toggle_turbo(model, key));
    match on {
        Some(on) => Outcome { changed: true, message: Some(Message::Turbo(key, on)), ..Outcome::default() },
        None => Outcome::default(),
    }
}

/// The effect key (`LedEffectCycle`, M3 part C): the global effect
/// setting steps to the next one of the menu's LEDs list
/// ([`crate::menu::next_effect`]: "From profile", then each effect,
/// around), in RAM. The colours stay. The lights follow; the banner names
/// the new setting.
pub fn effect_cycle(cfg: &mut Config) -> Outcome {
    let next = crate::menu::next_effect(cfg.global.led_effect);
    cfg.edit_global(|g| g.led_effect = next);
    Outcome { changed: true, message: Some(Message::Effect(next)), ..Outcome::default() }
}

/// The colour keys (`ColourPrev`, `ColourNext`; round 18): the global
/// colours setting steps to the previous or next one of the menu's LEDs
/// list ([`crate::menu::step_colours`]: "From profile", the default
/// colours, each colour set, around), in RAM. The effect stays.
pub fn colour_step(cfg: &mut Config, forward: bool) -> Outcome {
    let next = crate::menu::step_colours(cfg.global.led_colours, forward);
    cfg.edit_global(|g| g.led_colours = next);
    Outcome { changed: true, message: Some(Message::Colour(next)), ..Outcome::default() }
}

/// A press of `key` in the shift layer that core 0 handed to the config
/// service: the key's shift entry is a system action ([`shift_action`]),
/// or Fn + the key toggles its turbo (round 12, [`toggle_turbo`]).
/// `None`: the key has neither. `cycle` gives the slot that profile next
/// (`true`) or prev goes to.
pub fn shift_press(
    key: KeyId,
    cfg: &mut Config,
    model: &Model,
    cycle: impl FnOnce(&Config, bool) -> Option<u8>,
) -> Option<Outcome> {
    match cfg.profile.shift.get(key) {
        Some(&action) if action.is_system() => {
            let slot = cycle(cfg, action == padii_config::KeyAction::ProfileNext);
            Some(shift_action(action, cfg, slot))
        }
        _ if cfg.profile.fn_toggles_turbo(model, key) => Some(toggle_turbo(cfg, model, key)),
        _ => None,
    }
}

/// A system action of the shift layer (Fn + key, M2 part C): the key's
/// shift entry is one of [`KeyAction::SYSTEM`](padii_config::KeyAction).
/// The same changes as the layer's quick functions, in RAM; no page
/// opens. `cycle` is the slot that profile next/prev goes to (the config
/// service knows which slots hold a profile in the cycle); it does not
/// switch while the active profile has unsaved changes (no prompt
/// outside the layer: a message says so).
pub fn shift_action(a: padii_config::KeyAction, cfg: &mut Config, cycle: Option<u8>) -> Outcome {
    use padii_config::KeyAction as K;
    let msg = |m| Outcome { message: Some(m), ..Outcome::default() };
    match a {
        K::SocdCycle => {
            let m = cfg.profile.settings.socd.next();
            cfg.edit_profile(|p| p.settings.socd = m);
            Outcome { changed: true, ..msg(Message::Socd(m)) }
        }
        K::DpadCycle => {
            let m = cfg.profile.settings.dpad_mode.next();
            cfg.edit_profile(|p| p.settings.dpad_mode = m);
            Outcome { changed: true, ..msg(Message::Dpad(m)) }
        }
        K::BrightnessDown | K::BrightnessUp => {
            let p = step_brightness(cfg.global.led_brightness, a == K::BrightnessUp);
            cfg.edit_global(|g| g.led_brightness = p);
            Outcome { changed: true, ..msg(Message::Brightness(p)) }
        }
        K::LedEffectCycle => effect_cycle(cfg),
        K::ProfilePrev | K::ProfileNext => match cycle {
            Some(slot) if slot != cfg.slot && cfg.switch_loses_changes() => msg(Message::Unsaved),
            Some(slot) if slot != cfg.slot => Outcome { switch: Some(slot), ..Outcome::default() },
            _ => Outcome::default(),
        },
        _ => Outcome::default(),
    }
}

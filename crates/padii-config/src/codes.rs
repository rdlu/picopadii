//! The values on the wire: small numeric codes with fixed meanings
//! (§8.4). A code is never reused. An unknown code (from a newer
//! firmware or host) reads as "not set" in a record field, and drops the
//! entry in a key map ([`crate::KeyMap`]).
//!
//! The padii-core types stay free of CBOR; these mirror them and convert.

use crate::keyed::Keyed;
use minicbor::{Decode, Encode};
use padii_boards::Platform;
use padii_core::{Action, Buttons, Dpad, DpadMode, SocdMode};

/// A logical button, by its neutral Linux gamepad name (§8.4). The code
/// is the bit position in [`Buttons`] (design §4.1).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(index_only)]
pub enum Button {
    #[n(0)]
    South = 0,
    #[n(1)]
    East = 1,
    #[n(2)]
    West = 2,
    #[n(3)]
    North = 3,
    #[n(4)]
    Tl = 4,
    #[n(5)]
    Tr = 5,
    #[n(6)]
    Tl2 = 6,
    #[n(7)]
    Tr2 = 7,
    #[n(8)]
    Select = 8,
    #[n(9)]
    Start = 9,
    #[n(10)]
    Thumbl = 10,
    #[n(11)]
    Thumbr = 11,
    #[n(12)]
    Mode = 12,
    /// The capture key.
    #[n(13)]
    Misc1 = 13,
    /// C, the Switch 2 Pro Controller's chat button (Linux `BTN_C`).
    #[n(14)]
    C = 14,
    /// GL, the Switch 2 Pro Controller's left grip button (Linux
    /// `BTN_GRIPL`).
    #[n(15)]
    Gripl = 15,
    /// GR, the Switch 2 Pro Controller's right grip button (Linux
    /// `BTN_GRIPR`).
    #[n(16)]
    Gripr = 16,
}

impl Button {
    pub const ALL: [Button; 17] = [
        Self::South,
        Self::East,
        Self::West,
        Self::North,
        Self::Tl,
        Self::Tr,
        Self::Tl2,
        Self::Tr2,
        Self::Select,
        Self::Start,
        Self::Thumbl,
        Self::Thumbr,
        Self::Mode,
        Self::Misc1,
        Self::C,
        Self::Gripl,
        Self::Gripr,
    ];

    /// The Linux name (`south`, …, `misc1`, `c`, `gripl`, `gripr`).
    pub const fn name(self) -> &'static str {
        match self {
            Self::South => "south",
            Self::East => "east",
            Self::West => "west",
            Self::North => "north",
            Self::Tl => "tl",
            Self::Tr => "tr",
            Self::Tl2 => "tl2",
            Self::Tr2 => "tr2",
            Self::Select => "select",
            Self::Start => "start",
            Self::Thumbl => "thumbl",
            Self::Thumbr => "thumbr",
            Self::Mode => "mode",
            Self::Misc1 => "misc1",
            Self::C => "c",
            Self::Gripl => "gripl",
            Self::Gripr => "gripr",
        }
    }

    /// The stable key ([`crate::keyed`]): the Linux name, as [`Self::name`].
    pub const fn key(self) -> &'static str {
        self.name()
    }

    /// The button of a [`Self::key`].
    pub fn from_key(key: &str) -> Option<Self> {
        <Self as Keyed>::from_key(key)
    }

    pub const fn buttons(self) -> Buttons {
        Buttons(1 << self as u32)
    }

    /// The button of a one-bit [`Buttons`].
    pub fn from_buttons(b: Buttons) -> Option<Self> {
        Self::ALL.into_iter().find(|x| x.buttons() == b)
    }
}

/// A D-pad direction. The code is the bit position in [`Dpad`].
#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(index_only)]
pub enum Direction {
    #[n(0)]
    Up = 0,
    #[n(1)]
    Down = 1,
    #[n(2)]
    Left = 2,
    #[n(3)]
    Right = 3,
}

impl Direction {
    pub const ALL: [Direction; 4] = [Self::Up, Self::Down, Self::Left, Self::Right];

    /// The stable key ([`crate::keyed`]).
    pub const fn key(self) -> &'static str {
        match self {
            Self::Up => "up",
            Self::Down => "down",
            Self::Left => "left",
            Self::Right => "right",
        }
    }

    /// The direction of a [`Self::key`].
    pub fn from_key(key: &str) -> Option<Self> {
        <Self as Keyed>::from_key(key)
    }

    pub const fn dpad(self) -> Dpad {
        Dpad(1 << self as u8)
    }

    pub fn from_dpad(d: Dpad) -> Option<Self> {
        Self::ALL.into_iter().find(|x| x.dpad() == d)
    }
}

/// What a key does: in the pin map, the shift layer, the Fn tap. CBOR:
/// `[code]` or `[code, arg]` (a flat array).
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(flat)]
pub enum KeyAction {
    /// Nothing: an explicit "unmapped", which overrides a default.
    #[default]
    #[n(0)]
    None,
    #[n(1)]
    Button(#[n(0)] Button),
    #[n(2)]
    Dpad(#[n(0)] Direction),
    /// Turbo (the Fn tap's default, §7.4). Data only: no turbo engine
    /// yet, so the pin map gets nothing for it.
    #[n(3)]
    Turbo,
    // The system actions (M2 part C, §7.4): for the shift layer (Fn +
    // key). The host never sees them: the pin map gets nothing, and the
    // firmware runs them on the config at the key's press, as the system
    // layer's quick functions of the same name. In the pin map or as the
    // Fn tap they do nothing.
    /// The next SOCD mode of the active profile.
    #[n(4)]
    SocdCycle,
    /// The next D-pad mode of the active profile.
    #[n(5)]
    DpadCycle,
    /// The LED brightness one step down.
    #[n(6)]
    BrightnessDown,
    /// The LED brightness one step up.
    #[n(7)]
    BrightnessUp,
    /// The next LED effect.
    #[n(8)]
    LedEffectCycle,
    /// The previous profile in the cycle (the slots that hold a profile
    /// and are enabled).
    #[n(9)]
    ProfilePrev,
    /// The next profile in the cycle.
    #[n(10)]
    ProfileNext,
    /// Starts the profile's macro of this index, 0–15 (decision
    /// 2026-11-10, [`crate::macros`]). In the key map or the shift layer.
    /// The host never sees it: the pin map gets nothing. As the Fn tap it
    /// does nothing, as the system actions. An index with no macro does
    /// nothing; a write with an index of 16 or more is refused.
    #[n(11)]
    Macro(#[n(0)] u8),
}

/// The keys of `Macro(0)` to `Macro(15)`.
const MACRO_KEYS: [&str; crate::MAX_MACROS] = [
    "macro-0", "macro-1", "macro-2", "macro-3", "macro-4", "macro-5", "macro-6", "macro-7", "macro-8", "macro-9",
    "macro-10", "macro-11", "macro-12", "macro-13", "macro-14", "macro-15",
];

impl KeyAction {
    /// The system actions, in code order.
    pub const SYSTEM: [KeyAction; 7] = [
        Self::SocdCycle,
        Self::DpadCycle,
        Self::BrightnessDown,
        Self::BrightnessUp,
        Self::LedEffectCycle,
        Self::ProfilePrev,
        Self::ProfileNext,
    ];

    /// Every action, in code order: `None`, the buttons, the directions,
    /// `Turbo`, the system actions, a macro for each index.
    pub const ALL: [KeyAction; 46] = [
        Self::None,
        Self::Button(Button::South),
        Self::Button(Button::East),
        Self::Button(Button::West),
        Self::Button(Button::North),
        Self::Button(Button::Tl),
        Self::Button(Button::Tr),
        Self::Button(Button::Tl2),
        Self::Button(Button::Tr2),
        Self::Button(Button::Select),
        Self::Button(Button::Start),
        Self::Button(Button::Thumbl),
        Self::Button(Button::Thumbr),
        Self::Button(Button::Mode),
        Self::Button(Button::Misc1),
        Self::Button(Button::C),
        Self::Button(Button::Gripl),
        Self::Button(Button::Gripr),
        Self::Dpad(Direction::Up),
        Self::Dpad(Direction::Down),
        Self::Dpad(Direction::Left),
        Self::Dpad(Direction::Right),
        Self::Turbo,
        Self::SocdCycle,
        Self::DpadCycle,
        Self::BrightnessDown,
        Self::BrightnessUp,
        Self::LedEffectCycle,
        Self::ProfilePrev,
        Self::ProfileNext,
        Self::Macro(0),
        Self::Macro(1),
        Self::Macro(2),
        Self::Macro(3),
        Self::Macro(4),
        Self::Macro(5),
        Self::Macro(6),
        Self::Macro(7),
        Self::Macro(8),
        Self::Macro(9),
        Self::Macro(10),
        Self::Macro(11),
        Self::Macro(12),
        Self::Macro(13),
        Self::Macro(14),
        Self::Macro(15),
    ];

    /// The stable key ([`crate::keyed`]): a button's key (`south`),
    /// `dpad-` and a direction's key (`dpad-up`), or the action's own
    /// (`turbo`, `socd-cycle`), `macro-3` for a macro. An index of 16 or
    /// more (a write refuses it) gives `macro`, which [`Self::from_key`]
    /// does not take.
    pub const fn key(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Button(b) => b.key(),
            Self::Dpad(Direction::Up) => "dpad-up",
            Self::Dpad(Direction::Down) => "dpad-down",
            Self::Dpad(Direction::Left) => "dpad-left",
            Self::Dpad(Direction::Right) => "dpad-right",
            Self::Turbo => "turbo",
            Self::SocdCycle => "socd-cycle",
            Self::DpadCycle => "dpad-cycle",
            Self::BrightnessDown => "brightness-down",
            Self::BrightnessUp => "brightness-up",
            Self::LedEffectCycle => "led-effect-cycle",
            Self::ProfilePrev => "profile-prev",
            Self::ProfileNext => "profile-next",
            Self::Macro(n) => {
                let n = n as usize;
                if n < MACRO_KEYS.len() { MACRO_KEYS[n] } else { "macro" }
            }
        }
    }

    /// The action of a [`Self::key`].
    pub fn from_key(key: &str) -> Option<Self> {
        <Self as Keyed>::from_key(key)
    }

    /// The action that `padii_core::map` runs. A system action runs nothing
    /// in the map: the firmware runs it on the config ([`Self::is_system`]).
    pub const fn action(self) -> Action {
        match self {
            Self::Button(b) => Action::Button(b.buttons()),
            Self::Dpad(d) => Action::Dpad(d.dpad()),
            Self::None
            | Self::Turbo
            | Self::SocdCycle
            | Self::DpadCycle
            | Self::BrightnessDown
            | Self::BrightnessUp
            | Self::LedEffectCycle
            | Self::ProfilePrev
            | Self::ProfileNext
            | Self::Macro(_) => Action::None,
        }
    }

    /// A system action: the firmware runs it on the config when the key
    /// is pressed in the shift layer.
    pub const fn is_system(self) -> bool {
        matches!(
            self,
            Self::SocdCycle
                | Self::DpadCycle
                | Self::BrightnessDown
                | Self::BrightnessUp
                | Self::LedEffectCycle
                | Self::ProfilePrev
                | Self::ProfileNext
        )
    }

    /// The key action of a padii-core action with one button or one
    /// direction; `None` for several.
    pub fn from_action(a: Action) -> Option<Self> {
        match a {
            Action::None => Some(Self::None),
            Action::Button(b) => Button::from_buttons(b).map(Self::Button),
            Action::Dpad(d) => Direction::from_dpad(d).map(Self::Dpad),
        }
    }
}

/// The SOCD mode (padii-core's [`SocdMode`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(index_only)]
pub enum SocdCode {
    #[n(0)]
    Neutral,
    #[n(1)]
    LastWins,
    #[n(2)]
    UpPriority,
    #[n(3)]
    FirstWins,
    #[n(4)]
    Off,
}

impl SocdCode {
    pub const ALL: [SocdCode; 5] = [Self::Neutral, Self::LastWins, Self::UpPriority, Self::FirstWins, Self::Off];

    /// The stable key ([`crate::keyed`]).
    pub const fn key(self) -> &'static str {
        match self {
            Self::Neutral => "neutral",
            Self::LastWins => "last-wins",
            Self::UpPriority => "up-priority",
            Self::FirstWins => "first-wins",
            Self::Off => "off",
        }
    }

    /// The mode of a [`Self::key`].
    pub fn from_key(key: &str) -> Option<Self> {
        <Self as Keyed>::from_key(key)
    }
}

impl From<SocdCode> for SocdMode {
    fn from(c: SocdCode) -> Self {
        match c {
            SocdCode::Neutral => Self::Neutral,
            SocdCode::LastWins => Self::LastWins,
            SocdCode::UpPriority => Self::UpPriority,
            SocdCode::FirstWins => Self::FirstWins,
            SocdCode::Off => Self::Off,
        }
    }
}

impl From<SocdMode> for SocdCode {
    fn from(m: SocdMode) -> Self {
        match m {
            SocdMode::Neutral => Self::Neutral,
            SocdMode::LastWins => Self::LastWins,
            SocdMode::UpPriority => Self::UpPriority,
            SocdMode::FirstWins => Self::FirstWins,
            SocdMode::Off => Self::Off,
        }
    }
}

/// The D-pad mode (padii-core's [`DpadMode`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(index_only)]
pub enum DpadModeCode {
    #[n(0)]
    Digital,
    #[n(1)]
    LeftStick,
    #[n(2)]
    RightStick,
}

impl DpadModeCode {
    pub const ALL: [DpadModeCode; 3] = [Self::Digital, Self::LeftStick, Self::RightStick];

    /// The stable key ([`crate::keyed`]).
    pub const fn key(self) -> &'static str {
        match self {
            Self::Digital => "digital",
            Self::LeftStick => "left-stick",
            Self::RightStick => "right-stick",
        }
    }

    /// The mode of a [`Self::key`].
    pub fn from_key(key: &str) -> Option<Self> {
        <Self as Keyed>::from_key(key)
    }
}

impl From<DpadModeCode> for DpadMode {
    fn from(c: DpadModeCode) -> Self {
        match c {
            DpadModeCode::Digital => Self::Digital,
            DpadModeCode::LeftStick => Self::LeftStick,
            DpadModeCode::RightStick => Self::RightStick,
        }
    }
}

impl From<DpadMode> for DpadModeCode {
    fn from(m: DpadMode) -> Self {
        match m {
            DpadMode::Digital => Self::Digital,
            DpadMode::LeftStick => Self::LeftStick,
            DpadMode::RightStick => Self::RightStick,
        }
    }
}

/// An input mode (the firmware's `Mode`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(index_only)]
pub enum InputMode {
    /// The Xbox 360 pad, `045E:028E` (the OLED and the menu say Xbox).
    #[n(0)]
    XInput,
    /// The HID gamepad, `1209:0001`.
    #[n(1)]
    Hid,
    /// The boot keyboard, `1209:0002`.
    #[n(2)]
    Keyboard,
    /// The HORI pad for the Switch, `0F0D:0092`.
    #[n(3)]
    Switch,
    /// The learn identity, `1209:0003`.
    #[n(4)]
    Learn,
    /// The Nintendo Switch Pro Controller, `057E:2009` (M4).
    #[n(5)]
    SwitchPro,
    /// XInput++: the Xbox 360 gamepad interface and the channel's vendor
    /// interface under our own ID, `1209:0005`, for Windows (M4).
    #[n(6)]
    XInputPlus,
    /// The Nintendo Switch 2 Pro Controller, `057E:2069` (M4;
    /// unverified, design §5.2).
    #[n(7)]
    Switch2Pro,
    /// A wired DualShock 3 for the PlayStation 3, `054C:0268` (M6;
    /// unverified, design §5.4).
    #[n(8)]
    Ps3,
}

impl InputMode {
    pub const ALL: [InputMode; 9] = [
        Self::XInput,
        Self::Hid,
        Self::Keyboard,
        Self::Switch,
        Self::Learn,
        Self::SwitchPro,
        Self::XInputPlus,
        Self::Switch2Pro,
        Self::Ps3,
    ];

    /// The order in which a list shows the modes to the user: from the
    /// best supported and recommended to the least (owner, 2026-10-30).
    /// Learn mode is not in it: it is a tool mode. The codes do not
    /// follow this order; [`Self::ALL`] is in the order of the codes.
    /// The Switch 2 Pro goes right after the Switch Pro (owner). The PS3
    /// is last until a console test (M6; the owner can move it).
    pub const MENU_ORDER: [InputMode; 8] = [
        Self::XInputPlus,
        Self::SwitchPro,
        Self::Switch2Pro,
        Self::XInput,
        Self::Hid,
        Self::Keyboard,
        Self::Switch,
        Self::Ps3,
    ];

    /// The stable key ([`crate::keyed`]). `XInput` is `xinput`, not
    /// `x-input`: padctl printed `xinput` before the keys.
    pub const fn key(self) -> &'static str {
        match self {
            Self::XInput => "xinput",
            Self::Hid => "hid",
            Self::Keyboard => "keyboard",
            Self::Switch => "switch",
            Self::Learn => "learn",
            Self::SwitchPro => "switch-pro",
            Self::XInputPlus => "xinput-plus",
            Self::Switch2Pro => "switch2-pro",
            Self::Ps3 => "ps3",
        }
    }

    /// The mode of a [`Self::key`].
    pub fn from_key(key: &str) -> Option<Self> {
        <Self as Keyed>::from_key(key)
    }

    /// The name for a person: the OLED's mode lists (Input mode,
    /// Default mode, About), the menu, and a host tool. Plain XInput is
    /// `Xbox` (decision 2026-10-27); the HORI mode is `Switch`.
    /// `XInput++`, `Switch Pro` and `Switch 2 Pro` are provisional
    /// (M4 parts B and C), `PS3` too (M6). The longest is 12 characters.
    pub const fn name(self) -> &'static str {
        match self {
            Self::XInput => "Xbox",
            Self::Hid => "HID",
            Self::Keyboard => "Keyboard",
            Self::Switch => "Switch",
            Self::Learn => "Learn",
            Self::SwitchPro => "Switch Pro",
            Self::XInputPlus => "XInput++",
            Self::Switch2Pro => "Switch 2 Pro",
            Self::Ps3 => "PS3",
        }
    }

    /// The short name: the OLED's sidebar (its first line, design
    /// §6.8.1), the boot key picker, and the logs. At most
    /// [`Self::SHORT_NAME_LEN`] characters, so the sidebar keeps its
    /// width. The same as [`Self::name`] when that fits.
    pub const fn short_name(self) -> &'static str {
        match self {
            Self::XInput => "Xbox",
            Self::Hid => "HID",
            Self::Keyboard => "Kbd",
            Self::Switch => "Switch",
            Self::Learn => "Learn",
            Self::SwitchPro => "SwPro",
            Self::XInputPlus => "XIn++",
            Self::Switch2Pro => "Sw2Pro",
            Self::Ps3 => "PS3",
        }
    }

    /// The longest [`Self::short_name`], in characters.
    pub const SHORT_NAME_LEN: usize = 6;

    /// The host that the mode is made for. Another host can take it too
    /// (the HORI pad and the Switch Pro work on a Switch 2). Learn mode
    /// is for the learn tool on a PC.
    pub const fn host(self) -> Host {
        match self {
            Self::XInput | Self::Hid | Self::Keyboard | Self::Learn | Self::XInputPlus => Host::Pc,
            Self::Switch | Self::SwitchPro => Host::Switch,
            Self::Switch2Pro => Host::Switch2,
            Self::Ps3 => Host::Ps3,
        }
    }

    /// Whose button names the mode uses: the OLED's input history (design
    /// §6.8.1) shows the actions with them. The PC modes use the Xbox
    /// names (the keyboard too: not the keys it types), the Switch modes
    /// the Switch names, the PS3 the DualShock 3 names (Select and Start
    /// for S1 and S2). `None` for learn mode: it has no map, so the
    /// history names the keys.
    pub const fn button_names(self) -> Option<Platform> {
        match self {
            Self::XInput | Self::Hid | Self::Keyboard | Self::XInputPlus => Some(Platform::Xbox),
            Self::Switch | Self::SwitchPro | Self::Switch2Pro => Some(Platform::Switch),
            Self::Ps3 => Some(Platform::Ps3),
            Self::Learn => None,
        }
    }
}

/// The host that an input mode is made for ([`InputMode::host`]). Not on
/// the wire: a host tool groups or labels the modes with it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Host {
    /// A computer: Windows, Linux, macOS, Steam.
    Pc,
    /// The Nintendo Switch (the first one).
    Switch,
    /// The Nintendo Switch 2.
    Switch2,
    /// The Sony PlayStation 3.
    Ps3,
}

impl Host {
    pub const ALL: [Host; 4] = [Self::Pc, Self::Switch, Self::Switch2, Self::Ps3];

    /// The name for a person.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Pc => "PC",
            Self::Switch => "Switch",
            Self::Switch2 => "Switch 2",
            Self::Ps3 => "PS3",
        }
    }
}

/// How the screen's sidebar shows its lines (padii-screen's
/// `SidebarStyle`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(index_only)]
pub enum Sidebar {
    #[n(0)]
    Text,
    #[n(1)]
    Icons,
}

impl Sidebar {
    pub const ALL: [Sidebar; 2] = [Self::Text, Self::Icons];

    /// The stable key ([`crate::keyed`]).
    pub const fn key(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Icons => "icons",
        }
    }

    /// The style of a [`Self::key`].
    pub fn from_key(key: &str) -> Option<Self> {
        <Self as Keyed>::from_key(key)
    }
}

/// What the pad does with a controller on its host port (M6 part 3,
/// owner 2026-11-07 and 2026-11-08): the global `added`.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(index_only)]
pub enum Added {
    /// Nothing: the pad reads and reports the controller, and sends its
    /// own keys only.
    #[default]
    #[n(0)]
    Off,
    /// The controller's input joins the pad's keys, in the pad's own mode
    /// (2026-11-13; the profile's `added_*` fields).
    #[n(1)]
    Merge,
    /// The pad sends a copy of the controller's report, as a Switch Pro
    /// Controller (the pad's keys stay local).
    #[n(2)]
    Relay,
}

impl Added {
    pub const ALL: [Added; 3] = [Self::Off, Self::Merge, Self::Relay];

    /// The stable key ([`crate::keyed`]).
    pub const fn key(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Merge => "merge",
            Self::Relay => "relay",
        }
    }

    /// The value of a [`Self::key`].
    pub fn from_key(key: &str) -> Option<Self> {
        <Self as Keyed>::from_key(key)
    }

    /// The name for a person.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Merge => "Merge",
            Self::Relay => "Relay",
        }
    }
}

/// What the merge does with the added controller's sticks (owner,
/// 2026-11-13): a profile's `added_sticks`.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(index_only)]
pub enum AddedSticks {
    /// The controller's sticks do nothing.
    #[n(0)]
    Off,
    /// The controller's left stick is the left stick, its right stick the
    /// right stick.
    #[default]
    #[n(1)]
    On,
    /// The controller's left stick is the right stick, and its right
    /// stick the left stick.
    #[n(2)]
    Swap,
}

impl AddedSticks {
    pub const ALL: [AddedSticks; 3] = [Self::Off, Self::On, Self::Swap];

    /// The stable key ([`crate::keyed`]).
    pub const fn key(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::On => "on",
            Self::Swap => "swap",
        }
    }

    /// The value of a [`Self::key`].
    pub fn from_key(key: &str) -> Option<Self> {
        <Self as Keyed>::from_key(key)
    }

    /// The name for a person.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::On => "On",
            Self::Swap => "Swap",
        }
    }

    /// The setting of padii-core's merge stage.
    pub const fn to_core(self) -> padii_core::merge::Sticks {
        match self {
            Self::Off => padii_core::merge::Sticks::Off,
            Self::On => padii_core::merge::Sticks::On,
            Self::Swap => padii_core::merge::Sticks::Swap,
        }
    }
}

/// A quick function of the Fn key's layers (§7.4). CBOR: `[code]` or
/// `[code, arg]`. Data only: the engine is part E.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(flat)]
pub enum QuickFn {
    /// Nothing: overrides a default.
    #[default]
    #[n(0)]
    None,
    /// Go to a profile slot (0-based).
    #[n(1)]
    Favorite(#[n(0)] u8),
    #[n(2)]
    ColourPrev,
    #[n(3)]
    ColourNext,
    #[n(4)]
    BrightnessDown,
    #[n(5)]
    BrightnessUp,
    /// The input mode picker.
    #[n(6)]
    InputMode,
    #[n(7)]
    SocdCycle,
    #[n(8)]
    DpadCycle,
    #[n(9)]
    LedsToggle,
    #[n(10)]
    LedEffectCycle,
    #[n(11)]
    ThemeCycle,
    /// The zen cycle (round 15): zen, off, normal, as a Fn tap does.
    #[n(12)]
    ZenCycle,
}

/// The keys of `Favorite(0)` to `Favorite(15)`.
const FAVORITE_KEYS: [&str; crate::MAX_PROFILES] = [
    "favorite-0",
    "favorite-1",
    "favorite-2",
    "favorite-3",
    "favorite-4",
    "favorite-5",
    "favorite-6",
    "favorite-7",
    "favorite-8",
    "favorite-9",
    "favorite-10",
    "favorite-11",
    "favorite-12",
    "favorite-13",
    "favorite-14",
    "favorite-15",
];

impl QuickFn {
    /// Every quick function with a key, in code order: a favorite for
    /// each profile slot.
    pub const ALL: [QuickFn; 28] = [
        Self::None,
        Self::Favorite(0),
        Self::Favorite(1),
        Self::Favorite(2),
        Self::Favorite(3),
        Self::Favorite(4),
        Self::Favorite(5),
        Self::Favorite(6),
        Self::Favorite(7),
        Self::Favorite(8),
        Self::Favorite(9),
        Self::Favorite(10),
        Self::Favorite(11),
        Self::Favorite(12),
        Self::Favorite(13),
        Self::Favorite(14),
        Self::Favorite(15),
        Self::ColourPrev,
        Self::ColourNext,
        Self::BrightnessDown,
        Self::BrightnessUp,
        Self::InputMode,
        Self::SocdCycle,
        Self::DpadCycle,
        Self::LedsToggle,
        Self::LedEffectCycle,
        Self::ThemeCycle,
        Self::ZenCycle,
    ];

    /// The stable key ([`crate::keyed`]): `favorite-3` for the slot
    /// (0-based), else the function's own (`colour-prev`). A slot of 16
    /// or more (validation refuses it) gives `favorite`, which
    /// [`Self::from_key`] does not take.
    pub const fn key(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Favorite(n) => {
                let n = n as usize;
                if n < FAVORITE_KEYS.len() { FAVORITE_KEYS[n] } else { "favorite" }
            }
            Self::ColourPrev => "colour-prev",
            Self::ColourNext => "colour-next",
            Self::BrightnessDown => "brightness-down",
            Self::BrightnessUp => "brightness-up",
            Self::InputMode => "input-mode",
            Self::SocdCycle => "socd-cycle",
            Self::DpadCycle => "dpad-cycle",
            Self::LedsToggle => "leds-toggle",
            Self::LedEffectCycle => "led-effect-cycle",
            Self::ThemeCycle => "theme-cycle",
            Self::ZenCycle => "zen-cycle",
        }
    }

    /// The quick function of a [`Self::key`].
    pub fn from_key(key: &str) -> Option<Self> {
        <Self as Keyed>::from_key(key)
    }
}

/// Decodes an optional enum field; an unknown code gives `None`.
///
/// For the record fields (`#[cbor(decode_with)]`). minicbor-derive
/// 0.19.5 maps an unknown variant of an `Option` field to `None` itself,
/// but then skips one more CBOR item: for an `index_only` enum the code
/// is already read, so it skips the next map key and the record fails
/// to decode. This resets to the field's start and skips the value once.
pub fn lenient<'b, Ctx, T: Decode<'b, Ctx>>(
    d: &mut minicbor::Decoder<'b>,
    ctx: &mut Ctx,
) -> Result<Option<T>, minicbor::decode::Error> {
    let at = d.position();
    match Option::<T>::decode(d, ctx) {
        Ok(v) => Ok(v),
        Err(e) if e.is_unknown_variant() => {
            d.set_position(at);
            d.skip()?;
            Ok(None)
        }
        Err(e) => Err(e),
    }
}

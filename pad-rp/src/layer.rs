//! The system layer (configuration §7.4): what each key does while the
//! layer is open, and the labels the OLED shows on the keys (the
//! which-key view).
//!
//! Core 0's [`pad_core::SystemKeys`] opens the layer, sends the neutral
//! report and reports each key pressed; core 1's config service runs
//! [`Layer::press`] on the RAM config and carries out the [`Outcome`]
//! (a save, a profile switch, a restart in another mode, the close).
//!
//! Pages:
//!
//! - **Keys** (when the layer opens): the fixed keys, S2 close, S1 back
//!   (here: close), A1 the menu, A2 save; the large keys are the quick
//!   functions of the global settings. After one quick function the
//!   layer closes, unless the global "keep open" setting is on.
//! - **Picker** (the input mode key): one mode on each boot key's key
//!   (B1 Switch, B2 XInput, B3 HID, R2 keyboard: the keys a player holds
//!   at plug-in for the same modes). A mode other than the running one
//!   restarts the pad in it; the running one becomes the default mode
//!   in RAM. With a pending mode (the active profile's), the input mode
//!   key itself is "apply now".
//! - **Prompt** (a profile switch that would drop unsaved changes): A2
//!   saves and switches, the same switch again discards and switches,
//!   any other key cancels.
//! - **Menu** (A1): the small menu ([`crate::menu`], part G).
//!
//! Pure: no hardware types. The host tests include this file.

use crate::board::keys;
use crate::config::{self, Config};
use crate::menu::{Menu, MenuPage};
use crate::mode::Mode;
use core::fmt::Write as _;
use heapless::String;
use pad_boards::{KeyId, Model};
use pad_config::{DEFAULT_LED_BRIGHTNESS, InputMode, MAX_LED_BRIGHTNESS, QuickFn};
use pad_core::{DpadMode, SocdMode};

/// The most keys a model may have (pad-screen's masks are `u32`).
pub const MAX_KEYS: usize = 32;

/// A brightness key moves to the next multiple of this, in percent.
pub const BRIGHTNESS_STEP: u8 = 10;

/// How long a message shows on the OLED, in ms.
pub const MESSAGE_MS: u32 = 1500;

/// The fixed keys of the layer (not configurable).
pub const CLOSE: KeyId = keys::S2;
pub const BACK: KeyId = keys::S1;
pub const MENU: KeyId = keys::A1;
pub const SAVE: KeyId = keys::A2;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Keys,
    Picker,
    Menu,
    /// A switch to `slot` waits: unsaved changes.
    Prompt {
        slot: u8,
    },
}

/// What the OLED shows for a moment after a key.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Message {
    Socd(SocdMode),
    Dpad(DpadMode),
    Brightness(u8),
    Leds(bool),
    /// The colour keys: the LED colours come with M3.
    Colour,
    /// The effect key: only `Pressed` exists so far.
    Effect,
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
}

impl Message {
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
            Message::Colour => {
                let _ = v.push_str("not yet");
                "LED colour"
            }
            Message::Effect => {
                let _ = v.push_str("Pressed only");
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
        };
        (title, v)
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
/// save, switch, restart, BOOTSEL, close.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Outcome {
    pub save: bool,
    pub switch: Option<u8>,
    pub restart: Option<Restart>,
    /// Restart into the ROM's USB bootloader (the menu's BOOTSEL entry).
    pub bootsel: bool,
    pub close: bool,
    pub message: Option<Message>,
    /// The RAM config changed: a new runtime for the input loop.
    pub changed: bool,
}

/// What the layer needs besides the config.
#[derive(Clone, Copy)]
pub struct Ctx<'a> {
    pub model: &'static Model,
    /// The mode of this boot.
    pub running: Mode,
    /// The theme IDs of this build, in settings order (the theme key).
    pub themes: &'a [&'static str],
}

/// The labels of the which-key view, by model key index, and the keys
/// drawn marked (the active profile's favourite, the running mode).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Labels {
    pub text: [&'static str; MAX_KEYS],
    pub marked: u32,
}

impl Labels {
    pub const NONE: Self = Self { text: [""; MAX_KEYS], marked: 0 };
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
}

impl Default for Layer {
    fn default() -> Self {
        Self::new()
    }
}

impl Layer {
    pub const fn new() -> Self {
        Self { page: None, leds_level: DEFAULT_LED_BRIGHTNESS, menu: Menu::new() }
    }

    pub fn open(&mut self) {
        self.page = Some(Page::Keys);
    }

    pub const fn is_open(&self) -> bool {
        self.page.is_some()
    }

    /// The key `key` was pressed while the layer is open. Closed: nothing.
    pub fn press(&mut self, key: KeyId, cfg: &mut Config, ctx: &Ctx) -> Outcome {
        let out = match self.page {
            None => return Outcome::default(),
            Some(Page::Keys) => self.on_keys(key, cfg, ctx),
            Some(Page::Picker) => self.on_picker(key, cfg, ctx),
            Some(Page::Menu) => self.on_menu(key, cfg, ctx),
            Some(Page::Prompt { slot }) => {
                let again = quick(cfg, key) == QuickFn::Favorite(slot);
                if key == SAVE || again {
                    self.done(cfg, Outcome { save: key == SAVE, switch: Some(slot), ..Outcome::default() })
                } else {
                    self.page = Some(Page::Keys);
                    Outcome::default()
                }
            }
        };
        if out.close || out.restart.is_some() || out.bootsel {
            self.page = None;
        }
        out
    }

    /// After a quick function: close, unless the layer stays open.
    fn done(&mut self, cfg: &Config, out: Outcome) -> Outcome {
        if cfg.global.keep_layer_open {
            self.page = Some(Page::Keys);
            out
        } else {
            Outcome { close: true, ..out }
        }
    }

    fn on_keys(&mut self, key: KeyId, cfg: &mut Config, ctx: &Ctx) -> Outcome {
        match key {
            CLOSE | BACK => return Outcome { close: true, ..Outcome::default() },
            MENU => {
                self.page = Some(Page::Menu);
                self.menu.page = MenuPage::List;
                return Outcome::default();
            }
            SAVE => return self.done(cfg, Outcome { save: true, ..Outcome::default() }),
            _ => {}
        }
        let msg = |m| Outcome { message: Some(m), ..Outcome::default() };
        let out = match quick(cfg, key) {
            QuickFn::None => return Outcome::default(),
            QuickFn::Favorite(slot) if slot == cfg.slot => Outcome::default(),
            QuickFn::Favorite(slot) => {
                if cfg.switch_loses_changes() {
                    self.page = Some(Page::Prompt { slot });
                    return Outcome::default();
                }
                Outcome { switch: Some(slot), ..Outcome::default() }
            }
            QuickFn::ColourPrev | QuickFn::ColourNext => msg(Message::Colour),
            QuickFn::LedEffectCycle => msg(Message::Effect),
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
                return Outcome::default();
            }
        };
        self.done(cfg, out)
    }

    fn on_picker(&mut self, key: KeyId, cfg: &mut Config, ctx: &Ctx) -> Outcome {
        match key {
            CLOSE => return Outcome { close: true, ..Outcome::default() },
            BACK => {
                self.page = Some(Page::Keys);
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
        self.done(cfg, Outcome { changed: true, message: Some(Message::DefaultMode(mode)), ..Outcome::default() })
    }

    /// The labels of the open page; none for the menu and the prompt
    /// (text pages) and when closed.
    pub fn labels(&self, cfg: &Config, ctx: &Ctx) -> Labels {
        let mut l = Labels::NONE;
        let fixed = |l: &mut Labels, back: &'static str| {
            for (k, t) in [(CLOSE, "Exit"), (BACK, back)] {
                set(l, ctx.model, k, t);
            }
        };
        match self.page {
            Some(Page::Keys) => {
                for (k, f) in cfg.global.quick.iter() {
                    set(&mut l, ctx.model, k, quick_label(*f));
                    if *f == QuickFn::Favorite(cfg.slot) {
                        mark(&mut l, ctx.model, k);
                    }
                }
                fixed(&mut l, "Back");
                set(&mut l, ctx.model, MENU, "Menu");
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

/// The quick function of `key` (none for a key with none).
fn quick(cfg: &Config, key: KeyId) -> QuickFn {
    cfg.global.quick.get(key).copied().unwrap_or_default()
}

/// The mode a key picks in the picker: its boot key mode, not learn
/// mode (a tool mode, with no system layer to leave it).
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

/// The next brightness: to the next multiple of [`BRIGHTNESS_STEP`] up
/// or down, from 0 (off) to 100.
pub fn step_brightness(p: u8, up: bool) -> u8 {
    let p = p.min(MAX_LED_BRIGHTNESS);
    if up {
        (p / BRIGHTNESS_STEP + 1).saturating_mul(BRIGHTNESS_STEP).min(MAX_LED_BRIGHTNESS)
    } else if !p.is_multiple_of(BRIGHTNESS_STEP) {
        p - p % BRIGHTNESS_STEP
    } else {
        p.saturating_sub(BRIGHTNESS_STEP)
    }
}

/// The label of a quick function on its key: at most 4 characters.
pub fn quick_label(f: QuickFn) -> &'static str {
    const FAV: [&str; 16] =
        ["P1", "P2", "P3", "P4", "P5", "P6", "P7", "P8", "P9", "P10", "P11", "P12", "P13", "P14", "P15", "P16"];
    match f {
        QuickFn::None => "",
        QuickFn::Favorite(s) => FAV.get(s as usize).copied().unwrap_or("P?"),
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
    }
}

/// The prompt's lines (owner, 2026-10-26: "unsaved changes: A2 save ·
/// switch again to discard"), naming the favourite key's label.
pub fn prompt_lines(slot: u8) -> [String<24>; 3] {
    let mut again = String::new();
    let _ = write!(again, "{} again: discard", quick_label(QuickFn::Favorite(slot)));
    [String::try_from("Unsaved changes").unwrap_or_default(), String::try_from("A2: save").unwrap_or_default(), again]
}

/// A system action of the shift layer (Fn + key, M2 part C): the key's
/// shift entry is one of [`KeyAction::SYSTEM`](pad_config::KeyAction).
/// The same changes as the layer's quick functions, in RAM; no page
/// opens. `cycle` is the slot that profile next/prev goes to (the config
/// service knows which slots hold a profile in the cycle); it does not
/// switch while the active profile has unsaved changes (no prompt
/// outside the layer: a message says so).
pub fn shift_action(a: pad_config::KeyAction, cfg: &mut Config, cycle: Option<u8>) -> Outcome {
    use pad_config::KeyAction as K;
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
        K::LedEffectCycle => msg(Message::Effect),
        K::ProfilePrev | K::ProfileNext => match cycle {
            Some(slot) if slot != cfg.slot && cfg.switch_loses_changes() => msg(Message::Unsaved),
            Some(slot) if slot != cfg.slot => Outcome { switch: Some(slot), ..Outcome::default() },
            _ => Outcome::default(),
        },
        _ => Outcome::default(),
    }
}

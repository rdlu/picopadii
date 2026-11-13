//! The game screen's choices on the pad (design §6.8.8, step 4): what
//! the OLED task needs from a profile's image sections, with no hardware
//! types, so the host tests check it.
//!
//! - [`decode`]: a slot's `labels` and `screen` sections as padii-screen's
//!   actions, icons and zen logo. The bytes passed the checks of `Apply`,
//!   so a failure here is a bug: the screen then shows the main screen and
//!   counts it ([`Bad`]).
//! - [`GameParts::is_game`]: a game profile has labels or an icon; it
//!   gets the game screen in place of the main screen.
//! - [`PlaceCache`]: padii-screen's [`place`] once for each change of the
//!   data, not each frame.
//! - [`pressed`]: the inputs that are active now, from the pipeline's
//!   output (the snapshot's buttons and D-pad).
//! - [`Splash`]: when the splash shows: at a profile switch to a slot
//!   with a splash, and when the active stored slot's splash changes;
//!   never at a put of the game slot. A new key press ends it early.

use padii_config::images::{self, ActionPlace, ICON_8_LEN, ICON_10_LEN, LabelFontCode, MAX_ACTIONS, ZEN_LOGO_LEN};
use padii_core::{Buttons, Dpad};
use padii_screen::game::{Action, INPUT_DPAD, InputSet, LabelError, LabelFont, Place, Placement, Pos, place};

/// How long the splash shows, at most (a key press ends it early).
pub const SPLASH_MS: u64 = 1500;

/// padii-screen's font of a font code.
pub const fn label_font(code: LabelFontCode) -> LabelFont {
    match code {
        LabelFontCode::Tiny8 => LabelFont::Tiny8,
        LabelFontCode::Spleen5x8 => LabelFont::Spleen5x8,
        LabelFontCode::Cozette => LabelFont::Cozette,
    }
}

/// padii-screen's place of an action's place.
pub const fn action_place(p: ActionPlace) -> Place {
    match p {
        ActionPlace::Flow => Place::Flow,
        ActionPlace::At { x, y } => Place::At(Pos { x, y }),
        ActionPlace::HistoryOnly => Place::HistoryOnly,
    }
}

/// The inputs that are active: the buttons after the map (inputs 0 to
/// 31, a button's code is its bit) and the directions after SOCD and the
/// D-pad mode ([`INPUT_DPAD`] + the direction's bit). One action on two
/// keys is one input, so its box inverts while either key is down.
pub fn pressed(buttons: Buttons, dpad: Dpad) -> InputSet {
    let mut set = InputSet::from_mask(buttons.0);
    for d in 0..4u8 {
        if dpad.0 >> d & 1 == 1 {
            set.insert(INPUT_DPAD + d);
        }
    }
    set
}

/// Why a slot's sections give no game screen. `Apply` checks them, so
/// each one is a bug or a flash fault.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bad {
    /// The labels do not decode.
    Labels,
    /// The labels name a font that this build does not know.
    Font,
    /// An action has an `x` with no `y` (or the reverse).
    Place,
    /// The screen part does not decode, or an image has a wrong length.
    Screen,
    /// padii-screen's [`place`] refuses the actions.
    Placement(LabelError),
}

impl Bad {
    /// A short name for the log.
    pub const fn name(self) -> &'static str {
        match self {
            Bad::Labels => "labels do not decode",
            Bad::Font => "unknown font",
            Bad::Place => "bad x/y",
            Bad::Screen => "screen part does not decode",
            Bad::Placement(_) => "the placement fails",
        }
    }
}

/// A profile's game data, borrowed from its section bytes.
#[derive(Clone, Debug, Default)]
pub struct GameParts<'a> {
    /// The labels section is not empty.
    pub labels: bool,
    pub font: Option<LabelFont>,
    pub actions: heapless::Vec<Action<'a>, MAX_ACTIONS>,
    pub icon_10: Option<&'a [u8; ICON_10_LEN]>,
    pub icon_8: Option<&'a [u8; ICON_8_LEN]>,
    pub zen_logo: Option<&'a [u8; ZEN_LOGO_LEN]>,
}

impl GameParts<'_> {
    /// A game profile: it has labels or an icon (design §6.8.8). A zen
    /// logo or a splash alone does not make one.
    pub fn is_game(&self) -> bool {
        self.labels || self.icon_10.is_some() || self.icon_8.is_some()
    }
}

/// An image of its exact length; `Err` for another length.
fn image<const N: usize>(b: Option<&[u8]>) -> Result<Option<&[u8; N]>, Bad> {
    b.map(|b| <&[u8; N]>::try_from(b).map_err(|_| Bad::Screen)).transpose()
}

/// Decodes a profile's `labels` and `screen` sections (either can be
/// empty: no part).
pub fn decode<'a>(labels: &'a [u8], screen: &'a [u8]) -> Result<GameParts<'a>, Bad> {
    let mut parts = GameParts { labels: !labels.is_empty(), ..GameParts::default() };
    if !labels.is_empty() {
        let rec = images::decode_labels(labels).map_err(|_| Bad::Labels)?;
        parts.font = rec.font_code().map_err(|_| Bad::Font)?.map(label_font);
        for a in &rec.actions {
            let p = a.place().ok_or(Bad::Place)?;
            // At most MAX_ACTIONS: the decode refuses more.
            let _ = parts.actions.push(Action { input: a.input, place: action_place(p), short: a.short, long: a.long });
        }
    }
    if !screen.is_empty() {
        let rec = images::decode_screen(screen).map_err(|_| Bad::Screen)?;
        parts.icon_10 = image(rec.icon_10)?;
        parts.icon_8 = image(rec.icon_8)?;
        parts.zen_logo = image(rec.zen_logo)?;
    }
    Ok(parts)
}

/// Where the active profile comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// A stored slot (0-based).
    Slot(u8),
    /// The game slot (RAM).
    Game,
}

/// What a data key names: the source and the count of its changes
/// (the image region's generation, or the game slot's).
pub type Key = (Source, u32);

/// padii-screen's placement of the last data, kept until the data change.
#[derive(Default)]
pub struct PlaceCache {
    last: Option<(Key, Result<Placement, Bad>)>,
    /// How many placements ran: a test sees the cache work.
    pub runs: u32,
}

impl PlaceCache {
    /// The placement of `parts`, whose data `key` names: [`place`] runs
    /// only when the key changes.
    pub fn get(&mut self, key: Key, parts: &GameParts) -> Result<Placement, Bad> {
        match &self.last {
            Some((k, r)) if *k == key => *r,
            _ => {
                self.runs = self.runs.wrapping_add(1);
                let r = place(parts.font, &parts.actions).map_err(Bad::Placement);
                self.last = Some((key, r));
                r
            }
        }
    }

    /// The data changed in a way that the key does not show.
    pub fn forget(&mut self) {
        self.last = None;
    }
}

/// When the splash shows (design §6.8.8): for [`SPLASH_MS`] after a
/// switch to a profile that has a splash, and after the active stored
/// slot's splash changes. A key pressed while it shows ends it. A put of
/// the game slot does not show it (owner): only a switch to the game
/// slot does, with the splash of that first `Apply`.
#[derive(Clone, Copy, Debug)]
pub struct Splash {
    source: Source,
    /// The last splash seen for `source` (its CRC-32). A slot reads as
    /// "no images" during a write: that does not forget it, so a write
    /// of the labels alone does not show the splash again.
    seen: Option<u32>,
    until: Option<u64>,
    keys: u64,
}

impl Splash {
    /// At boot: `source` is active, with no splash shown.
    pub const fn new(source: Source, splash: Option<u32>) -> Self {
        Self { source, seen: splash, until: None, keys: 0 }
    }

    /// One frame at `now` (ms). `source` is the active profile, `splash`
    /// the CRC-32 of its splash (`None`: none, or not readable now),
    /// `keys` the keys held or pressed during the frame. True: the splash
    /// shows in this frame.
    pub fn update(&mut self, now: u64, source: Source, splash: Option<u32>, keys: u64) -> bool {
        let new_keys = keys & !self.keys;
        self.keys = keys;
        let start = if source != self.source {
            self.source = source;
            self.seen = splash;
            splash.is_some()
        } else {
            match source {
                Source::Slot(_) => {
                    let changed = splash.is_some() && splash != self.seen;
                    if splash.is_some() {
                        self.seen = splash;
                    }
                    changed
                }
                // A put of the game slot: no splash, even a new one.
                Source::Game => {
                    self.seen = splash;
                    false
                }
            }
        };
        if start {
            // The key that switched is held: only a new press ends it.
            self.until = Some(now + SPLASH_MS);
            return true;
        }
        let Some(until) = self.until else { return false };
        if now >= until || new_keys != 0 {
            self.until = None;
            return false;
        }
        true
    }
}

/// No banner over the splash (design §6.8.8, round 1): a message that
/// comes while the splash shows waits, and shows when the splash ends,
/// for `show_ms` from then. A newer message replaces it. `M` is the
/// layer's message; the wake sign does not wait (the screen puts it over
/// any other message).
#[derive(Clone, Copy, Debug)]
pub struct BannerHold<M> {
    show_ms: u64,
    held: Option<M>,
    /// Until when the held message shows: set at the splash's end.
    until: Option<u64>,
}

impl<M: Copy + PartialEq> BannerHold<M> {
    pub const fn new(show_ms: u64) -> Self {
        Self { show_ms, held: None, until: None }
    }

    /// One frame at `now` (ms): `splash` the splash shows in this frame,
    /// `banner` the layer's message now. The message to draw: none while
    /// the splash shows.
    pub fn frame(&mut self, now: u64, splash: bool, banner: Option<M>) -> Option<M> {
        if splash {
            if banner.is_some() {
                self.held = banner;
                self.until = None;
            }
            return None;
        }
        let Some(held) = self.held else { return banner };
        if banner.is_some() && banner != Some(held) {
            self.held = None;
            return banner;
        }
        let until = *self.until.get_or_insert(now + self.show_ms);
        if now < until {
            return Some(held);
        }
        self.held = None;
        banner
    }
}

/// Which name the bar shows: the profile's or the active variant's
/// (2026-11-11, configuration §7.1.2). The two take turns in the name's
/// place. Each name stays for its turn (the screen's
/// `MainScreen::bar_name_ms`: about 3 s, or one whole scroll of a long
/// name), then the other one shows. A new variant shows at once; a new
/// profile shows its name first, also when its variant's name comes a
/// frame later (owner, 2026-11-11: "the profile name should be shown
/// before the variant name"). With no variant, the profile's name stays.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NameTurns {
    /// The variant's name shows now.
    variant: bool,
    /// When the name that shows now started (ms).
    since: u64,
    /// A hash of each name at the last frame: a change starts a turn.
    /// `None` before the first frame.
    names: Option<(u32, u32)>,
    /// The profile's first turn after a profile change runs: a new
    /// variant name in it does not cut it.
    profile_first: bool,
}

impl Default for NameTurns {
    fn default() -> Self {
        Self::new()
    }
}

/// FNV-1a: a name's hash, to see a change with no copy of the name.
fn name_hash(s: &str) -> u32 {
    s.bytes().fold(0x811C_9DC5, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193))
}

impl NameTurns {
    pub const fn new() -> Self {
        Self { variant: false, since: 0, names: None, profile_first: false }
    }

    /// One frame at `now` (ms): the name to show and the time since it
    /// showed (for its scroll). `turn_ms` gives a name's turn.
    pub fn frame<'a>(
        &mut self,
        now: u64,
        profile: &'a str,
        variant: &'a str,
        turn_ms: impl Fn(&str) -> u32,
    ) -> (&'a str, u32) {
        let names = (name_hash(profile), name_hash(variant));
        if Some(names) != self.names {
            let new_profile = self.names.is_none_or(|n| n.0 != names.0);
            if new_profile {
                // A new profile (or the first frame): its name first.
                self.variant = false;
                self.since = now;
                self.profile_first = true;
            } else if !self.profile_first {
                // A new variant of the same profile: at once.
                self.variant = !variant.is_empty();
                self.since = now;
            }
            self.names = Some(names);
        }
        if variant.is_empty() {
            self.variant = false;
        }
        let shown = |v: bool| if v { variant } else { profile };
        let elapsed = now.saturating_sub(self.since);
        if variant.is_empty() && self.profile_first && elapsed >= u64::from(turn_ms(profile)) {
            // No variant: the profile's turn ends with no switch.
            self.profile_first = false;
        }
        if !variant.is_empty() && elapsed >= u64::from(turn_ms(shown(self.variant))) {
            self.variant = !self.variant;
            self.since = now;
            self.profile_first = false;
        }
        let ms = u32::try_from(now.saturating_sub(self.since)).unwrap_or(u32::MAX);
        (shown(self.variant), ms)
    }
}

//! The resolved config: what the firmware runs, every default filled in.
//!
//! `resolve` checks a record against the model and lays it over the
//! model's factory defaults ([`crate::factory`]): a field that is not set
//! keeps the default, and a key map is laid over the default map key by
//! key (so a key that an older record does not name keeps its default
//! action, and `none` unmaps a key). `to_record` gives the full record,
//! with every field set; resolving it again gives the same value.
//!
//! **Sparse saves** (round 9, 2026-10-26): `to_sparse_record` gives the
//! record a save writes: only the fields (and the map entries) that
//! differ from what `resolve` lays the record over. A field left at its
//! default is not written, so a later firmware with another default
//! gives the pad that default; a value the user set is kept even when a
//! later default changes. Resolving the sparse record gives the same
//! value as resolving the full one (the `sparse` tests, field by field).
//! The full record stays what the channel reads and what the profile
//! hash covers ([`Profile::content_hash`]).

use crate::added::{AddedSettings, MAX_ADDED_DEAD_ZONE};
use crate::codes::{Added, InputMode, KeyAction, QuickFn, Sidebar};
use crate::crc::Crc32;
use crate::error::{ConfigError, ErrorKind};
use crate::factory::{factory_default, factory_global};
use crate::keymap::{KeyBits, KeyMap, KeySet};
use crate::leds::old::old_ref_for;
use crate::leds::{
    DEFAULT_RUMBLE_SPEED, EffectChoice, KeyColours, LedColours, MAX_RUMBLE_SPEED, OldLedRef, OldLedSetting, Rumble,
};
use crate::record::{GlobalRecord, ModelRecord, ProfileMetaRecord, ProfileRecord};
use crate::section::{SectionId, Slot};
use crate::text::{WireText, char_count};
use crate::variant::{IdList, VariantRecord};
use crate::{
    DEFAULT_TURBO_RATE, DEFAULT_ZEN_TAP, ID_LEN, MAX_BOOT_KEYS, MAX_FAVOURITES, MAX_FN_HOLD_MS, MAX_LED_BRIGHTNESS,
    MAX_MAP_KEYS, MAX_PROFILE_VARIANTS, MAX_PROFILES, MAX_SHIFT_KEYS, MAX_TURBO_RATE, MIN_FN_HOLD_MS, MIN_TURBO_RATE,
    PAD_NAME_LEN, PROFILE_NAME_CHARS, PROFILE_NAME_LEN, SCHEMA_VERSION,
};
use heapless::String;
use padii_boards::haute42_cosmox::keys;
use padii_boards::{Board, KeyId, Model};
use padii_core::{Action, MacroKeys, PinMap, Settings};

/// The global settings, resolved.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Global {
    /// The profile slot at boot (0-based).
    pub default_profile: u8,
    /// The theme's settings ID. One that this build does not have means
    /// the default theme (the screen decides).
    pub theme: String<ID_LEN>,
    /// `None`: the theme's own choice (Tiny8 inverts, the others not).
    pub inverted_bar: Option<bool>,
    /// `None`: the theme's own choice.
    pub sidebar: Option<Sidebar>,
    /// Percent.
    pub led_brightness: u8,
    pub fn_hold_ms: u16,
    pub keep_layer_open: bool,
    /// Key → quick function; [`QuickFn::None`] entries are kept, so the
    /// record says that a default was removed.
    pub quick: KeyMap<QuickFn, MAX_MAP_KEYS>,
    pub default_mode: InputMode,
    /// Key → mode at plug-in; `None` entries as in `quick`.
    pub boot_keys: KeyMap<Option<InputMode>, MAX_BOOT_KEYS>,
    /// The effect for every profile; `None`: each profile's own. See
    /// [`crate::resolve_leds`].
    pub led_effect: Option<EffectChoice>,
    /// The colours for every profile; `None`: each profile's own.
    pub led_colours: Option<LedColours>,
    /// The effect of a profile that names none.
    pub effect_fallback: EffectChoice,
    /// The colours of a profile that names none.
    pub colours_fallback: LedColours,
    /// Presses per second of a turbo key.
    pub turbo_rate: u8,
    /// A Fn tap alone cycles the zen mode (with the profile's tap
    /// `turbo`); off: the tap does nothing.
    pub zen_tap: bool,
    /// The pad's name; empty: not set (the default name,
    /// [`crate::pad_name::effective_name`]).
    pub name: String<PAD_NAME_LEN>,
    /// A controller on the host port: off, merge (stored, no effect yet)
    /// or relay.
    pub added: Added,
}

/// A slot's name and cycle flag, resolved.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ProfileMeta {
    /// At most 24 characters (2026-11-11).
    pub name: String<PROFILE_NAME_LEN>,
    /// In the profile cycle.
    pub enabled: bool,
}

/// A profile's content, resolved.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Profile {
    /// Key → action, sorted by key; [`KeyAction::None`] entries kept.
    pub map: KeyMap<KeyAction, MAX_MAP_KEYS>,
    /// The direction stages as chosen; the firmware adapts SOCD to the
    /// host ([`padii_core::SocdMode::for_host`]).
    pub settings: Settings,
    pub fn_tap: KeyAction,
    /// Fn + key → action. Data only until the tap-hold engine (part E).
    pub shift: KeyMap<KeyAction, MAX_SHIFT_KEYS>,
    /// The input mode at plug-in when this profile starts; `None`: the
    /// global default mode (§7.4). A switch to it never re-enumerates.
    pub mode: Option<InputMode>,
    /// The profile's effect; `None`: the global fallback.
    pub led_effect: Option<EffectChoice>,
    /// The profile's colours; `None`: the global fallback.
    pub led_colours: Option<LedColours>,
    /// The keys with turbo on. A key that cannot have turbo
    /// ([`turbo_able`]) is kept here but never runs it.
    pub turbo: KeyBits,
    /// The lights under rumble: the effect, the colour and the blink
    /// (owner, 2026-10-29; field 16, or the old field 12).
    pub rumble: Rumble,
    /// The rumble speed, percent, 0–100 (round 20): the blink rates and
    /// the fast effect's speed.
    pub rumble_speed: u8,
    /// The profile's own key colours (field 17), over `led_colours`;
    /// `None`: not set. See [`crate::leds::keys`].
    pub key_colours: Option<KeyColours>,
    /// The variants that the profile can use (field 18, 2026-11-11), in
    /// the menu's order; the first is the default. Empty: the profile
    /// plays its own macros.
    pub variants: heapless::Vec<u8, MAX_PROFILE_VARIANTS>,
    /// The variant layer's favourites (field 19), each one in
    /// `variants`.
    pub favourites: heapless::Vec<u8, MAX_FAVOURITES>,
    /// The merge's settings (fields 20 to 24, owner 2026-11-13).
    pub added: AddedSettings,
}

/// The four special keys (round 12, owner 2026-10-26): Start, Select
/// (Back), Home and Capture are only for the Fn key's layers and the
/// menu. They never have turbo, and Fn + one of them opens its layer.
pub const SPECIAL_KEYS: [KeyId; 4] = [keys::S2, keys::S1, keys::A1, keys::A2];

/// Whether `key` can have turbo on `model`: a key of the model that is
/// not one of the [`SPECIAL_KEYS`] nor the model's Fn key.
pub fn turbo_able(model: &Model, key: KeyId) -> bool {
    model.key(key).is_some() && !SPECIAL_KEYS.contains(&key) && model.fn_key != Some(key)
}

impl Default for ProfileMeta {
    /// A slot with content and no meta record: no name, in the cycle.
    fn default() -> Self {
        Self { name: String::new(), enabled: true }
    }
}

/// Checks that each key of `map` is on the model, once.
pub(crate) fn check_keys<V, const N: usize>(
    map: &KeyMap<V, N>,
    section: SectionId,
    field: &'static str,
    model: &Model,
) -> Result<(), ConfigError> {
    if let Some((k, _)) = map.iter().find(|(k, _)| model.key(*k).is_none()) {
        return Err(ConfigError::at_key(section, field, k, ErrorKind::KeyNotOnModel));
    }
    if let Some(k) = map.duplicate() {
        return Err(ConfigError::at_key(section, field, k, ErrorKind::KeySetTwice));
    }
    Ok(())
}

/// The entries of `map` that `base` does not have with the same value:
/// what an overlay on `base` needs to give `map` again. `None` when there
/// are none. A key of `base` that `map` lacks cannot be said (an overlay
/// never removes a key); a resolved map has every key of its base.
fn map_diff<V: Clone + PartialEq, const N: usize>(map: &KeyMap<V, N>, base: &KeyMap<V, N>) -> Option<KeyMap<V, N>> {
    let mut out = KeyMap::new();
    for (k, v) in map.iter().filter(|(k, v)| base.get(*k) != Some(*v)) {
        // At most as many entries as `map`.
        let _ = out.set(k, v.clone());
    }
    (!out.is_empty()).then_some(out)
}

/// Checks that each key of `set` is on the model, once.
fn check_set<const N: usize>(
    set: &KeySet<N>,
    section: SectionId,
    field: &'static str,
    model: &Model,
) -> Result<(), ConfigError> {
    if let Some(k) = set.iter().find(|k| model.key(*k).is_none()) {
        return Err(ConfigError::at_key(section, field, k, ErrorKind::KeyNotOnModel));
    }
    if let Some(k) = set.duplicate() {
        return Err(ConfigError::at_key(section, field, k, ErrorKind::KeySetTwice));
    }
    Ok(())
}

/// `Some(v)` when `v` differs from the default `d`.
fn differs<T: PartialEq>(v: T, d: T) -> Option<T> {
    (v != d).then_some(v)
}

/// Lays `over` on `base`, key by key.
fn overlay<V: Clone, const N: usize>(
    base: &mut KeyMap<V, N>,
    over: &KeyMap<V, N>,
    section: SectionId,
    field: &'static str,
) -> Result<(), ConfigError> {
    for (k, v) in over.iter() {
        base.set(k, v.clone()).map_err(|_| {
            ConfigError::new(section, field, ErrorKind::TooMany { max: u16::try_from(N).unwrap_or(u16::MAX) })
        })?;
    }
    Ok(())
}

pub(crate) fn text<const N: usize>(
    t: &WireText<N>,
    section: SectionId,
    field: &'static str,
) -> Result<String<N>, ConfigError> {
    match t {
        WireText::Ok(s) => Ok(s.clone()),
        WireText::TooLong(_) => {
            Err(ConfigError::new(section, field, ErrorKind::TooLong { max: u16::try_from(N).unwrap_or(u16::MAX) }))
        }
    }
}

fn range<T: Copy + Into<u32>>(v: T, min: T, max: T, section: SectionId, field: &'static str) -> Result<T, ConfigError> {
    let (x, lo, hi) = (v.into(), min.into(), max.into());
    if x < lo || x > hi {
        return Err(ConfigError::new(section, field, ErrorKind::OutOfRange { min: lo, max: hi }));
    }
    Ok(v)
}

/// A mode at plug-in (the global `default_mode`, a profile's `mode`):
/// never learn mode, which has no control channel and no Fn layer, so
/// nothing could set it back (owner, 2026-10-28). A boot key and a
/// one-boot `SetMode` can still pick learn mode.
fn not_learn(m: InputMode, section: SectionId, field: &'static str) -> Result<InputMode, ConfigError> {
    match m {
        InputMode::Learn => Err(ConfigError::new(section, field, ErrorKind::LearnAtPlugIn)),
        InputMode::XInput
        | InputMode::Hid
        | InputMode::Keyboard
        | InputMode::Switch
        | InputMode::SwitchPro
        | InputMode::XInputPlus
        | InputMode::Switch2Pro
        | InputMode::Ps3 => Ok(m),
    }
}

/// The model of a [`ModelRecord`]: the board's default model when unset.
pub fn resolve_model(rec: &ModelRecord, board: &Board) -> Result<&'static Model, ConfigError> {
    let s = SectionId::Model;
    match &rec.model_id {
        None => Ok(board.default_model),
        Some(t) => {
            let id = text(t, s, "id")?;
            board.model(&id).ok_or(ConfigError::new(s, "id", ErrorKind::UnknownModel))
        }
    }
}

impl ModelRecord {
    pub fn for_model(model: &Model) -> Self {
        Self { schema: Some(SCHEMA_VERSION), model_id: WireText::new(model.id) }
    }
}

impl GlobalRecord {
    /// Checks the record against the model and fills in the defaults.
    pub fn resolve(&self, model: &Model) -> Result<Global, ConfigError> {
        let s = SectionId::Global;
        let mut g = factory_global(model);
        if let Some(n) = self.default_profile {
            #[allow(clippy::cast_possible_truncation, reason = "MAX_PROFILES is 16")]
            let last = MAX_PROFILES as u8 - 1;
            g.default_profile = range(n, 0, last, s, "default_profile")?;
        }
        if let Some(t) = &self.theme {
            g.theme = text(t, s, "theme")?;
        }
        if self.inverted_bar.is_some() {
            g.inverted_bar = self.inverted_bar;
        }
        if self.sidebar.is_some() {
            g.sidebar = self.sidebar;
        }
        if let Some(b) = self.led_brightness {
            g.led_brightness = range(b, 0, MAX_LED_BRIGHTNESS, s, "led_brightness")?;
        }
        if let Some(ms) = self.fn_hold_ms {
            g.fn_hold_ms = range(ms, MIN_FN_HOLD_MS, MAX_FN_HOLD_MS, s, "fn_hold_ms")?;
        }
        if let Some(k) = self.keep_layer_open {
            g.keep_layer_open = k;
        }
        if let Some(q) = &self.quick {
            check_keys(q, s, "quick", model)?;
            for (k, f) in q.iter() {
                if let QuickFn::Favorite(slot) = f
                    && *slot as usize >= MAX_PROFILES
                {
                    #[allow(clippy::cast_possible_truncation, reason = "MAX_PROFILES is 16")]
                    let max = MAX_PROFILES as u32 - 1;
                    return Err(ConfigError::at_key(s, "quick", k, ErrorKind::OutOfRange { min: 0, max }));
                }
            }
            overlay(&mut g.quick, q, s, "quick")?;
        }
        if let Some(m) = self.default_mode {
            g.default_mode = not_learn(m, s, "default_mode")?;
        }
        if let Some(b) = &self.boot_keys {
            check_keys(b, s, "boot_keys", model)?;
            overlay(&mut g.boot_keys, b, s, "boot_keys")?;
        }
        // The old fields first; a new field at the same level wins.
        if let Some((e, c)) = self.leds.map(|l| l.split(s, "leds")).transpose()?.flatten() {
            (g.led_effect, g.led_colours) = (Some(e), Some(c));
        }
        if let Some((e, c)) = self.led_fallback.map(|l| l.split(s, "led_fallback")).transpose()? {
            (g.effect_fallback, g.colours_fallback) = (e, c);
        }
        if let Some(e) = self.led_effect {
            g.led_effect = Some(EffectChoice::Effect(e).check(s, "led_effect")?);
        }
        if let Some(c) = self.led_colours {
            g.led_colours = Some(c.check(s, "led_colours")?);
        }
        if let Some(e) = self.effect_fallback {
            g.effect_fallback = EffectChoice::Effect(e).check(s, "effect_fallback")?;
        }
        if let Some(c) = self.colours_fallback {
            g.colours_fallback = c.check(s, "colours_fallback")?;
        }
        if let Some(r) = self.turbo_rate {
            g.turbo_rate = range(r, MIN_TURBO_RATE, MAX_TURBO_RATE, s, "turbo_rate")?;
        }
        if let Some(z) = self.zen_tap {
            g.zen_tap = z;
        }
        if let Some(t) = &self.name {
            g.name = text(t, s, "name")?;
        }
        if let Some(a) = self.added {
            g.added = a;
        }
        Ok(g)
    }
}

impl Global {
    /// The full record.
    pub fn to_record(&self) -> GlobalRecord {
        GlobalRecord {
            schema: Some(SCHEMA_VERSION),
            default_profile: Some(self.default_profile),
            theme: Some(WireText::Ok(self.theme.clone())),
            inverted_bar: self.inverted_bar,
            sidebar: self.sidebar,
            led_brightness: Some(self.led_brightness),
            fn_hold_ms: Some(self.fn_hold_ms),
            keep_layer_open: Some(self.keep_layer_open),
            quick: Some(self.quick.clone()),
            default_mode: Some(self.default_mode),
            boot_keys: Some(self.boot_keys.clone()),
            // Unset at the default: the factory record (a wire fixture)
            // is the same as before the field (round 12).
            turbo_rate: differs(self.turbo_rate, DEFAULT_TURBO_RATE),
            // The same (round 15).
            zen_tap: differs(self.zen_tap, DEFAULT_ZEN_TAP),
            // Unset when not set (2026-11-02): the factory record stays
            // the same bytes.
            name: self.name_field(),
            // Unset at the default (2026-11-08): the factory record stays
            // the same bytes.
            added: differs(self.added, Added::Off),
            // Unset at the default; the old fields only for a preset's old
            // effect (`leds::old`).
            ..self.led_fields(&factory_led_defaults())
        }
    }

    /// Field 19: set only when the pad has a name (empty is not set).
    fn name_field(&self) -> Option<WireText<PAD_NAME_LEN>> {
        (!self.name.is_empty()).then(|| WireText::Ok(self.name.clone()))
    }

    /// The LED fields of a record (full or sparse: the same, as the
    /// factory sets none of them): the new fields, unset at the default,
    /// and an old one only where an effect is a preset's old one.
    fn led_fields(&self, d: &(EffectChoice, LedColours)) -> GlobalRecord {
        let (old, led_colours) = old_ref_for(self.led_effect, self.led_colours);
        let (old_fallback, fallback_colours) = old_ref_for(Some(self.effect_fallback), Some(self.colours_fallback));
        GlobalRecord {
            leds: old.map(OldLedSetting::Custom),
            led_fallback: old_fallback.map(OldLedRef::Custom),
            led_effect: self.led_effect.and_then(new_effect),
            led_colours,
            effect_fallback: differs(self.effect_fallback, d.0).and_then(new_effect),
            // With the old field, any other colours are written (the old
            // field gives the preset's).
            colours_fallback: if old_fallback.is_some() {
                fallback_colours
            } else {
                fallback_colours.and_then(|c| differs(c, d.1))
            },
            ..GlobalRecord::default()
        }
    }

    /// The record a save writes: only what differs from the model's
    /// factory globals (see the module notes).
    pub fn to_sparse_record(&self, model: &Model) -> GlobalRecord {
        let d = factory_global(model);
        GlobalRecord {
            schema: Some(SCHEMA_VERSION),
            default_profile: differs(self.default_profile, d.default_profile),
            theme: differs(&self.theme, &d.theme).map(|t| WireText::Ok(t.clone())),
            // Unset is "the theme's own", the factory choice.
            inverted_bar: self.inverted_bar,
            sidebar: self.sidebar,
            led_brightness: differs(self.led_brightness, d.led_brightness),
            fn_hold_ms: differs(self.fn_hold_ms, d.fn_hold_ms),
            keep_layer_open: differs(self.keep_layer_open, d.keep_layer_open),
            quick: map_diff(&self.quick, &d.quick),
            default_mode: differs(self.default_mode, d.default_mode),
            boot_keys: map_diff(&self.boot_keys, &d.boot_keys),
            turbo_rate: differs(self.turbo_rate, d.turbo_rate),
            zen_tap: differs(self.zen_tap, d.zen_tap),
            name: self.name_field(),
            added: differs(self.added, d.added),
            ..self.led_fields(&(d.effect_fallback, d.colours_fallback))
        }
    }

    /// The input mode for the keys held at plug-in (§7.4): one boot key
    /// held gives its mode; none, or several at once, the default mode.
    /// Keys that are not boot keys do not count.
    pub fn boot_mode(&self, held: impl Fn(KeyId) -> bool) -> InputMode {
        let mut chosen = None;
        for (key, mode) in self.boot_keys.iter() {
            if let Some(mode) = mode
                && held(key)
            {
                if chosen.is_some() {
                    return self.default_mode;
                }
                chosen = Some(*mode);
            }
        }
        chosen.unwrap_or(self.default_mode)
    }
}

impl ProfileMetaRecord {
    /// Checks the record and fills in the defaults ([`ProfileMeta::default`]).
    pub fn resolve(&self, slot: u8) -> Result<ProfileMeta, ConfigError> {
        let s = SectionId::ProfileMeta(slot);
        let mut m = ProfileMeta::default();
        if let Some(t) = &self.name {
            m.name = text(t, s, "name")?;
            if char_count(&m.name) > PROFILE_NAME_CHARS {
                #[allow(clippy::cast_possible_truncation, reason = "PROFILE_NAME_CHARS is 24")]
                let max = PROFILE_NAME_CHARS as u16;
                return Err(ConfigError::new(s, "name", ErrorKind::TooManyChars { max }));
            }
        }
        if let Some(e) = self.enabled {
            m.enabled = e;
        }
        Ok(m)
    }
}

impl ProfileMeta {
    pub fn to_record(&self) -> ProfileMetaRecord {
        ProfileMetaRecord {
            schema: Some(SCHEMA_VERSION),
            name: Some(WireText::Ok(self.name.clone())),
            enabled: Some(self.enabled),
        }
    }

    /// The record a save writes: only what differs from
    /// [`ProfileMeta::default`] (what a meta record is laid over).
    pub fn to_sparse_record(&self) -> ProfileMetaRecord {
        let d = ProfileMeta::default();
        ProfileMetaRecord {
            schema: Some(SCHEMA_VERSION),
            name: differs(&self.name, &d.name).map(|n| WireText::Ok(n.clone())),
            enabled: differs(self.enabled, d.enabled),
        }
    }
}

impl ProfileRecord {
    /// Checks the record against the model and lays it over the model's
    /// factory profile.
    pub fn resolve(&self, slot: Slot, model: &Model) -> Result<Profile, ConfigError> {
        let s = slot.content();
        let mut p = factory_default(model);
        if let Some(m) = &self.map {
            check_keys(m, s, "map", model)?;
            overlay(&mut p.map, m, s, "map")?;
        }
        if let Some(v) = self.socd {
            p.settings.socd = v.into();
        }
        if let Some(v) = self.dpad_mode {
            p.settings.dpad_mode = v.into();
        }
        if let Some(v) = self.four_way {
            p.settings.four_way = v;
        }
        if let Some(v) = self.invert_x {
            p.settings.invert_x = v;
        }
        if let Some(v) = self.invert_y {
            p.settings.invert_y = v;
        }
        if let Some(v) = self.fn_tap {
            p.fn_tap = v;
        }
        if let Some(m) = &self.shift {
            check_keys(m, s, "shift", model)?;
            overlay(&mut p.shift, m, s, "shift")?;
        }
        if let Some(m) = self.mode {
            p.mode = Some(not_learn(m, s, "mode")?);
        }
        // The old field first; a new field wins (`leds::old`).
        if let Some((e, c)) = self.leds.map(|l| l.split(s, "leds")).transpose()? {
            (p.led_effect, p.led_colours) = (Some(e), Some(c));
        }
        if let Some(e) = self.led_effect {
            p.led_effect = Some(EffectChoice::Effect(e).check(s, "led_effect")?);
        }
        if let Some(c) = self.led_colours {
            p.led_colours = Some(c.check(s, "led_colours")?);
        }
        if let Some(t) = &self.turbo {
            check_set(t, s, "turbo", model)?;
            let mut bits = KeyBits::new();
            for k in t.iter() {
                let max = u32::from(KeyBits::LIMIT) - 1;
                bits.insert(k)
                    .map_err(|k| ConfigError::at_key(s, "turbo", k, ErrorKind::OutOfRange { min: 0, max }))?;
            }
            p.turbo = bits;
        }
        // The old field first; the new one wins (`leds::rumble::old`).
        if let Some(r) = self.rumble_leds {
            p.rumble = r.check(s, "rumble_leds")?.to_rumble();
        }
        if let Some(r) = &self.rumble {
            p.rumble = r.resolve(s, "rumble")?;
        }
        if let Some(v) = self.rumble_speed {
            if v > MAX_RUMBLE_SPEED {
                let max = u32::from(MAX_RUMBLE_SPEED);
                return Err(ConfigError::new(s, "rumble_speed", ErrorKind::OutOfRange { min: 0, max }));
            }
            p.rumble_speed = v;
        }
        if let Some(k) = &self.key_colours {
            p.key_colours = k.resolve(s, model)?;
        }
        if let Some(v) = &self.variants {
            if v.duplicate().is_some() {
                return Err(ConfigError::new(s, "variants", ErrorKind::Twice));
            }
            p.variants = v.0.clone();
        }
        if let Some(f) = &self.favourites {
            if f.duplicate().is_some() {
                return Err(ConfigError::new(s, "favourites", ErrorKind::Twice));
            }
            if f.0.iter().any(|id| !p.variants.contains(id)) {
                return Err(ConfigError::new(s, "favourites", ErrorKind::NotInList));
            }
            p.favourites = f.0.clone();
        }
        self.resolve_added(s, &mut p.added)?;
        Ok(p)
    }

    /// Fields 20 to 24, the merge (owner, 2026-11-13), over `a`.
    fn resolve_added(&self, s: SectionId, a: &mut AddedSettings) -> Result<(), ConfigError> {
        if let Some(v) = self.added_buttons {
            a.buttons = v;
        }
        if let Some(v) = self.added_sticks {
            a.sticks = v;
        }
        if let Some(v) = self.added_dead_zone {
            if v > MAX_ADDED_DEAD_ZONE {
                let max = u32::from(MAX_ADDED_DEAD_ZONE);
                return Err(ConfigError::new(s, "added_dead_zone", ErrorKind::OutOfRange { min: 0, max }));
            }
            a.dead_zone = v;
        }
        if let Some(v) = self.added_gyro {
            a.gyro = v;
        }
        if let Some(v) = self.added_rumble {
            a.rumble = v;
        }
        Ok(())
    }
}

impl Profile {
    /// The pin map and the direction settings that `padii_core::Pipeline`
    /// runs. Keys are turned into GPIOs through the model; a key that the
    /// model does not have is left out (`resolve` refuses those).
    pub fn to_runtime(&self, model: &Model) -> (PinMap, Settings) {
        let mut pins = PinMap::empty();
        for (k, a) in self.map.iter() {
            if let Some(key) = model.key(k) {
                pins = pins.with(key.gpio as usize, a.action());
            }
        }
        (pins, self.settings)
    }

    /// Lays the key map overlay of the active variant `v` over this
    /// profile (owner, 2026-11-24, configuration §7.1.2): each entry of
    /// its `map` replaces this profile's action for that key, and each
    /// entry of its `shift` does the same in the shift layer. The other
    /// keys, SOCD, the D-pad mode and the Fn tap stay the profile's.
    ///
    /// An entry that [`VariantRecord::check_model`] refuses is skipped:
    /// a key that is not on `model`, or its Fn key. So is a shift entry
    /// over a full shift layer. A host uses this to show the merged map.
    pub fn lay_variant(&mut self, v: &VariantRecord, model: &Model) {
        self.lay_overlay(&v.map, &v.shift, model);
    }

    /// [`Self::lay_variant`] with the two maps only: for a caller that
    /// keeps the overlay and not the whole variant record.
    pub fn lay_overlay(
        &mut self,
        map: &KeyMap<KeyAction, MAX_MAP_KEYS>,
        shift: &KeyMap<KeyAction, MAX_SHIFT_KEYS>,
        model: &Model,
    ) {
        let fits = |k: KeyId| model.key(k).is_some() && model.fn_key != Some(k);
        for (k, a) in map.iter().filter(|(k, _)| fits(*k)) {
            // A key of the model is in a resolved map: `set` replaces it.
            let _ = self.map.set(k, *a);
        }
        for (k, a) in shift.iter().filter(|(k, _)| fits(*k)) {
            // Over a full layer of other keys: skipped (above).
            let _ = self.shift.set(k, *a);
        }
    }

    /// The shift layer as the pipeline runs it (Fn + key, §7.4): `base`
    /// (the profile's pin map) with each shift entry laid over it. A key
    /// with no entry toggles its turbo (round 12), so it gives nothing,
    /// as `none`, `turbo` and the system actions do; the special keys and
    /// the Fn key, which cannot have turbo, keep their normal action.
    pub fn shift_map(&self, model: &Model, base: &PinMap) -> PinMap {
        let mut pins = *base;
        for key in model.keys {
            if turbo_able(model, key.id) && self.shift.get(key.id).is_none() {
                pins = pins.with(key.gpio as usize, Action::None);
            }
        }
        for (k, a) in self.shift.iter() {
            if let Some(key) = model.key(k) {
                pins = pins.with(key.gpio as usize, a.action());
            }
        }
        pins
    }

    /// The macro keys as the player runs them (decision 2026-11-10): the
    /// keys with `Macro(n)` in the map, and in the shift layer as
    /// [`Self::shift_map`] lays it: a shift entry, else the map's action
    /// on a key that keeps it there (a special key, the Fn key). An index
    /// of 16 or more is no macro key.
    pub fn macro_keys(&self, model: &Model) -> MacroKeys {
        let index = |a: &KeyAction| match a {
            KeyAction::Macro(n) => Some(*n),
            _ => None,
        };
        let mut keys = MacroKeys::NONE;
        for (k, a) in self.map.iter() {
            if let Some(key) = model.key(k) {
                let (pin, n) = (usize::from(key.gpio), index(a));
                keys = keys.with_game(pin, n);
                if !turbo_able(model, k) && self.shift.get(k).is_none() {
                    keys = keys.with_shift(pin, n);
                }
            }
        }
        for (k, a) in self.shift.iter() {
            if let Some(key) = model.key(k) {
                keys = keys.with_shift(usize::from(key.gpio), index(a));
            }
        }
        keys
    }

    /// Whether Fn + `key` toggles the key's turbo (round 12): a key that
    /// can have turbo, with no shift entry or a `turbo` one. Any other
    /// entry (a button, a direction, `none`, a system action) keeps its
    /// meaning.
    pub fn fn_toggles_turbo(&self, model: &Model, key: KeyId) -> bool {
        turbo_able(model, key) && matches!(self.shift.get(key), None | Some(KeyAction::Turbo))
    }

    /// The GPIOs (a mask) whose Fn + key toggles turbo.
    pub fn turbo_toggle_pins(&self, model: &Model) -> u64 {
        model.keys.iter().filter(|k| self.fn_toggles_turbo(model, k.id)).fold(0, |m, k| m | 1u64 << k.gpio)
    }

    /// The GPIOs (a mask) that run turbo: the turbo keys that can have it.
    pub fn turbo_pins(&self, model: &Model) -> u64 {
        self.turbo
            .iter()
            .filter(|k| turbo_able(model, *k))
            .filter_map(|k| model.key(k))
            .fold(0, |m, k| m | 1u64 << k.gpio)
    }

    /// Turns `key`'s turbo on or off; the new state. `None` (no change)
    /// for a key that cannot have turbo (or a key ID of 64 or more).
    pub fn toggle_turbo(&mut self, model: &Model, key: KeyId) -> Option<bool> {
        if !turbo_able(model, key) {
            return None;
        }
        if self.turbo.remove(key) {
            return Some(false);
        }
        self.turbo.insert(key).ok().map(|()| true)
    }

    /// The full record.
    pub fn to_record(&self) -> ProfileRecord {
        let s = self.settings;
        ProfileRecord {
            schema: Some(SCHEMA_VERSION),
            map: Some(self.map.clone()),
            socd: Some(s.socd.into()),
            dpad_mode: Some(s.dpad_mode.into()),
            four_way: Some(s.four_way),
            invert_x: Some(s.invert_x),
            invert_y: Some(s.invert_y),
            fn_tap: Some(self.fn_tap),
            shift: Some(self.shift.clone()),
            // Not set stays not set: the factory profile's record (and
            // its hash) is the same as before the field existed.
            mode: self.mode,
            // Unset stays unset: "the global fallback" is a choice. The
            // old field only for a preset's old effect (`leds::old`).
            leds: self.old_leds(),
            led_effect: self.led_effect.and_then(new_effect),
            led_colours: old_ref_for(self.led_effect, self.led_colours).1,
            // None is unset: the factory record and its hash are as
            // before the field (round 12).
            turbo: (!self.turbo.is_empty()).then(|| self.turbo.to_set()),
            // The old field is read only (`leds::rumble::old`).
            rumble_leds: None,
            // Unset at the default: the factory record and its hash are
            // as before the field (round 20).
            rumble_speed: differs(self.rumble_speed, DEFAULT_RUMBLE_SPEED),
            // Unset at the default (Blink, no colour, Both): the factory
            // record and its hash are as before the field.
            rumble: differs(self.rumble, Rumble::DEFAULT).map(Rumble::to_record),
            // Unset stays unset: the factory record and its hash are as
            // before the field.
            key_colours: self.key_colours.clone(),
            // Empty is unset (2026-11-11): the factory record and its
            // hash are as before the fields.
            variants: self.variants_field(),
            favourites: self.favourites_field(),
            // Unset at the default (2026-11-13): the factory record and its
            // hash are as before the fields.
            ..self.added_fields(&AddedSettings::DEFAULT)
        }
    }

    /// Fields 20 to 24: each one set only where it differs from `d`.
    fn added_fields(&self, d: &AddedSettings) -> ProfileRecord {
        let a = &self.added;
        ProfileRecord {
            added_buttons: differs(a.buttons, d.buttons),
            added_sticks: differs(a.sticks, d.sticks),
            added_dead_zone: differs(a.dead_zone, d.dead_zone),
            added_gyro: differs(a.gyro, d.gyro),
            added_rumble: differs(a.rumble, d.rumble),
            ..ProfileRecord::default()
        }
    }

    /// Field 18: set only when the list has an ID.
    fn variants_field(&self) -> Option<IdList<MAX_PROFILE_VARIANTS>> {
        (!self.variants.is_empty()).then(|| IdList(self.variants.clone()))
    }

    /// Field 19: set only when the list has an ID.
    fn favourites_field(&self) -> Option<IdList<MAX_FAVOURITES>> {
        (!self.favourites.is_empty()).then(|| IdList(self.favourites.clone()))
    }

    /// The profile takes its macros from a variant (2026-11-11): it has a
    /// `variants` list.
    pub fn uses_variants(&self) -> bool {
        !self.variants.is_empty()
    }

    /// The default variant: the first of the list.
    pub fn default_variant(&self) -> Option<u8> {
        self.variants.first().copied()
    }

    /// Adds `id` to the favourites, or takes it out; the new state (`None`:
    /// no change, an ID not in `variants` or a full list).
    pub fn toggle_favourite(&mut self, id: u8) -> Option<bool> {
        if let Some(i) = self.favourites.iter().position(|f| *f == id) {
            self.favourites.remove(i);
            return Some(false);
        }
        if !self.variants.contains(&id) {
            return None;
        }
        self.favourites.push(id).ok().map(|()| true)
    }

    /// The record a save writes: only what differs from the model's
    /// factory profile (see the module notes). The profile hash stays the
    /// full record's.
    pub fn to_sparse_record(&self, model: &Model) -> ProfileRecord {
        let d = factory_default(model);
        let (s, ds) = (self.settings, d.settings);
        ProfileRecord {
            schema: Some(SCHEMA_VERSION),
            map: map_diff(&self.map, &d.map),
            socd: differs(s.socd, ds.socd).map(Into::into),
            dpad_mode: differs(s.dpad_mode, ds.dpad_mode).map(Into::into),
            four_way: differs(s.four_way, ds.four_way),
            invert_x: differs(s.invert_x, ds.invert_x),
            invert_y: differs(s.invert_y, ds.invert_y),
            fn_tap: differs(self.fn_tap, d.fn_tap),
            shift: map_diff(&self.shift, &d.shift),
            // The factory profile has neither: unset is the default.
            mode: self.mode,
            leds: self.old_leds(),
            led_effect: self.led_effect.and_then(new_effect),
            led_colours: old_ref_for(self.led_effect, self.led_colours).1,
            // The factory profile has none.
            turbo: (!self.turbo.is_empty()).then(|| self.turbo.to_set()),
            rumble_leds: None,
            rumble_speed: differs(self.rumble_speed, d.rumble_speed),
            rumble: differs(self.rumble, d.rumble).map(Rumble::to_record),
            // The factory profile has none.
            key_colours: self.key_colours.clone(),
            variants: self.variants_field(),
            favourites: self.favourites_field(),
            ..self.added_fields(&d.added)
        }
    }

    /// The open codes are known to this firmware (owner, 2026-10-29): the
    /// channel's `Apply` refuses a write with a rumble effect or colour
    /// code that this build does not have. Loading a record does not
    /// check it, so a code from a newer firmware stays after a downgrade.
    ///
    /// A macro index of 16 or more in the key map or the shift layer is
    /// refused the same way (decision 2026-11-10): no section holds it.
    pub fn check_codes(&self, section: SectionId) -> Result<(), ConfigError> {
        self.rumble.check_codes(section)?;
        // MAX_MACROS is 16: it always fits.
        let max = u32::try_from(crate::MAX_MACROS).unwrap_or(u32::MAX) - 1;
        let map = self.map.iter().map(|(k, a)| ("map", k, a));
        let shift = self.shift.iter().map(|(k, a)| ("shift", k, a));
        for (field, k, a) in map.chain(shift) {
            if let KeyAction::Macro(n) = a
                && usize::from(*n) >= crate::MAX_MACROS
            {
                return Err(ConfigError::at_key(section, field, k, ErrorKind::OutOfRange { min: 0, max }));
            }
        }
        Ok(())
    }

    /// The old field, only for a preset's old effect.
    fn old_leds(&self) -> Option<OldLedRef> {
        old_ref_for(self.led_effect, self.led_colours).0.map(OldLedRef::Custom)
    }

    /// The profile hash (§8.10): the CRC-32 of the full record with no
    /// schema version, as [`to_record`](Self::to_record) encodes it. The
    /// name and the cycle flag are another section, so a rename does not
    /// change it. The maps are sorted by key, so the same profile always
    /// gives the same hash, however a host ordered its write.
    pub fn content_hash(&self) -> u32 {
        let rec = ProfileRecord { schema: None, ..self.to_record() };
        let mut crc = Crc32::new();
        match minicbor::encode(&rec, &mut crc) {
            Ok(()) => crc.finish(),
            Err(e) => match e.into_write() {
                Some(never) => match never {},
                // The record holds no text, so nothing fails to encode.
                None => unreachable!(),
            },
        }
    }
}

/// The factory fallback: `Pressed` at 50, the default colours.
fn factory_led_defaults() -> (EffectChoice, LedColours) {
    (EffectChoice::DEFAULT, LedColours::Default)
}

/// A new effect field's value: an effect, not a preset's old one.
fn new_effect(e: EffectChoice) -> Option<crate::leds::EffectSpeed> {
    match e {
        EffectChoice::Effect(e) => Some(e),
        EffectChoice::OfPreset(_) => None,
    }
}

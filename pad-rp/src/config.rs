//! The config at run time (M2 part D, configuration §7.1, §7.4): the
//! boot load, the input mode at plug-in, the config in RAM, and what the
//! input loop runs.
//!
//! - **Boot** ([`boot`]): the global settings, then the starting
//!   profile's name and content, from the store. A section that is
//!   missing (an empty or a foreign region) or that does not decode or
//!   validate is the factory default of `padii-config`, with an [`Issue`]
//!   for the log; nothing panics. The factory default is the M1 compiled
//!   profile ([`crate::profile`]; a host test holds them equal).
//! - **The mode at plug-in** ([`plug_in_mode`]): a boot key held, then
//!   the starting profile's mode, then the global default mode.
//! - **The config in RAM** ([`Config`]): the globals and the active
//!   profile, the `config_gen` counter, and the same three as the flash
//!   has them (the baseline): a section is unsaved when it differs from
//!   its baseline, so a change and its undo leave nothing to save
//!   (round 11). Core 1 owns it after boot (`config_service`); a save
//!   encodes the changed sections from it ([`Config::encode`]).
//! - **What the input loop runs** ([`Runtime`]): the `PinMap` and the
//!   `Settings` (SOCD adapted to the host), the turbo keys and rate, the
//!   Fn key's setup, the macro keys, swapped in between passes. The
//!   macros themselves go to core 0 on their own route
//!   (`config_service::post_macros`).
//!
//! Pure: no hardware types. The host tests in `pad-rp/host-tests`
//! include this file.

use crate::board::keys;
use crate::mode::Mode;
use crate::profile;
use embedded_storage_async::nor_flash::MultiwriteNorFlash;
use padii_boards::Model;
use padii_config::{
    CodecError, ConfigError, Global, GlobalRecord, InputMode, KeyAction, MAX_PROFILES, MAX_SECTION_LEN, Profile,
    ProfileMeta, ProfileMetaRecord, ProfileRecord, Record, SCHEMA_VERSION, SectionId, Slot, decode_section,
    encode_section, factory_default, factory_global, factory_meta,
};
use padii_core::{FnSetup, MacroKeys, PinMap, PinSample, Pipeline, Settings, SystemKeys};
use padii_store::Store;

/// The schema's input mode of a firmware mode.
pub const fn input_mode_of(m: Mode) -> InputMode {
    match m {
        Mode::XInput => InputMode::XInput,
        Mode::Hid => InputMode::Hid,
        Mode::Keyboard => InputMode::Keyboard,
        Mode::Switch => InputMode::Switch,
        Mode::Learn => InputMode::Learn,
        Mode::SwitchPro => InputMode::SwitchPro,
        Mode::XInputPlus => InputMode::XInputPlus,
        Mode::Switch2Pro => InputMode::Switch2Pro,
        Mode::Ps3 => InputMode::Ps3,
    }
}

/// The firmware's mode of a schema input mode.
pub const fn mode_of(m: InputMode) -> Mode {
    match m {
        InputMode::XInput => Mode::XInput,
        InputMode::Hid => Mode::Hid,
        InputMode::Keyboard => Mode::Keyboard,
        InputMode::Switch => Mode::Switch,
        InputMode::Learn => Mode::Learn,
        InputMode::SwitchPro => Mode::SwitchPro,
        InputMode::XInputPlus => Mode::XInputPlus,
        InputMode::Switch2Pro => Mode::Switch2Pro,
        InputMode::Ps3 => Mode::Ps3,
    }
}

// --- what the input loop runs --------------------------------------------

/// The fallback combo's hold time (configuration §7.4): on a model with
/// no Fn key, S1 + S2 and no other key, held this long, open the system
/// layer. Shorter than the BOOTSEL hotkey (S1 + S2 + A1, 2 s); with A1
/// held too the combo does not count.
pub const FALLBACK_COMBO_MS: u64 = 1000;

/// The active profile as the pipeline runs it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Runtime {
    pub pin_map: PinMap,
    /// The shift layer: the pin map with the profile's Fn + key entries
    /// laid over it.
    pub shift_map: PinMap,
    /// SOCD already adapted to the host of the running mode.
    pub settings: Settings,
    /// The Fn key, the fallback combo and the tap action.
    pub fn_setup: FnSetup,
    /// The pins whose shift-layer action is a system action (SOCD cycle,
    /// profile next, …: [`padii_config::KeyAction::is_system`]). The shift
    /// map gives them nothing; core 0 hands a press of one in the shift
    /// layer to the config service, which runs it on the config.
    pub shift_system: u64,
    /// The pins whose Fn + key toggles their turbo (round 12: no shift
    /// entry, or `turbo`; never the special keys nor Fn). Handed to the
    /// config service as the system actions are.
    pub shift_turbo: u64,
    /// The pins with turbo on, and the rate (presses per second).
    pub turbo_pins: u64,
    pub turbo_rate: u8,
    /// A Fn tap cycles the zen mode (the profile's tap is `turbo`, the
    /// factory one, and the global `zen_tap` is on, round 15).
    pub zen_tap: bool,
    /// The keys that start a macro (decision 2026-11-10), in the map and
    /// in the shift layer.
    pub macro_keys: MacroKeys,
    /// The profile's merge settings (2026-11-13): padii-core's part, the
    /// motion and the rumble back. Learn mode does not merge.
    pub merge: padii_core::merge::Setup,
    pub merge_gyro: bool,
    pub merge_rumble: bool,
}

impl Runtime {
    /// `profile` in the running `mode`: learn mode has no map (the report
    /// is the pins) and no Fn key (every key reaches the host, the Fn key
    /// too), and SOCD "off" becomes neutral where the host needs clean
    /// directions ([`Mode::host_needs_clean_socd`]).
    pub fn of(global: &Global, profile: &Profile, model: &Model, mode: Mode) -> Self {
        let (pin_map, settings) = profile.to_runtime(model);
        let settings = Settings { socd: settings.socd.for_host(mode.host_needs_clean_socd()), ..settings };
        if mode == Mode::Learn {
            let none = profile::LEARN_PIN_MAP;
            return Self {
                pin_map: none,
                shift_map: none,
                settings,
                fn_setup: FnSetup::NONE,
                shift_system: 0,
                shift_turbo: 0,
                turbo_pins: 0,
                turbo_rate: global.turbo_rate,
                zen_tap: false,
                macro_keys: MacroKeys::NONE,
                merge: NO_MERGE,
                merge_gyro: false,
                merge_rumble: false,
            };
        }
        let shift_map = profile.shift_map(model, &pin_map);
        let shift_system = profile
            .shift
            .iter()
            .filter(|(_, a)| a.is_system())
            .filter_map(|(k, _)| model.key(k))
            .fold(0u64, |m, k| m | 1u64 << k.gpio);
        Self {
            pin_map,
            shift_map,
            settings,
            fn_setup: fn_setup(global, profile, model),
            shift_system,
            shift_turbo: profile.turbo_toggle_pins(model),
            turbo_pins: profile.turbo_pins(model),
            turbo_rate: global.turbo_rate,
            zen_tap: profile.fn_tap == KeyAction::Turbo && global.zen_tap,
            macro_keys: profile.macro_keys(model),
            merge: profile.added.to_core(),
            merge_gyro: profile.added.gyro,
            merge_rumble: profile.added.rumble,
        }
    }

    /// Puts this into the input loop between two passes. The pipeline's
    /// state (the debounce times, the SOCD and 4-way press orders, the
    /// phases of the keys that keep turbo) stays, so a key held across a
    /// switch is not seen to bounce; the Fn key's state and an open Fn
    /// layer stay too. Each key held now keeps its action and its turbo
    /// until it is released (a latched key, design §6.4, owner
    /// 2026-11-02).
    ///
    /// A change of the maps or of the macro keys stops the macro that
    /// plays and drops a kept press (owner, 2026-11-10). Another change
    /// (SOCD, a global setting) lets it play on. New macros stop it too,
    /// when core 0 takes them.
    pub fn apply(&self, pipeline: &mut Pipeline, pin_map: &mut PinMap, shift_map: &mut PinMap, keys: &mut SystemKeys) {
        if self.pin_map != *pin_map || self.shift_map != *shift_map {
            pipeline.macros.stop();
        }
        pipeline.macros.set_keys(self.macro_keys);
        pipeline.latch(pin_map, shift_map);
        *pin_map = self.pin_map;
        *shift_map = self.shift_map;
        pipeline.settings = self.settings;
        pipeline.turbo.set(self.turbo_pins, self.turbo_rate);
        pipeline.merge.setup = self.merge;
        keys.setup = self.fn_setup;
    }
}

/// The merge's setup of learn mode: nothing joins.
const NO_MERGE: padii_core::merge::Setup =
    padii_core::merge::Setup { buttons: false, sticks: padii_core::merge::Sticks::Off, dead_zone: 0 };

/// The Fn key's setup in a game mode: the model's Fn key, or on a model
/// with none the fallback combo S1 + S2; the entry keys Start (S2), Home
/// (A1), Select (S1) and Capture (A2) (configuration §7.4); the hold time is
/// the global setting; a tap is a release within [`padii_core::fnkey::TAP_MAX_US`];
/// the tap's pulse is the profile's tap action (`turbo`, the factory
/// one, pulses nothing: it is the zen cycle, [`Runtime::zen_tap`]).
pub fn fn_setup(global: &Global, profile: &Profile, model: &Model) -> FnSetup {
    let pin = |k| model.key(k).map_or(0, |k| 1u64 << k.gpio);
    let fn_pin = model.fn_key.map_or(0, pin);
    let combo = if fn_pin == 0 { pin(keys::S1) | pin(keys::S2) } else { 0 };
    FnSetup {
        fn_pin,
        start_pin: pin(keys::S2),
        home_pin: pin(keys::A1),
        select_pin: pin(keys::S1),
        capture_pin: pin(keys::A2),
        hold_us: u64::from(global.fn_hold_ms) * 1000,
        tap_us: padii_core::fnkey::TAP_MAX_US,
        combo,
        combo_us: FALLBACK_COMBO_MS * 1000,
        tap: profile.fn_tap.action(),
    }
}

// --- the mode at plug-in --------------------------------------------------

/// The mode of the boot key held at plug-in: one boot key held gives its
/// mode; none, or several at once, gives `None` (the next rule decides).
/// Keys that are not boot keys do not count.
pub fn boot_key(global: &Global, model: &Model, held: PinSample) -> Option<Mode> {
    let mut chosen = None;
    for (key, mode) in global.boot_keys.iter() {
        let (Some(mode), Some(k)) = (mode, model.key(key)) else { continue };
        if held.is_pressed(k.gpio as usize) {
            if chosen.is_some() {
                return None;
            }
            chosen = Some(mode_of(*mode));
        }
    }
    chosen
}

/// The mode at plug-in (configuration §7.4): the first of a boot key
/// held, the starting profile's mode, the global default mode.
pub const fn plug_in_mode(boot_key: Option<Mode>, profile: Option<Mode>, default: Mode) -> Mode {
    match (boot_key, profile) {
        (Some(m), _) | (None, Some(m)) => m,
        (None, None) => default,
    }
}

/// The mode that the active profile asks for when it is not the running
/// one: the mode is **pending** until the next plug-in. A profile with
/// no mode asks for none (it runs in any mode), so it is never pending.
pub fn pending_mode(profile: &Profile, running: Mode) -> Option<Mode> {
    profile.mode.map(mode_of).filter(|m| *m != running)
}

// --- reading sections -------------------------------------------------------

/// What was wrong with a stored section; the factory default stands in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fault {
    /// The store could not read it.
    Read(padii_store::Error),
    /// Not a record of this section (`CodecError`, flattened: it is not
    /// `Copy`).
    Decode,
    /// A record that the model refuses.
    Invalid(ConfigError),
}

/// A section that fell back to the factory default.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Issue {
    pub section: SectionId,
    pub fault: Fault,
}

/// A section as the store gave it.
pub type Fetched<'a> = Result<Option<&'a [u8]>, padii_store::Error>;

/// One section, resolved.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Loaded<T> {
    pub value: T,
    /// A record from a newer firmware (its schema version is above
    /// ours): it is used, but a save over it is refused unless forced
    /// (control channel §8.7, rule 5).
    pub newer: bool,
    /// Why the factory default stands in, when it does. A missing
    /// section is no issue: an empty store is the factory default.
    pub issue: Option<Issue>,
}

trait Versioned {
    fn schema(&self) -> Option<u16>;
}
impl Versioned for GlobalRecord {
    fn schema(&self) -> Option<u16> {
        self.schema
    }
}
impl Versioned for ProfileMetaRecord {
    fn schema(&self) -> Option<u16> {
        self.schema
    }
}
impl Versioned for ProfileRecord {
    fn schema(&self) -> Option<u16> {
        self.schema
    }
}

fn load<R: Record + Versioned, T>(
    section: SectionId,
    fetched: Fetched<'_>,
    resolve: impl FnOnce(&R) -> Result<T, ConfigError>,
    factory: impl FnOnce() -> T,
) -> Loaded<T> {
    let fault = match fetched {
        Ok(None) => return Loaded { value: factory(), newer: false, issue: None },
        Ok(Some(bytes)) => match decode_section::<R>(bytes) {
            Ok(rec) => match resolve(&rec) {
                Ok(value) => {
                    let newer = rec.schema().is_some_and(|v| v > SCHEMA_VERSION);
                    return Loaded { value, newer, issue: None };
                }
                Err(e) => Fault::Invalid(e),
            },
            Err(_) => Fault::Decode,
        },
        Err(e) => Fault::Read(e),
    };
    Loaded { value: factory(), newer: false, issue: Some(Issue { section, fault }) }
}

/// The global settings from their stored bytes.
pub fn global_from(fetched: Fetched<'_>, model: &Model) -> Loaded<Global> {
    load::<GlobalRecord, _>(SectionId::Global, fetched, |r| r.resolve(model), || factory_global(model))
}

/// A slot's name and cycle flag. None stored: slot 0 is the factory
/// profile, "Default"; another slot is unnamed and in the cycle.
pub fn meta_from(fetched: Fetched<'_>, slot: u8) -> Loaded<ProfileMeta> {
    let factory = || if slot == 0 { factory_meta() } else { ProfileMeta::default() };
    load::<ProfileMetaRecord, _>(SectionId::ProfileMeta(slot), fetched, |r| r.resolve(slot), factory)
}

/// A slot's content. None stored: the factory profile.
pub fn profile_from(fetched: Fetched<'_>, slot: u8, model: &Model) -> Loaded<Profile> {
    let resolve = |r: &ProfileRecord| r.resolve(Slot::Stored(slot), model);
    load::<ProfileRecord, _>(SectionId::Profile(slot), fetched, resolve, || factory_default(model))
}

/// The storage key of a stored section. The schema's keys are `u8`
/// (`0x01`–`0x2F`), so none is the `storage-test` key `0xFFFE`.
pub fn key(section: SectionId) -> Option<padii_store::Key> {
    section.key().map(padii_store::Key::from)
}

async fn fetch<'b, F: MultiwriteNorFlash>(
    store: &mut Store<F>,
    section: SectionId,
    buf: &'b mut [u8; MAX_SECTION_LEN],
) -> Fetched<'b> {
    let Some(key) = key(section) else { return Ok(None) };
    match store.load(key, buf).await {
        Ok(Some(n)) => Ok(Some(&buf[..n])),
        Ok(None) => Ok(None),
        Err(e) => Err(e),
    }
}

/// The boot load: the globals, then the default profile's name and
/// content, each the factory default when it is missing or broken.
pub struct Boot {
    pub config: Config,
    /// The sections that fell back to the factory default (for the log).
    pub issues: heapless::Vec<Issue, 3>,
}

/// Loads the config at boot (see [`Boot`]). Reads only; the store may
/// repair its map after a power cut. `slot`: the profile to start with in
/// place of the default one (a restart in another mode keeps the active
/// profile, [`crate::handoff`]).
pub async fn boot<F: MultiwriteNorFlash>(store: &mut Store<F>, model: &Model, slot: Option<u8>) -> Boot {
    let mut buf = [0u8; MAX_SECTION_LEN];
    let global = global_from(fetch(store, SectionId::Global, &mut buf).await, model);
    let slot = slot.filter(|s| (*s as usize) < MAX_PROFILES).unwrap_or(global.value.default_profile);
    let meta = meta_from(fetch(store, SectionId::ProfileMeta(slot), &mut buf).await, slot);
    let profile = profile_from(fetch(store, SectionId::Profile(slot), &mut buf).await, slot, model);
    let mut issues = heapless::Vec::new();
    for issue in [global.issue, meta.issue, profile.issue].into_iter().flatten() {
        let _ = issues.push(issue);
    }
    Boot { config: Config::new(global, slot, meta, profile), issues }
}

// --- the config in RAM --------------------------------------------------------

/// A section of the RAM config.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    Global,
    Meta,
    Profile,
}

impl Part {
    pub const ALL: [Part; 3] = [Part::Global, Part::Meta, Part::Profile];
}

/// Why a section was not encoded for a save.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SaveError {
    /// The stored record is from a newer firmware: saving over it would
    /// drop the fields that this firmware does not know. Only a forced
    /// save writes it (§8.7, rule 5).
    NewerConfig,
    /// The record does not encode (a text that came in too long): a bug,
    /// `resolve` refuses those.
    Codec,
}

/// The globals and the active profile in RAM, and the same as the flash
/// has them.
///
/// **Unsaved means "differs from the flash"** (round 11): a part is
/// unsaved when its value differs from its baseline, the value loaded
/// from the flash (at boot, a switch, a revert) or last saved. So a
/// change and its undo (SOCD to Last wins and back) leave nothing to
/// save. The baseline is a full copy of each part, not a hash: the
/// resolved values are small (the profile is a few hundred bytes; the
/// sparse records are what can be large), a compare is a `memcmp`, and
/// a hash could collide.
#[derive(Clone, Debug)]
pub struct Config {
    pub global: Global,
    /// The active slot (0-based).
    pub slot: u8,
    pub meta: ProfileMeta,
    pub profile: Profile,
    /// The parts as the flash has them.
    flash: Baseline,
    /// Goes up on every change of the RAM config (`config_gen` of the
    /// control channel): an edit that changes something, or a switch.
    generation: u32,
    /// Per [`Part`]: the generation of its last change (a save that
    /// encoded it before that does not make it the baseline).
    changed_at: [u32; 3],
    /// Per [`Part`]: the stored record is from a newer firmware.
    newer: [bool; 3],
}

/// The globals and the active profile as the flash has them.
#[derive(Clone, Debug)]
struct Baseline {
    global: Global,
    meta: ProfileMeta,
    profile: Profile,
}

// The edits are for the Fn key's layers (part E) and the channel (part C).
#[allow(dead_code, reason = "the host tests use them now")]
impl Config {
    pub fn new(global: Loaded<Global>, slot: u8, meta: Loaded<ProfileMeta>, profile: Loaded<Profile>) -> Self {
        let flash = Baseline { global: global.value.clone(), meta: meta.value.clone(), profile: profile.value.clone() };
        Self {
            global: global.value,
            slot,
            meta: meta.value,
            profile: profile.value,
            flash,
            generation: 0,
            changed_at: [0; 3],
            newer: [global.newer, meta.newer, profile.newer],
        }
    }

    /// `part` differs from the flash.
    fn differs(&self, part: Part) -> bool {
        match part {
            Part::Global => self.global != self.flash.global,
            Part::Meta => self.meta != self.flash.meta,
            Part::Profile => self.profile != self.flash.profile,
        }
    }

    /// The factory config: what an empty store gives.
    pub fn factory(model: &Model) -> Self {
        let none = || Ok(None);
        Self::new(global_from(none(), model), 0, meta_from(none(), 0), profile_from(none(), 0, model))
    }

    /// `config_gen`.
    pub fn generation(&self) -> u32 {
        self.generation
    }

    /// `part` differs from the flash (`Status`'s unsaved sections).
    pub fn part_unsaved(&self, part: Part) -> bool {
        self.differs(part)
    }

    /// The RAM config differs from the flash.
    pub fn unsaved(&self) -> bool {
        Part::ALL.into_iter().any(|p| self.differs(p))
    }

    /// A profile switch would drop changes: the active profile's name or
    /// content differs from the flash (the globals keep theirs).
    pub fn switch_loses_changes(&self) -> bool {
        self.differs(Part::Meta) || self.differs(Part::Profile)
    }

    /// The sections that differ from the flash.
    pub fn unsaved_parts(&self) -> impl Iterator<Item = Part> + '_ {
        Part::ALL.into_iter().filter(|p| self.differs(*p))
    }

    /// A stored section of the config came from a newer firmware.
    pub fn newer(&self) -> bool {
        self.newer.iter().any(|n| *n)
    }

    fn changed(&mut self, part: Part) {
        self.generation = self.generation.wrapping_add(1);
        self.changed_at[part as usize] = self.generation;
    }

    /// Changes the globals in RAM. Only a real change counts (for
    /// `config_gen`); the part is unsaved while it differs from the
    /// flash.
    pub fn edit_global(&mut self, f: impl FnOnce(&mut Global)) {
        let before = self.global.clone();
        f(&mut self.global);
        if self.global != before {
            self.changed(Part::Global);
        }
    }

    /// Changes the active slot's name or cycle flag in RAM.
    pub fn edit_meta(&mut self, f: impl FnOnce(&mut ProfileMeta)) {
        let before = self.meta.clone();
        f(&mut self.meta);
        if self.meta != before {
            self.changed(Part::Meta);
        }
    }

    /// Changes the active profile in RAM.
    pub fn edit_profile(&mut self, f: impl FnOnce(&mut Profile)) {
        let before = self.profile.clone();
        f(&mut self.profile);
        if self.profile != before {
            self.changed(Part::Profile);
        }
    }

    /// A change outside the globals and the active profile (a section
    /// of another slot, an LED preset, the game slot): `config_gen` goes
    /// up.
    pub fn touch(&mut self) {
        self.generation = self.generation.wrapping_add(1);
    }

    /// The globals and the active profile as loaded from the flash again
    /// (the channel's `Revert`): nothing is unsaved, `config_gen` goes
    /// up.
    pub fn revert(&mut self, global: Loaded<Global>, meta: Loaded<ProfileMeta>, profile: Loaded<Profile>) {
        self.flash.global = global.value.clone();
        self.global = global.value;
        self.newer[Part::Global as usize] = global.newer;
        let slot = self.slot;
        self.switch(slot, meta, profile);
    }

    /// Makes `slot` the active profile, as loaded from the flash (they
    /// are its baseline). Unsaved changes of the profile that was active
    /// are dropped (the globals keep theirs): only the active profile is
    /// in RAM (m2-plan, risks).
    pub fn switch(&mut self, slot: u8, meta: Loaded<ProfileMeta>, profile: Loaded<Profile>) {
        debug_assert!((slot as usize) < MAX_PROFILES);
        self.slot = slot;
        self.flash.meta = meta.value.clone();
        self.flash.profile = profile.value.clone();
        self.meta = meta.value;
        self.profile = profile.value;
        self.newer[Part::Meta as usize] = meta.newer;
        self.newer[Part::Profile as usize] = profile.newer;
        self.generation = self.generation.wrapping_add(1);
    }

    /// The section that `part` is in storage.
    pub fn section(&self, part: Part) -> SectionId {
        match part {
            Part::Global => SectionId::Global,
            Part::Meta => SectionId::ProfileMeta(self.slot),
            Part::Profile => SectionId::Profile(self.slot),
        }
    }

    /// Encodes `part` for a save into `buf`: its storage key, its length,
    /// and the generation to hand to [`saved`](Self::saved) when the
    /// flash has it. The record is sparse (round 9): only the fields that
    /// differ from `model`'s factory defaults, so a later default reaches
    /// a field the user never set.
    pub fn encode(
        &self,
        model: &Model,
        part: Part,
        buf: &mut [u8; MAX_SECTION_LEN],
        force: bool,
    ) -> Result<(padii_store::Key, usize, u32), SaveError> {
        if self.newer[part as usize] && !force {
            return Err(SaveError::NewerConfig);
        }
        let n = match part {
            Part::Global => encode_section(&self.global.to_sparse_record(model), buf),
            Part::Meta => encode_section(&self.meta.to_sparse_record(), buf),
            Part::Profile => encode_section(&self.profile.to_sparse_record(model), buf),
        }
        .map_err(|_: CodecError| SaveError::Codec)?;
        let key = key(self.section(part)).ok_or(SaveError::Codec)?;
        Ok((key, n, self.generation))
    }

    /// The flash has `part` as it was at `generation`: it becomes the
    /// baseline. After a change made since (while the save ran) the
    /// baseline is not known exactly: it stays as it was, and the part
    /// shows unsaved until the next save.
    pub fn saved(&mut self, part: Part, generation: u32) {
        if self.changed_at[part as usize] > generation {
            return;
        }
        match part {
            Part::Global => self.flash.global = self.global.clone(),
            Part::Meta => self.flash.meta = self.meta.clone(),
            Part::Profile => self.flash.profile = self.profile.clone(),
        }
        self.newer[part as usize] = false;
    }

    /// What the input loop runs for the active profile in `mode`.
    pub fn runtime(&self, model: &Model, mode: Mode) -> Runtime {
        Runtime::of(&self.global, &self.profile, model, mode)
    }
}

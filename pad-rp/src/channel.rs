//! The control channel's work on core 1 (design §8.3, §8.7, §8.10): every
//! request that changes or reads the config, at a safe point of the
//! config service, never in an input pass.
//!
//! The USB side ([`crate::front`]) only copies a request frame into an
//! inbox; core 1 takes it, decodes it, does the work here
//! ([`Service::handle`]) and puts the encoded reply in the reply cache.
//! The flash work runs on core 0 through the [`Storage`] calls
//! (`storage.rs`): a save stops the input for one flash step at a time.
//!
//! **What is where.**
//!
//! - The globals and the active profile (its name and content) are the
//!   [`Config`] in RAM, as for the system layer: a write to them is a RAM
//!   edit, `Save` writes them.
//! - A write to another slot, to its name, or to an LED preset is kept in
//!   an **overlay** in RAM (the section's record, re-encoded from the
//!   resolved value, or "removed"), until `Save` writes it or `Revert`
//!   drops it. A switch to a slot loads it from the flash (the
//!   [`Config`]'s baseline) and lays its overlay over it as RAM edits:
//!   they leave the overlay and are the active profile's unsaved
//!   changes from then on (round 11; before, the overlay kept them and
//!   a save wrote them after the RAM's, over a later edit). A restart in
//!   another mode carries the [`Config`]'s unsaved parts only
//!   ([`crate::handoff`]): the overlay is lost then (an open question,
//!   docs/m2-plan.md).
//! - The **index** of the 16 profile slots and the 16 LED preset slots:
//!   which hold something, the names, cycle flags and hashes, for
//!   `ListProfiles`, `ListLedPresets` and the profile cycle. Built at
//!   boot from the store, kept up to date by every change here.
//! - The **game slot**: a profile in RAM only that runs in place of the
//!   active one ([`Service::runtime`]). A profile switch, `Revert` or a
//!   restart clears it.
//! - A **transaction** (`Begin`, `Put`, `Apply`): the `Put` bytes in a
//!   staging buffer of [`STAGING_LEN`] bytes, with their running length
//!   and CRC-32. `Apply` checks the length and the CRC, then decodes,
//!   resolves and checks every staged section (the LED preset slots they
//!   name too, against the presets after the `Apply`) before it changes
//!   anything: all or nothing.
//!
//! **The confirmations** (§8.7, guardrail 6): `Save` over a newer
//! firmware's record (`302`), a host's `SetProfile` that would drop
//! unsaved changes (`307`) and `FactoryReset` (`305`) each refuse with a
//! fresh token; the same request with that token does it. The pad never
//! asks on its OLED for a host's request.
//!
//! **The banner** (owner, 2026-10-27): a request that changed something
//! and succeeded names its change in [`Handled::pc`] ([`pc_change`]); the
//! config service shows it on the OLED as a message, in the zen states
//! too. The reads never do, nor `Begin` and `Put` (only `Apply` makes a
//! transaction live), nor the restarts (the pad goes away), nor an error.
//! A retry is answered from the reply cache and shows nothing again.
//!
//! Pure: no hardware types. The host tests include this file and run it
//! on pad-store's mock flash.

// A request's error is the wire's `Error` (128 bytes, its text and path
// inline: no allocator).
#![allow(clippy::result_large_err, reason = "made once per request, never in a loop")]
use crate::config::{self, Config, Loaded, Part, Runtime};
use crate::front::{Admitted, ENTRY_BYTES, Entry, Front, Now, StatusFields, Transport, error_frame, frame_key};
use crate::layer::Pc;
use crate::mode::Mode;
use heapless::Vec;
use minicbor::Encode;
use minicbor::encode::write::Cursor;
use pad_boards::{Board, Model};
use pad_config::crc::{Crc32, crc32};
use pad_config::{
    Global, LedPresetRecord, MAX_LED_PRESETS, MAX_PROFILES, MAX_SECTION_LEN, ModelRecord, Profile, ProfileMeta,
    ProfileMetaRecord, ProfileRecord, SCHEMA_VERSION, SectionId, Slot, WireText, decode_section, encode_section,
    resolve_model,
};
use pad_proto::ep0::Ep0Op;
use pad_proto::error::{Code, Error};
use pad_proto::frame::{Header, MAX_FRAME_LEN};
use pad_proto::ignored::{Ignored, ignored_fields};
use pad_proto::msg::*;
use pad_proto::session::Admit;
use pad_proto::{CapSet, InputMode, List, ModelView, Reply, Request, decode_request_frame};

/// The most bytes one transaction stages (Hello's `staging_len`): every
/// profile slot's content at its usual size, or a few at their largest.
pub const STAGING_LEN: usize = 4096;
/// The most sections one transaction stages.
pub const STAGED_SECTIONS: usize = 40;
/// The most sections the overlay holds: a write to more slots than this
/// before a `Save` is refused (`214`, "save first").
pub const OVERLAY: usize = 16;
/// The model data's longest encoding (a host test checks the S16's).
pub const MODEL_DATA_LEN: usize = 1536;
/// The buffer that [`Service::handle`] writes into: a frame, and room
/// for a whole section after it (`GetSection` reads it there).
pub const OUT_LEN: usize = pad_proto::MAX_FRAME_LEN + MODEL_DATA_LEN;

/// The settings storage, as core 1 reaches it: the firmware's goes
/// through core 0 (`storage.rs`), the host tests' is a pad-store `Store`
/// on the mock flash.
#[allow(async_fn_in_trait, reason = "the firmware runs it on one executor: no caller needs a `Send` future")]
pub trait Storage {
    async fn load(&mut self, key: pad_store::Key, out: &mut [u8]) -> Result<Option<usize>, pad_store::Error>;
    async fn save(&mut self, key: pad_store::Key, bytes: &[u8]) -> Result<(), pad_store::Error>;
    async fn remove(&mut self, key: pad_store::Key) -> Result<(), pad_store::Error>;
    /// Erases every value (the factory reset).
    async fn format(&mut self) -> Result<(), pad_store::Error>;
}

/// What the channel's work needs besides the config.
#[derive(Clone, Copy)]
pub struct Env {
    pub board: &'static Board,
    pub model: &'static Model,
    /// The mode of this boot.
    pub running: Mode,
    /// This identity has the vendor interface.
    pub vendor: bool,
}

/// What the firmware does after the reply is out.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum After {
    Nothing,
    /// A restart into the pad in this mode (the hand-off keeps the
    /// active profile and the unsaved parts of the config).
    Restart(Mode),
    /// The ROM's USB bootloader.
    Bootsel,
    /// A reset with no hand-off: the factory reset erased the storage.
    Reboot,
}

/// What a request did, for the config service.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Handled {
    /// The reply frame's length (in the caller's buffer).
    pub len: usize,
    /// `Status.last_result`: 0, or the error's code.
    pub code: u16,
    /// What the input loop runs changed: post [`Service::runtime`].
    pub runtime: bool,
    pub after: After,
    /// What the request changed, for the OLED's banner.
    pub pc: Option<Pc>,
}

/// The change a request makes when it succeeds, for the banner: `None`
/// for the reads, the transaction's `Begin` and `Put`, and the restarts.
pub fn pc_change(req: &Request<'_>) -> Option<Pc> {
    match *req {
        Request::Hello(_)
        | Request::Status(_)
        | Request::ListProfiles(_)
        | Request::Events(_)
        | Request::InputState(_)
        | Request::ListLedPresets(_)
        | Request::GetSection(_)
        | Request::Begin(_)
        | Request::Put(_)
        | Request::Restart(_)
        | Request::FactoryReset(_) => None,
        Request::Apply(_) => Some(Pc::Applied),
        Request::Save(_) => Some(Pc::Saved),
        Request::Revert(_) => Some(Pc::Reverted),
        Request::ClearProfile(ref c) => Some(Pc::Cleared(c.slot)),
        Request::SetProfileMeta(ref m) => Some(Pc::Renamed(m.slot)),
        Request::SetProfile(ref s) => Some(Pc::Profile(s.slot)),
        Request::ClearGameSlot(_) => Some(Pc::GameSlotOff),
        Request::SetMode(ref m) => m.mode.map(|m| Pc::Mode(config::mode_of(m))),
        Request::ClearLedPreset(_) => Some(Pc::PresetCleared),
    }
}

/// One slot of the profile index.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct SlotInfo {
    /// The slot holds a profile (slot 0 always: the factory profile).
    present: bool,
    name: heapless::String<{ pad_config::NAME_LEN }>,
    enabled: bool,
    hash: u32,
    /// A stored record of the slot is from a newer firmware.
    newer: bool,
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct PresetInfo {
    present: bool,
    name: heapless::String<{ pad_config::NAME_LEN }>,
    /// The CRC-32 of the section's bytes.
    hash: u32,
    newer: bool,
}

/// A section written in RAM, not saved yet: its bytes, or `None` for a
/// removed one.
struct Change {
    id: SectionId,
    bytes: Option<Vec<u8, MAX_SECTION_LEN>>,
}

/// A staged section: where its bytes are in the staging buffer.
#[derive(Clone, Copy)]
struct Staged {
    section: SectionRef,
    start: u16,
    len: u16,
}

struct Txn {
    /// `config_gen` at `Begin`.
    generation: u32,
    sections: Vec<Staged, STAGED_SECTIONS>,
    len: usize,
    crc: Crc32,
}

/// The tokens of the refusals a host may confirm.
#[derive(Clone, Copy, Default)]
struct Tokens {
    newer: Option<u32>,
    unsaved: Option<u32>,
    reset: Option<u32>,
}

/// The channel's state on core 1.
pub struct Service {
    profiles: [SlotInfo; MAX_PROFILES],
    presets: [PresetInfo; MAX_LED_PRESETS],
    overlay: Vec<Change, OVERLAY>,
    txn: Option<Txn>,
    staging: [u8; STAGING_LEN],
    game: Option<Profile>,
    /// `SetMode { one_boot }`: the mode of the next `Restart`.
    one_boot: Option<InputMode>,
    tokens: Tokens,
    /// xorshift32 state for the tokens; seeded from the ROSC.
    rng: u32,
    profiles_gen: u32,
    /// The CRC-32 of the published profile entries: a change bumps
    /// `profiles_gen`.
    entries_crc: u32,
    restart_pending: bool,
}

type Fetched = Result<Option<usize>, pad_store::Error>;

fn storage_code(e: pad_store::Error) -> Code {
    match e {
        pad_store::Error::Full => Code::StorageFull,
        pad_store::Error::BufferTooSmall(_) | pad_store::Error::Corrupted => Code::ReadFailed,
        _ => Code::WriteFailed,
    }
}

fn err_text(code: Code, text: &str) -> Error {
    Error { text: WireText::new(text), ..Error::new(code) }
}

fn with_token(code: Code, token: u32) -> Error {
    Error { confirm_token: Some(token), ..Error::with_text(code) }
}

fn encode_into<T: Encode<()>>(v: &T, out: &mut [u8]) -> Option<usize> {
    let mut c = Cursor::new(out);
    minicbor::encode(v, &mut c).ok()?;
    Some(c.position())
}

/// A section as the flash has it (not the overlay's), as `config::*_from`
/// takes it.
async fn flash_fetched<'b, S: Storage>(
    storage: &mut S,
    id: SectionId,
    buf: &'b mut [u8; MAX_SECTION_LEN],
) -> config::Fetched<'b> {
    let Some(key) = config::key(id) else { return Ok(None) };
    match storage.load(key, buf).await {
        Ok(Some(n)) => Ok(Some(&buf[..n])),
        Ok(None) => Ok(None),
        Err(e) => Err(e),
    }
}

/// A slot number that is in range.
/// A stored profile or meta record of a slot, resolved and encoded as
/// the full record into `buf` (`GetSection` of a slot that is not the
/// active one). `None` for another section, a record that does not
/// decode or resolve, or one from a newer firmware: those go out as
/// stored.
fn full_record(id: SectionId, bytes: &[u8], model: &pad_boards::Model, buf: &mut [u8]) -> Option<usize> {
    let newer = |v: Option<u16>| v.is_some_and(|v| v > SCHEMA_VERSION);
    match id {
        SectionId::Profile(s) => {
            let r = decode_section::<ProfileRecord>(bytes).ok().filter(|r| !newer(r.schema))?;
            encode_section(&r.resolve(Slot::Stored(s), model).ok()?.to_record(), buf).ok()
        }
        SectionId::ProfileMeta(s) => {
            let r = decode_section::<ProfileMetaRecord>(bytes).ok().filter(|r| !newer(r.schema))?;
            encode_section(&r.resolve(s).ok()?.to_record(), buf).ok()
        }
        _ => None,
    }
}

fn slot_ok(slot: u8, n: usize) -> Result<(), Error> {
    if (slot as usize) < n { Ok(()) } else { Err(Error::with_text(Code::BadSlot)) }
}

const NO_SLOT: SlotInfo =
    SlotInfo { present: false, name: heapless::String::new(), enabled: false, hash: 0, newer: false };
const NO_PRESET: PresetInfo = PresetInfo { present: false, name: heapless::String::new(), hash: 0, newer: false };

impl Service {
    /// The firmware keeps it in a static (`config_service`), not in the
    /// config service's task (round 11: its future was built on core 1's
    /// stack at spawn, 16 KB of a 32 KB stack).
    pub const fn new(seed: u32) -> Self {
        Self {
            profiles: [NO_SLOT; MAX_PROFILES],
            presets: [NO_PRESET; MAX_LED_PRESETS],
            overlay: Vec::new(),
            txn: None,
            staging: [0; STAGING_LEN],
            game: None,
            one_boot: None,
            tokens: Tokens { newer: None, unsaved: None, reset: None },
            rng: seed | 1,
            profiles_gen: 0,
            entries_crc: 0,
            restart_pending: false,
        }
    }

    fn token(&mut self) -> u32 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        x.max(1)
    }

    // --- the index ----------------------------------------------------------

    /// Builds the index from the store (core 1 at boot: 32 reads on core
    /// 0, one at a time).
    pub async fn boot<S: Storage>(&mut self, storage: &mut S, env: &Env) {
        let mut buf = [0u8; MAX_SECTION_LEN];
        for slot in 0..MAX_PROFILES as u8 {
            self.refresh_profile(storage, env, slot, &mut buf).await;
        }
        for slot in 0..MAX_LED_PRESETS as u8 {
            self.refresh_preset(storage, slot, &mut buf).await;
        }
    }

    /// A section's bytes: the overlay's, else the store's.
    async fn fetch<S: Storage>(&self, storage: &mut S, id: SectionId, buf: &mut [u8; MAX_SECTION_LEN]) -> Fetched {
        if let Some(c) = self.overlay.iter().find(|c| c.id == id) {
            return Ok(c.bytes.as_ref().map(|b| {
                buf[..b.len()].copy_from_slice(b);
                b.len()
            }));
        }
        let Some(key) = config::key(id) else { return Ok(None) };
        storage.load(key, buf).await
    }

    /// A section as `config::*_from` takes it.
    async fn fetched<'b, S: Storage>(
        &self,
        storage: &mut S,
        id: SectionId,
        buf: &'b mut [u8; MAX_SECTION_LEN],
    ) -> config::Fetched<'b> {
        match self.fetch(storage, id, buf).await {
            Ok(Some(n)) => Ok(Some(&buf[..n])),
            Ok(None) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// A slot's name and content as a switch loads them (the overlay
    /// first; the factory default for a missing or broken one).
    pub async fn load_slot<S: Storage>(
        &self,
        storage: &mut S,
        env: &Env,
        slot: u8,
    ) -> (Loaded<ProfileMeta>, Loaded<Profile>) {
        let mut buf = [0u8; MAX_SECTION_LEN];
        let meta = config::meta_from(self.fetched(storage, SectionId::ProfileMeta(slot), &mut buf).await, slot);
        let profile =
            config::profile_from(self.fetched(storage, SectionId::Profile(slot), &mut buf).await, slot, env.model);
        (meta, profile)
    }

    async fn refresh_profile<S: Storage>(
        &mut self,
        storage: &mut S,
        env: &Env,
        slot: u8,
        buf: &mut [u8; MAX_SECTION_LEN],
    ) {
        let has_content = matches!(self.fetch(storage, SectionId::Profile(slot), buf).await, Ok(Some(_)));
        let (meta, profile) = self.load_slot(storage, env, slot).await;
        self.profiles[slot as usize] = SlotInfo {
            present: slot == 0 || has_content,
            name: meta.value.name,
            enabled: meta.value.enabled,
            hash: profile.value.content_hash(),
            newer: meta.newer || profile.newer,
        };
    }

    async fn refresh_preset<S: Storage>(&mut self, storage: &mut S, slot: u8, buf: &mut [u8; MAX_SECTION_LEN]) {
        let info = match self.fetch(storage, SectionId::LedPreset(slot), buf).await {
            Ok(Some(n)) => {
                let rec = decode_section::<LedPresetRecord>(&buf[..n]).ok();
                let name = match rec.as_ref().and_then(|r| r.name.clone()) {
                    Some(WireText::Ok(s)) => s,
                    _ => heapless::String::new(),
                };
                let newer = rec.as_ref().and_then(|r| r.schema).is_some_and(|v| v > SCHEMA_VERSION);
                PresetInfo { present: true, name, hash: crc32(&buf[..n]), newer }
            }
            _ => PresetInfo::default(),
        };
        self.presets[slot as usize] = info;
    }

    /// A slot holds a profile (the active one always does).
    fn present(&self, cfg: &Config, slot: u8) -> bool {
        slot == cfg.slot || self.profiles.get(slot as usize).is_some_and(|p| p.present)
    }

    /// The slots that hold a profile, bit *n* for slot *n* (the profiles
    /// layer and the menu's list).
    pub fn present_mask(&self, cfg: &Config) -> u16 {
        (0..MAX_PROFILES as u8).filter(|s| self.present(cfg, *s)).fold(0, |m, s| m | 1 << s)
    }

    /// A slot's name as the index has it (the active slot's is the RAM
    /// one: `cfg.meta`).
    pub fn slot_name<'a>(&'a self, cfg: &'a Config, slot: u8) -> &'a str {
        if slot == cfg.slot {
            return cfg.meta.name.as_str();
        }
        self.profiles.get(slot as usize).map_or("", |p| p.name.as_str())
    }

    fn has_preset(&self, slot: u8) -> bool {
        self.presets.get(slot as usize).is_some_and(|p| p.present)
    }

    /// The slot that profile next (`up`) or prev goes to: the next slot
    /// in that direction that holds a profile in the cycle.
    pub fn cycle(&self, cfg: &Config, up: bool) -> Option<u8> {
        let n = MAX_PROFILES as u8;
        (1..n)
            .map(|i| if up { (cfg.slot + i) % n } else { (cfg.slot + n - i) % n })
            .find(|&s| self.present(cfg, s) && self.profiles[s as usize].enabled)
    }

    // --- what the USB side and the screen read ------------------------------

    /// The RAM config differs from the flash (the unsaved icon).
    pub fn unsaved(&self, cfg: &Config) -> bool {
        cfg.unsaved() || !self.overlay.is_empty()
    }

    /// The profile that runs: the game slot's, else the active one.
    pub fn profile<'a>(&'a self, cfg: &'a Config) -> &'a Profile {
        self.game.as_ref().unwrap_or(&cfg.profile)
    }

    pub fn game_active(&self) -> bool {
        self.game.is_some()
    }

    pub fn restart_pending(&self) -> bool {
        self.restart_pending
    }

    /// What the input loop runs: the game slot when it is set.
    pub fn runtime(&self, cfg: &Config, env: &Env) -> Runtime {
        Runtime::of(&cfg.global, self.game.as_ref().unwrap_or(&cfg.profile), env.model, env.running)
    }

    /// The status numbers; `layer`: the system layer is open.
    pub fn status(&self, cfg: &Config, env: &Env, layer: bool, last_result: u16) -> StatusFields {
        use status_flags::*;
        let mut flags = 0;
        let newer = cfg.newer() || self.profiles.iter().any(|p| p.newer) || self.presets.iter().any(|p| p.newer);
        for (on, bit) in [
            (self.unsaved(cfg), UNSAVED),
            (layer, SYSTEM_LAYER),
            (newer, NEWER_CONFIG),
            (self.game.is_some(), GAME_SLOT),
            (self.restart_pending, RESTART_PENDING),
            (self.txn.is_some(), TRANSACTION),
        ] {
            if on {
                flags |= bit;
            }
        }
        StatusFields {
            mode: config::input_mode_of(env.running) as u8,
            profile: cfg.slot,
            flags,
            config_gen: cfg.generation(),
            profiles_gen: self.profiles_gen,
            last_result,
        }
    }

    /// The `ProfileEntry` of each slot, encoded (empty: no profile).
    /// Bumps `profiles_gen` when they changed since the last call.
    pub fn profile_entries(&mut self, cfg: &Config) -> [Entry; MAX_PROFILES] {
        let mut out = [Entry::EMPTY; MAX_PROFILES];
        let mut crc = Crc32::new();
        for slot in 0..MAX_PROFILES as u8 {
            if !self.present(cfg, slot) {
                continue;
            }
            let i = &self.profiles[slot as usize];
            let e = if slot == cfg.slot {
                ProfileEntry {
                    slot,
                    name: WireText::Ok(cfg.meta.name.clone()),
                    enabled: cfg.meta.enabled,
                    hash: cfg.profile.content_hash(),
                }
            } else {
                ProfileEntry { slot, name: WireText::Ok(i.name.clone()), enabled: i.enabled, hash: i.hash }
            };
            let mut b = [0u8; ENTRY_BYTES];
            if let Some(n) = encode_into(&e, &mut b) {
                crc.update(&b[..n]);
                out[slot as usize] = Entry::new(&b[..n]).unwrap_or(Entry::EMPTY);
            }
        }
        let crc = crc.finish();
        if crc != self.entries_crc {
            if self.entries_crc != 0 {
                self.profiles_gen = self.profiles_gen.wrapping_add(1);
            }
            self.entries_crc = crc;
        }
        out
    }

    /// The `LedPresetEntry` of each slot, encoded.
    pub fn preset_entries(&self) -> [Entry; MAX_LED_PRESETS] {
        let mut out = [Entry::EMPTY; MAX_LED_PRESETS];
        for (slot, p) in self.presets.iter().enumerate().filter(|(_, p)| p.present) {
            let e = LedPresetEntry { slot: slot as u8, name: WireText::Ok(p.name.clone()), hash: p.hash };
            let mut b = [0u8; ENTRY_BYTES];
            if let Some(n) = encode_into(&e, &mut b) {
                out[slot] = Entry::new(&b[..n]).unwrap_or(Entry::EMPTY);
            }
        }
        out
    }

    // --- the requests ---------------------------------------------------------

    /// Does a submitted request and writes its reply frame (with
    /// `header`) into `out`. `msg`: the request's message bytes, or the
    /// code of a frame that did not decode.
    pub async fn handle<S: Storage>(
        &mut self,
        cfg: &mut Config,
        env: &Env,
        storage: &mut S,
        header: Header,
        req: Result<Request<'_>, Code>,
        out: &mut [u8],
    ) -> Handled {
        let mut h = Handled { len: 0, code: 0, runtime: false, after: After::Nothing, pc: None };
        let r = match req {
            Err(code) => Err(Error::new(code)),
            Ok(req) => {
                let pc = pc_change(&req);
                let r = self.run(cfg, env, storage, req, &mut h, out).await;
                if r.is_ok() {
                    h.pc = pc;
                }
                r
            }
        };
        match r {
            Ok(Reply2::Done(to, done)) => {
                h.len = Reply::Done { to, done }.to_frame(header, out).unwrap_or(0);
            }
            Ok(Reply2::Section(sec, offset, total, crc, start, n)) => {
                // The bytes sit in `out` past the frame's room: copy them
                // out first (a 448-byte part, on the stack).
                let mut part = [0u8; CHUNK_LEN];
                part[..n].copy_from_slice(&out[start..start + n]);
                let data =
                    SectionData { section: sec, offset, total, bytes: &part[..n], crc, config_gen: cfg.generation() };
                h.len = Reply::GetSection(data).to_frame(header, out).unwrap_or(0);
            }
            Err(e) => {
                h.code = e.code;
                h.len = Reply::Error(e).to_frame(header, out).unwrap_or(0);
            }
        }
        h
    }

    async fn run<S: Storage>(
        &mut self,
        cfg: &mut Config,
        env: &Env,
        storage: &mut S,
        req: Request<'_>,
        h: &mut Handled,
        out: &mut [u8],
    ) -> Result<Reply2, Error> {
        let live = || Done { effect: Some(Effect::Live), ..Done::default() };
        let id = req.id();
        match req {
            // The direct reads are answered by the USB side.
            Request::Hello(_)
            | Request::Status(_)
            | Request::ListProfiles(_)
            | Request::Events(_)
            | Request::InputState(_)
            | Request::ListLedPresets(_) => Err(Error::with_text(Code::BadMessage)),
            Request::GetSection(g) => self.get_section(cfg, env, storage, g, out).await,
            Request::Begin(b) => {
                if b.expect_config_gen != cfg.generation() {
                    return Err(Error::with_text(Code::ConfigChanged));
                }
                self.txn = Some(Txn { generation: cfg.generation(), sections: Vec::new(), len: 0, crc: Crc32::new() });
                Ok(Reply2::Done(id, Done { config_gen: Some(cfg.generation()), ..live() }))
            }
            Request::Put(p) => self.put(p).map(|n| Reply2::Done(id, Done { staged: Some(n), ..Done::default() })),
            Request::Apply(a) => {
                let r = self.apply(cfg, env, storage, a, h).await;
                self.txn = None;
                r.map(|d| Reply2::Done(id, d))
            }
            Request::Save(s) => {
                self.save(cfg, env, storage, s.force).await?;
                Ok(Reply2::Done(id, self.gens(cfg, live())))
            }
            Request::Revert(_) => {
                self.revert(cfg, env, storage).await;
                h.runtime = true;
                Ok(Reply2::Done(id, self.gens(cfg, live())))
            }
            Request::ClearProfile(c) => {
                slot_ok(c.slot, MAX_PROFILES)?;
                if c.slot == cfg.slot {
                    return Err(err_text(Code::Invalid, "active profile: switch first"));
                }
                self.change(SectionId::Profile(c.slot), None)?;
                self.change(SectionId::ProfileMeta(c.slot), None)?;
                self.profiles[c.slot as usize] = SlotInfo::default();
                cfg.touch();
                Ok(Reply2::Done(id, self.gens(cfg, live())))
            }
            Request::SetProfileMeta(m) => {
                self.set_meta(cfg, storage, m).await?;
                Ok(Reply2::Done(id, self.gens(cfg, live())))
            }
            Request::SetProfile(s) => {
                self.set_profile(cfg, env, storage, s, h).await?;
                Ok(Reply2::Done(id, self.gens(cfg, live())))
            }
            Request::ClearGameSlot(_) => {
                if self.game.take().is_some() {
                    cfg.touch();
                    h.runtime = true;
                }
                Ok(Reply2::Done(id, self.gens(cfg, live())))
            }
            Request::SetMode(m) => {
                let mode = m.mode.ok_or_else(|| Error::with_text(Code::UnknownCode))?;
                if m.one_boot {
                    self.one_boot = Some(mode);
                } else {
                    cfg.edit_global(|g| g.default_mode = mode);
                }
                self.restart_pending = true;
                let done = Done { effect: Some(Effect::NeedsRestart), ..Done::default() };
                Ok(Reply2::Done(id, self.gens(cfg, done)))
            }
            Request::Restart(r) => {
                h.after = match r.into.ok_or_else(|| Error::with_text(Code::UnknownCode))? {
                    RestartTarget::Pad => After::Restart(self.next_mode(cfg)),
                    RestartTarget::Bootsel => After::Bootsel,
                    RestartTarget::ConfigIdentity => return Err(Error::with_text(Code::NotSupported)),
                };
                Ok(Reply2::Done(id, Done { effect: Some(Effect::Reenumerates), ..Done::default() }))
            }
            Request::FactoryReset(f) => {
                if f.confirm_token.is_none() || f.confirm_token != self.tokens.reset {
                    let t = self.token();
                    self.tokens.reset = Some(t);
                    return Err(with_token(Code::ConfirmNeeded, t));
                }
                self.tokens.reset = None;
                storage.format().await.map_err(|e| Error::with_text(storage_code(e)))?;
                h.after = After::Reboot;
                Ok(Reply2::Done(id, Done { effect: Some(Effect::Reenumerates), ..Done::default() }))
            }
            Request::ClearLedPreset(c) => {
                slot_ok(c.slot, MAX_LED_PRESETS)?;
                self.preset_in_use(cfg, storage, env, c.slot).await?;
                self.change(SectionId::LedPreset(c.slot), None)?;
                self.presets[c.slot as usize] = PresetInfo::default();
                cfg.touch();
                Ok(Reply2::Done(id, self.gens(cfg, live())))
            }
        }
    }

    /// `config_gen` and `profiles_gen` after the change.
    fn gens(&mut self, cfg: &Config, d: Done) -> Done {
        let _ = self.profile_entries(cfg);
        Done { config_gen: Some(cfg.generation()), profiles_gen: Some(self.profiles_gen), ..d }
    }

    /// The mode of a `Restart { Pad }`: the one-boot mode, else the mode
    /// at plug-in (with no boot key held) of the RAM config.
    pub fn next_mode(&self, cfg: &Config) -> Mode {
        match self.one_boot {
            Some(m) => config::mode_of(m),
            None => config::plug_in_mode(
                None,
                cfg.profile.mode.map(config::mode_of),
                config::mode_of(cfg.global.default_mode),
            ),
        }
    }

    /// Writes a section into the overlay (`None`: removed).
    fn change(&mut self, id: SectionId, bytes: Option<&[u8]>) -> Result<(), Error> {
        let bytes = match bytes {
            Some(b) => Some(Vec::from_slice(b).map_err(|_| Error::with_text(Code::BadLength))?),
            None => None,
        };
        if let Some(c) = self.overlay.iter_mut().find(|c| c.id == id) {
            c.bytes = bytes;
            return Ok(());
        }
        self.overlay
            .push(Change { id, bytes })
            .map_err(|_| err_text(Code::StagingFull, "too many unsaved sections: save first"))
    }

    /// `216` when a profile or the globals name the preset slot.
    async fn preset_in_use<S: Storage>(&self, cfg: &Config, storage: &mut S, env: &Env, slot: u8) -> Result<(), Error> {
        let none = |n: u8| n != slot;
        cfg.global.check_presets(none).map_err(|e| Error::from_config(&e))?;
        for s in 0..MAX_PROFILES as u8 {
            if !self.present(cfg, s) {
                continue;
            }
            let p = if s == cfg.slot { cfg.profile.clone() } else { self.load_slot(storage, env, s).await.1.value };
            p.check_presets(SectionId::Profile(s), none).map_err(|e| Error::from_config(&e))?;
        }
        if let Some(g) = &self.game {
            g.check_presets(SectionId::GameSlot, none).map_err(|e| Error::from_config(&e))?;
        }
        Ok(())
    }

    // --- GetSection -------------------------------------------------------------

    /// A `GetSection`: the section's bytes go into `out` after the room
    /// of a frame ([`OUT_LEN`]), and the reply has the part asked for.
    async fn get_section<S: Storage>(
        &mut self,
        cfg: &Config,
        env: &Env,
        storage: &mut S,
        g: GetSection,
        out: &mut [u8],
    ) -> Result<Reply2, Error> {
        // The section's bytes go into `out` after the frame's room.
        const AT: usize = pad_proto::MAX_FRAME_LEN;
        let room = out.len().saturating_sub(AT);
        let buf = &mut out[AT..];
        let n = match g.section {
            SectionRef::Model => {
                let mut c = Cursor::new(&mut buf[..room.min(MODEL_DATA_LEN)]);
                minicbor::encode(ModelView::new(env.board, env.model), &mut c)
                    .map_err(|_| Error::with_text(Code::TooLarge))?;
                c.position()
            }
            SectionRef::Global => self.encode(&cfg.global.to_record(), buf)?,
            SectionRef::ProfileMeta(s) if s == cfg.slot => self.encode(&cfg.meta.to_record(), buf)?,
            SectionRef::Profile(s) if s == cfg.slot => self.encode(&cfg.profile.to_record(), buf)?,
            SectionRef::GameSlot => match &self.game {
                Some(p) => self.encode(&p.to_record(), buf)?,
                None => 0,
            },
            sec => {
                let id = sec.section_id().ok_or_else(|| Error::with_text(Code::BadSection))?;
                match id {
                    SectionId::Profile(s) | SectionId::ProfileMeta(s) => slot_ok(s, MAX_PROFILES)?,
                    SectionId::LedPreset(s) => slot_ok(s, MAX_LED_PRESETS)?,
                    _ => {}
                }
                let mut b = [0u8; MAX_SECTION_LEN];
                match self.fetch(storage, id, &mut b).await.map_err(|e| Error::with_text(storage_code(e)))? {
                    // A slot's stored record is sparse (round 9: only what
                    // differs from the defaults); the host reads it full,
                    // as the active slot's. A newer firmware's record or
                    // one that does not resolve goes out as stored.
                    Some(n) => match full_record(id, &b[..n], env.model, buf) {
                        Some(len) => len,
                        None => {
                            buf.get_mut(..n).ok_or_else(|| Error::with_text(Code::TooLarge))?.copy_from_slice(&b[..n]);
                            n
                        }
                    },
                    // An empty slot with a profile (slot 0's factory
                    // profile): its resolved defaults.
                    None => match id {
                        SectionId::Profile(s) if self.present(cfg, s) => {
                            let (_, p) = self.load_slot(storage, env, s).await;
                            self.encode(&p.value.to_record(), buf)?
                        }
                        SectionId::ProfileMeta(s) if self.present(cfg, s) => {
                            let (m, _) = self.load_slot(storage, env, s).await;
                            self.encode(&m.value.to_record(), buf)?
                        }
                        SectionId::Model => {
                            let rec =
                                ModelRecord { schema: Some(SCHEMA_VERSION), model_id: WireText::new(env.model.id) };
                            self.encode(&rec, buf)?
                        }
                        _ => 0,
                    },
                }
            }
        };
        let off = g.offset as usize;
        if off > n {
            return Err(Error::with_text(Code::BadOffset));
        }
        let part = (n - off).min(CHUNK_LEN);
        let crc = crc32(&out[AT..AT + n]);
        Ok(Reply2::Section(g.section, g.offset, n as u16, crc, AT + off, part))
    }

    fn encode<R: pad_config::Record>(&self, rec: &R, buf: &mut [u8]) -> Result<usize, Error> {
        encode_section(rec, buf).map_err(|e| Error::from_codec(&e))
    }

    // --- the transaction ----------------------------------------------------------

    fn put(&mut self, p: Put<'_>) -> Result<u16, Error> {
        let txn = self.txn.as_mut().ok_or_else(|| Error::with_text(Code::NoTransaction))?;
        if !p.section.writable() {
            return Err(Error::with_text(Code::BadSection));
        }
        match p.section {
            SectionRef::Profile(s) | SectionRef::ProfileMeta(s) => slot_ok(s, MAX_PROFILES)?,
            SectionRef::LedPreset(s) => slot_ok(s, MAX_LED_PRESETS)?,
            _ => {}
        }
        let max = p.section.section_id().map_or(0, SectionId::max_len);
        let last = txn.sections.last().copied();
        let continues = last.is_some_and(|s| s.section == p.section) && p.offset > 0;
        let staged_len = if continues { last.map_or(0, |s| s.len as usize) } else { 0 };
        if p.offset as usize != staged_len || (p.offset == 0 && txn.sections.iter().any(|s| s.section == p.section)) {
            return Err(Error::with_text(Code::BadOffset));
        }
        if staged_len + p.bytes.len() > max {
            return Err(Error::with_text(Code::BadLength));
        }
        if txn.len + p.bytes.len() > STAGING_LEN {
            return Err(Error::with_text(Code::StagingFull));
        }
        if continues {
            if let Some(s) = txn.sections.last_mut() {
                s.len += p.bytes.len() as u16;
            }
        } else {
            let s = Staged { section: p.section, start: txn.len as u16, len: p.bytes.len() as u16 };
            txn.sections.push(s).map_err(|_| Error::with_text(Code::StagingFull))?;
        }
        self.staging[txn.len..txn.len + p.bytes.len()].copy_from_slice(p.bytes);
        txn.len += p.bytes.len();
        txn.crc.update(p.bytes);
        Ok(txn.len as u16)
    }

    async fn apply<S: Storage>(
        &mut self,
        cfg: &mut Config,
        env: &Env,
        storage: &mut S,
        a: Apply,
        h: &mut Handled,
    ) -> Result<Done, Error> {
        let txn = self.txn.as_ref().ok_or_else(|| Error::with_text(Code::NoTransaction))?;
        if a.len as usize != txn.len {
            return Err(Error::with_text(Code::BadLength));
        }
        if a.crc != txn.crc.finish() {
            return Err(Error::with_text(Code::BadCrc));
        }
        if txn.generation != cfg.generation() {
            return Err(Error::with_text(Code::ConfigChanged));
        }
        let sections: Vec<Staged, STAGED_SECTIONS> = txn.sections.clone();
        // The presets after the Apply.
        let mut presets = 0u32;
        for i in 0..MAX_LED_PRESETS as u8 {
            if self.has_preset(i) {
                presets |= 1 << i;
            }
        }
        for s in &sections {
            if let SectionRef::LedPreset(n) = s.section {
                presets |= 1 << n;
            }
        }
        let has = |n: u8| presets & (1 << n) != 0;
        // Pass 1: everything decodes, resolves and names presets that
        // will be there. Nothing changes yet.
        let mut ignored = Ignored::default();
        for s in &sections {
            let bytes = &self.staging[s.start as usize..(s.start + s.len) as usize];
            check(s.section, bytes, env, &has)?;
            if let Ok(i) = ignored_fields(s.section, bytes) {
                for p in i.paths.iter() {
                    if ignored.paths.push(p.clone()).is_err() {
                        ignored.more = true;
                    }
                }
                ignored.more |= i.more;
            }
        }
        // Pass 2: make them live.
        let mut hashes: List<SlotHash, MAX_PROFILES> = List::new();
        let mut game_hash = None;
        let mut buf = [0u8; MAX_SECTION_LEN];
        let mut refresh: Vec<u8, MAX_PROFILES> = Vec::new();
        let mut refresh_presets: Vec<u8, MAX_LED_PRESETS> = Vec::new();
        for s in &sections {
            let bytes = &self.staging[s.start as usize..(s.start + s.len) as usize];
            let mut tmp = [0u8; MAX_SECTION_LEN];
            tmp[..bytes.len()].copy_from_slice(bytes);
            let bytes = &tmp[..s.len as usize];
            let bad = |_| Error::with_text(Code::Invalid);
            match s.section {
                SectionRef::Global => {
                    let g = decode_section::<pad_config::GlobalRecord>(bytes).map_err(|_| bad(()))?;
                    let g = g.resolve(env.model).map_err(|e| Error::from_config(&e))?;
                    cfg.edit_global(|x| *x = g);
                    h.runtime = true;
                }
                SectionRef::ProfileMeta(n) => {
                    let m = decode_section::<ProfileMetaRecord>(bytes).map_err(|_| bad(()))?;
                    let m = m.resolve(n).map_err(|e| Error::from_config(&e))?;
                    if n == cfg.slot {
                        cfg.edit_meta(|x| *x = m);
                    } else {
                        // Sparse, as a save from the pad (round 9).
                        let len = self.encode(&m.to_sparse_record(), &mut buf)?;
                        self.change(SectionId::ProfileMeta(n), Some(&buf[..len]))?;
                        let _ = refresh.push(n);
                    }
                }
                SectionRef::Profile(n) => {
                    let p = decode_section::<ProfileRecord>(bytes).map_err(|_| bad(()))?;
                    let p = p.resolve(Slot::Stored(n), env.model).map_err(|e| Error::from_config(&e))?;
                    let _ = hashes.push(SlotHash { slot: n, hash: p.content_hash() });
                    if n == cfg.slot {
                        cfg.edit_profile(|x| *x = p);
                        h.runtime = true;
                    } else {
                        let len = self.encode(&p.to_sparse_record(env.model), &mut buf)?;
                        self.change(SectionId::Profile(n), Some(&buf[..len]))?;
                        let _ = refresh.push(n);
                    }
                }
                SectionRef::GameSlot => {
                    let p = decode_section::<ProfileRecord>(bytes).map_err(|_| bad(()))?;
                    let p = p.resolve(Slot::Game, env.model).map_err(|e| Error::from_config(&e))?;
                    game_hash = Some(p.content_hash());
                    self.game = Some(p);
                    h.runtime = true;
                }
                SectionRef::LedPreset(n) => {
                    let p = decode_section::<LedPresetRecord>(bytes).map_err(|_| bad(()))?;
                    let p = p.resolve(n, env.model).map_err(|e| Error::from_config(&e))?;
                    let len = self.encode(&p.to_record(), &mut buf)?;
                    self.change(SectionId::LedPreset(n), Some(&buf[..len]))?;
                    let _ = refresh_presets.push(n);
                }
                SectionRef::ModelId => {
                    let m = decode_section::<ModelRecord>(bytes).map_err(|_| bad(()))?;
                    let model = resolve_model(&m, env.board).map_err(|e| Error::from_config(&e))?;
                    if model.id != env.model.id {
                        return Err(err_text(Code::NeedsRestart, "another model: not in this build"));
                    }
                    let len = self.encode(&m, &mut buf)?;
                    self.change(SectionId::Model, Some(&buf[..len]))?;
                }
                SectionRef::Model => return Err(Error::with_text(Code::BadSection)),
            }
        }
        for n in refresh {
            self.refresh_profile(storage, env, n, &mut buf).await;
        }
        for n in refresh_presets {
            self.refresh_preset(storage, n, &mut buf).await;
        }
        cfg.touch();
        let mut done = Done {
            effect: Some(Effect::Live),
            hashes: (!hashes.is_empty()).then_some(hashes),
            game_hash,
            ..Done::default()
        };
        done.set_ignored(ignored);
        Ok(self.gens(cfg, done))
    }

    // --- Save, Revert --------------------------------------------------------------

    /// Writes the RAM config: the [`Config`]'s unsaved parts and the
    /// overlay. Over a newer firmware's record, `302` with a token,
    /// unless `force` is that token; then nothing is written.
    pub async fn save<S: Storage>(
        &mut self,
        cfg: &mut Config,
        env: &Env,
        storage: &mut S,
        force: Option<u32>,
    ) -> Result<(), Error> {
        let forced = force.is_some() && force == self.tokens.newer;
        let over_newer =
            cfg.unsaved_parts().any(|p| cfg.encode(env.model, p, &mut [0; MAX_SECTION_LEN], false).is_err())
                || self.overlay.iter().any(|c| match c.id {
                    SectionId::Profile(s) | SectionId::ProfileMeta(s) => self.profiles[s as usize].newer,
                    SectionId::LedPreset(s) => self.presets[s as usize].newer,
                    _ => false,
                });
        if over_newer && !forced {
            let t = self.token();
            self.tokens.newer = Some(t);
            return Err(with_token(Code::NewerConfig, t));
        }
        self.tokens.newer = None;
        let mut buf = [0u8; MAX_SECTION_LEN];
        let parts: Vec<Part, 3> = cfg.unsaved_parts().collect();
        for part in parts {
            let (key, n, generation) =
                cfg.encode(env.model, part, &mut buf, true).map_err(|_| Error::with_text(Code::Invalid))?;
            storage.save(key, &buf[..n]).await.map_err(|e| Error::with_text(storage_code(e)))?;
            cfg.saved(part, generation);
        }
        while let Some(c) = self.overlay.first() {
            let Some(key) = config::key(c.id) else {
                self.overlay.remove(0);
                continue;
            };
            let r = match &c.bytes {
                Some(b) => storage.save(key, b).await,
                None => storage.remove(key).await,
            };
            r.map_err(|e| Error::with_text(storage_code(e)))?;
            let id = c.id;
            self.overlay.remove(0);
            match id {
                SectionId::Profile(s) | SectionId::ProfileMeta(s) => {
                    self.refresh_profile(storage, env, s, &mut buf).await
                }
                SectionId::LedPreset(s) => self.refresh_preset(storage, s, &mut buf).await,
                _ => {}
            }
        }
        let slot = cfg.slot as usize;
        self.profiles[slot].newer = false;
        Ok(())
    }

    /// The save of the system layer's save key (`force` false) and of
    /// `config_service::request_save`: the same writes; a forced one
    /// writes over a newer firmware's record with no token.
    pub async fn save_local<S: Storage>(
        &mut self,
        cfg: &mut Config,
        env: &Env,
        storage: &mut S,
        force: bool,
    ) -> Result<(), Error> {
        let token = if force {
            let t = self.token();
            self.tokens.newer = Some(t);
            Some(t)
        } else {
            None
        };
        self.save(cfg, env, storage, token).await
    }

    /// Drops every RAM change: the overlay, a transaction, the game slot;
    /// the globals and the active profile from the flash again.
    pub async fn revert<S: Storage>(&mut self, cfg: &mut Config, env: &Env, storage: &mut S) {
        self.overlay.clear();
        self.txn = None;
        self.game = None;
        self.one_boot = None;
        let mut buf = [0u8; MAX_SECTION_LEN];
        let global = config::global_from(self.fetched(storage, SectionId::Global, &mut buf).await, env.model);
        let (meta, profile) = self.load_slot(storage, env, cfg.slot).await;
        cfg.revert(global, meta, profile);
        self.boot(storage, env).await;
    }

    // --- the slots ----------------------------------------------------------------

    async fn set_meta<S: Storage>(
        &mut self,
        cfg: &mut Config,
        storage: &mut S,
        m: SetProfileMeta,
    ) -> Result<(), Error> {
        slot_ok(m.slot, MAX_PROFILES)?;
        let mut rec = ProfileMetaRecord { schema: Some(SCHEMA_VERSION), name: m.name, enabled: m.enabled };
        // A name that came in too long is refused, never cut.
        let resolved = rec.resolve(m.slot).map_err(|e| Error::from_config(&e))?;
        if m.slot == cfg.slot {
            cfg.edit_meta(|x| {
                if rec.name.is_some() {
                    x.name = resolved.name.clone();
                }
                if let Some(e) = rec.enabled {
                    x.enabled = e;
                }
            });
            return Ok(());
        }
        let i = &self.profiles[m.slot as usize];
        if rec.name.is_none() {
            rec.name = Some(WireText::Ok(i.name.clone()));
        }
        if rec.enabled.is_none() {
            rec.enabled = Some(i.enabled);
        }
        let mut buf = [0u8; MAX_SECTION_LEN];
        let n = self.encode(&rec, &mut buf)?;
        self.change(SectionId::ProfileMeta(m.slot), Some(&buf[..n]))?;
        let i = &mut self.profiles[m.slot as usize];
        if let Some(WireText::Ok(name)) = rec.name {
            i.name = name;
        }
        i.enabled = rec.enabled.unwrap_or(true);
        cfg.touch();
        let _ = storage;
        Ok(())
    }

    async fn set_profile<S: Storage>(
        &mut self,
        cfg: &mut Config,
        env: &Env,
        storage: &mut S,
        s: SetProfile,
        h: &mut Handled,
    ) -> Result<(), Error> {
        slot_ok(s.slot, MAX_PROFILES)?;
        if !self.present(cfg, s.slot) {
            return Err(err_text(Code::BadSlot, "empty slot"));
        }
        let confirmed = s.confirm.is_some() && s.confirm == self.tokens.unsaved;
        if s.slot != cfg.slot && cfg.switch_loses_changes() && !confirmed {
            let t = self.token();
            self.tokens.unsaved = Some(t);
            return Err(with_token(Code::UnsavedChanges, t));
        }
        self.tokens.unsaved = None;
        if s.slot != cfg.slot || self.game.is_some() {
            self.switch(cfg, env, storage, s.slot).await;
            h.runtime = true;
        }
        if s.persist {
            cfg.edit_global(|g| g.default_profile = s.slot);
        }
        Ok(())
    }

    /// Makes `slot` the active profile, as the flash has it, with its
    /// overlay laid over it as RAM edits (unsaved while they differ from
    /// the flash); clears the game slot. The unsaved changes of the
    /// profile that was active are dropped (the caller asked).
    pub async fn switch<S: Storage>(&mut self, cfg: &mut Config, env: &Env, storage: &mut S, slot: u8) {
        let old = cfg.slot;
        let mut buf = [0u8; MAX_SECTION_LEN];
        let meta = config::meta_from(flash_fetched(storage, SectionId::ProfileMeta(slot), &mut buf).await, slot);
        let profile = flash_fetched(storage, SectionId::Profile(slot), &mut buf).await;
        let profile = config::profile_from(profile, slot, env.model);
        cfg.switch(slot, meta, profile);
        if let Some(i) = self.overlay.iter().position(|c| c.id == SectionId::ProfileMeta(slot)) {
            let c = self.overlay.remove(i);
            let m = config::meta_from(Ok(c.bytes.as_deref()), slot).value;
            cfg.edit_meta(|x| *x = m);
        }
        if let Some(i) = self.overlay.iter().position(|c| c.id == SectionId::Profile(slot)) {
            let c = self.overlay.remove(i);
            let p = config::profile_from(Ok(c.bytes.as_deref()), slot, env.model).value;
            cfg.edit_profile(|x| *x = p);
        }
        self.game = None;
        // The slot left keeps its index entry from the flash (its unsaved
        // changes are gone).
        self.refresh_profile(storage, env, old, &mut buf).await;
    }

    /// A system layer or shift-layer change took control: the game slot
    /// stops.
    pub fn clear_game(&mut self) -> bool {
        self.game.take().is_some()
    }
}

/// What `run` answers, before it is a frame.
#[allow(clippy::large_enum_variant, reason = "one per request, on the stack: the size difference does not matter")]
enum Reply2 {
    Done(u8, Done),
    /// A `SectionData`: the section, the offset, the total, the CRC, and
    /// where the part is in `out` and its length.
    Section(SectionRef, u16, u16, u32, usize, usize),
}

/// Pass 1 of `Apply` for one staged section.
fn check(section: SectionRef, bytes: &[u8], env: &Env, has: &impl Fn(u8) -> bool) -> Result<(), Error> {
    let codec = |e: pad_config::CodecError| Error::from_codec(&e);
    let cfgerr = |e: pad_config::ConfigError| Error::from_config(&e);
    match section {
        SectionRef::Global => {
            let g: Global =
                decode_section::<pad_config::GlobalRecord>(bytes).map_err(codec)?.resolve(env.model).map_err(cfgerr)?;
            g.check_presets(has).map_err(cfgerr)
        }
        SectionRef::ProfileMeta(n) => {
            decode_section::<ProfileMetaRecord>(bytes).map_err(codec)?.resolve(n).map_err(cfgerr).map(|_| ())
        }
        SectionRef::Profile(n) => {
            let p = decode_section::<ProfileRecord>(bytes).map_err(codec)?;
            let p = p.resolve(Slot::Stored(n), env.model).map_err(cfgerr)?;
            p.check_presets(SectionId::Profile(n), has).map_err(cfgerr)
        }
        SectionRef::GameSlot => {
            let p = decode_section::<ProfileRecord>(bytes).map_err(codec)?;
            let p = p.resolve(Slot::Game, env.model).map_err(cfgerr)?;
            p.check_presets(SectionId::GameSlot, has).map_err(cfgerr)
        }
        SectionRef::LedPreset(n) => {
            decode_section::<LedPresetRecord>(bytes).map_err(codec)?.resolve(n, env.model).map_err(cfgerr).map(|_| ())
        }
        SectionRef::ModelId => {
            let m = decode_section::<ModelRecord>(bytes).map_err(codec)?;
            resolve_model(&m, env.board).map_err(cfgerr).map(|_| ())
        }
        SectionRef::Model => Err(Error::with_text(Code::BadSection)),
    }
}

// --- Hello ------------------------------------------------------------------------

/// What `Hello` says about this build and this pad.
#[derive(Clone, Copy)]
pub struct HelloInfo<'a> {
    pub build_id: &'a str,
    pub board_uid: [u8; 8],
}

/// The capabilities of this build in `env`'s identity.
pub fn capabilities(env: &Env) -> CapSet {
    let mut c = CapSet::new();
    for cap in [
        Cap::Ep0,
        Cap::Reads,
        Cap::Transactions,
        Cap::Slots,
        Cap::GameSlot,
        Cap::SetMode,
        Cap::Restart,
        Cap::RestartBootsel,
        Cap::FactoryReset,
        Cap::ModelData,
        Cap::LedPresets,
    ] {
        c = c.with_cap(cap);
    }
    if env.vendor {
        c = c.with_cap(Cap::VendorInterface).with_cap(Cap::EventPush);
    }
    c
}

/// The `Hello` reply message (`[1, {…}]`) with nonce `0xFFFF` and token
/// `0xFFFF_FFFF`, for [`crate::front::Front::publish_hello`].
pub fn hello_message(env: &Env, info: &HelloInfo<'_>, out: &mut [u8]) -> Option<usize> {
    let mut modes = List::new();
    for m in Mode::ALL {
        let _ = modes.push(config::input_mode_of(m));
    }
    let r = HelloReply {
        magic: pad_proto::HELLO_MAGIC,
        major: pad_proto::MAJOR,
        minor: pad_proto::MINOR,
        nonce: 0xFFFF,
        token: 0xFFFF_FFFF,
        capabilities: capabilities(env),
        build_id: info.build_id,
        board_uid: info.board_uid,
        board: env.board.id,
        board_name: env.board.name,
        model_id: env.model.id,
        model_hash: pad_proto::model_hash(env.board, env.model),
        key_count: env.model.keys.len() as u8,
        modes,
        slot_count: MAX_PROFILES as u8,
        name_len: pad_config::NAME_LEN as u8,
        staging_len: STAGING_LEN as u16,
        led_preset_count: MAX_LED_PRESETS as u8,
    };
    Reply::Hello(r).encode(out).ok()
}

// --- events -----------------------------------------------------------------------

/// The longest event fits [`crate::front::EVENT_BYTES`].
pub fn encode_event(e: &Event, out: &mut [u8; crate::front::EVENT_BYTES]) -> Option<usize> {
    encode_into(e, out)
}

/// Which of a pass's keys took which map, for the events: the pins that
/// went down or up, with the pass (down) or the pass before (up).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct RawEdge {
    pub time_us: u32,
    /// The debounced pins before and after.
    pub before: u32,
    pub after: u32,
    /// Of the changed pins: those that took the pin map, and those that
    /// took the shift layer (neither: the Fn key, the system layer, a key
    /// held back).
    pub game: u32,
    pub shifted: u32,
}

/// The actions of each GPIO in the pin map and in the shift layer, as
/// the events name them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Actions {
    pub key: [u8; 32],
    pub normal: [Option<pad_config::KeyAction>; 32],
    pub shift: [Option<pad_config::KeyAction>; 32],
}

impl Actions {
    pub const NONE: Self = Self { key: [255; 32], normal: [None; 32], shift: [None; 32] };

    /// The actions of `profile` on `model` (learn mode: none, the report
    /// is the pins).
    pub fn of(profile: &Profile, model: &Model, mode: Mode) -> Self {
        let mut a = Self::NONE;
        for k in model.keys {
            if let Some(i) = a.key.get_mut(k.gpio as usize) {
                *i = k.id.0;
            }
        }
        if mode == Mode::Learn {
            return a;
        }
        for (k, act) in profile.map.iter() {
            if let Some(key) = model.key(k)
                && let Some(x) = a.normal.get_mut(key.gpio as usize)
            {
                *x = Some(*act);
            }
        }
        a.shift = a.normal;
        // Fn + a key with no shift entry toggles its turbo (round 12).
        for k in model.keys {
            if profile.fn_toggles_turbo(model, k.id)
                && let Some(x) = a.shift.get_mut(k.gpio as usize)
            {
                *x = Some(pad_config::KeyAction::Turbo);
            }
        }
        for (k, act) in profile.shift.iter() {
            if let Some(key) = model.key(k)
                && let Some(x) = a.shift.get_mut(key.gpio as usize)
            {
                *x = Some(*act);
            }
        }
        a
    }

    /// The input edges of `e`, in GPIO order.
    pub fn edges(&self, e: &RawEdge) -> impl Iterator<Item = InputEdge> + '_ {
        let changed = e.before ^ e.after;
        let e = *e;
        (0..32u32).filter(move |g| changed & (1 << g) != 0 && self.key[*g as usize] != 255).map(move |g| {
            let bit = 1 << g;
            let action = if e.shifted & bit != 0 {
                // A turbo toggle ran on the config, not as a key.
                self.shift[g as usize].filter(|a| *a != pad_config::KeyAction::Turbo)
            } else if e.game & bit != 0 {
                self.normal[g as usize]
            } else {
                None
            };
            InputEdge {
                key: self.key[g as usize],
                down: e.after & bit != 0,
                // A system action ran on the config, not as a key.
                action: action.filter(|a| !a.is_system() && *a != pad_config::KeyAction::None),
                queued_us: None,
            }
        })
    }
}

// --- core 1's loop ----------------------------------------------------------------

/// The shared [`Front`]: the firmware's is a critical-section mutex
/// (each side holds it for a copy), the host tests' a `RefCell`.
pub trait FrontLock {
    fn with<R>(&self, f: impl FnOnce(&mut Front) -> R) -> R;
}

/// A request that core 1 served.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Served {
    pub handled: Handled,
    pub transport: Transport,
    pub header: Header,
}

/// The EP0 direct read of a request that came another way.
const fn op_of(r: &Request<'_>) -> Option<Ep0Op> {
    Some(match *r {
        Request::Hello(h) => Ep0Op::Hello(h),
        Request::Status(_) => Ep0Op::Status,
        Request::ListProfiles(l) => Ep0Op::ListProfiles(l),
        Request::Events(e) => Ep0Op::Events(e),
        Request::InputState(_) => Ep0Op::InputState,
        Request::ListLedPresets(l) => Ep0Op::ListLedPresets(l),
        _ => return None,
    })
}

/// Core 1, at a safe point: takes one request from the inboxes, does
/// it, and puts its reply in the reply cache (and for the vendor
/// interface, in the outbox). `None` when no request waits.
///
/// A direct read that came on the vendor interface is answered from the
/// same data as on EP0 ([`Front::direct`], [`Front::hello`]), with the
/// request's seq, and not cached.
#[allow(clippy::too_many_arguments, reason = "the core 1 state that one request can touch")]
pub async fn serve<S: Storage, L: FrontLock>(
    front: &L,
    svc: &mut Service,
    cfg: &mut Config,
    env: &Env,
    storage: &mut S,
    now: &Now,
    random: impl FnOnce() -> u32,
    out: &mut [u8; OUT_LEN],
) -> Option<Served> {
    let work = front.with(Front::take_work)?;
    let t = work.transport;
    let none = Handled { len: 0, code: 0, runtime: false, after: After::Nothing, pc: None };
    let frame: &mut [u8; MAX_FRAME_LEN] = (&mut out[..MAX_FRAME_LEN]).try_into().ok()?;
    // The vendor interface's direct reads and the frames that do not
    // decode: answered at once, not cached.
    if t == Transport::Vendor {
        let (h, req) = match decode_request_frame(work.bytes()) {
            Ok(x) => x,
            Err((h, code)) => {
                let h = h.map_or(Header::reply(0, 0), |h| Header::reply(h.token, h.seq));
                let n = error_frame(h, code, frame);
                front.with(|f| f.send(&frame[..n]));
                return Some(Served {
                    handled: Handled { len: n, code: code as u16, ..none },
                    transport: t,
                    header: h,
                });
            }
        };
        if let Some(op) = op_of(&req) {
            let reply = Header::reply(h.token, h.seq);
            let n = front.with(|f| {
                let n = match op {
                    Ep0Op::Hello(hello) => {
                        f.open_vendor();
                        f.hello(hello.nonce, reply, random, frame)
                    }
                    op => match f.session.check_direct(req.id()) {
                        Err(code) => error_frame(reply, code, frame),
                        Ok(()) => f.direct(&op, reply, now, frame),
                    },
                };
                f.send(&frame[..n]);
                n
            });
            return Some(Served { handled: Handled { len: n, ..none }, transport: t, header: reply });
        }
    }
    let Some((h, crc)) = frame_key(work.bytes()) else {
        let n = error_frame(Header::reply(0, 0), Code::BadFrame, frame);
        front.with(|f| {
            f.release_ep0();
            if t == Transport::Vendor {
                f.send(&frame[..n]);
            }
        });
        return Some(Served { handled: none, transport: t, header: Header::reply(0, 0) });
    };
    let reply_h = Header::reply(h.token, h.seq);
    // Not in the cache: refused, or another request's turn.
    let refuse = |code: Code, frame: &mut [u8; MAX_FRAME_LEN]| {
        let n = error_frame(reply_h, code, frame);
        front.with(|f| {
            f.release_ep0();
            f.set_last_result(code as u16);
            if t == Transport::Vendor {
                f.send(&frame[..n]);
            }
        });
        Some(Served { handled: Handled { len: n, code: code as u16, ..none }, transport: t, header: reply_h })
    };
    match front.with(|f| f.admit(h, crc)) {
        Admitted::Refused(_, code) => return refuse(code, frame),
        Admitted::Cache(_, Admit::Busy) => return refuse(Code::Busy, frame),
        Admitted::Cache(_, Admit::Replay | Admit::InWork) => {
            front.with(|f| {
                f.release_ep0();
                if t == Transport::Vendor
                    && let Some(n) = f.cached_reply(frame)
                {
                    f.send(&frame[..n]);
                }
            });
            return Some(Served { handled: none, transport: t, header: reply_h });
        }
        Admitted::Cache(_, Admit::Evicted) => {
            let n = error_frame(reply_h, Code::ReplyEvicted, frame);
            front.with(|f| {
                f.finish(t, &frame[..n]);
                if t == Transport::Vendor {
                    f.send(&frame[..n]);
                }
            });
            let handled = Handled { len: n, code: Code::ReplyEvicted as u16, ..none };
            return Some(Served { handled, transport: t, header: reply_h });
        }
        Admitted::Cache(_, Admit::Run) => {}
    }
    let decoded = decode_request_frame(work.bytes()).map(|(_, r)| r).map_err(|(_, c)| c);
    let handled = match decoded.as_ref().ok().and_then(op_of) {
        // A direct read submitted with a token: the same answer, cached.
        Some(op) => {
            let n = match op {
                Ep0Op::Hello(_) => error_frame(reply_h, Code::BadMessage, frame),
                op => front.with(|f| f.direct(&op, reply_h, now, frame)),
            };
            Handled { len: n, ..none }
        }
        None => svc.handle(cfg, env, storage, reply_h, decoded, out).await,
    };
    let n = handled.len;
    front.with(|f| {
        f.finish(t, &out[..n]);
        f.set_last_result(handled.code);
        if handled.after != After::Nothing {
            f.await_delivery(reply_h.token, reply_h.seq);
        }
        if t == Transport::Vendor {
            f.send(&out[..n]);
        }
    });
    Some(Served { handled, transport: t, header: reply_h })
}

/// Publishes what the direct reads answer from: the status (with the
/// last result kept), the profile and preset entries.
pub fn publish<L: FrontLock>(front: &L, svc: &mut Service, cfg: &Config, env: &Env, layer: bool) {
    let profiles = svc.profile_entries(cfg);
    let presets = svc.preset_entries();
    let last = front.with(|f| f.status().last_result);
    let status = svc.status(cfg, env, layer, last);
    front.with(|f| {
        f.publish_status(status);
        for (i, e) in profiles.iter().enumerate() {
            f.publish_profile(i as u8, *e);
        }
        for (i, e) in presets.iter().enumerate() {
            f.publish_preset(i as u8, *e);
        }
    });
}

/// Adds one event to the ring (core 1): its seq from the ring, encoded
/// outside the lock (core 1 is the only writer, and nothing awaits in
/// between).
pub fn push_event<L: FrontLock>(front: &L, time_us: u32, kind: EventKind) {
    let seq = front.with(|f| f.event_seq());
    let mut b = [0u8; crate::front::EVENT_BYTES];
    if let Some(n) = encode_event(&Event { seq, time_us, kind: Some(kind) }, &mut b) {
        front.with(|f| f.push_event(seq, &b[..n]));
    }
}

/// What the config events are made from: a change between two looks is
/// an event (`ProfileChanged`, `ModeChanged`, `SystemLayer`,
/// `ConfigChanged`, `GameSlotSet`/`Cleared`, `RestartPending`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Watch {
    slot: u8,
    mode: Mode,
    layer: bool,
    generation: u32,
    game: bool,
    restart: bool,
}

impl Watch {
    pub fn of(svc: &Service, cfg: &Config, layer: bool) -> Self {
        Self {
            slot: cfg.slot,
            mode: svc.next_mode(cfg),
            layer,
            generation: cfg.generation(),
            game: svc.game_active(),
            restart: svc.restart_pending(),
        }
    }

    /// The events from `self` to `now`.
    pub fn events(&self, now: &Watch) -> Vec<EventKind, 6> {
        let mut v = Vec::new();
        if now.slot != self.slot {
            let _ = v.push(EventKind::ProfileChanged(now.slot));
        }
        if now.mode != self.mode {
            let _ = v.push(EventKind::ModeChanged(config::input_mode_of(now.mode)));
        }
        if now.layer != self.layer {
            let _ = v.push(EventKind::SystemLayer(now.layer));
        }
        if now.generation != self.generation {
            let _ = v.push(EventKind::ConfigChanged(now.generation));
        }
        if now.game != self.game {
            let _ = v.push(if now.game { EventKind::GameSlotSet } else { EventKind::GameSlotCleared });
        }
        if now.restart && !self.restart {
            let _ = v.push(EventKind::RestartPending);
        }
        v
    }
}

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
//!   another mode carries the [`Config`]'s unsaved parts and the game
//!   slot only ([`crate::handoff`]): the overlay is lost then (an open
//!   question, docs/m2-plan.md).
//! - The **index** of the 16 profile slots and the 16 LED preset slots:
//!   which hold something, the names, cycle flags and hashes, for
//!   `ListProfiles`, `ListLedPresets` and the profile cycle. Built at
//!   boot from the store, kept up to date by every change here.
//! - The **game slot**: a profile in RAM only that runs in place of the
//!   active one ([`Service::runtime`]). A profile switch, `Revert`, a
//!   change from the pad's keys, BOOTSEL, a factory reset or a power cut
//!   clears it. A restart (a mode change) keeps it: the hand-off carries
//!   it ([`Service::restore_game`], decision 2026-10-29).
//! - The **game screen's sections** (2026-11-06, [`images`]): a stored
//!   slot's go to the image region at `Apply`, outside `Save` and
//!   `Revert` and the overlay; the game slot's stay in RAM.
//! - The **macros** (2026-11-10, [`macros`]): a slot's are config
//!   sections in the overlay, the active slot's too; the game slot's
//!   stay in RAM.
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
mod check;
mod events;
mod hello;
#[cfg(feature = "host-port")]
mod host_send;
mod images;
mod macros;
#[cfg(feature = "xsm3")]
pub mod secret;
mod serve;
mod slots;

// The same paths as before the split. The firmware does not name all
// of them; the host tests and vpad do.
#[allow(unused_imports, reason = "the host tests and vpad use them")]
pub use events::{Actions, DownActions, RawEdge, Watch, encode_event, push_event};
#[allow(unused_imports, reason = "the host tests and vpad use them")]
pub use hello::{HelloInfo, HelloName, capabilities, hello_message};
#[cfg(feature = "host-port")]
pub use host_send::HostLink;
#[cfg(not(target_os = "none"))]
pub use images::RamImages;
pub use images::{GameImages, hash_of};
pub use macros::RunningMacros;
#[allow(unused_imports, reason = "the host tests and vpad use them")]
pub use serve::{FrontLock, Publish, Served, publish, serve};

use crate::config::{self, Config, Loaded, Part, Runtime};
use crate::front::{Admitted, ENTRY_BYTES, Entry, Front, Now, StatusFields, Transport, error_frame, frame_key};
use crate::layer::Pc;
use crate::mode::Mode;
use check::check;
use heapless::Vec;
use minicbor::Encode;
use minicbor::encode::write::Cursor;
use pad_boards::{Board, Model};
use pad_config::crc::{Crc32, crc32};
use pad_config::{
    ImagePart, LedPreset, LedPresetRecord, MAX_LED_PRESETS, MAX_PROFILES, MAX_SECTION_LEN, ModelRecord, Profile,
    ProfileMeta, ProfileMetaRecord, ProfileRecord, SCHEMA_VERSION, SectionId, Slot, WireText, decode_section,
    encode_section, resolve_model,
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
    /// Erases every value and the image region (the factory reset).
    async fn format(&mut self) -> Result<(), pad_store::Error>;
    /// The image region (configuration §7.2.1, 2026-11-06): `slot`'s
    /// `part`, copied into `out`. `None`: no such part.
    async fn image(&mut self, slot: u8, part: ImagePart, out: &mut [u8]) -> Option<usize>;
    /// The CRC-32 of `slot`'s `part`; `None`: no such part.
    fn image_hash(&mut self, slot: u8, part: ImagePart) -> Option<u32>;
    /// Writes the parts of `slot` that are `Some` (an empty one: no part)
    /// and keeps the others; all empty is a clear. On the flash at once.
    async fn write_images(&mut self, slot: u8, parts: [Option<&[u8]>; 3]) -> Result<(), Code>;
    /// The settings map's use after the last finished request
    /// (`pad_store::Store::usage`, 2026-11-10): no flash read.
    fn usage(&mut self) -> Option<pad_store::Usage>;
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
        | Request::ListChoices(_)
        | Request::GetSection(_)
        | Request::Begin(_)
        | Request::Put(_)
        | Request::Restart(_)
        | Request::FactoryReset(_)
        | Request::PutSecret(_)
        | Request::EraseSecret(_)
        | Request::SecretStatus(_)
        | Request::HostPort(_)
        | Request::HostSend(_)
        | Request::HostControl(_)
        | Request::HostSwitch(_) => None,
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

/// An `Apply` of these sections shows no banner (design §6.8.8): each
/// one is an image section. A live preview puts images 2 to 4 times a
/// second, and a banner each time would cover the screen. An empty
/// transaction is not "images only": its `Apply` keeps the banner.
pub fn images_only(mut sections: impl Iterator<Item = SectionRef>) -> bool {
    let mut any = false;
    let all = sections.all(|s| {
        any = true;
        s.image().is_some()
    });
    any && all
}

/// The sections that differ from the flash, for `Status`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Unsaved {
    /// The global section.
    pub global: bool,
    /// The model ID section.
    pub model: bool,
    /// Bit `n`: profile slot `n` (its name, cycle flag or content).
    pub profiles: u16,
    /// Bit `n`: LED preset slot `n`.
    pub presets: u16,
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
pub(crate) struct Staged {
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
    /// The game slot's labels, icons and splash (2026-11-06).
    game_images: GameImages,
    /// The game slot's macros (2026-11-10).
    game_macros: macros::GameMacros,
    /// The CRC-32 of each slot's macros, the overlay's or the storage's
    /// (`None`: none).
    macros_hashes: [Option<u32>; MAX_PROFILES],
    /// The record that every macros decode writes (about 1.6 KB): here,
    /// in the service's static, and never on core 1's stack (round M:
    /// the copies of a decode by value overflowed it, design §10.9.1).
    macros_record: pad_config::MacrosRecord,
    /// The CRC-32 of each slot's labels, screen and splash in the image
    /// region (`None`: no such part).
    image_hashes: [[Option<u32>; 3]; MAX_PROFILES],
    /// The settings map's use (2026-11-10): taken from the storage after
    /// each request, the boot, a save and a revert.
    storage_use: Option<pad_store::Usage>,
    /// `SetMode { one_boot }`: the mode of the next `Restart`.
    one_boot: Option<InputMode>,
    tokens: Tokens,
    /// xorshift32 state for the tokens; seeded from the ROSC.
    rng: u32,
    profiles_gen: u32,
    /// The CRC-32 of the published profile entries: a change bumps
    /// `profiles_gen`.
    entries_crc: u32,
    /// Goes up when the published LED preset entries change.
    presets_gen: u32,
    /// The CRC-32 of the published preset entries; `None` before the
    /// first publish (the CRC of no presets is 0).
    presets_crc: Option<u32>,
    /// `config_gen` after the last request that changed the config.
    channel_gen: u32,
    restart_pending: bool,
    /// The signer's counts for `SecretStatus` (2026-11-04).
    #[cfg(feature = "xsm3")]
    signer: secret::SignerStats,
    /// The host port's record for `HostPort` (2026-11-06).
    #[cfg(feature = "host-port")]
    host_port: pad_proto::HostPortReply,
    /// The host task's side of `HostSend` (2026-11-07). `None`: not set
    /// (`500`).
    #[cfg(feature = "host-port")]
    host_link: Option<&'static dyn HostLink>,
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
            game_images: GameImages::new(),
            game_macros: Vec::new(),
            macros_hashes: [None; MAX_PROFILES],
            macros_record: pad_config::MacrosRecord::new(),
            image_hashes: [[None; 3]; MAX_PROFILES],
            storage_use: None,
            one_boot: None,
            tokens: Tokens { newer: None, unsaved: None, reset: None },
            rng: seed | 1,
            profiles_gen: 0,
            entries_crc: 0,
            presets_gen: 0,
            presets_crc: None,
            channel_gen: 0,
            restart_pending: false,
            #[cfg(feature = "xsm3")]
            signer: secret::SignerStats {
                in_use: false,
                answered: 0,
                refused: 0,
                last_refusal: None,
                longest_us: None,
            },
            #[cfg(feature = "host-port")]
            host_port: pad_proto::HostPortReply::new(),
            #[cfg(feature = "host-port")]
            host_link: None,
        }
    }

    /// The signer's counts that `SecretStatus` answers with: the
    /// firmware copies them before each serve.
    #[cfg(feature = "xsm3")]
    pub fn set_signer(&mut self, stats: secret::SignerStats) {
        self.signer = stats;
    }

    /// The host port's record that `HostPort` answers with: the firmware
    /// copies it before each serve.
    #[cfg(feature = "host-port")]
    pub fn set_host_port(&mut self, record: &pad_proto::HostPortReply) {
        self.host_port.clone_from(record);
    }

    /// The host task's side of `HostSend`: the firmware sets it once at
    /// the start.
    #[cfg(feature = "host-port")]
    pub fn set_host_link(&mut self, link: &'static dyn HostLink) {
        self.host_link = Some(link);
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

    /// Builds the index from the store (core 1 at boot: 48 reads on core
    /// 0, one at a time: the meta and the content of each profile slot,
    /// each LED preset).
    ///
    /// A key that the store does not have costs a scan of the whole map
    /// (pad-store's cache only knows where the stored keys are), and on
    /// core 0 each read of the scan waits for an input pass (`storage.rs`):
    /// on a well-used store, a few hundred ms per empty slot (round 16b).
    /// Only the boot builds the whole index; every change refreshes the
    /// slots it touched.
    pub async fn boot<S: Storage>(&mut self, storage: &mut S, env: &Env) {
        let mut buf = [0u8; MAX_SECTION_LEN];
        for slot in 0..MAX_PROFILES as u8 {
            self.refresh_profile(storage, env, slot).await;
            self.refresh_images(storage, slot);
            self.refresh_macros(storage, slot).await;
        }
        for slot in 0..MAX_LED_PRESETS as u8 {
            self.refresh_preset(storage, slot, &mut buf).await;
        }
        self.storage_use = storage.usage();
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
        let (meta, profile, _) = self.read_slot(storage, env, slot).await;
        (meta, profile)
    }

    /// [`Self::load_slot`], and whether the slot has a content record:
    /// two reads.
    async fn read_slot<S: Storage>(
        &self,
        storage: &mut S,
        env: &Env,
        slot: u8,
    ) -> (Loaded<ProfileMeta>, Loaded<Profile>, bool) {
        let mut buf = [0u8; MAX_SECTION_LEN];
        let meta = config::meta_from(self.fetched(storage, SectionId::ProfileMeta(slot), &mut buf).await, slot);
        let fetched = self.fetched(storage, SectionId::Profile(slot), &mut buf).await;
        let has_content = matches!(fetched, Ok(Some(_)));
        let profile = config::profile_from(fetched, slot, env.model);
        (meta, profile, has_content)
    }

    /// A slot's index entry from its loaded meta and content.
    fn slot_info(slot: u8, meta: &Loaded<ProfileMeta>, profile: &Loaded<Profile>, has_content: bool) -> SlotInfo {
        SlotInfo {
            present: slot == 0 || has_content,
            name: meta.value.name.clone(),
            enabled: meta.value.enabled,
            hash: profile.value.content_hash(),
            newer: meta.newer || profile.newer,
        }
    }

    async fn refresh_profile<S: Storage>(&mut self, storage: &mut S, env: &Env, slot: u8) {
        let (meta, profile, has_content) = self.read_slot(storage, env, slot).await;
        self.profiles[slot as usize] = Self::slot_info(slot, &meta, &profile, has_content);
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

    /// The CRC-32 of a preset slot's bytes (the overlay's, else the
    /// store's), or `None` when the slot holds no preset. The lights
    /// resolve the LED choice with it, and see a preset write by it.
    pub fn preset_hash(&self, slot: u8) -> Option<u32> {
        self.presets.get(slot as usize).filter(|p| p.present).map(|p| p.hash)
    }

    /// A preset slot, resolved for the lights (the overlay first). `None`
    /// for an empty slot, or one that does not read, decode or resolve.
    pub async fn load_preset<S: Storage>(&self, storage: &mut S, env: &Env, slot: u8) -> Option<LedPreset> {
        let mut buf = [0u8; MAX_SECTION_LEN];
        let n = self.fetch(storage, SectionId::LedPreset(slot), &mut buf).await.ok()??;
        let rec = decode_section::<LedPresetRecord>(&buf[..n]).ok()?;
        rec.resolve(slot, env.model).ok()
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

    /// The game slot, for the restart hand-off.
    pub fn game(&self) -> Option<&Profile> {
        self.game.as_ref()
    }

    /// The boot after a restart: the game slot that the hand-off carried
    /// runs again. Call [`Service::check_game_presets`] once the index
    /// is built.
    pub fn restore_game(&mut self, game: Option<Profile>) {
        self.game = game;
    }

    /// After [`Service::boot`]: checks the game slot's LED presets
    /// against the slot index, as `Apply` checks them. A preset that is
    /// gone drops the game slot, because `Apply` refuses such a game
    /// slot (`216`). This occurs when the preset was only in the overlay:
    /// a restart loses the overlay. The error names the field, for the
    /// log; `Ok` when the slot stays or none is set.
    pub fn check_game_presets(&mut self) -> Result<(), pad_config::ConfigError> {
        let Some(g) = &self.game else { return Ok(()) };
        let r = g.check_presets(SectionId::GameSlot, |n| self.has_preset(n));
        if r.is_err() {
            self.game = None;
            self.game_images.clear();
            self.game_macros.clear();
        }
        r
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
        let u = self.unsaved_sections(cfg);
        for (on, bit) in [
            (self.unsaved(cfg), UNSAVED),
            (layer, SYSTEM_LAYER),
            (newer, NEWER_CONFIG),
            (self.game.is_some(), GAME_SLOT),
            (self.restart_pending, RESTART_PENDING),
            (self.txn.is_some(), TRANSACTION),
            (u.global, UNSAVED_GLOBAL),
            (u.model, UNSAVED_MODEL),
            (self.one_boot.is_some(), ONE_BOOT),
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
            unsaved_profiles: u.profiles,
            unsaved_presets: u.presets,
            next_mode: config::input_mode_of(self.next_mode(cfg)) as u8,
            default_mode: cfg.global.default_mode as u8,
            presets_gen: self.presets_gen,
            channel_gen: self.channel_gen,
            game_hashes: self.game_hashes(),
            storage: self.storage_use(),
        }
    }

    /// The storage's use for `Status` field 18 (2026-11-10).
    fn storage_use(&self) -> Option<StorageUse> {
        let u = self.storage_use?;
        let images = self.image_hashes.iter().filter(|h| h.iter().any(Option::is_some)).count();
        // At most MAX_PROFILES (16).
        let image_slots = u8::try_from(images).unwrap_or(u8::MAX);
        Some(StorageUse { used: u.used, capacity: u.capacity, largest: u.largest, image_slots })
    }

    /// Which sections differ from the flash (`Status`, owner decision B
    /// of 2026-10-28): the active slot's from the [`Config`], the other
    /// slots', the presets' and the model's from the overlay.
    pub fn unsaved_sections(&self, cfg: &Config) -> Unsaved {
        let mut u = Unsaved { global: cfg.part_unsaved(Part::Global), model: false, profiles: 0, presets: 0 };
        if cfg.part_unsaved(Part::Meta) || cfg.part_unsaved(Part::Profile) {
            u.profiles |= 1 << cfg.slot;
        }
        for c in &self.overlay {
            match c.id {
                SectionId::Profile(n) | SectionId::ProfileMeta(n) | SectionId::Macros(n) => u.profiles |= 1 << n,
                SectionId::LedPreset(n) => u.presets |= 1 << n,
                SectionId::Model => u.model = true,
                SectionId::Global => u.global = true,
                // RAM only: never saved.
                SectionId::GameSlot | SectionId::GameMacros => {}
            }
        }
        u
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
            let [labels_hash, screen_hash, splash_hash] = self.image_hashes(slot);
            let (name, enabled, hash) = if slot == cfg.slot {
                (cfg.meta.name.clone(), cfg.meta.enabled, cfg.profile.content_hash())
            } else {
                (i.name.clone(), i.enabled, i.hash)
            };
            let name = WireText::Ok(name);
            let macros_hash = self.macros_hash(slot);
            let e = ProfileEntry { slot, name, enabled, hash, labels_hash, screen_hash, splash_hash, macros_hash };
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

    /// The `LedPresetEntry` of each slot, encoded. Bumps `presets_gen`
    /// when they changed since the last call.
    pub fn preset_entries(&mut self) -> [Entry; MAX_LED_PRESETS] {
        let mut out = [Entry::EMPTY; MAX_LED_PRESETS];
        let mut crc = Crc32::new();
        for (slot, p) in self.presets.iter().enumerate().filter(|(_, p)| p.present) {
            let e = LedPresetEntry { slot: slot as u8, name: WireText::Ok(p.name.clone()), hash: p.hash };
            let mut b = [0u8; ENTRY_BYTES];
            if let Some(n) = encode_into(&e, &mut b) {
                crc.update(&b[..n]);
                out[slot] = Entry::new(&b[..n]).unwrap_or(Entry::EMPTY);
            }
        }
        let crc = Some(crc.finish());
        if crc != self.presets_crc {
            if self.presets_crc.is_some() {
                self.presets_gen = self.presets_gen.wrapping_add(1);
            }
            self.presets_crc = crc;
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
        let before = cfg.generation();
        let r = match req {
            Err(code) => Err(Error::new(code)),
            Ok(req) => {
                // Read before `run`: the `Apply` ends the transaction.
                let images_only = self.txn.as_ref().is_some_and(|t| images_only(t.sections.iter().map(|s| s.section)));
                let pc = match req {
                    Request::Apply(_) if images_only => None,
                    _ => pc_change(&req),
                };
                let r = self.run(cfg, env, storage, req, &mut h, out).await;
                self.storage_use = storage.usage();
                if r.is_ok() {
                    h.pc = pc;
                }
                r
            }
        };
        if cfg.generation() != before {
            self.channel_gen = cfg.generation();
        }
        match r {
            Ok(Reply2::Done(to, done)) => {
                h.len = Reply::Done { to, done }.to_frame(header, out).unwrap_or(0);
            }
            #[cfg(feature = "xsm3")]
            Ok(Reply2::Secret(s)) => {
                h.len = Reply::SecretStatus(s).to_frame(header, out).unwrap_or(0);
            }
            #[cfg(feature = "host-port")]
            Ok(Reply2::HostPort(r)) => h.len = Reply::HostPort(r).to_frame(header, out).unwrap_or(0),
            #[cfg(feature = "host-port")]
            Ok(Reply2::HostSend(r)) => h.len = Reply::HostSend(r).to_frame(header, out).unwrap_or(0),
            #[cfg(feature = "host-port")]
            Ok(Reply2::HostControl(r)) => h.len = Reply::HostControl(r).to_frame(header, out).unwrap_or(0),
            #[cfg(feature = "host-port")]
            Ok(Reply2::HostSwitch(r)) => h.len = Reply::HostSwitch(r).to_frame(header, out).unwrap_or(0),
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
            | Request::ListLedPresets(_)
            | Request::ListChoices(_) => Err(Error::with_text(Code::BadMessage)),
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
                self.clear_macros(c.slot)?;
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
                self.game_images.clear();
                self.game_macros.clear();
                if self.game.take().is_some() {
                    cfg.touch();
                    h.runtime = true;
                }
                Ok(Reply2::Done(id, self.gens(cfg, live())))
            }
            Request::SetMode(m) => {
                let mode = m.mode.ok_or_else(|| Error::with_text(Code::UnknownCode))?;
                if mode == InputMode::Learn && !m.one_boot {
                    // Owner, 2026-10-28: learn mode as the default would
                    // start every boot with no channel and no Fn layer.
                    // The same error as a global record with it.
                    let e = pad_config::ConfigError {
                        section: SectionId::Global,
                        field: "default_mode",
                        key: None,
                        kind: pad_config::ErrorKind::LearnAtPlugIn,
                    };
                    return Err(Error::from_config(&e));
                }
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
                self.factory_reset(storage).await.map_err(|e| Error::with_text(storage_code(e)))?;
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
            // The secrets (2026-11-04): the storage only, not the config.
            #[cfg(feature = "xsm3")]
            Request::PutSecret(p) => secret::put(storage, p.kind, p.bytes).await.map(|()| Reply2::Done(id, live())),
            #[cfg(feature = "xsm3")]
            Request::EraseSecret(e) => secret::erase(storage, e.kind).await.map(|()| Reply2::Done(id, live())),
            #[cfg(feature = "xsm3")]
            Request::SecretStatus(s) => secret::status(storage, s.kind, self.signer).await.map(Reply2::Secret),
            #[cfg(not(feature = "xsm3"))]
            Request::PutSecret(_) | Request::EraseSecret(_) | Request::SecretStatus(_) => {
                Err(Error::with_text(Code::NotSupported))
            }
            // The host port (2026-11-06; host_send.rs): its record, the
            // send, the control transfer and the Switch host.
            #[cfg(feature = "host-port")]
            Request::HostPort(_) => Ok(Reply2::HostPort(self.host_port.clone())),
            #[cfg(feature = "host-port")]
            Request::HostSend(s) => {
                Ok(Reply2::HostSend(host_send::send(host_send::linked(self.host_link)?, s.bytes).await))
            }
            #[cfg(feature = "host-port")]
            Request::HostControl(c) => {
                Ok(Reply2::HostControl(host_send::control(host_send::linked(self.host_link)?, &c).await))
            }
            #[cfg(feature = "host-port")]
            Request::HostSwitch(s) => host_send::switch(self.host_link, &s).map(Reply2::HostSwitch),
            #[cfg(not(feature = "host-port"))]
            Request::HostPort(_) | Request::HostSend(_) | Request::HostControl(_) | Request::HostSwitch(_) => {
                Err(Error::with_text(Code::NotSupported))
            }
        }
    }

    /// `config_gen` and `profiles_gen` after the change.
    fn gens(&mut self, cfg: &Config, d: Done) -> Done {
        let _ = self.profile_entries(cfg);
        Done { config_gen: Some(cfg.generation()), profiles_gen: Some(self.profiles_gen), ..d }
    }

    /// The mode of a `Restart { Pad }`: the one-boot mode, else the mode
    /// at plug-in (with no boot key held) of the RAM config: a Switch Pro
    /// with `added` at relay (`relay::plug_in`, 2026-11-08).
    pub fn next_mode(&self, cfg: &Config) -> Mode {
        match self.one_boot {
            Some(m) => config::mode_of(m),
            None => {
                crate::relay::plug_in(
                    cfg.global.added,
                    None,
                    cfg.profile.mode.map(config::mode_of),
                    config::mode_of(cfg.global.default_mode),
                )
                .0
            }
        }
    }

    /// Writes a section into the overlay (`None`: removed). The bytes go
    /// into the overlay's entry in place: a `Change` (1 KB) by value cost
    /// 4 KB of core 1's stack (design §10.9.1).
    fn change(&mut self, id: SectionId, bytes: Option<&[u8]>) -> Result<(), Error> {
        if bytes.is_some_and(|b| b.len() > MAX_SECTION_LEN) {
            return Err(Error::with_text(Code::BadLength));
        }
        let c = match self.overlay.iter().position(|c| c.id == id) {
            Some(i) => &mut self.overlay[i],
            None => {
                self.overlay
                    .push(Change { id, bytes: None })
                    .map_err(|_| err_text(Code::StagingFull, "too many unsaved sections: save first"))?;
                let last = self.overlay.len() - 1;
                &mut self.overlay[last]
            }
        };
        match bytes {
            Some(b) => {
                let v = c.bytes.get_or_insert_with(Vec::new);
                v.clear();
                // At most MAX_SECTION_LEN: checked above.
                let _ = v.extend_from_slice(b);
            }
            None => c.bytes = None,
        }
        Ok(())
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
            SectionRef::GameMacros => self.get_game_macros(buf)?,
            sec if sec.image().is_some() => {
                let Some((part, slot)) = sec.image() else { return Err(Error::with_text(Code::BadSection)) };
                self.get_image(storage, part, slot, buf).await?
            }
            sec => {
                let id = sec.section_id().ok_or_else(|| Error::with_text(Code::BadSection))?;
                match id {
                    SectionId::Profile(s) | SectionId::ProfileMeta(s) | SectionId::Macros(s) => {
                        slot_ok(s, MAX_PROFILES)?
                    }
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
            SectionRef::Profile(s)
            | SectionRef::ProfileMeta(s)
            | SectionRef::Labels(s)
            | SectionRef::Screen(s)
            | SectionRef::Splash(s)
            | SectionRef::Macros(s) => slot_ok(s, MAX_PROFILES)?,
            SectionRef::LedPreset(s) => slot_ok(s, MAX_LED_PRESETS)?,
            _ => {}
        }
        let max = p.section.max_len();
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
        self.check_images(cfg, &sections)?;
        self.check_macros(cfg, &sections)?;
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
        // Pass 2: the images go to the flash first (outside Save and
        // Revert), then the config sections go live.
        self.apply_images(storage, &sections).await?;
        // A new game slot profile drops the old game's macros; the ones
        // that come with it are set below (as the images).
        if sections.iter().any(|s| s.section == SectionRef::GameSlot) {
            self.game_macros.clear();
        }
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
                SectionRef::Macros(n) => self.apply_macros(Some(n), bytes)?,
                SectionRef::GameMacros => self.apply_macros(None, bytes)?,
                SectionRef::Model => return Err(Error::with_text(Code::BadSection)),
                // Written above.
                SectionRef::Labels(_)
                | SectionRef::GameLabels
                | SectionRef::Screen(_)
                | SectionRef::GameScreen
                | SectionRef::Splash(_)
                | SectionRef::GameSplash => {}
            }
        }
        for n in refresh {
            self.refresh_profile(storage, env, n).await;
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
            let (id, removed) = (c.id, c.bytes.is_none());
            self.overlay.remove(0);
            match id {
                SectionId::Profile(s) | SectionId::ProfileMeta(s) => self.refresh_profile(storage, env, s).await,
                SectionId::LedPreset(s) => self.refresh_preset(storage, s, &mut buf).await,
                _ => {}
            }
            // A cleared slot's images go with it (2026-11-06).
            if let (SectionId::Profile(s), true) = (id, removed) {
                self.clear_images(storage, s).await?;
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
        let r = self.save(cfg, env, storage, token).await;
        self.storage_use = storage.usage();
        r
    }

    /// Drops every RAM change: the overlay, a transaction, the game slot;
    /// the globals and the active profile from the flash again.
    ///
    /// The index is refreshed only where it can differ from the flash
    /// (round 16b): the active slot, and the slots and presets that the
    /// overlay wrote. Every other change to the index goes through the
    /// overlay or a switch (which refreshes the slot it leaves). Before,
    /// `Revert` rebuilt the whole index as the boot does: 67 reads on core
    /// 0, most of them of keys the store does not have (a scan of the
    /// whole map each): on the S16's store, longer than padctl's 10 s
    /// wait for the reply. Now 3 reads, plus 2 per profile slot and 1 per
    /// preset that the overlay held.
    pub async fn revert<S: Storage>(&mut self, cfg: &mut Config, env: &Env, storage: &mut S) {
        let (mut slots, mut presets, mut macros) = (0u32, 0u32, 0u32);
        for c in &self.overlay {
            match c.id {
                SectionId::Profile(s) | SectionId::ProfileMeta(s) => slots |= 1 << s,
                SectionId::LedPreset(s) => presets |= 1 << s,
                SectionId::Macros(s) => macros |= 1 << s,
                _ => {}
            }
        }
        self.overlay.clear();
        self.txn = None;
        self.game = None;
        self.game_images.clear();
        self.game_macros.clear();
        self.one_boot = None;
        let mut buf = [0u8; MAX_SECTION_LEN];
        let global = config::global_from(self.fetched(storage, SectionId::Global, &mut buf).await, env.model);
        let slot = cfg.slot;
        let (meta, profile, has_content) = self.read_slot(storage, env, slot).await;
        self.profiles[slot as usize] = Self::slot_info(slot, &meta, &profile, has_content);
        cfg.revert(global, meta, profile);
        slots &= !(1 << slot);
        for s in (0..MAX_PROFILES as u8).filter(|s| (slots & (1 << s)) != 0) {
            self.refresh_profile(storage, env, s).await;
            // A slot that only the overlay held: its images were written
            // at an Apply and go now (2026-11-06). A failed erase leaves
            // them; the next profile there shows them.
            if !self.profiles[s as usize].present {
                let _ = self.clear_images(storage, s).await;
            }
        }
        for s in (0..MAX_LED_PRESETS as u8).filter(|s| (presets & (1 << s)) != 0) {
            self.refresh_preset(storage, s, &mut buf).await;
        }
        for s in (0..MAX_PROFILES as u8).filter(|s| (macros & (1 << s)) != 0) {
            self.refresh_macros(storage, s).await;
        }
        self.storage_use = storage.usage();
    }
}

/// What `run` answers, before it is a frame.
#[allow(clippy::large_enum_variant, reason = "one per request, on the stack: the size difference does not matter")]
enum Reply2 {
    Done(u8, Done),
    /// A `SectionData`: the section, the offset, the total, the CRC, and
    /// where the part is in `out` and its length.
    Section(SectionRef, u16, u16, u32, usize, usize),
    /// A `SecretStatusReply` (2026-11-04).
    #[cfg(feature = "xsm3")]
    Secret(pad_proto::SecretStatusReply),
    /// The host port's replies (2026-11-06, host_send.rs).
    #[cfg(feature = "host-port")]
    HostPort(pad_proto::HostPortReply),
    #[cfg(feature = "host-port")]
    HostSend(pad_proto::HostSendReply),
    #[cfg(feature = "host-port")]
    HostControl(pad_proto::HostControlReply),
    #[cfg(feature = "host-port")]
    HostSwitch(pad_proto::HostSwitchReply),
}

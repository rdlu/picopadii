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
//! - The **variants** (2026-11-11, [`variants`]): saved at once in their
//!   own flash area at `Apply`, outside `Save` and `Revert` and the
//!   overlay; the active one is a RAM pick of the running profile.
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
//! on padii-store's mock flash.

// A request's error is the wire's `Error` (128 bytes, its text and path
// inline: no allocator).
#![allow(clippy::result_large_err, reason = "made once per request, never in a loop")]
mod check;
mod events;
mod hello;
#[cfg(feature = "host-port")]
mod host_send;
mod images;
mod index;
mod macros;
mod save;
#[cfg(feature = "xsm3")]
pub mod secret;
mod section;
mod serve;
mod slots;
mod status;
mod txn;
mod variants;
pub use variants::{NAMES, Names};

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
use padii_boards::{Board, Model};
use padii_config::crc::{Crc32, crc32};
use padii_config::{
    ImagePart, LedPreset, LedPresetRecord, MAX_LED_PRESETS, MAX_PROFILES, MAX_SECTION_LEN, ModelRecord, Profile,
    ProfileMeta, ProfileMetaRecord, ProfileRecord, SCHEMA_VERSION, SectionId, Slot, WireText, decode_section,
    encode_section, resolve_model,
};
use padii_proto::ep0::Ep0Op;
use padii_proto::error::{Code, Error};
use padii_proto::frame::{Header, MAX_FRAME_LEN};
use padii_proto::ignored::{Ignored, ignored_fields};
use padii_proto::msg::*;
use padii_proto::session::Admit;
use padii_proto::{CapSet, InputMode, List, ModelView, Reply, Request, decode_request_frame};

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
pub const OUT_LEN: usize = padii_proto::MAX_FRAME_LEN + MODEL_DATA_LEN;

/// The settings storage, as core 1 reaches it: the firmware's goes
/// through core 0 (`storage.rs`), the host tests' is a padii-store `Store`
/// on the mock flash.
#[allow(async_fn_in_trait, reason = "the firmware runs it on one executor: no caller needs a `Send` future")]
pub trait Storage {
    async fn load(&mut self, key: padii_store::Key, out: &mut [u8]) -> Result<Option<usize>, padii_store::Error>;
    async fn save(&mut self, key: padii_store::Key, bytes: &[u8]) -> Result<(), padii_store::Error>;
    async fn remove(&mut self, key: padii_store::Key) -> Result<(), padii_store::Error>;
    /// Erases every value and the image region (the factory reset).
    async fn format(&mut self) -> Result<(), padii_store::Error>;
    /// The image region (configuration §7.2.1, 2026-11-06): `slot`'s
    /// `part`, copied into `out`. `None`: no such part.
    async fn image(&mut self, slot: u8, part: ImagePart, out: &mut [u8]) -> Option<usize>;
    /// The CRC-32 of `slot`'s `part`; `None`: no such part.
    fn image_hash(&mut self, slot: u8, part: ImagePart) -> Option<u32>;
    /// Writes the parts of `slot` that are `Some` (an empty one: no part)
    /// and keeps the others; all empty is a clear. On the flash at once.
    async fn write_images(&mut self, slot: u8, parts: [Option<&[u8]>; 3]) -> Result<(), Code>;
    /// The settings map's use after the last finished request
    /// (`padii_store::Store::usage`, 2026-11-10): no flash read.
    fn usage(&mut self) -> Option<padii_store::Usage>;
    /// The capture log on the flash (2026-11-11): its bytes with its
    /// header, empty when there is none. Read before any await.
    fn capture(&mut self) -> &[u8] {
        &[]
    }
    /// Erases the capture log and the arm marker.
    async fn clear_capture(&mut self) -> Result<(), Code> {
        Err(Code::NotSupported)
    }
    /// The arm marker is on the flash (2026-11-11): the next plug-in
    /// records a capture.
    fn capture_armed(&mut self) -> bool {
        false
    }
    /// A capture of this boot is not on the flash yet (2026-11-11): it
    /// records, or its save runs. Its entries now.
    fn capture_recording(&mut self) -> Option<u32> {
        None
    }
    /// Writes the arm marker.
    async fn arm_capture(&mut self) -> Result<(), Code> {
        Err(Code::NotSupported)
    }
    /// The variants area (2026-11-11, configuration §7.1.2): the variant
    /// `id` into `out`. `Ok(None)`: no such variant.
    async fn load_variant(&mut self, id: u8, out: &mut [u8]) -> Result<Option<usize>, Code> {
        let _ = (id, out);
        Ok(None)
    }
    /// Saves `bytes` as the variant `id`, on the flash at once.
    async fn save_variant(&mut self, id: u8, bytes: &[u8]) -> Result<(), Code> {
        let _ = (id, bytes);
        Err(Code::NotSupported)
    }
    /// Deletes the variant `id`; no error when there is none.
    async fn remove_variant(&mut self, id: u8) -> Result<(), Code> {
        let _ = id;
        Err(Code::NotSupported)
    }
    /// The length of the variant `id` (`Some(0)`: none), with no flash
    /// read. `None`: the area is not open.
    fn variant_len(&mut self, id: u8) -> Option<u16> {
        let _ = id;
        None
    }
    /// The variants area's use and its variant count, with no flash read.
    fn variant_usage(&mut self) -> Option<(padii_store::Usage, u16)> {
        None
    }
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
        | Request::HostSwitch(_)
        | Request::RelayDelay(_)
        | Request::GetCapture(_)
        | Request::ClearCapture(_)
        | Request::ArmCapture(_)
        | Request::ListVariants(_) => None,
        // The pick shows on the OLED with the variant's name (stage D).
        Request::SelectVariant(ref v) => Some(Pc::Variant(v.id)),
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
    name: heapless::String<{ padii_config::PROFILE_NAME_LEN }>,
    enabled: bool,
    hash: u32,
    /// A stored record of the slot is from a newer firmware.
    newer: bool,
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct PresetInfo {
    present: bool,
    name: heapless::String<{ padii_config::NAME_LEN }>,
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
    macros_record: padii_config::MacrosRecord,
    /// The CRC-32 of each slot's labels, screen and splash in the image
    /// region (`None`: no such part).
    image_hashes: [[Option<u32>; 3]; MAX_PROFILES],
    /// The settings map's use (2026-11-10): taken from the storage after
    /// each request, the boot, a save and a revert.
    storage_use: Option<padii_store::Usage>,
    /// `SetMode { one_boot }`: the mode of the next `Restart`.
    one_boot: Option<InputMode>,
    /// The CRC-32 of each variant that core 1 knows (2026-11-11,
    /// `variants.rs`).
    variant_hashes: variants::Hashes,
    /// The count of variant writes and deletes: a change clears the
    /// screen's names ([`variants::Names`]).
    variant_writes: u32,
    /// The record that every variant decode writes (about 1.8 KB): in the
    /// service's static, never on core 1's stack (design §10.9.1).
    variant_record: padii_config::VariantRecord,
    /// The key map overlay of the running variant (2026-11-24,
    /// configuration §7.1.2): its `map` and `shift` only, taken when its
    /// bytes are decoded for the player ([`Service::running_record`]).
    layout: Layout,
    /// The [`RunningMacros`] that [`Self::layout`] is for; `None`: no
    /// overlay. Another running variant (a pick, a switch, a write) does
    /// not use it.
    layout_of: Option<RunningMacros>,
    /// The running profile with the overlay laid over it
    /// ([`Service::running_profile`]): in the service's static, not on
    /// core 1's stack.
    merged: Option<Profile>,
    /// `SelectVariant`'s pick for the running profile; `None`: the
    /// profile's default variant.
    variant_pick: Option<Option<u8>>,
    /// The recent variants, the last one first (the variant layer's R2
    /// and L2; RAM since the plug-in).
    variant_recent: [Option<u8>; 2],
    /// The active variant at the last [`Service::note_active_variant`].
    variant_last: Option<u8>,
    /// The running profile of the recent list: (the game slot, the slot).
    variant_source: Option<(bool, u8)>,
    /// The variants area's use: taken after each request and each wake.
    variant_use: Option<padii_proto::VariantUse>,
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
    host_port: padii_proto::HostPortReply,
    /// The host task's side of `HostSend` (2026-11-07). `None`: not set
    /// (`500`).
    #[cfg(feature = "host-port")]
    host_link: Option<&'static dyn HostLink>,
}

type Fetched = Result<Option<usize>, padii_store::Error>;

fn storage_code(e: padii_store::Error) -> Code {
    match e {
        padii_store::Error::Full => Code::StorageFull,
        padii_store::Error::BufferTooSmall(_) | padii_store::Error::Corrupted => Code::ReadFailed,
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
fn slot_ok(slot: u8, n: usize) -> Result<(), Error> {
    if (slot as usize) < n { Ok(()) } else { Err(Error::with_text(Code::BadSlot)) }
}

const NO_SLOT: SlotInfo =
    SlotInfo { present: false, name: heapless::String::new(), enabled: false, hash: 0, newer: false };
/// The key map overlay of the running variant (2026-11-24): its `map`
/// and `shift` only, not a whole variant record (about 300 bytes, not
/// 2 KB: the service is built at boot).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Layout {
    pub map: padii_config::KeyMap<padii_config::KeyAction, { padii_config::MAX_MAP_KEYS }>,
    pub shift: padii_config::KeyMap<padii_config::KeyAction, { padii_config::MAX_SHIFT_KEYS }>,
}

impl Layout {
    pub const NONE: Self = Self { map: padii_config::KeyMap::new(), shift: padii_config::KeyMap::new() };
}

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
            macros_record: padii_config::MacrosRecord::new(),
            image_hashes: [[None; 3]; MAX_PROFILES],
            storage_use: None,
            one_boot: None,
            variant_hashes: variants::Hashes::new(),
            variant_writes: 0,
            variant_record: padii_config::VariantRecord::new(),
            layout: Layout::NONE,
            layout_of: None,
            merged: None,
            variant_pick: None,
            variant_recent: [None; 2],
            variant_last: None,
            variant_source: None,
            variant_use: None,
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
            host_port: padii_proto::HostPortReply::new(),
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
    pub fn set_host_port(&mut self, record: &padii_proto::HostPortReply) {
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
                self.variant_use = variants::variant_use(storage);
                if r.is_ok() {
                    h.pc = pc;
                }
                r
            }
        };
        if cfg.generation() != before {
            self.channel_gen = cfg.generation();
        }
        reply_frame(cfg.generation(), header, r, out, &mut h);
        h
    }
}

/// The reply frame of a request's result, with `header`, into `out`.
/// Not inlined: the reply and its part's copy stay out of the config
/// service's frame on core 1's stack (2026-11-11, the stack-frames
/// check).
#[inline(never)]
fn reply_frame(config_gen: u32, header: Header, r: Result<Reply2, Error>, out: &mut [u8], h: &mut Handled) {
    match r {
        Ok(Reply2::Done(to, done)) => {
            h.len = Reply::Done { to, done }.to_frame(header, out).unwrap_or(0);
        }
        Ok(Reply2::Variants(l)) => h.len = Reply::ListVariants(l).to_frame(header, out).unwrap_or(0),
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
        #[cfg(feature = "host-port")]
        Ok(Reply2::RelayDelay(r)) => h.len = Reply::RelayDelay(r).to_frame(header, out).unwrap_or(0),
        Ok(Reply2::Capture(total, offset, start, n, armed, recording)) => {
            // As a section's part: out of `out` first.
            let mut part = [0u8; CHUNK_LEN];
            part[..n].copy_from_slice(&out[start..start + n]);
            let data = padii_proto::CaptureData { total, offset, bytes: &part[..n], armed, recording };
            h.len = Reply::GetCapture(data).to_frame(header, out).unwrap_or(0);
        }
        Ok(Reply2::Section(sec, offset, total, crc, start, n)) => {
            // The bytes sit in `out` past the frame's room: copy them
            // out first (a 448-byte part, on the stack).
            let mut part = [0u8; CHUNK_LEN];
            part[..n].copy_from_slice(&out[start..start + n]);
            let data = SectionData { section: sec, offset, total, bytes: &part[..n], crc, config_gen };
            h.len = Reply::GetSection(data).to_frame(header, out).unwrap_or(0);
        }
        Err(e) => {
            h.code = e.code;
            h.len = Reply::Error(e).to_frame(header, out).unwrap_or(0);
        }
    }
}

impl Service {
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
                self.set_meta(cfg, m)?;
                Ok(Reply2::Done(id, self.gens(cfg, live())))
            }
            Request::SetProfile(s) => {
                self.set_profile(cfg, env, storage, s, h).await?;
                Ok(Reply2::Done(id, self.gens(cfg, live())))
            }
            Request::ClearGameSlot(_) => {
                if self.clear_game() {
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
                    let e = padii_config::ConfigError {
                        section: SectionId::Global,
                        field: "default_mode",
                        key: None,
                        kind: padii_config::ErrorKind::LearnAtPlugIn,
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
            #[cfg(feature = "host-port")]
            Request::RelayDelay(d) => host_send::relay_delay(self.host_link, d.reset).map(Reply2::RelayDelay),
            #[cfg(not(feature = "host-port"))]
            Request::HostPort(_)
            | Request::HostSend(_)
            | Request::HostControl(_)
            | Request::HostSwitch(_)
            | Request::RelayDelay(_) => Err(Error::with_text(Code::NotSupported)),
            // The capture log (2026-11-11): the flash only, not the config.
            Request::GetCapture(g) => get_capture(storage, g.offset, out),
            Request::ClearCapture(_) => {
                storage.clear_capture().await.map_err(Error::with_text)?;
                Ok(Reply2::Done(id, live()))
            }
            // The arm marker (2026-11-11): the next plug-in records.
            Request::ArmCapture(_) => {
                storage.arm_capture().await.map_err(Error::with_text)?;
                Ok(Reply2::Done(id, live()))
            }
            // The variants (2026-11-11, variants.rs).
            Request::ListVariants(l) => self.list_variants(storage, l.first).await.map(Reply2::Variants),
            Request::SelectVariant(s) => {
                self.select_variant(cfg, s.id)?;
                if let Some(v) = s.id {
                    let mut buf = [0u8; MAX_SECTION_LEN];
                    let _ = self.learn_hash(storage, v, &mut buf).await;
                }
                Ok(Reply2::Done(id, live()))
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

    fn encode<R: padii_config::Record>(&self, rec: &R, buf: &mut [u8]) -> Result<usize, Error> {
        encode_section(rec, buf).map_err(|e| Error::from_codec(&e))
    }
}

/// A `GetCapture`: the part from `offset` goes into `out` after the room
/// of a frame, as a section's part.
fn get_capture<S: Storage>(storage: &mut S, offset: u32, out: &mut [u8]) -> Result<Reply2, Error> {
    const AT: usize = padii_proto::MAX_FRAME_LEN;
    let log = storage.capture();
    let off = usize::try_from(offset).map_err(|_| Error::with_text(Code::BadOffset))?;
    if off > log.len() {
        return Err(Error::with_text(Code::BadOffset));
    }
    let n = (log.len() - off).min(CHUNK_LEN);
    out.get_mut(AT..AT + n).ok_or_else(|| Error::with_text(Code::TooLarge))?.copy_from_slice(&log[off..off + n]);
    // The log is at most the capture's flash area (32 KB).
    let total = u32::try_from(log.len()).unwrap_or(u32::MAX);
    Ok(Reply2::Capture(total, offset, AT, n, storage.capture_armed(), storage.capture_recording()))
}

/// What `run` answers, before it is a frame.
#[allow(clippy::large_enum_variant, reason = "one per request, on the stack: the size difference does not matter")]
enum Reply2 {
    Done(u8, Done),
    /// A `SectionData`: the section, the offset, the total, the CRC, and
    /// where the part is in `out` and its length.
    Section(SectionRef, u16, u16, u32, usize, usize),
    /// A `CaptureData` (2026-11-11): the total, the offset, where the
    /// part is in `out` and its length, the arm marker, and the entries
    /// of this boot's capture that is not saved yet.
    Capture(u32, u32, usize, usize, bool, Option<u32>),
    /// A `VariantList` (2026-11-11).
    Variants(padii_proto::VariantList),
    /// A `SecretStatusReply` (2026-11-04).
    #[cfg(feature = "xsm3")]
    Secret(padii_proto::SecretStatusReply),
    /// The host port's replies (2026-11-06, host_send.rs).
    #[cfg(feature = "host-port")]
    HostPort(padii_proto::HostPortReply),
    #[cfg(feature = "host-port")]
    HostSend(padii_proto::HostSendReply),
    #[cfg(feature = "host-port")]
    HostControl(padii_proto::HostControlReply),
    #[cfg(feature = "host-port")]
    HostSwitch(padii_proto::HostSwitchReply),
    #[cfg(feature = "host-port")]
    RelayDelay(padii_proto::RelayDelayReply),
}

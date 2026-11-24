//! The message bodies (design §8.10). Each is a CBOR map keyed by the
//! field's fixed index (`#[n(k)]`); an index is never reused, an unknown
//! field is skipped, and a field added after minor 0 is an `Option`, so a
//! missing one decodes as `None` (§8.4). An enum field decodes with
//! padii-config's [`lenient`]: an unknown code reads as `None`.
//!
//! The envelope (`[id, body]`, the message IDs) is in [`crate::envelope`].

use crate::error::FieldPath;
use crate::list::{CapSet, List};
use minicbor::{Decode, Encode};
use padii_config::codes::lenient;
use padii_config::{ImagePart, InputMode, KeyAction, SectionId, WireText};

/// A short name on the wire: an LED preset's, a choice's: at most 16
/// bytes of UTF-8 (§8.10).
pub type Name = WireText<{ padii_config::NAME_LEN }>;

/// A profile name on the wire (2026-11-11): at most 24 characters and 96
/// bytes of UTF-8 (16 bytes before).
pub type ProfileName = WireText<{ padii_config::PROFILE_NAME_LEN }>;

// --- direct reads ---------------------------------------------------------

/// Starts a client: the reply has a token of its own for the requests
/// that need one ([`session`](crate::session)). On EP0 the nonce is
/// `wValue`. Every token stays valid until a bus reset, so a second
/// program (waybar) that sends Hello does not break the first one's
/// session. Needs no session.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct Hello {
    /// Echoed in the reply, so the host knows the reply is for it.
    #[n(0)]
    pub nonce: u16,
}

/// Needs no session: waybar sends this one control transfer and nothing
/// else.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct Status {}

/// The profile slots from `first` on; on EP0 `first` is `wValue`.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct ListProfiles {
    #[n(0)]
    pub first: u8,
}

/// The events from seq `since` on; on EP0 `since` is `wValue`.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct Events {
    #[n(0)]
    pub since: u16,
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct InputState {}

/// The custom LED preset slots from `first` on; on EP0 `first` is
/// `wValue`.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct ListLedPresets {
    #[n(0)]
    pub first: u8,
}

/// The choices of one kind that this firmware has (owner, 2026-10-29:
/// the pad describes its choices), from entry `first` on. `kind` is an
/// open code ([`ChoiceKind`]); a kind this firmware does not have gives
/// an empty list with `total` 0. On EP0 `wValue` is `kind | first << 8`.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct ListChoices {
    #[n(0)]
    pub kind: u8,
    #[n(1)]
    pub first: u8,
}

// --- submit, then collect -------------------------------------------------

/// A section on the channel. CBOR: `[code]` or `[code, slot]`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(flat)]
pub enum SectionRef {
    /// padii-config's `GlobalRecord`.
    #[n(0)]
    Global,
    /// A slot's name and cycle flag (`ProfileMetaRecord`), 0-based.
    #[n(1)]
    ProfileMeta(#[n(0)] u8),
    /// A slot's content (`ProfileRecord`), 0-based.
    #[n(2)]
    Profile(#[n(0)] u8),
    /// The game slot's content (`ProfileRecord`): RAM only, never saved.
    #[n(3)]
    GameSlot,
    /// The model data ([`ModelData`](crate::ModelData)): read only.
    #[n(4)]
    Model,
    /// The model this pad is set to (padii-config's `ModelRecord`).
    #[n(5)]
    ModelId,
    /// A custom LED preset (padii-config's `LedPresetRecord`), 0-based,
    /// below `MAX_LED_PRESETS` (16). An empty slot reads with total 0.
    #[n(6)]
    LedPreset(#[n(0)] u8),
    // The game screen's sections (2026-11-06, capability `GameScreen`,
    // design §6.8.8): padii-config's `images`. Not config records: a slot's
    // go to the image region's flash at `Apply`, outside `Save` and
    // `Revert`; the game slot's stay in RAM. Codes 0x40–0x6F.
    /// A slot's labels (padii-config's `LabelsRecord`), 0-based.
    #[n(0x40)]
    Labels(#[n(0)] u8),
    /// The game slot's labels: RAM only.
    #[n(0x41)]
    GameLabels,
    /// A slot's icons and zen logo (padii-config's `ScreenRecord`), 0-based.
    #[n(0x50)]
    Screen(#[n(0)] u8),
    /// The game slot's icons and zen logo: RAM only.
    #[n(0x51)]
    GameScreen,
    /// A slot's splash: 1024 raw bytes, 0-based.
    #[n(0x60)]
    Splash(#[n(0)] u8),
    /// The game slot's splash: RAM only.
    #[n(0x61)]
    GameSplash,
    // The macros (2026-11-10, capability `Macros`, configuration §7.1.1):
    // config sections. A slot's go into the settings storage at `Save`,
    // and `Revert` drops them, as a profile's content; the game slot's
    // stay in RAM. Codes 0x70–0x71. Not the EP0 request `0x70`: that is
    // `bRequest` of a control transfer, this is a code inside a frame.
    /// A slot's macros (padii-config's `MacrosRecord`), 0-based.
    #[n(0x70)]
    Macros(#[n(0)] u8),
    /// The game slot's macros: RAM only, never saved.
    #[n(0x71)]
    GameMacros,
    /// A variant (2026-11-11, capability `Variants`, configuration
    /// §7.1.2): padii-config's `VariantRecord`, by its ID (0–255). Not a
    /// config section: an `Apply` saves it at once in the variants' flash
    /// area, outside `Save` and `Revert`. An empty `Put` deletes it.
    #[n(0x72)]
    Variant(#[n(0)] u8),
}

impl SectionRef {
    /// The padii-config section; `None` for the model data, which is not a
    /// config section.
    pub const fn section_id(self) -> Option<SectionId> {
        match self {
            Self::Global => Some(SectionId::Global),
            Self::ProfileMeta(n) => Some(SectionId::ProfileMeta(n)),
            Self::Profile(n) => Some(SectionId::Profile(n)),
            Self::GameSlot => Some(SectionId::GameSlot),
            Self::ModelId => Some(SectionId::Model),
            Self::LedPreset(n) => Some(SectionId::LedPreset(n)),
            Self::Macros(n) => Some(SectionId::Macros(n)),
            Self::GameMacros => Some(SectionId::GameMacros),
            Self::Model
            | Self::Labels(_)
            | Self::GameLabels
            | Self::Screen(_)
            | Self::GameScreen
            | Self::Splash(_)
            | Self::GameSplash
            | Self::Variant(_) => None,
        }
    }

    /// An image section: its part, and its slot (`None`: the game slot).
    pub const fn image(self) -> Option<(ImagePart, Option<u8>)> {
        match self {
            Self::Labels(n) => Some((ImagePart::Labels, Some(n))),
            Self::GameLabels => Some((ImagePart::Labels, None)),
            Self::Screen(n) => Some((ImagePart::Screen, Some(n))),
            Self::GameScreen => Some((ImagePart::Screen, None)),
            Self::Splash(n) => Some((ImagePart::Splash, Some(n))),
            Self::GameSplash => Some((ImagePart::Splash, None)),
            Self::Global
            | Self::ProfileMeta(_)
            | Self::Profile(_)
            | Self::GameSlot
            | Self::Model
            | Self::ModelId
            | Self::LedPreset(_)
            | Self::Macros(_)
            | Self::GameMacros
            | Self::Variant(_) => None,
        }
    }

    /// A macros section (2026-11-10): `Some(slot)` (`None` in it: the
    /// game slot).
    pub const fn macros(self) -> Option<Option<u8>> {
        match self {
            Self::Macros(n) => Some(Some(n)),
            Self::GameMacros => Some(None),
            Self::Global
            | Self::ProfileMeta(_)
            | Self::Profile(_)
            | Self::GameSlot
            | Self::Model
            | Self::ModelId
            | Self::LedPreset(_)
            | Self::Labels(_)
            | Self::GameLabels
            | Self::Screen(_)
            | Self::GameScreen
            | Self::Splash(_)
            | Self::GameSplash
            | Self::Variant(_) => None,
        }
    }

    /// A variant (2026-11-11): its ID.
    pub const fn variant(self) -> Option<u8> {
        match self {
            Self::Variant(id) => Some(id),
            Self::Global
            | Self::ProfileMeta(_)
            | Self::Profile(_)
            | Self::GameSlot
            | Self::Model
            | Self::ModelId
            | Self::LedPreset(_)
            | Self::Labels(_)
            | Self::GameLabels
            | Self::Screen(_)
            | Self::GameScreen
            | Self::Splash(_)
            | Self::GameSplash
            | Self::Macros(_)
            | Self::GameMacros => None,
        }
    }

    /// The image section of `part` for `slot` (`None`: the game slot).
    pub const fn of_image(part: ImagePart, slot: Option<u8>) -> Self {
        match (part, slot) {
            (ImagePart::Labels, Some(n)) => Self::Labels(n),
            (ImagePart::Labels, None) => Self::GameLabels,
            (ImagePart::Screen, Some(n)) => Self::Screen(n),
            (ImagePart::Screen, None) => Self::GameScreen,
            (ImagePart::Splash, Some(n)) => Self::Splash(n),
            (ImagePart::Splash, None) => Self::GameSplash,
        }
    }

    /// The longest bytes of the section that a `Put` may stage (0 for the
    /// model data, which is read only).
    pub const fn max_len(self) -> usize {
        if self.variant().is_some() {
            return padii_config::MAX_VARIANT_LEN;
        }
        match (self.section_id(), self.image()) {
            (Some(id), _) => id.max_len(),
            (None, Some((part, _))) => part.max_len(),
            (None, None) => 0,
        }
    }

    pub const fn from_section_id(id: SectionId) -> Self {
        match id {
            SectionId::Global => Self::Global,
            SectionId::ProfileMeta(n) => Self::ProfileMeta(n),
            SectionId::Profile(n) => Self::Profile(n),
            SectionId::GameSlot => Self::GameSlot,
            SectionId::Model => Self::ModelId,
            SectionId::LedPreset(n) => Self::LedPreset(n),
            SectionId::Macros(n) => Self::Macros(n),
            SectionId::GameMacros => Self::GameMacros,
        }
    }

    /// A `Put` may write it.
    pub const fn writable(self) -> bool {
        !matches!(self, Self::Model)
    }
}

/// Reads a section, in parts: the reply has at most [`CHUNK_LEN`] bytes
/// from `offset`, and the section's total length.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(map)]
pub struct GetSection {
    #[n(0)]
    pub section: SectionRef,
    #[n(1)]
    pub offset: u16,
}

/// The most section bytes in one `Put` or one `SectionData`: the frame
/// with the rest of the message stays under 512 bytes.
pub const CHUNK_LEN: usize = 448;

/// Starts a transaction, if the config in RAM is still the one the host
/// read (an optimistic lock): else `301 ConfigChanged`. Drops any staged
/// bytes of an earlier transaction.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct Begin {
    #[n(0)]
    pub expect_config_gen: u32,
}

/// Stages a part of a section. `offset` is where the part goes in the
/// section's bytes and must be the length staged so far for that section
/// (0 starts it). Nothing changes until `Apply`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(map)]
pub struct Put<'a> {
    #[n(0)]
    pub section: SectionRef,
    #[n(1)]
    pub offset: u16,
    #[b(2)]
    #[cbor(with = "minicbor::bytes")]
    pub bytes: &'a [u8],
}

impl<'a> Put<'a> {
    /// The `Put`s that stage all of `bytes` as `section`. Empty bytes are
    /// one empty `Put` (2026-11-06): an empty image section clears its part.
    #[allow(
        clippy::cast_possible_truncation,
        reason = "a section is at most padii-config's MAX_SECTION_LEN, 1024 bytes"
    )]
    pub fn chunks(section: SectionRef, bytes: &'a [u8]) -> impl Iterator<Item = Put<'a>> {
        let empty = bytes.is_empty().then_some(Put { section, offset: 0, bytes });
        let parts = bytes.chunks(CHUNK_LEN).enumerate();
        empty.into_iter().chain(parts.map(move |(i, b)| Put { section, offset: (i * CHUNK_LEN) as u16, bytes: b }))
    }
}

/// Ends a transaction: checks the length and the CRC-32 of every staged
/// byte (the `Put` bytes in the order the pad took them), validates each
/// staged section against the model, and makes them live in RAM. Writes
/// no flash. A failed `Apply` changes nothing and ends the transaction.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct Apply {
    #[n(0)]
    pub len: u32,
    /// padii-config's [`crc32`](padii_config::crc::crc32).
    #[n(1)]
    pub crc: u32,
}

/// Writes the RAM config to flash: the sections that changed, never the
/// game slot. Over a record from a newer firmware it fails with
/// `302 NewerConfig` and a confirm token; `force` with that token saves.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct Save {
    #[n(0)]
    pub force: Option<u32>,
}

/// Reloads the RAM config from flash, with no restart. Drops a staged
/// transaction.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct Revert {}

/// Empties a slot (RAM; `Save` keeps it).
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct ClearProfile {
    #[n(0)]
    pub slot: u8,
}

/// Renames a slot or sets its cycle flag, with no profile write (RAM;
/// `Save` keeps it). A field not sent is not changed.
#[derive(Clone, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct SetProfileMeta {
    #[n(0)]
    pub slot: u8,
    /// At most 24 characters and 96 bytes (2026-11-11).
    #[n(1)]
    pub name: Option<ProfileName>,
    #[n(2)]
    pub enabled: Option<bool>,
}

/// Switches the active profile, between two passes, with no restart.
/// `persist`: also the profile at boot (the global `default_profile`, in
/// RAM; `Save` keeps it).
///
/// A switch drops the unsaved changes of the active profile (its name
/// and content; only the active profile is in RAM). When it has some, the
/// pad refuses with `307 UnsavedChanges` and a confirm token, and never
/// asks on the OLED: the host asks its user, then sends the request
/// again with `confirm` set to that token to drop them (or `Save` first).
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct SetProfile {
    #[n(0)]
    pub slot: u8,
    #[n(1)]
    pub persist: bool,
    /// The token of a `307`: switch, and drop the unsaved changes.
    #[n(2)]
    pub confirm: Option<u32>,
}

/// Empties a custom LED preset slot (RAM; `Save` keeps it). Refused with
/// `216 NoPreset` while a profile or the global LED setting names the
/// slot (the path names that field): change those first.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct ClearLedPreset {
    #[n(0)]
    pub slot: u8,
}

/// Drops the game slot; the stored active profile runs again.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct ClearGameSlot {}

/// The input mode at the next boot: for that boot only (`one_boot`), or
/// as the global `default_mode` (RAM; `Save` keeps it). The reply says
/// `NeedsRestart`; `Restart` does it.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct SetMode {
    /// `None` after decoding: a code this firmware does not know
    /// (`207 UnknownCode`).
    #[n(0)]
    #[cbor(decode_with = "lenient")]
    pub mode: Option<InputMode>,
    #[n(1)]
    pub one_boot: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(index_only)]
pub enum RestartTarget {
    /// The pad again, in its boot mode.
    #[n(0)]
    Pad,
    /// The config identity (M4).
    #[n(1)]
    ConfigIdentity,
    /// The RP2040 boot ROM (BOOTSEL).
    #[n(2)]
    Bootsel,
}

/// Restarts after the reply has gone out (the pad waits until the host
/// collected it, or 100 ms).
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct Restart {
    /// `None` after decoding: a target this firmware does not know.
    #[n(0)]
    #[cbor(decode_with = "lenient")]
    pub into: Option<RestartTarget>,
}

/// Erases the config storage. Without a token, or with a wrong one, it
/// fails with `305 ConfirmNeeded` and a fresh token; the host asks the
/// user and sends it again with that token. Its own capability; gamepadii
/// does not send it in M2.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct FactoryReset {
    #[n(0)]
    pub confirm_token: Option<u32>,
}

// --- replies --------------------------------------------------------------

/// The longest `build_id`, board ID and board name, in bytes.
pub const BUILD_ID_LEN: usize = 32;
pub const BOARD_ID_LEN: usize = 24;
pub const BOARD_NAME_LEN: usize = 32;

/// The most capabilities a pad lists, so that `HelloReply` fits a frame.
pub const MAX_CAPS: usize = 64;

/// The reply to `Hello`.
#[derive(Clone, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(map)]
pub struct HelloReply<'a> {
    /// [`HELLO_MAGIC`](crate::HELLO_MAGIC).
    #[n(0)]
    pub magic: u32,
    #[n(1)]
    pub major: u16,
    #[n(2)]
    pub minor: u16,
    /// The host's nonce.
    #[n(3)]
    pub nonce: u16,
    /// The session token, never 0.
    #[n(4)]
    pub token: u32,
    /// [`Cap`] numbers; at most [`MAX_CAPS`].
    #[n(5)]
    pub capabilities: CapSet,
    /// The build: the git hash and `+` when the tree was dirty
    /// (`059fcae+`). Opaque; compared byte for byte (a deny list). At most
    /// [`BUILD_ID_LEN`] bytes.
    #[b(6)]
    pub build_id: &'a str,
    /// The flash unique ID: tells two pads apart.
    #[n(7)]
    #[cbor(with = "minicbor::bytes")]
    pub board_uid: [u8; 8],
    /// The board's ID in the board data (`haute42-cosmox`), at most
    /// [`BOARD_ID_LEN`] bytes.
    #[b(8)]
    pub board: &'a str,
    /// The board's name (`Haute42 COSMOX`), at most [`BOARD_NAME_LEN`]
    /// bytes.
    #[b(9)]
    pub board_name: &'a str,
    /// The model's ID (`haute42-s16`).
    #[b(10)]
    pub model_id: &'a str,
    /// [`model_hash`](crate::model_hash): the CRC-32 of the model data, so
    /// a host can keep a copy and read it again only when it changed.
    #[n(11)]
    pub model_hash: u32,
    /// The model's key count.
    #[n(12)]
    pub key_count: u8,
    /// The input modes this build has.
    #[n(13)]
    pub modes: List<InputMode, 16>,
    /// Profile slots: 16.
    #[n(14)]
    pub slot_count: u8,
    /// The longest profile name, in bytes: 96 (16 before 2026-11-11).
    /// Field 21 also gives the characters.
    #[n(15)]
    pub name_len: u8,
    /// The most bytes one transaction can stage.
    #[n(16)]
    pub staging_len: u16,
    /// Custom LED preset slots: 16 (padii-config's `MAX_LED_PRESETS`).
    #[n(17)]
    pub led_preset_count: u8,
    /// The most changed sections that the RAM config holds unsaved
    /// (2026-10-29). Not set: an older pad (16 there).
    #[n(18)]
    pub unsaved_sections: Option<u8>,
    /// The most sections in one transaction (2026-10-29). Not set: an
    /// older pad (40 there).
    #[n(19)]
    pub staged_sections: Option<u8>,
    /// The pad's effective name (2026-11-02): the global `name`, or the
    /// default name (`Haute42 S16 9AB9`, padii-config's `pad_name`). At
    /// most [`EFFECTIVE_NAME_LEN`](padii_config::EFFECTIVE_NAME_LEN)
    /// bytes. Not set: an older pad.
    #[b(20)]
    pub name: Option<&'a str>,
    /// The longest profile name (2026-11-11): 24 characters and 96 bytes
    /// of UTF-8. Not set: an older pad (16 bytes, `name_len`).
    #[n(21)]
    pub profile_name: Option<NameLimit>,
    /// The longest variant name (2026-11-11): 20 characters and 80 bytes.
    /// Not set: a pad with no variants.
    #[n(22)]
    pub variant_name: Option<NameLimit>,
    /// The longest macro name, in bytes (2026-11-11): 12.
    #[n(23)]
    pub macro_name_len: Option<u8>,
    /// The longest short name of a variant, in bytes (2026-11-11): 6.
    #[n(24)]
    pub variant_short_len: Option<u8>,
}

/// The limits of a name (`HelloReply` fields 21 and 22, 2026-11-11): at
/// most `chars` Unicode characters and `bytes` bytes of UTF-8. A CBOR
/// array `[chars, bytes]`.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(array)]
pub struct NameLimit {
    #[n(0)]
    pub chars: u8,
    #[n(1)]
    pub bytes: u8,
}

/// The first four fields of `HelloReply`, which every major version keeps
/// at the same indexes with the same meaning. A host decodes them from a
/// pad of any major, even one whose reply has required fields this host
/// does not know, and then says which firmware it found.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(map)]
pub struct HelloHead {
    /// [`HELLO_MAGIC`](crate::HELLO_MAGIC); check it first.
    #[n(0)]
    pub magic: u32,
    #[n(1)]
    pub major: u16,
    #[n(2)]
    pub minor: u16,
    /// The host's nonce.
    #[n(3)]
    pub nonce: u16,
}

impl HelloHead {
    /// The head of a Hello reply message (`[1, {…}]`, the bytes after the
    /// frame header). `Err(UnknownMessage)` for another message (an error
    /// reply), `BadMessage` when the head's fields are not there.
    pub fn from_message(message: &[u8]) -> Result<Self, crate::error::Code> {
        use crate::error::Code;
        let mut d = minicbor::Decoder::new(message);
        if d.array().ok() != Some(Some(2)) {
            return Err(Code::BadFrame);
        }
        match d.u8() {
            Ok(crate::envelope::id::HELLO) => {}
            Ok(_) => return Err(Code::UnknownMessage),
            Err(_) => return Err(Code::BadFrame),
        }
        <Self as Decode<()>>::decode(&mut d, &mut ()).map_err(|_| Code::BadMessage)
    }

    /// The head of a Hello reply frame (header and message).
    pub fn from_frame(frame: &[u8]) -> Result<Self, crate::error::Code> {
        let (_, msg) = crate::frame::split(frame).map_err(|_| crate::error::Code::BadFrame)?;
        Self::from_message(msg)
    }

    /// A pad of this crate's protocol: our magic and our major.
    pub const fn is_ours(&self) -> bool {
        self.magic == crate::HELLO_MAGIC && self.major == crate::MAJOR
    }
}

/// A capability: a message or a behaviour that a host may use only when
/// `Hello` lists it (§8.4, §8.7). A number is never reused.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u16)]
pub enum Cap {
    /// The channel on EP0: direct reads, submit and collect.
    Ep0 = 0,
    /// The vendor interface: requests on the interrupt endpoints.
    VendorInterface = 1,
    /// Events pushed on the vendor interface's IN endpoint.
    EventPush = 2,
    /// `Status`, `ListProfiles`, `Events`, `InputState`, `GetSection`.
    Reads = 3,
    /// `Begin`, `Put`, `Apply`, `Save`, `Revert`.
    Transactions = 4,
    /// `ClearProfile`, `SetProfileMeta`, `SetProfile`.
    Slots = 5,
    /// The game slot section and `ClearGameSlot`.
    GameSlot = 6,
    /// `SetMode`.
    SetMode = 7,
    /// `Restart { into: Pad }`.
    Restart = 8,
    /// `Restart { into: Bootsel }`.
    RestartBootsel = 9,
    /// `Restart { into: ConfigIdentity }` (M4).
    RestartConfigIdentity = 10,
    /// `FactoryReset`.
    FactoryReset = 11,
    /// `GetSection(Model)`: the model data.
    ModelData = 12,
    /// The custom LED presets: the `LedPreset` section, `ClearLedPreset`,
    /// `ListLedPresets`.
    LedPresets = 13,
    /// `ListChoices`: the pad lists its choices (owner, 2026-10-29).
    Choices = 14,
    /// `PutSecret`, `EraseSecret`, `SecretStatus` (2026-11-04): a build
    /// with a local signer.
    Secrets = 15,
    /// `HostPort` (2026-11-06): a build with the host port.
    HostPort = 16,
    /// The game screen's sections (2026-11-06): `[0x40, n]`, `[0x41]`,
    /// `[0x50, n]`, `[0x51]`, `[0x60, n]`, `[0x61]`; their hashes in
    /// `ProfileEntry` and `StatusReply`.
    GameScreen = 17,
    /// `HostSend` (2026-11-07): a build with the host port sends a host's
    /// bytes to the device on it.
    HostSend = 18,
    /// `HostControl` (2026-11-07): a build with the host port sends a
    /// host's control transfer to the device on it.
    HostControl = 19,
    /// `HostSwitch` (2026-11-07): a build with the host port runs the
    /// Switch handshake with a Switch Pro device on it and decodes its
    /// reports.
    HostSwitch = 20,
    /// The macros (2026-11-10): the sections `[0x70, n]` and `[0x71]`,
    /// their hashes in `ProfileEntry` and `StatusReply`, and the key
    /// action `[11, i]`.
    Macros = 21,
    /// The capture log (2026-11-11): `GetCapture`, `ClearCapture`.
    Capture = 22,
    /// The arm marker (2026-11-11): `ArmCapture`, and `armed` in
    /// `CaptureData`.
    CaptureArm = 23,
    /// The variants (2026-11-11): the section `[0x72, id]`, `ListVariants`,
    /// `SelectVariant`, the variant fields of `StatusReply` (19 to 21),
    /// and a profile's fields 18 and 19.
    Variants = 24,
    /// `RelayDelay` (2026-11-12): a build with the host port times the
    /// relay's copies.
    RelayDelay = 25,
    /// The key map overlay of a variant (2026-11-24): keys 4 and 5 of
    /// section `[0x72, id]`. A pad with no such capability drops them.
    VariantLayouts = 26,
}

impl Cap {
    pub const ALL: [Cap; 27] = [
        Self::Ep0,
        Self::VendorInterface,
        Self::EventPush,
        Self::Reads,
        Self::Transactions,
        Self::Slots,
        Self::GameSlot,
        Self::SetMode,
        Self::Restart,
        Self::RestartBootsel,
        Self::RestartConfigIdentity,
        Self::FactoryReset,
        Self::ModelData,
        Self::LedPresets,
        Self::Choices,
        Self::Secrets,
        Self::HostPort,
        Self::GameScreen,
        Self::HostSend,
        Self::HostControl,
        Self::HostSwitch,
        Self::Macros,
        Self::Capture,
        Self::CaptureArm,
        Self::Variants,
        Self::RelayDelay,
        Self::VariantLayouts,
    ];
}

impl CapSet {
    pub const fn with_cap(self, c: Cap) -> Self {
        self.with(c as u16)
    }

    pub const fn has(&self, c: Cap) -> bool {
        self.contains(c as u16)
    }
}

/// `StatusReply::flags`.
pub mod status_flags {
    /// The RAM config differs from flash (the unsaved icon).
    pub const UNSAVED: u32 = 1 << 0;
    /// The system layer is open.
    pub const SYSTEM_LAYER: u32 = 1 << 1;
    /// A stored record is from a newer firmware (§8.7, guardrail 5).
    pub const NEWER_CONFIG: u32 = 1 << 2;
    /// The game slot is the active profile.
    pub const GAME_SLOT: u32 = 1 << 3;
    /// A change waits for a restart.
    pub const RESTART_PENDING: u32 = 1 << 4;
    /// A transaction is open (`Begin` with no `Apply` yet).
    pub const TRANSACTION: u32 = 1 << 5;
    /// The global section in RAM differs from the flash (added 2026-10-28).
    pub const UNSAVED_GLOBAL: u32 = 1 << 6;
    /// The model ID section waits for a save (added 2026-10-28).
    pub const UNSAVED_MODEL: u32 = 1 << 7;
    /// A `SetMode { one_boot: true }` waits: `StatusReply::next_mode` is
    /// that mode (added 2026-10-28).
    pub const ONE_BOOT: u32 = 1 << 8;
}

/// The reply to `Status`: one direct read, all that waybar needs.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(map)]
pub struct StatusReply {
    /// The input mode now.
    #[n(0)]
    #[cbor(decode_with = "lenient")]
    pub mode: Option<InputMode>,
    /// The active stored profile slot (with the game slot flag, the slot
    /// that runs again when the game slot is cleared).
    #[n(1)]
    pub profile: u8,
    /// [`status_flags`]; a host ignores a bit it does not know.
    #[n(2)]
    pub flags: u32,
    #[n(3)]
    pub uptime_ms: u64,
    /// Goes up at each change of the config in RAM.
    #[n(4)]
    pub config_gen: u32,
    /// Goes up when a profile's name, slot or content changes.
    #[n(5)]
    pub profiles_gen: u32,
    /// The code of the last submitted request's reply: 0 when it worked.
    #[n(6)]
    pub last_result: u16,
    /// The seq that the next event gets.
    #[n(7)]
    pub event_seq: u16,
    // Fields 8–13 and flags 64, 128, 256 came on 2026-10-28 (owner
    // decisions B, C, D). A pad built before sends none of them: a host
    // reads `None` there and uses `UNSAVED` alone.
    /// The profile slots with unsaved changes: bit `n` is slot `n` (its
    /// name, its cycle flag or its content differs from the flash, or
    /// the slot was cleared and not saved). A `SetProfile` away from the
    /// active slot drops that slot's changes.
    #[n(8)]
    pub unsaved_profiles: Option<u16>,
    /// The custom LED preset slots with unsaved changes: bit `n` is slot
    /// `n` (written or cleared, not saved).
    #[n(9)]
    pub unsaved_presets: Option<u16>,
    /// The mode of a `Restart { into: Pad }` now: the one-boot mode of a
    /// `SetMode` if one waits (`ONE_BOOT`), else the mode at plug-in
    /// with no boot key held (the active profile's mode, else
    /// `default_mode`).
    #[n(10)]
    #[cbor(decode_with = "lenient")]
    pub next_mode: Option<InputMode>,
    /// The global `default_mode` in RAM (the flash's value unless
    /// `UNSAVED_GLOBAL`). Never `learn`.
    #[n(11)]
    #[cbor(decode_with = "lenient")]
    pub default_mode: Option<InputMode>,
    /// Goes up when a custom LED preset's slot, name or content changes,
    /// as `profiles_gen` does for the profiles: read `ListLedPresets`
    /// again only then.
    #[n(12)]
    pub presets_gen: Option<u32>,
    /// `config_gen` just after the last channel request that changed the
    /// config (any client's). `config_gen` above it: the pad itself (the
    /// system layer, a hotkey, the menu) changed the config since.
    #[n(13)]
    pub channel_gen: Option<u32>,
    /// The CRC-32 of the game slot's labels, icons and splash (sections
    /// `[0x41]`, `[0x51]`, `[0x61]`; 2026-11-06). Not set: no such part,
    /// or an older pad.
    #[n(14)]
    pub game_labels_hash: Option<u32>,
    #[n(15)]
    pub game_screen_hash: Option<u32>,
    #[n(16)]
    pub game_splash_hash: Option<u32>,
    /// The CRC-32 of the game slot's macros (section `[0x71]`;
    /// 2026-11-10). Not set: no macro, or an older pad.
    #[n(17)]
    pub game_macros_hash: Option<u32>,
    /// The use of the pad's storage (2026-11-10): the settings map and
    /// the image region. Not set: the pad does not know it now, or an
    /// older pad.
    #[n(18)]
    pub storage: Option<StorageUse>,
    /// The active variant of the running profile (2026-11-11): the ID.
    /// Not set: the profile has no `variants` list, no variant is
    /// picked, or an older pad.
    #[n(19)]
    pub variant: Option<u8>,
    /// The CRC-32 of the active variant's bytes (section `[0x72, id]`).
    /// Not set: no active variant, it is not on the pad, or the pad has
    /// not read it yet.
    #[n(20)]
    pub variant_hash: Option<u32>,
    /// The variants area's use (2026-11-11). Not set: the pad does not
    /// know it now.
    #[n(21)]
    pub variants: Option<crate::variant::VariantUse>,
}

/// The use of the pad's storage (`StatusReply` field 18, 2026-11-10). A
/// CBOR array `[used, capacity, largest, image_slots]`.
///
/// The settings map holds the saved config sections. `used` counts the
/// newest record of each key: its value and 10 bytes of record header.
/// `capacity` is what the map can hold (every page but one, which it
/// keeps free). A `Save` of a section of up to `largest` bytes surely
/// fits; a longer one may fail with `400` (storage full). The image
/// region has one sector for each slot; it cannot fill up.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(array)]
pub struct StorageUse {
    /// The bytes of the live records of the settings map.
    #[n(0)]
    pub used: u32,
    /// The bytes that the settings map can hold.
    #[n(1)]
    pub capacity: u32,
    /// The longest section (at most 1024 bytes) that a `Save` surely
    /// stores now; 0: a save may fail.
    #[n(2)]
    pub largest: u16,
    /// The slots (of 16) whose game screen images are in the image region.
    #[n(3)]
    pub image_slots: u8,
}

/// One slot in [`ProfileList`].
#[derive(Clone, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(map)]
pub struct ProfileEntry {
    #[n(0)]
    pub slot: u8,
    /// At most 24 characters and 96 bytes (2026-11-11).
    #[n(1)]
    pub name: ProfileName,
    /// In the profile cycle.
    #[n(2)]
    pub enabled: bool,
    /// padii-config's `Profile::content_hash`: the content without the name
    /// and the flag. The host stores the pad's hash and never computes it.
    #[n(3)]
    pub hash: u32,
    /// The CRC-32 of the slot's labels, icons and splash (sections
    /// `[0x40, n]`, `[0x50, n]`, `[0x60, n]`; 2026-11-06). Not set: no
    /// such part, or an older pad. A change moves `profiles_gen`.
    #[n(4)]
    pub labels_hash: Option<u32>,
    #[n(5)]
    pub screen_hash: Option<u32>,
    #[n(6)]
    pub splash_hash: Option<u32>,
    /// The CRC-32 of the slot's macros (section `[0x70, n]`; 2026-11-10):
    /// the RAM's, saved or not. Not set: no macro, or an older pad. A
    /// change moves `profiles_gen`.
    #[n(7)]
    pub macros_hash: Option<u32>,
}

impl ProfileEntry {
    /// The hash of an image part (`None`: the slot has none).
    pub const fn image_hash(&self, part: ImagePart) -> Option<u32> {
        match part {
            ImagePart::Labels => self.labels_hash,
            ImagePart::Screen => self.screen_hash,
            ImagePart::Splash => self.splash_hash,
        }
    }
}

/// The longest encoded [`ProfileEntry`] (a 96-byte name, every hash
/// set: 134 bytes since the profile name of 96 bytes, 2026-11-11; 53
/// before) or [`LedPresetEntry`] (a test checks both).
pub const MAX_ENTRY_LEN: usize = 134;

/// The reply to `ListProfiles`: the slots from `first` on that hold a
/// profile, in slot order; empty slots are left out. The entries that
/// fit one frame: with the image and macros hashes (2026-11-06,
/// 2026-11-10) all 16 may not, and `next` names the slot to ask from. At
/// least 3 entries fit (9 with names of 16 bytes).
#[derive(Clone, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct ProfileList {
    #[n(0)]
    pub entries: List<ProfileEntry, { padii_config::MAX_PROFILES }>,
    /// The first slot not looked at, when the reply was full: ask again
    /// from there.
    #[n(1)]
    pub next: Option<u8>,
}

/// One slot in [`LedPresetList`].
#[derive(Clone, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(map)]
pub struct LedPresetEntry {
    #[n(0)]
    pub slot: u8,
    /// The preset's name (empty when it has none).
    #[n(1)]
    pub name: Name,
    /// The CRC-32 of the preset's section bytes: the `crc` of its
    /// `SectionData`. The host stores the pad's hash and never computes
    /// it; a different hash means the preset changed.
    #[n(2)]
    pub hash: u32,
}

/// The reply to `ListLedPresets`: the slots from `first` on that hold a
/// preset, in slot order; empty slots are left out.
#[derive(Clone, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct LedPresetList {
    #[n(0)]
    pub entries: List<LedPresetEntry, { padii_config::MAX_LED_PRESETS }>,
    /// The first slot not looked at, when the reply was full: ask again
    /// from there.
    #[n(1)]
    pub next: Option<u8>,
}

/// A kind of choice list ([`ListChoices`]): an open code. A later
/// firmware adds kinds (the LED effects, the colour sets); a code is
/// never used again.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ChoiceKind {
    /// padii-config's `RumbleEffect`s: code, name, `params` (bit flags:
    /// 1 the colour, 2 `blink_by`, 4 the rumble speed) and, when it has
    /// one, `colour` (its own `SolidColour` code).
    RumbleEffects,
    /// padii-config's `SolidColour`s: code, name, `rgb`.
    RumbleColours,
}

impl ChoiceKind {
    pub const ALL: [ChoiceKind; 2] = [Self::RumbleEffects, Self::RumbleColours];

    pub const fn code(self) -> u8 {
        match self {
            Self::RumbleEffects => 0,
            Self::RumbleColours => 1,
        }
    }

    /// `None` for a kind this firmware does not have.
    pub const fn from_code(code: u8) -> Option<Self> {
        match code {
            0 => Some(Self::RumbleEffects),
            1 => Some(Self::RumbleColours),
            _ => None,
        }
    }
}

/// The most entries in one [`ChoiceList`]: the longest reply fits a
/// frame (a host test).
pub const MAX_CHOICES: usize = 8;

/// One entry in [`ChoiceList`]. The parts after `name` depend on the
/// kind ([`ChoiceKind`]); a host skips a part it does not know.
#[derive(Clone, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(map)]
pub struct ChoiceEntry {
    /// The code that the config field takes.
    #[n(0)]
    pub code: u8,
    /// The name to show, at most 16 bytes.
    #[n(1)]
    pub name: Name,
    /// The parameters the choice uses: bit flags (padii-config's
    /// `leds::rumble::params`).
    #[n(2)]
    pub params: Option<u8>,
    /// The colour, `0xRRGGBB`.
    #[n(3)]
    pub rgb: Option<padii_config::Rgb>,
    /// The choice's own colour, a `SolidColour` code: what it shows when
    /// the profile names no colour. Not set: no colour.
    #[n(4)]
    pub colour: Option<u8>,
    /// The stable key (kebab-case, at most 16 bytes): the string of a
    /// host's profile file. It never changes once it is out; the name
    /// can.
    #[n(5)]
    pub key: Name,
}

/// The reply to `ListChoices`: the entries of `kind` from `first` on, in
/// the order a menu shows them.
#[derive(Clone, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct ChoiceList {
    #[n(0)]
    pub kind: u8,
    /// The number of entries of this kind (0: the pad does not have the
    /// kind).
    #[n(1)]
    pub total: u8,
    #[n(2)]
    pub entries: List<ChoiceEntry, MAX_CHOICES>,
    /// The first entry not sent, when the reply was full: ask again from
    /// there.
    #[n(3)]
    pub next: Option<u8>,
}

/// The most events in one [`EventBatch`]: the largest batch fits a frame.
pub const MAX_EVENTS: usize = 16;

/// The reply to `Events`, and the frame the pad pushes on the vendor
/// interface (with `FLAG_EVENT`).
#[derive(Clone, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct EventBatch {
    /// In seq order. A first seq after the `since` asked for is a gap:
    /// the ring dropped events; read `InputState`.
    #[n(0)]
    pub events: List<Event, MAX_EVENTS>,
    /// The seq after the last event here: the next `since`.
    #[n(1)]
    pub next: u16,
    /// More events wait: ask again at once.
    #[n(2)]
    pub more: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(map)]
pub struct Event {
    /// Wraps at 65536.
    #[n(0)]
    pub seq: u16,
    /// The pad's clock, in µs; wraps after about 71 minutes. For deltas.
    #[n(1)]
    pub time_us: u32,
    /// `None` after decoding: a kind this host does not know.
    #[n(2)]
    #[cbor(decode_with = "lenient")]
    pub kind: Option<EventKind>,
}

/// What happened. CBOR: `[code]` or `[code, arg]`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(flat)]
pub enum EventKind {
    /// A key went down or up.
    #[n(0)]
    Input(#[n(0)] InputEdge),
    /// The active stored profile changed (a slot, 0-based).
    #[n(1)]
    ProfileChanged(#[n(0)] u8),
    /// The input mode changed (a `SetMode` or the mode picker: for the
    /// next boot).
    #[n(2)]
    ModeChanged(#[n(0)] InputMode),
    /// The system layer opened (`true`) or closed.
    #[n(3)]
    SystemLayer(#[n(0)] bool),
    /// The config in RAM changed; the new `config_gen`.
    #[n(4)]
    ConfigChanged(#[n(0)] u32),
    /// The game slot became the active profile.
    #[n(5)]
    GameSlotSet,
    /// The game slot was cleared.
    #[n(6)]
    GameSlotCleared,
    /// A change waits for a restart.
    #[n(7)]
    RestartPending,
}

/// An input edge: both sides, the key and what it did (§8.5).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(map)]
pub struct InputEdge {
    /// The key ID (padii-boards).
    #[n(0)]
    pub key: u8,
    /// Down (`true`) or up.
    #[n(1)]
    pub down: bool,
    /// The logical result: the action the key ran. Not set when the key
    /// ran no action of a profile (the Fn key, the system layer).
    #[n(2)]
    #[cbor(decode_with = "lenient")]
    pub action: Option<KeyAction>,
    /// How long the edge waited in the pad, in µs: from the input pass
    /// that saw it (the event's `time_us`) to the encode of the event.
    /// 65535: that or more.
    #[n(3)]
    pub queued_us: Option<u16>,
}

/// The reply to `InputState`: the state now, to resync after a gap.
///
/// Indexes 4–9 are kept for the sticks and the triggers (`lx`, `ly`,
/// `rx`, `ry`, `lt`, `rt`), and 10 for a list of keys held on a model
/// with more than 64 keys. The S16 sends none of them.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct InputStateReply {
    /// Keys held: bit `n` is key ID `n`.
    #[n(0)]
    pub keys: u64,
    /// Logical buttons: bit `n` is padii-config's `Button` code `n`
    /// (`south` = 0 … `misc1` = 13, `c` 14, `gripl` 15, `gripr` 16). The table is fixed; no names on the
    /// wire.
    #[n(1)]
    pub buttons: u64,
    /// The D-pad: bit `n` is padii-config's `Direction` code `n` (up 0,
    /// down 1, left 2, right 3).
    #[n(2)]
    pub dpad: u8,
    /// The seq that the next event gets: read `Events` from here.
    #[n(3)]
    pub event_seq: u16,
}

/// The reply to `GetSection`: a part of the section's bytes. For a config
/// section, the bytes are the padii-config record; for `Model`, the
/// [`ModelData`](crate::ModelData). A host joins the parts with
/// [`SectionReader`](crate::SectionReader), which checks that `total`,
/// `crc` and `config_gen` stay the same across them.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(map)]
pub struct SectionData<'a> {
    #[n(0)]
    pub section: SectionRef,
    #[n(1)]
    pub offset: u16,
    /// The section's length; 0 when the slot is empty.
    #[n(2)]
    pub total: u16,
    #[b(3)]
    #[cbor(with = "minicbor::bytes")]
    pub bytes: &'a [u8],
    /// The CRC-32 of all `total` bytes, to check the parts once joined.
    #[n(4)]
    pub crc: u32,
    /// `config_gen` when this part was read: a change between two parts
    /// means the section may have changed; read it again from offset 0.
    #[n(5)]
    pub config_gen: u32,
}

/// What a change did (§8.3).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(index_only)]
pub enum Effect {
    /// Running now.
    #[n(0)]
    Live,
    /// Runs after a restart.
    #[n(1)]
    NeedsRestart,
    /// The pad leaves the bus and comes back (a restart, a mode change).
    #[n(2)]
    Reenumerates,
}

/// A profile hash after a write.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(map)]
pub struct SlotHash {
    #[n(0)]
    pub slot: u8,
    #[n(1)]
    pub hash: u32,
}

/// The most field paths in `Done::ignored`.
pub const MAX_IGNORED: usize = 8;

/// The reply to every request that changes something. Each field is set
/// only when it means something for that request.
#[derive(Clone, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct Done {
    #[n(0)]
    #[cbor(decode_with = "lenient")]
    pub effect: Option<Effect>,
    /// The fields of the write that this firmware does not know and did
    /// not apply (§8.7, guardrail 4); at most [`MAX_IGNORED`].
    #[n(1)]
    pub ignored: Option<List<FieldPath, MAX_IGNORED>>,
    /// After the change.
    #[n(2)]
    pub config_gen: Option<u32>,
    #[n(3)]
    pub profiles_gen: Option<u32>,
    /// The hash of each stored profile that the request wrote.
    #[n(4)]
    pub hashes: Option<List<SlotHash, { padii_config::MAX_PROFILES }>>,
    /// The game slot's hash, when the request wrote it.
    #[n(5)]
    pub game_hash: Option<u32>,
    /// `Put`: the bytes staged so far in this transaction.
    #[n(6)]
    pub staged: Option<u16>,
    /// `true`: the write holds more unknown fields than `ignored` lists
    /// (more than [`MAX_IGNORED`]). Not set: no more.
    #[n(7)]
    pub ignored_more: Option<bool>,
}

impl Done {
    /// Sets `ignored` and `ignored_more` from [`crate::ignored::ignored_fields`];
    /// both stay unset when nothing was ignored.
    pub fn set_ignored(&mut self, ignored: crate::ignored::Ignored) {
        if !ignored.is_empty() {
            self.ignored = Some(ignored.paths);
        }
        if ignored.more {
            self.ignored_more = Some(true);
        }
    }
}

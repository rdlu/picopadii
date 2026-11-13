//! The envelope: a message is the CBOR array `[id, body]`, `id` its
//! message ID and `body` its map (design §8.10). A reply has the ID of its
//! request, or 0 for an [`Error`]. A Pending reply has no message at all
//! (the header's `FLAG_PENDING`).

use crate::capture::{ArmCapture, CaptureData, ClearCapture, GetCapture};
use crate::error::{Code, Error};
use crate::frame::{FrameError, HEADER_LEN, Header, MAX_FRAME_LEN};
use crate::host::{HostControl, HostControlReply, HostPort, HostPortReply, HostSend, HostSendReply};
use crate::host_switch::{HostSwitch, HostSwitchReply};
use crate::msg::*;
use crate::relay_delay::{RelayDelay, RelayDelayReply};
use crate::secret::{EraseSecret, PutSecret, SecretStatus, SecretStatusReply};
use crate::variant::{ListVariants, SelectVariant, VariantList};
use minicbor::decode::Decoder;
use minicbor::encode::write::{Cursor, EndOfSlice};
use minicbor::{Decode, Encode, Encoder};

/// The message IDs. A number is never reused.
pub mod id {
    pub const ERROR: u8 = 0;
    pub const HELLO: u8 = 1;
    pub const STATUS: u8 = 2;
    pub const LIST_PROFILES: u8 = 3;
    pub const EVENTS: u8 = 4;
    pub const INPUT_STATE: u8 = 5;
    pub const GET_SECTION: u8 = 6;
    pub const BEGIN: u8 = 7;
    pub const PUT: u8 = 8;
    pub const APPLY: u8 = 9;
    pub const SAVE: u8 = 10;
    pub const REVERT: u8 = 11;
    pub const CLEAR_PROFILE: u8 = 12;
    pub const SET_PROFILE_META: u8 = 13;
    pub const SET_PROFILE: u8 = 14;
    pub const CLEAR_GAME_SLOT: u8 = 15;
    pub const SET_MODE: u8 = 16;
    pub const RESTART: u8 = 17;
    pub const FACTORY_RESET: u8 = 18;
    pub const CLEAR_LED_PRESET: u8 = 19;
    pub const LIST_LED_PRESETS: u8 = 20;
    pub const LIST_CHOICES: u8 = 21;
    pub const PUT_SECRET: u8 = 22;
    pub const ERASE_SECRET: u8 = 23;
    pub const SECRET_STATUS: u8 = 24;
    pub const HOST_PORT: u8 = 25;
    pub const HOST_SEND: u8 = 26;
    pub const HOST_CONTROL: u8 = 27;
    pub const HOST_SWITCH: u8 = 28;
    pub const GET_CAPTURE: u8 = 29;
    pub const CLEAR_CAPTURE: u8 = 30;
    pub const ARM_CAPTURE: u8 = 31;
    pub const LIST_VARIANTS: u8 = 32;
    pub const SELECT_VARIANT: u8 = 33;
    pub const RELAY_DELAY: u8 = 34;
}

/// A request, host to pad.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Request<'a> {
    Hello(Hello),
    Status(Status),
    ListProfiles(ListProfiles),
    Events(Events),
    InputState(InputState),
    GetSection(GetSection),
    Begin(Begin),
    Put(Put<'a>),
    Apply(Apply),
    Save(Save),
    Revert(Revert),
    ClearProfile(ClearProfile),
    SetProfileMeta(SetProfileMeta),
    SetProfile(SetProfile),
    ClearGameSlot(ClearGameSlot),
    SetMode(SetMode),
    Restart(Restart),
    FactoryReset(FactoryReset),
    ClearLedPreset(ClearLedPreset),
    ListLedPresets(ListLedPresets),
    ListChoices(ListChoices),
    PutSecret(PutSecret<'a>),
    EraseSecret(EraseSecret),
    SecretStatus(SecretStatus),
    HostPort(HostPort),
    HostSend(HostSend<'a>),
    HostControl(HostControl<'a>),
    HostSwitch(HostSwitch),
    GetCapture(GetCapture),
    ClearCapture(ClearCapture),
    ArmCapture(ArmCapture),
    ListVariants(ListVariants),
    SelectVariant(SelectVariant),
    RelayDelay(RelayDelay),
}

/// A reply, pad to host.
#[derive(Clone, PartialEq, Eq, Debug)]
#[allow(
    clippy::large_enum_variant,
    reason = "a ProfileList of 16 entries with the image hashes is about 1 KB; one reply at a time, and the pad encodes its lists by hand"
)]
pub enum Reply<'a> {
    Error(Error),
    Hello(HelloReply<'a>),
    Status(StatusReply),
    ListProfiles(ProfileList),
    Events(EventBatch),
    InputState(InputStateReply),
    GetSection(SectionData<'a>),
    ListLedPresets(LedPresetList),
    ListChoices(ChoiceList),
    SecretStatus(SecretStatusReply),
    HostPort(HostPortReply),
    HostSend(HostSendReply),
    HostControl(HostControlReply),
    HostSwitch(HostSwitchReply),
    GetCapture(CaptureData<'a>),
    ListVariants(VariantList),
    RelayDelay(RelayDelayReply),
    /// The reply to the request with ID `to` (one that changes something).
    Done {
        to: u8,
        done: Done,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EncodeError {
    /// The message does not fit the buffer or the frame.
    TooLarge,
    /// A value that cannot be encoded (a `WireText` that came in too
    /// long), or a `Done` for an ID that does not take one.
    Invalid,
}

impl From<FrameError> for EncodeError {
    fn from(_: FrameError) -> Self {
        Self::TooLarge
    }
}

fn write<T: Encode<()>>(id: u8, body: &T, buf: &mut [u8]) -> Result<usize, EncodeError> {
    let mut cur = Cursor::new(buf);
    let mut e = Encoder::new(&mut cur);
    let r = e.array(2).and_then(|e| e.u8(id)).and_then(|e| e.encode(body)).map(|_| ());
    r.map_err(|e| match e.as_write() {
        Some(EndOfSlice { .. }) => EncodeError::TooLarge,
        None => EncodeError::Invalid,
    })?;
    Ok(cur.position())
}

/// Reads `[id, body]`; returns the ID and a decoder at the body.
fn open(bytes: &[u8]) -> Result<(u8, Decoder<'_>), Code> {
    let mut d = Decoder::new(bytes);
    match d.array() {
        Ok(Some(2)) => {}
        _ => return Err(Code::BadFrame),
    }
    let id = d.u8().map_err(|_| Code::BadFrame)?;
    Ok((id, d))
}

fn body<'b, T: Decode<'b, ()>>(d: &mut Decoder<'b>) -> Result<T, Code> {
    let t = T::decode(d, &mut ()).map_err(|_| Code::BadMessage)?;
    if d.position() != d.input().len() {
        return Err(Code::BadFrame);
    }
    Ok(t)
}

impl<'a> Request<'a> {
    pub const fn id(&self) -> u8 {
        match self {
            Self::Hello(_) => id::HELLO,
            Self::Status(_) => id::STATUS,
            Self::ListProfiles(_) => id::LIST_PROFILES,
            Self::Events(_) => id::EVENTS,
            Self::InputState(_) => id::INPUT_STATE,
            Self::GetSection(_) => id::GET_SECTION,
            Self::Begin(_) => id::BEGIN,
            Self::Put(_) => id::PUT,
            Self::Apply(_) => id::APPLY,
            Self::Save(_) => id::SAVE,
            Self::Revert(_) => id::REVERT,
            Self::ClearProfile(_) => id::CLEAR_PROFILE,
            Self::SetProfileMeta(_) => id::SET_PROFILE_META,
            Self::SetProfile(_) => id::SET_PROFILE,
            Self::ClearGameSlot(_) => id::CLEAR_GAME_SLOT,
            Self::SetMode(_) => id::SET_MODE,
            Self::Restart(_) => id::RESTART,
            Self::FactoryReset(_) => id::FACTORY_RESET,
            Self::ClearLedPreset(_) => id::CLEAR_LED_PRESET,
            Self::ListLedPresets(_) => id::LIST_LED_PRESETS,
            Self::ListChoices(_) => id::LIST_CHOICES,
            Self::PutSecret(_) => id::PUT_SECRET,
            Self::EraseSecret(_) => id::ERASE_SECRET,
            Self::SecretStatus(_) => id::SECRET_STATUS,
            Self::HostPort(_) => id::HOST_PORT,
            Self::HostSend(_) => id::HOST_SEND,
            Self::HostControl(_) => id::HOST_CONTROL,
            Self::HostSwitch(_) => id::HOST_SWITCH,
            Self::GetCapture(_) => id::GET_CAPTURE,
            Self::ClearCapture(_) => id::CLEAR_CAPTURE,
            Self::ArmCapture(_) => id::ARM_CAPTURE,
            Self::ListVariants(_) => id::LIST_VARIANTS,
            Self::SelectVariant(_) => id::SELECT_VARIANT,
            Self::RelayDelay(_) => id::RELAY_DELAY,
        }
    }

    /// A direct read (§8.10): answered at once from RAM, with no token.
    /// The others need a token from `Hello`.
    pub const fn is_direct_read(&self) -> bool {
        matches!(
            self,
            Self::Hello(_)
                | Self::Status(_)
                | Self::ListProfiles(_)
                | Self::Events(_)
                | Self::InputState(_)
                | Self::ListLedPresets(_)
                | Self::ListChoices(_)
        )
    }

    /// Writes `[id, body]` into `buf`; returns the length.
    pub fn encode(&self, buf: &mut [u8]) -> Result<usize, EncodeError> {
        match self {
            Self::Hello(b) => write(self.id(), b, buf),
            Self::Status(b) => write(self.id(), b, buf),
            Self::ListProfiles(b) => write(self.id(), b, buf),
            Self::Events(b) => write(self.id(), b, buf),
            Self::InputState(b) => write(self.id(), b, buf),
            Self::GetSection(b) => write(self.id(), b, buf),
            Self::Begin(b) => write(self.id(), b, buf),
            Self::Put(b) => write(self.id(), b, buf),
            Self::Apply(b) => write(self.id(), b, buf),
            Self::Save(b) => write(self.id(), b, buf),
            Self::Revert(b) => write(self.id(), b, buf),
            Self::ClearProfile(b) => write(self.id(), b, buf),
            Self::SetProfileMeta(b) => write(self.id(), b, buf),
            Self::SetProfile(b) => write(self.id(), b, buf),
            Self::ClearGameSlot(b) => write(self.id(), b, buf),
            Self::SetMode(b) => write(self.id(), b, buf),
            Self::Restart(b) => write(self.id(), b, buf),
            Self::FactoryReset(b) => write(self.id(), b, buf),
            Self::ClearLedPreset(b) => write(self.id(), b, buf),
            Self::ListLedPresets(b) => write(self.id(), b, buf),
            Self::ListChoices(b) => write(self.id(), b, buf),
            Self::PutSecret(b) => write(self.id(), b, buf),
            Self::EraseSecret(b) => write(self.id(), b, buf),
            Self::SecretStatus(b) => write(self.id(), b, buf),
            Self::HostPort(b) => write(self.id(), b, buf),
            Self::HostSend(b) => write(self.id(), b, buf),
            Self::HostControl(b) => write(self.id(), b, buf),
            Self::HostSwitch(b) => write(self.id(), b, buf),
            Self::GetCapture(b) => write(self.id(), b, buf),
            Self::ClearCapture(b) => write(self.id(), b, buf),
            Self::ArmCapture(b) => write(self.id(), b, buf),
            Self::ListVariants(b) => write(self.id(), b, buf),
            Self::SelectVariant(b) => write(self.id(), b, buf),
            Self::RelayDelay(b) => write(self.id(), b, buf),
        }
    }

    /// Reads one message from all of `bytes`. The error is the code to
    /// send back (1xx).
    pub fn decode(bytes: &'a [u8]) -> Result<Self, Code> {
        let (id, mut d) = open(bytes)?;
        let d = &mut d;
        Ok(match id {
            id::HELLO => Self::Hello(body(d)?),
            id::STATUS => Self::Status(body(d)?),
            id::LIST_PROFILES => Self::ListProfiles(body(d)?),
            id::EVENTS => Self::Events(body(d)?),
            id::INPUT_STATE => Self::InputState(body(d)?),
            id::GET_SECTION => Self::GetSection(body(d)?),
            id::BEGIN => Self::Begin(body(d)?),
            id::PUT => Self::Put(body(d)?),
            id::APPLY => Self::Apply(body(d)?),
            id::SAVE => Self::Save(body(d)?),
            id::REVERT => Self::Revert(body(d)?),
            id::CLEAR_PROFILE => Self::ClearProfile(body(d)?),
            id::SET_PROFILE_META => Self::SetProfileMeta(body(d)?),
            id::SET_PROFILE => Self::SetProfile(body(d)?),
            id::CLEAR_GAME_SLOT => Self::ClearGameSlot(body(d)?),
            id::SET_MODE => Self::SetMode(body(d)?),
            id::RESTART => Self::Restart(body(d)?),
            id::FACTORY_RESET => Self::FactoryReset(body(d)?),
            id::CLEAR_LED_PRESET => Self::ClearLedPreset(body(d)?),
            id::LIST_LED_PRESETS => Self::ListLedPresets(body(d)?),
            id::LIST_CHOICES => Self::ListChoices(body(d)?),
            id::PUT_SECRET => Self::PutSecret(body(d)?),
            id::ERASE_SECRET => Self::EraseSecret(body(d)?),
            id::SECRET_STATUS => Self::SecretStatus(body(d)?),
            id::HOST_PORT => Self::HostPort(body(d)?),
            id::HOST_SEND => Self::HostSend(body(d)?),
            id::HOST_CONTROL => Self::HostControl(body(d)?),
            id::HOST_SWITCH => Self::HostSwitch(body(d)?),
            id::GET_CAPTURE => Self::GetCapture(body(d)?),
            id::CLEAR_CAPTURE => Self::ClearCapture(body(d)?),
            id::ARM_CAPTURE => Self::ArmCapture(body(d)?),
            id::LIST_VARIANTS => Self::ListVariants(body(d)?),
            id::SELECT_VARIANT => Self::SelectVariant(body(d)?),
            id::RELAY_DELAY => Self::RelayDelay(body(d)?),
            _ => return Err(Code::UnknownMessage),
        })
    }

    /// Writes a whole frame: `header` and this request.
    pub fn to_frame(&self, header: Header, buf: &mut [u8]) -> Result<usize, EncodeError> {
        to_frame(header, buf, |b| self.encode(b))
    }
}

fn to_frame(
    header: Header,
    buf: &mut [u8],
    f: impl FnOnce(&mut [u8]) -> Result<usize, EncodeError>,
) -> Result<usize, EncodeError> {
    let n = buf.len().min(MAX_FRAME_LEN);
    let buf = &mut buf[..n];
    let (h, rest) = buf.split_first_chunk_mut::<HEADER_LEN>().ok_or(EncodeError::TooLarge)?;
    *h = header.to_bytes();
    Ok(HEADER_LEN + f(rest)?)
}

impl<'a> Reply<'a> {
    pub const fn id(&self) -> u8 {
        match self {
            Self::Error(_) => id::ERROR,
            Self::Hello(_) => id::HELLO,
            Self::Status(_) => id::STATUS,
            Self::ListProfiles(_) => id::LIST_PROFILES,
            Self::Events(_) => id::EVENTS,
            Self::InputState(_) => id::INPUT_STATE,
            Self::GetSection(_) => id::GET_SECTION,
            Self::ListLedPresets(_) => id::LIST_LED_PRESETS,
            Self::ListChoices(_) => id::LIST_CHOICES,
            Self::SecretStatus(_) => id::SECRET_STATUS,
            Self::HostPort(_) => id::HOST_PORT,
            Self::HostSend(_) => id::HOST_SEND,
            Self::HostControl(_) => id::HOST_CONTROL,
            Self::HostSwitch(_) => id::HOST_SWITCH,
            Self::GetCapture(_) => id::GET_CAPTURE,
            Self::ListVariants(_) => id::LIST_VARIANTS,
            Self::RelayDelay(_) => id::RELAY_DELAY,
            Self::Done { to, .. } => *to,
        }
    }

    /// The requests whose reply is a [`Done`].
    pub const fn takes_done(id: u8) -> bool {
        matches!(
            id,
            id::BEGIN
                ..=id::CLEAR_LED_PRESET
                    | id::PUT_SECRET
                    | id::ERASE_SECRET
                    | id::CLEAR_CAPTURE
                    | id::ARM_CAPTURE
                    | id::SELECT_VARIANT
        )
    }

    pub fn encode(&self, buf: &mut [u8]) -> Result<usize, EncodeError> {
        match self {
            Self::Error(b) => write(self.id(), b, buf),
            Self::Hello(b) => write(self.id(), b, buf),
            Self::Status(b) => write(self.id(), b, buf),
            Self::ListProfiles(b) => write(self.id(), b, buf),
            Self::Events(b) => write(self.id(), b, buf),
            Self::InputState(b) => write(self.id(), b, buf),
            Self::GetSection(b) => write(self.id(), b, buf),
            Self::ListLedPresets(b) => write(self.id(), b, buf),
            Self::ListChoices(b) => write(self.id(), b, buf),
            Self::SecretStatus(b) => write(self.id(), b, buf),
            Self::HostPort(b) => write(self.id(), b, buf),
            Self::HostSend(b) => write(self.id(), b, buf),
            Self::HostControl(b) => write(self.id(), b, buf),
            Self::HostSwitch(b) => write(self.id(), b, buf),
            Self::GetCapture(b) => write(self.id(), b, buf),
            Self::ListVariants(b) => write(self.id(), b, buf),
            Self::RelayDelay(b) => write(self.id(), b, buf),
            Self::Done { to, done } if Self::takes_done(*to) => write(*to, done, buf),
            Self::Done { .. } => Err(EncodeError::Invalid),
        }
    }

    /// Reads one reply from all of `bytes`.
    pub fn decode(bytes: &'a [u8]) -> Result<Self, Code> {
        let (id, mut d) = open(bytes)?;
        let d = &mut d;
        Ok(match id {
            id::ERROR => Self::Error(body(d)?),
            id::HELLO => Self::Hello(body(d)?),
            id::STATUS => Self::Status(body(d)?),
            id::LIST_PROFILES => Self::ListProfiles(body(d)?),
            id::EVENTS => Self::Events(body(d)?),
            id::INPUT_STATE => Self::InputState(body(d)?),
            id::GET_SECTION => Self::GetSection(body(d)?),
            id::LIST_LED_PRESETS => Self::ListLedPresets(body(d)?),
            id::LIST_CHOICES => Self::ListChoices(body(d)?),
            id::SECRET_STATUS => Self::SecretStatus(body(d)?),
            id::HOST_PORT => Self::HostPort(body(d)?),
            id::HOST_SEND => Self::HostSend(body(d)?),
            id::HOST_CONTROL => Self::HostControl(body(d)?),
            id::HOST_SWITCH => Self::HostSwitch(body(d)?),
            id::GET_CAPTURE => Self::GetCapture(body(d)?),
            id::LIST_VARIANTS => Self::ListVariants(body(d)?),
            id::RELAY_DELAY => Self::RelayDelay(body(d)?),
            to if Self::takes_done(to) => Self::Done { to, done: body(d)? },
            _ => return Err(Code::UnknownMessage),
        })
    }

    /// Writes a whole frame: `header` and this reply.
    pub fn to_frame(&self, header: Header, buf: &mut [u8]) -> Result<usize, EncodeError> {
        to_frame(header, buf, |b| self.encode(b))
    }
}

/// A frame from the pad, read by a host.
#[allow(clippy::large_enum_variant, reason = "no allocator: no Box")]
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Incoming<'a> {
    /// The work for `header.seq` is not done yet.
    Pending(Header),
    Reply(Header, Reply<'a>),
}

/// Reads a frame from the pad.
pub fn decode_reply_frame(frame: &[u8]) -> Result<Incoming<'_>, Code> {
    let (h, msg) = crate::frame::split(frame).map_err(|e| match e {
        FrameError::TooLarge => Code::TooLarge,
        _ => Code::BadFrame,
    })?;
    if h.is_pending() {
        return Ok(Incoming::Pending(h));
    }
    Ok(Incoming::Reply(h, Reply::decode(msg)?))
}

/// Reads a frame from the host: its header and its request. The error is
/// the one to send back; a request with an unknown flag is refused.
pub fn decode_request_frame(frame: &[u8]) -> Result<(Header, Request<'_>), (Option<Header>, Code)> {
    let (h, msg) = crate::frame::split(frame).map_err(|e| match e {
        FrameError::TooLarge => (None, Code::TooLarge),
        _ => (None, Code::BadFrame),
    })?;
    if h.flags & !crate::frame::KNOWN_FLAGS != 0 || h.is_reply() {
        return Err((Some(h), Code::UnknownFlags));
    }
    Request::decode(msg).map(|r| (h, r)).map_err(|e| (Some(h), e))
}

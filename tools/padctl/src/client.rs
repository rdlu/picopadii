//! The host side of the channel on EP0 (design §8.2, §8.10): a direct read
//! is one IN control transfer; a request that changes something is a
//! Submit (OUT, the request frame with the session token) and then
//! Collect (IN, by seq) until the reply is there.
//!
//! **The flow of a restart.**
//!
//! 1. `Hello` (IN, `wIndex 0x7001`, `wValue` the host's nonce): the reply
//!    has the magic `PADP`, the major, the nonce back, and a session token
//!    of this client's own.
//! 2. Submit (OUT, `wIndex 0x7020`): the frame `[token, seq, flags 0]` +
//!    `[17, {0: into}]`. The pad stalls it when the header is refused or
//!    another EP0 request is in work; `Status.last_result` says why.
//! 3. Collect (IN, `wIndex 0x7021`, `wValue` the seq): a Pending frame
//!    (header only) while the work runs, then the reply, `Done { effect:
//!    Reenumerates }`. The host takes it only when its header
//!    [answers](pad_proto::Header::answers) the request.
//! 4. The pad restarts once the reply has reached the host, or after
//!    100 ms. A Collect that fails after a Submit may only mean the pad
//!    was faster: the caller looks for the device it restarts into.
//!
//! `Restart` needs no confirm token: the confirm tokens are for `Save {
//! force }` (302), `SetProfile` over unsaved changes (307) and
//! `FactoryReset` (305). The session token from `Hello` is all it needs.
//!
//! An IN request asks for exactly [`MAX_FRAME_LEN`] bytes: the pad sends
//! at most that, so a 512-byte reply ends the transfer with no
//! zero-length packet, and a shorter one ends with its short packet.

use pad_proto::envelope::id;
use pad_proto::ep0::{Ep0Op, Setup};
use pad_proto::frame::{HEADER_LEN, Header, MAX_FRAME_LEN};
use pad_proto::msg::{
    Apply, Begin, Cap, ClearLedPreset, Done, Hello, HelloHead, LedPresetList, ListLedPresets, Put, Restart,
    RestartTarget, Revert, Save, SectionRef, SetMode,
};
use pad_proto::session::Seq;
use pad_proto::{
    Code, Effect, Incoming, InputMode, ReadError, Reply, Request, SectionReader, crc32, decode_reply_frame,
};
use std::fmt;
use std::io;

/// An EP0 transport: control transfers to the device.
pub trait Ep0 {
    /// A vendor IN request: the bytes the device sent (at most
    /// `setup.length`).
    fn control_in(&mut self, setup: Setup) -> io::Result<Vec<u8>>;
    /// A vendor OUT request with `data` (`setup.length` is its length).
    fn control_out(&mut self, setup: Setup, data: &[u8]) -> io::Result<()>;
    /// Wait a moment before asking again (a Pending reply, `300 Busy`).
    fn pause(&mut self) {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// How many times a host asks again: a Pending, a `Busy`, another
/// client's frame. With the 5 ms pause, about 2 s.
pub const TRIES: usize = 400;

/// The setup packet of a direct read or a Collect: `wLength` is the frame
/// cap.
pub fn setup_in(op: Ep0Op) -> Setup {
    op.setup(MAX_FRAME_LEN as u16)
}

/// The setup packet of a Submit of `frame`.
pub fn setup_submit(frame: &[u8]) -> Setup {
    Ep0Op::Submit.setup(frame.len() as u16)
}

/// The request frame of `Restart { into }`.
pub fn restart_frame(token: u32, seq: u16, into: RestartTarget) -> Vec<u8> {
    let mut b = [0u8; MAX_FRAME_LEN];
    let n = Request::Restart(Restart { into: Some(into) })
        .to_frame(Header::request(token, seq), &mut b)
        .expect("a Restart frame fits");
    b[..n].to_vec()
}

/// What a host learns from `Hello` and `Status`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PadInfo {
    pub major: u16,
    pub minor: u16,
    pub token: u32,
    pub build_id: String,
    pub board: String,
    pub board_name: String,
    pub model_id: String,
    pub board_uid: [u8; 8],
    pub caps: Vec<u16>,
    pub modes: Vec<InputMode>,
}

impl PadInfo {
    pub fn has(&self, c: Cap) -> bool {
        self.caps.contains(&(c as u16))
    }
}

#[derive(Debug)]
pub enum ClientError {
    /// The device stalls the channel's `Hello`, or answers with another
    /// magic: not this firmware. Nothing else was sent.
    NotOurs(String),
    /// This firmware's magic, another major: only the head was read.
    OtherMajor {
        major: u16,
        minor: u16,
    },
    /// The pad refused the request.
    Refused(Box<pad_proto::Error>),
    /// The pad does not list the capability.
    NoCap(Cap),
    /// A frame that does not decode, or does not answer the request.
    Protocol(String),
    Io(io::Error),
}

impl fmt::Display for ClientError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotOurs(why) => write!(f, "not this firmware: {why}"),
            Self::OtherMajor { major, minor } => {
                write!(f, "this firmware, but channel version {major}.{minor}; this tool speaks {}.x", pad_proto::MAJOR)
            }
            Self::Refused(e) => write!(f, "the pad refused: {e}"),
            Self::NoCap(c) => write!(f, "the pad does not list the capability {c:?}"),
            Self::Protocol(s) => write!(f, "protocol: {s}"),
            Self::Io(e) => write!(f, "USB: {e}"),
        }
    }
}

impl std::error::Error for ClientError {}

impl From<io::Error> for ClientError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

fn is_stall(e: &io::Error) -> bool {
    e.raw_os_error() == Some(libc::EPIPE)
}

/// Reads a Hello reply frame: the pad's info, or why it is not ours. The
/// magic is checked first, on the head only (any major has it).
pub fn parse_hello(frame: &[u8], nonce: u16) -> Result<PadInfo, ClientError> {
    if frame.len() < HEADER_LEN {
        return Err(ClientError::NotOurs(format!("a {}-byte reply to Hello", frame.len())));
    }
    let head = match HelloHead::from_frame(frame) {
        Ok(h) => h,
        // Our framing, an error reply (`300 Busy` in the first moments).
        Err(Code::UnknownMessage) => {
            return match decode_reply_frame(frame) {
                Ok(Incoming::Reply(_, Reply::Error(e))) => Err(ClientError::Refused(Box::new(e))),
                _ => Err(ClientError::NotOurs("the reply to Hello is not a Hello".into())),
            };
        }
        Err(_) => return Err(ClientError::NotOurs("the reply to Hello does not decode".into())),
    };
    if head.magic != pad_proto::HELLO_MAGIC {
        return Err(ClientError::NotOurs(format!("magic {:#010x}, not PADP", head.magic)));
    }
    if head.major != pad_proto::MAJOR {
        return Err(ClientError::OtherMajor { major: head.major, minor: head.minor });
    }
    if head.nonce != nonce {
        return Err(ClientError::Protocol(format!("Hello echoed nonce {:#06x}, sent {nonce:#06x}", head.nonce)));
    }
    let h = match decode_reply_frame(frame) {
        Ok(Incoming::Reply(_, Reply::Hello(h))) => h,
        other => return Err(ClientError::Protocol(format!("Hello reply: {other:?}"))),
    };
    Ok(PadInfo {
        major: h.major,
        minor: h.minor,
        token: h.token,
        build_id: h.build_id.into(),
        board: h.board.into(),
        board_name: h.board_name.into(),
        model_id: h.model_id.into(),
        board_uid: h.board_uid,
        caps: h.capabilities.iter().collect(),
        modes: h.modes.iter().copied().collect(),
    })
}

/// The running mode and the last result, from a Status reply frame.
pub fn parse_status(frame: &[u8]) -> Result<pad_proto::StatusReply, ClientError> {
    match decode_reply_frame(frame) {
        Ok(Incoming::Reply(_, Reply::Status(s))) => Ok(s),
        Ok(Incoming::Reply(_, Reply::Error(e))) => Err(ClientError::Refused(Box::new(e))),
        other => Err(ClientError::Protocol(format!("Status reply: {other:?}"))),
    }
}

/// What a Collect brought, for the request with header `req`.
#[derive(Debug, PartialEq, Eq)]
pub enum Collected {
    Pending,
    /// Another client's reply with the same seq: submit again (a retry,
    /// never done twice) and collect again.
    NotOurs,
    /// The reply: what the change does.
    Done(Option<Effect>),
}

/// What a collected frame is for the request `req`, whatever the message.
#[allow(clippy::large_enum_variant, reason = "one at a time, on the stack")]
enum Frame<'a> {
    Pending,
    NotOurs,
    /// The reply to `req`, not an error.
    Ours(Reply<'a>),
}

fn classify<'a>(frame: &'a [u8], req: &Header) -> Result<Frame<'a>, ClientError> {
    let incoming = decode_reply_frame(frame).map_err(|c| ClientError::Protocol(format!("collected frame: {c:?}")))?;
    let (h, reply) = match incoming {
        Incoming::Pending(h) if h.token == req.token && h.seq == req.seq => return Ok(Frame::Pending),
        Incoming::Pending(_) => return Ok(Frame::NotOurs),
        Incoming::Reply(h, r) => (h, r),
    };
    if !h.answers(req) {
        // `103` with token 0: the pad has no reply for this seq at all.
        if let Reply::Error(e) = &reply
            && h.token == 0
        {
            return Err(ClientError::Refused(Box::new(e.clone())));
        }
        return Ok(Frame::NotOurs);
    }
    match reply {
        Reply::Error(e) => Err(ClientError::Refused(Box::new(e))),
        r => Ok(Frame::Ours(r)),
    }
}

/// Reads a collected frame for the request `req` with message ID `id`.
pub fn parse_collected(frame: &[u8], req: &Header, id: u8) -> Result<Collected, ClientError> {
    match classify(frame, req)? {
        Frame::Pending => Ok(Collected::Pending),
        Frame::NotOurs => Ok(Collected::NotOurs),
        Frame::Ours(Reply::Done { to, done }) if to == id => Ok(Collected::Done(done.effect)),
        Frame::Ours(other) => Err(ClientError::Protocol(format!("reply {other:?} to message {id}"))),
    }
}

/// The `Done` in a reply frame to the message `id` (a frame that
/// [`Client::call`] returned).
pub fn done_of(frame: &[u8], id: u8) -> Result<Done, ClientError> {
    match decode_reply_frame(frame) {
        Ok(Incoming::Reply(_, Reply::Done { to, done })) if to == id => Ok(done),
        other => Err(ClientError::Protocol(format!("reply {other:?} to message {id}"))),
    }
}

/// A section read whole: its bytes and the `config_gen` they were read
/// at (the `expect_config_gen` of a `Begin` that writes it back).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SectionBytes {
    pub bytes: Vec<u8>,
    pub config_gen: u32,
}

/// How many times a section is read again from offset 0 when it changed
/// while it was read.
const READ_AGAIN: usize = 4;

/// How many Pending frames a host takes for one submitted request: with
/// the 5 ms pause, about 10 s (a `Save` waits for the flash).
pub const COLLECT_TRIES: usize = 2000;

/// How a restart went.
#[derive(Debug)]
pub enum Restarted {
    /// The pad's reply: it restarts now.
    Done(Option<Effect>),
    /// The Submit was taken, then the Collect failed: the pad may have
    /// restarted before the reply reached the host. Look for the device.
    Unconfirmed(io::Error),
}

/// A client on one device.
pub struct Client<T: Ep0> {
    pub dev: T,
}

impl<T: Ep0> Client<T> {
    pub fn new(dev: T) -> Self {
        Self { dev }
    }

    /// `Hello` with `nonce`; asks again while the pad is `300 Busy` (the
    /// first moments after boot). A stall is not this firmware.
    pub fn hello(&mut self, nonce: u16) -> Result<PadInfo, ClientError> {
        for _ in 0..TRIES {
            let frame = match self.dev.control_in(setup_in(Ep0Op::Hello(Hello { nonce }))) {
                Ok(f) => f,
                Err(e) if is_stall(&e) => {
                    return Err(ClientError::NotOurs("the device stalls the channel's Hello (bRequest 0x70)".into()));
                }
                Err(e) => return Err(e.into()),
            };
            match parse_hello(&frame, nonce) {
                Err(ClientError::Refused(e)) if e.code() == Some(Code::Busy) => self.dev.pause(),
                r => return r,
            }
        }
        Err(ClientError::Protocol("the pad stayed busy".into()))
    }

    pub fn status(&mut self) -> Result<pad_proto::StatusReply, ClientError> {
        let f = self.dev.control_in(setup_in(Ep0Op::Status))?;
        parse_status(&f)
    }

    /// `Restart { into }` with the token of `info`, from seq `seq`.
    pub fn restart(&mut self, info: &PadInfo, into: RestartTarget, seq: &mut Seq) -> Result<Restarted, ClientError> {
        let cap = match into {
            RestartTarget::Pad => Cap::Restart,
            RestartTarget::Bootsel => Cap::RestartBootsel,
            RestartTarget::ConfigIdentity => Cap::RestartConfigIdentity,
        };
        if !info.has(cap) {
            return Err(ClientError::NoCap(cap));
        }
        let s = seq.next();
        let header = Header::request(info.token, s);
        let frame = restart_frame(info.token, s, into);
        self.submit(&frame)?;
        for _ in 0..TRIES {
            let got = match self.dev.control_in(setup_in(Ep0Op::Collect { seq: s })) {
                Ok(f) => f,
                Err(e) => return Ok(Restarted::Unconfirmed(e)),
            };
            match parse_collected(&got, &header, id::RESTART)? {
                Collected::Pending => self.dev.pause(),
                Collected::NotOurs => {
                    self.submit(&frame)?;
                }
                Collected::Done(effect) => return Ok(Restarted::Done(effect)),
            }
        }
        Err(ClientError::Protocol("no reply to Restart".into()))
    }

    /// Submits `req` with `token` and the next seq, and collects the
    /// reply: the whole frame of a reply that answers it and is not an
    /// error (an error is [`ClientError::Refused`]). Asks again while the
    /// pad answers Pending (about 10 s); another client's frame makes a
    /// retry (the same bytes and seq: never done twice).
    pub fn call(&mut self, token: u32, seq: &mut Seq, req: &Request<'_>) -> Result<Vec<u8>, ClientError> {
        let s = seq.next();
        let header = Header::request(token, s);
        let mut b = [0u8; MAX_FRAME_LEN];
        let n = req.to_frame(header, &mut b).map_err(|e| ClientError::Protocol(format!("encode {req:?}: {e:?}")))?;
        let frame = &b[..n];
        self.submit(frame)?;
        for _ in 0..COLLECT_TRIES {
            let got = self.dev.control_in(setup_in(Ep0Op::Collect { seq: s }))?;
            match classify(&got, &header)? {
                Frame::Pending => self.dev.pause(),
                Frame::NotOurs => self.submit(frame)?,
                Frame::Ours(_) => return Ok(got),
            }
        }
        Err(ClientError::Protocol(format!("no reply to message {} (seq {s}): the result is unknown", req.id())))
    }

    /// A whole section: `GetSection` in parts, joined and checked by
    /// pad-proto's [`SectionReader`], and read again from the start when
    /// it changed between two parts.
    pub fn get_section(
        &mut self,
        info: &PadInfo,
        seq: &mut Seq,
        section: SectionRef,
    ) -> Result<SectionBytes, ClientError> {
        if !info.has(Cap::Reads) {
            return Err(ClientError::NoCap(Cap::Reads));
        }
        let mut buf = vec![0u8; pad_proto::model::MAX_MODEL_DATA_LEN.max(pad_proto::pad_config::MAX_SECTION_LEN)];
        let mut r = SectionReader::new(section, &mut buf);
        let mut again = 0;
        while let Some(g) = r.next() {
            let f = self.call(info.token, seq, &Request::GetSection(g))?;
            let d = match decode_reply_frame(&f) {
                Ok(Incoming::Reply(_, Reply::GetSection(d))) => d,
                other => return Err(ClientError::Protocol(format!("reply {other:?} to GetSection"))),
            };
            match r.push(&d) {
                Ok(_) => {}
                // The reader has started over.
                Err(ReadError::Changed | ReadError::BadCrc | ReadError::Empty) if again < READ_AGAIN => again += 1,
                Err(e) => return Err(ClientError::Protocol(format!("GetSection({section:?}): {e}"))),
            }
        }
        let config_gen = r.config_gen().unwrap_or(0);
        Ok(SectionBytes { bytes: r.bytes().unwrap_or_default().to_vec(), config_gen })
    }

    /// One transaction: `Begin` at `expect_config_gen` (else `301`), a
    /// `Put` per [`CHUNK_LEN`](pad_proto::CHUNK_LEN) part of each section,
    /// then `Apply` with the length and the CRC-32 of every staged byte.
    /// The pad validates on `Apply` and changes nothing when it refuses.
    /// RAM only: `Save` writes the flash.
    pub fn write(
        &mut self,
        info: &PadInfo,
        seq: &mut Seq,
        expect_config_gen: u32,
        sections: &[(SectionRef, &[u8])],
    ) -> Result<Done, ClientError> {
        if !info.has(Cap::Transactions) {
            return Err(ClientError::NoCap(Cap::Transactions));
        }
        let f = self.call(info.token, seq, &Request::Begin(Begin { expect_config_gen }))?;
        done_of(&f, id::BEGIN)?;
        let mut all = Vec::new();
        for (section, bytes) in sections {
            for p in Put::chunks(*section, bytes) {
                all.extend_from_slice(p.bytes);
                let f = self.call(info.token, seq, &Request::Put(p))?;
                let staged = done_of(&f, id::PUT)?.staged;
                if staged != Some(all.len() as u16) {
                    return Err(ClientError::Protocol(format!("Put: the pad staged {staged:?}, sent {}", all.len())));
                }
            }
        }
        let f = self.call(info.token, seq, &Request::Apply(Apply { len: all.len() as u32, crc: crc32(&all) }))?;
        done_of(&f, id::APPLY)
    }

    /// `Save { force }`: the RAM config to the flash. Over a newer
    /// firmware's record the pad refuses with `302` and a confirm token;
    /// `force` with that token saves.
    pub fn save(&mut self, info: &PadInfo, seq: &mut Seq, force: Option<u32>) -> Result<Done, ClientError> {
        if !info.has(Cap::Transactions) {
            return Err(ClientError::NoCap(Cap::Transactions));
        }
        let f = self.call(info.token, seq, &Request::Save(Save { force }))?;
        done_of(&f, id::SAVE)
    }

    /// `Revert`: the RAM config from the flash again. Drops every unsaved
    /// change (the pad's own too), an open transaction and the game slot.
    pub fn revert(&mut self, info: &PadInfo, seq: &mut Seq) -> Result<Done, ClientError> {
        if !info.has(Cap::Transactions) {
            return Err(ClientError::NoCap(Cap::Transactions));
        }
        let f = self.call(info.token, seq, &Request::Revert(Revert {}))?;
        done_of(&f, id::REVERT)
    }

    /// `SetMode { mode, one_boot }`: the mode of the next restart, for
    /// one boot or as the global `default_mode` (RAM; `Save` keeps it).
    /// The pad refuses learn mode as the default (`200`).
    pub fn set_mode(
        &mut self,
        info: &PadInfo,
        seq: &mut Seq,
        mode: InputMode,
        one_boot: bool,
    ) -> Result<Done, ClientError> {
        if !info.has(Cap::SetMode) {
            return Err(ClientError::NoCap(Cap::SetMode));
        }
        let f = self.call(info.token, seq, &Request::SetMode(SetMode { mode: Some(mode), one_boot }))?;
        done_of(&f, id::SET_MODE)
    }

    /// `ListLedPresets` (a direct read on EP0, from slot `first`): the
    /// slots that hold a preset, with their names and hashes. The direct
    /// read sends every slot from `first` on in one frame.
    pub fn list_led_presets(&mut self, info: &PadInfo, first: u8) -> Result<LedPresetList, ClientError> {
        if !info.has(Cap::LedPresets) {
            return Err(ClientError::NoCap(Cap::LedPresets));
        }
        let f = self.dev.control_in(setup_in(Ep0Op::ListLedPresets(ListLedPresets { first })))?;
        match decode_reply_frame(&f) {
            Ok(Incoming::Reply(_, Reply::ListLedPresets(l))) => Ok(l),
            Ok(Incoming::Reply(_, Reply::Error(e))) => Err(ClientError::Refused(Box::new(e))),
            other => Err(ClientError::Protocol(format!("ListLedPresets reply: {other:?}"))),
        }
    }

    /// `ClearLedPreset { slot }`: empties the slot in RAM (`Save` keeps
    /// it). The pad refuses with `216` while a profile or the global LED
    /// setting names the slot; the error's path names that field.
    pub fn clear_led_preset(&mut self, info: &PadInfo, seq: &mut Seq, slot: u8) -> Result<Done, ClientError> {
        if !info.has(Cap::LedPresets) {
            return Err(ClientError::NoCap(Cap::LedPresets));
        }
        let f = self.call(info.token, seq, &Request::ClearLedPreset(ClearLedPreset { slot }))?;
        done_of(&f, id::CLEAR_LED_PRESET)
    }

    /// Submits `frame`; while the pad stalls it with `300 Busy`, again.
    fn submit(&mut self, frame: &[u8]) -> Result<(), ClientError> {
        for _ in 0..TRIES {
            match self.dev.control_out(setup_submit(frame), frame) {
                Ok(()) => return Ok(()),
                Err(e) if is_stall(&e) => {
                    let code = self.status()?.last_result;
                    if code == Code::Busy as u16 {
                        self.dev.pause();
                        continue;
                    }
                    let mut err = pad_proto::Error { code, text: None, path: None, confirm_token: None };
                    if let Some(c) = Code::from_u16(code) {
                        err = pad_proto::Error::with_text(c);
                    }
                    return Err(ClientError::Refused(Box::new(err)));
                }
                Err(e) => return Err(e.into()),
            }
        }
        Err(ClientError::Protocol("the pad stayed busy".into()))
    }
}

/// The CDDL name of a mode.
pub fn mode_name(m: Option<InputMode>) -> &'static str {
    match m {
        Some(InputMode::XInput) => "xinput",
        Some(InputMode::Hid) => "hid",
        Some(InputMode::Keyboard) => "keyboard",
        Some(InputMode::Switch) => "switch",
        Some(InputMode::Learn) => "learn",
        None => "unknown",
    }
}

/// A random u16 from the std hasher's keys (no dependency): the nonce
/// and the first seq.
pub fn random_u16() -> u16 {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos());
    h.finish() as u16
}

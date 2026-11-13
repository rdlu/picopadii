//! The client: the host side of the channel on EP0 (design §8.2,
//! §8.10). A direct read is one IN control transfer; a request that
//! changes something is a Submit (OUT, the request frame with the session
//! token) and then Collect (IN, by seq) until the reply is there.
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
//!    [answers](padii_proto::Header::answers) the request.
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

use crate::error::{ClientError, NotOurs, ProtocolError};
use crate::transport::{Ep0, TransportError};
use padii_proto::capture::{ArmCapture, ClearCapture, GetCapture};
use padii_proto::envelope::id;
use padii_proto::ep0::{Ep0Op, Setup};
use padii_proto::frame::{HEADER_LEN, Header, MAX_FRAME_LEN};
use padii_proto::host::{HostControl, HostControlReply, HostPort, HostPortReply, HostSend, HostSendReply};
use padii_proto::host_switch::{HostSwitch, HostSwitchReply};
use padii_proto::msg::{
    Apply, Begin, Cap, ChoiceEntry, ChoiceList, ClearLedPreset, ClearProfile, Done, EventBatch, Events, FactoryReset,
    Hello, HelloHead, InputStateReply, LedPresetList, ListChoices, ListLedPresets, ListProfiles, ProfileList, Put,
    Restart, RestartTarget, Revert, Save, SectionRef, SetMode,
};
use padii_proto::relay_delay::{RelayDelay, RelayDelayReply};
use padii_proto::secret::{EraseSecret, PutSecret, SecretKind, SecretStatus, SecretStatusReply};
use padii_proto::session::Seq;
use padii_proto::{
    Code, Effect, Incoming, InputMode, ReadError, Reply, Request, SectionReader, crc32, decode_reply_frame,
};

/// How many times a host asks again: a Pending, a `Busy`, another
/// client's frame. With the 5 ms pause, about 2 s.
pub const TRIES: usize = 400;

/// The setup packet of a direct read or a Collect: `wLength` is the frame
/// cap.
pub fn setup_in(op: Ep0Op) -> Setup {
    // MAX_FRAME_LEN is 512: it fits.
    op.setup(MAX_FRAME_LEN as u16)
}

/// The setup packet of a Submit of `frame`.
pub fn setup_submit(frame: &[u8]) -> Setup {
    // A frame is at most MAX_FRAME_LEN (512) bytes: it fits.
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
    /// The CRC-32 of the model data: read the model again only when it changes.
    pub model_hash: u32,
    pub key_count: u8,
    pub slot_count: u8,
    /// The longest profile name, in bytes.
    pub name_len: u8,
    /// The most bytes one transaction can stage.
    pub staging_len: u16,
    pub led_preset_count: u8,
    /// The most changed sections that the pad holds unsaved; `None`: an
    /// older pad that does not say.
    pub unsaved_sections: Option<u8>,
    /// The most sections in one transaction; `None`: an older pad.
    pub staged_sections: Option<u8>,
    /// The pad's effective name (2026-11-02): its set name, or the model's
    /// name and the short serial (padii-config's `pad_name`). `None`: an
    /// older pad (`pad_name::default_name` gives the same default).
    pub name: Option<String>,
    /// The limits of a profile name and of a variant name (2026-11-11):
    /// characters and bytes. `None`: an older pad.
    pub profile_name: Option<padii_proto::NameLimit>,
    pub variant_name: Option<padii_proto::NameLimit>,
    /// The longest macro name and variant short name, in bytes
    /// (2026-11-11). `None`: an older pad.
    pub macro_name_len: Option<u8>,
    pub variant_short_len: Option<u8>,
}

impl PadInfo {
    pub fn has(&self, c: Cap) -> bool {
        self.caps.contains(&(c as u16))
    }
}

/// Reads a Hello reply frame: the pad's info, or why it is not ours. The
/// magic is checked first, on the head only (any major has it).
pub fn parse_hello(frame: &[u8], nonce: u16) -> Result<PadInfo, ClientError> {
    if frame.len() < HEADER_LEN {
        return Err(ClientError::NotOurs(NotOurs::Short(frame.len())));
    }
    let head = match HelloHead::from_frame(frame) {
        Ok(h) => h,
        // Our framing, an error reply (`300 Busy` in the first moments).
        Err(Code::UnknownMessage) => {
            return match decode_reply_frame(frame) {
                Ok(Incoming::Reply(_, Reply::Error(e))) => Err(ClientError::Refused(Box::new(e))),
                _ => Err(ClientError::NotOurs(NotOurs::NotHello)),
            };
        }
        Err(_) => return Err(ClientError::NotOurs(NotOurs::NoDecode)),
    };
    if head.magic != padii_proto::HELLO_MAGIC {
        return Err(ClientError::NotOurs(NotOurs::Magic(head.magic)));
    }
    if head.major != padii_proto::MAJOR {
        return Err(ClientError::OtherMajor { major: head.major, minor: head.minor });
    }
    if head.nonce != nonce {
        return Err(ProtocolError::Nonce { sent: nonce, echoed: head.nonce }.into());
    }
    let h = match decode_reply_frame(frame) {
        Ok(Incoming::Reply(_, Reply::Hello(h))) => h,
        other => return Err(unexpected("Hello", &other)),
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
        model_hash: h.model_hash,
        key_count: h.key_count,
        slot_count: h.slot_count,
        name_len: h.name_len,
        staging_len: h.staging_len,
        led_preset_count: h.led_preset_count,
        unsaved_sections: h.unsaved_sections,
        staged_sections: h.staged_sections,
        name: h.name.map(Into::into),
        profile_name: h.profile_name,
        variant_name: h.variant_name,
        macro_name_len: h.macro_name_len,
        variant_short_len: h.variant_short_len,
    })
}

/// The running mode and the last result, from a Status reply frame.
pub fn parse_status(frame: &[u8]) -> Result<padii_proto::StatusReply, ClientError> {
    match decode_reply_frame(frame) {
        Ok(Incoming::Reply(_, Reply::Status(s))) => Ok(s),
        Ok(Incoming::Reply(_, Reply::Error(e))) => Err(ClientError::Refused(Box::new(e))),
        other => Err(unexpected("Status", &other)),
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
    let incoming = decode_reply_frame(frame).map_err(ProtocolError::Decode)?;
    let (h, reply) = match incoming {
        Incoming::Pending(h) if h.token == req.token && h.seq == req.seq => return Ok(Frame::Pending),
        Incoming::Pending(_) => return Ok(Frame::NotOurs),
        Incoming::Reply(h, r) => (h, r),
    };
    if !h.answers(req) {
        // Token 0: the pad has no reply and no eviction mark for this seq.
        // A Collect comes only after the pad took the Submit, so `103`
        // here means that more clients than the marks (`session::EVICTED`)
        // pushed this one out. The request can have run: `306`.
        if let Reply::Error(e) = &reply
            && h.token == 0
        {
            let e = if e.code() == Some(Code::UnknownSeq) {
                padii_proto::Error::with_text(Code::ReplyEvicted)
            } else {
                e.clone()
            };
            return Err(ClientError::Refused(Box::new(e)));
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
        Frame::Ours(other) => Err(unexpected(&format!("message {id}"), &other)),
    }
}

/// The `Done` in a reply frame to the message `id` (a frame that
/// [`Client::call`] returned).
pub fn done_of(frame: &[u8], id: u8) -> Result<Done, ClientError> {
    match decode_reply_frame(frame) {
        Ok(Incoming::Reply(_, Reply::Done { to, done })) if to == id => Ok(done),
        other => Err(unexpected(&format!("message {id}"), &other)),
    }
}

/// A section read whole: its bytes and the `config_gen` they were read
/// at (the `expect_config_gen` of a `Begin` that writes it back).
/// The capture's state from `GetCapture` ([`Client::capture_state`],
/// 2026-11-11).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct CaptureState {
    /// The arm marker is on the flash: the next plug-in records.
    pub armed: bool,
    /// A capture of this boot is not on the flash yet (it records, or
    /// its save runs): its entries now.
    pub recording: Option<u32>,
}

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
    Unconfirmed(TransportError),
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
                Err(TransportError::Stall) => return Err(ClientError::NotOurs(NotOurs::Stall)),
                Err(e) => return Err(e.into()),
            };
            match parse_hello(&frame, nonce) {
                Err(ClientError::Refused(e)) if e.code() == Some(Code::Busy) => self.dev.pause(),
                r => return r,
            }
        }
        Err(ProtocolError::StayedBusy.into())
    }

    pub fn status(&mut self) -> Result<padii_proto::StatusReply, ClientError> {
        let f = self.dev.control_in(setup_in(Ep0Op::Status))?;
        parse_status(&f)
    }

    /// The use of the pad's storage (`Status` field 18, 2026-11-10).
    /// `None`: the pad does not know it now, or it is older.
    pub fn storage_use(&mut self) -> Result<Option<padii_proto::StorageUse>, ClientError> {
        Ok(self.status()?.storage)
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
        let frame = restart_frame(info.token, s, into);
        self.leave_bus(info.token, s, &frame, id::RESTART)
    }

    /// `FactoryReset`: the first request gets `305` and a confirm token,
    /// the second (with it) erases the config storage, and the pad
    /// restarts with the factory config. A Collect that fails after the
    /// second Submit may only mean the pad was faster.
    pub fn factory_reset(&mut self, info: &PadInfo, seq: &mut Seq) -> Result<Restarted, ClientError> {
        if !info.has(Cap::FactoryReset) {
            return Err(ClientError::NoCap(Cap::FactoryReset));
        }
        let ask = Request::FactoryReset(FactoryReset { confirm_token: None });
        let token = match self.call(info.token, seq, &ask) {
            Err(ClientError::Refused(e)) if e.code() == Some(Code::ConfirmNeeded) => e.confirm_token,
            Err(e) => return Err(e),
            Ok(f) => return Err(unexpected("FactoryReset without a token", &decode_reply_frame(&f))),
        };
        let Some(token) = token else {
            return Err(ProtocolError::Unexpected { to: "FactoryReset".into(), got: "305 with no token".into() }.into());
        };
        let s = seq.next();
        let mut b = [0u8; MAX_FRAME_LEN];
        let n = Request::FactoryReset(FactoryReset { confirm_token: Some(token) })
            .to_frame(Header::request(info.token, s), &mut b)
            .map_err(|_| ProtocolError::Encode { id: id::FACTORY_RESET })?;
        self.leave_bus(info.token, s, &b[..n], id::FACTORY_RESET)
    }

    /// Submits `frame` (message `msg`, seq `s`) of a request after which
    /// the pad leaves the bus, and collects its reply. A failed Collect
    /// is [`Restarted::Unconfirmed`].
    fn leave_bus(&mut self, token: u32, s: u16, frame: &[u8], msg: u8) -> Result<Restarted, ClientError> {
        let header = Header::request(token, s);
        self.submit(frame)?;
        for _ in 0..TRIES {
            let got = match self.dev.control_in(setup_in(Ep0Op::Collect { seq: s })) {
                Ok(f) => f,
                Err(e) => return Ok(Restarted::Unconfirmed(e)),
            };
            match parse_collected(&got, &header, msg)? {
                Collected::Pending => self.dev.pause(),
                Collected::NotOurs => {
                    self.submit(frame)?;
                }
                Collected::Done(effect) => return Ok(Restarted::Done(effect)),
            }
        }
        Err(ProtocolError::NoReply { id: msg, seq: s }.into())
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
        let n = req.to_frame(header, &mut b).map_err(|_| ProtocolError::Encode { id: req.id() })?;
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
        Err(ProtocolError::NoReply { id: req.id(), seq: s }.into())
    }

    /// A whole section: `GetSection` in parts, joined and checked by
    /// padii-proto's [`SectionReader`], and read again from the start when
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
        let mut buf = vec![0u8; padii_proto::model::MAX_MODEL_DATA_LEN.max(padii_proto::padii_config::MAX_SECTION_LEN)];
        let mut r = SectionReader::new(section, &mut buf);
        let mut again = 0;
        while let Some(g) = r.next() {
            let f = self.call(info.token, seq, &Request::GetSection(g))?;
            let d = match decode_reply_frame(&f) {
                Ok(Incoming::Reply(_, Reply::GetSection(d))) => d,
                other => return Err(unexpected("GetSection", &other)),
            };
            match r.push(&d) {
                Ok(_) => {}
                // The reader has started over.
                Err(ReadError::Changed | ReadError::BadCrc | ReadError::Empty) if again < READ_AGAIN => again += 1,
                Err(error) => return Err(ProtocolError::Section { section, error }.into()),
            }
        }
        let config_gen = r.config_gen().unwrap_or(0);
        Ok(SectionBytes { bytes: r.bytes().unwrap_or_default().to_vec(), config_gen })
    }

    /// One transaction: `Begin` at `expect_config_gen` (else `301`), a
    /// `Put` per [`CHUNK_LEN`](padii_proto::CHUNK_LEN) part of each section,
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
                if staged.map(usize::from) != Some(all.len()) {
                    return Err(ProtocolError::Staged { staged, sent: all.len() }.into());
                }
            }
        }
        // At most a few sections of MAX_SECTION_LEN bytes: far below u32::MAX.
        let len = u32::try_from(all.len()).map_err(|_| ProtocolError::Staged { staged: None, sent: all.len() })?;
        let f = self.call(info.token, seq, &Request::Apply(Apply { len, crc: crc32(&all) }))?;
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
            other => Err(unexpected("ListLedPresets", &other)),
        }
    }

    /// `ListChoices` (a direct read on EP0): the choices of `kind` that
    /// the pad has, from entry `first` on (at most 8; `next` says where
    /// the rest starts). A kind the pad does not have gives `total` 0.
    pub fn list_choices(&mut self, info: &PadInfo, kind: u8, first: u8) -> Result<ChoiceList, ClientError> {
        if !info.has(Cap::Choices) {
            return Err(ClientError::NoCap(Cap::Choices));
        }
        let f = self.dev.control_in(setup_in(Ep0Op::ListChoices(ListChoices { kind, first })))?;
        match decode_reply_frame(&f) {
            Ok(Incoming::Reply(_, Reply::ListChoices(l))) => Ok(l),
            Ok(Incoming::Reply(_, Reply::Error(e))) => Err(ClientError::Refused(Box::new(e))),
            other => Err(unexpected("ListChoices", &other)),
        }
    }

    /// Every choice of `kind`: [`Client::list_choices`] page by page.
    pub fn all_choices(&mut self, info: &PadInfo, kind: u8) -> Result<Vec<ChoiceEntry>, ClientError> {
        let mut out = Vec::new();
        let mut first = 0;
        loop {
            let l = self.list_choices(info, kind, first)?;
            out.extend(l.entries.iter().cloned());
            match l.next {
                Some(n) if n > first => first = n,
                Some(_) | None => return Ok(out),
            }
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

    /// `ListProfiles { first }` (direct read): the slots from `first` on
    /// that hold a profile, with their names, cycle flags and hashes.
    pub fn list_profiles(&mut self, info: &PadInfo, first: u8) -> Result<ProfileList, ClientError> {
        if !info.has(Cap::Reads) {
            return Err(ClientError::NoCap(Cap::Reads));
        }
        let f = self.dev.control_in(setup_in(Ep0Op::ListProfiles(ListProfiles { first })))?;
        match decode_reply_frame(&f) {
            Ok(Incoming::Reply(_, Reply::ListProfiles(l))) => Ok(l),
            Ok(Incoming::Reply(_, Reply::Error(e))) => Err(ClientError::Refused(Box::new(e))),
            other => Err(unexpected("ListProfiles", &other)),
        }
    }

    /// `Events { since }` (direct read): the events from `since` on, at
    /// most one batch. `more` says that more wait.
    pub fn events(&mut self, info: &PadInfo, since: u16) -> Result<EventBatch, ClientError> {
        if !info.has(Cap::Reads) {
            return Err(ClientError::NoCap(Cap::Reads));
        }
        let f = self.dev.control_in(setup_in(Ep0Op::Events(Events { since })))?;
        match decode_reply_frame(&f) {
            Ok(Incoming::Reply(_, Reply::Events(b))) => Ok(b),
            Ok(Incoming::Reply(_, Reply::Error(e))) => Err(ClientError::Refused(Box::new(e))),
            other => Err(unexpected("Events", &other)),
        }
    }

    /// `InputState` (direct read): the held keys and the report's buttons
    /// and D-pad now, to resync after a gap in the events.
    pub fn input_state(&mut self, info: &PadInfo) -> Result<InputStateReply, ClientError> {
        if !info.has(Cap::Reads) {
            return Err(ClientError::NoCap(Cap::Reads));
        }
        let f = self.dev.control_in(setup_in(Ep0Op::InputState))?;
        match decode_reply_frame(&f) {
            Ok(Incoming::Reply(_, Reply::InputState(s))) => Ok(s),
            Ok(Incoming::Reply(_, Reply::Error(e))) => Err(ClientError::Refused(Box::new(e))),
            other => Err(unexpected("InputState", &other)),
        }
    }

    /// `ClearProfile { slot }`: empties the slot in RAM (`Save` keeps it).
    /// The pad refuses the active slot with `200`.
    pub fn clear_profile(&mut self, info: &PadInfo, seq: &mut Seq, slot: u8) -> Result<Done, ClientError> {
        if !info.has(Cap::Slots) {
            return Err(ClientError::NoCap(Cap::Slots));
        }
        let f = self.call(info.token, seq, &Request::ClearProfile(ClearProfile { slot }))?;
        done_of(&f, id::CLEAR_PROFILE)
    }

    /// `PutSecret { kind, bytes }` (2026-11-04): writes a secret to the
    /// pad's flash at once (no `Save`). The pad refuses a wrong length
    /// (`209`) and a kind it does not know (`207`). Write only: no call
    /// reads the bytes back. The signer takes it at the next boot.
    pub fn put_secret(
        &mut self,
        info: &PadInfo,
        seq: &mut Seq,
        kind: SecretKind,
        bytes: &[u8],
    ) -> Result<Done, ClientError> {
        if !info.has(Cap::Secrets) {
            return Err(ClientError::NoCap(Cap::Secrets));
        }
        let f = self.call(info.token, seq, &Request::PutSecret(PutSecret { kind: Some(kind), bytes }))?;
        done_of(&f, id::PUT_SECRET)
    }

    /// `EraseSecret { kind }`: removes a secret from the pad's flash. No
    /// secret there is not an error.
    pub fn erase_secret(&mut self, info: &PadInfo, seq: &mut Seq, kind: SecretKind) -> Result<Done, ClientError> {
        if !info.has(Cap::Secrets) {
            return Err(ClientError::NoCap(Cap::Secrets));
        }
        let f = self.call(info.token, seq, &Request::EraseSecret(EraseSecret { kind: Some(kind) }))?;
        done_of(&f, id::ERASE_SECRET)
    }

    /// `SecretStatus { kind }`: whether the pad has the secret, its
    /// CRC-32, and the signer's counts since the boot. Never the bytes.
    pub fn secret_status(
        &mut self,
        info: &PadInfo,
        seq: &mut Seq,
        kind: SecretKind,
    ) -> Result<SecretStatusReply, ClientError> {
        if !info.has(Cap::Secrets) {
            return Err(ClientError::NoCap(Cap::Secrets));
        }
        let f = self.call(info.token, seq, &Request::SecretStatus(SecretStatus { kind: Some(kind) }))?;
        match decode_reply_frame(&f) {
            Ok(Incoming::Reply(_, Reply::SecretStatus(r))) => Ok(r),
            other => Err(unexpected("SecretStatus", &other)),
        }
    }

    /// `HostPort {}` (2026-11-06): what the pad saw on its USB host port
    /// since the boot. Read only.
    pub fn host_port(&mut self, info: &PadInfo, seq: &mut Seq) -> Result<HostPortReply, ClientError> {
        if !info.has(Cap::HostPort) {
            return Err(ClientError::NoCap(Cap::HostPort));
        }
        let f = self.call(info.token, seq, &Request::HostPort(HostPort {}))?;
        match decode_reply_frame(&f) {
            Ok(Incoming::Reply(_, Reply::HostPort(r))) => Ok(r),
            other => Err(unexpected("HostPort", &other)),
        }
    }

    /// `HostSend { bytes }` (2026-11-07): the pad sends `bytes` (at most
    /// 64) to the device on its host port as one interrupt OUT
    /// transaction. The reply has the result: a refusal or a failed send is
    /// a reply, not an error.
    pub fn host_send(&mut self, info: &PadInfo, seq: &mut Seq, bytes: &[u8]) -> Result<HostSendReply, ClientError> {
        if !info.has(Cap::HostSend) {
            return Err(ClientError::NoCap(Cap::HostSend));
        }
        let f = self.call(info.token, seq, &Request::HostSend(HostSend { bytes }))?;
        match decode_reply_frame(&f) {
            Ok(Incoming::Reply(_, Reply::HostSend(r))) => Ok(r),
            other => Err(unexpected("HostSend", &other)),
        }
    }

    /// `HostControl` (2026-11-07): the pad sends one control transfer to
    /// the device on its host port, on EP0. The reply has the result and
    /// the IN data: a refusal or a failed transfer is a reply, not an
    /// error.
    pub fn host_control(
        &mut self,
        info: &PadInfo,
        seq: &mut Seq,
        control: &HostControl<'_>,
    ) -> Result<HostControlReply, ClientError> {
        if !info.has(Cap::HostControl) {
            return Err(ClientError::NoCap(Cap::HostControl));
        }
        let f = self.call(info.token, seq, &Request::HostControl(*control))?;
        match decode_reply_frame(&f) {
            Ok(Incoming::Reply(_, Reply::HostControl(r))) => Ok(r),
            other => Err(unexpected("HostControl", &other)),
        }
    }

    /// `HostSwitch` (2026-11-07): the Switch host's record (a Switch Pro
    /// controller on the host port); with `rumble` or `auto` set, the pad
    /// changes them first.
    pub fn host_switch(
        &mut self,
        info: &PadInfo,
        seq: &mut Seq,
        req: &HostSwitch,
    ) -> Result<HostSwitchReply, ClientError> {
        if !info.has(Cap::HostSwitch) {
            return Err(ClientError::NoCap(Cap::HostSwitch));
        }
        let f = self.call(info.token, seq, &Request::HostSwitch(*req))?;
        match decode_reply_frame(&f) {
            Ok(Incoming::Reply(_, Reply::HostSwitch(r))) => Ok(r),
            other => Err(unexpected("HostSwitch", &other)),
        }
    }

    /// `RelayDelay` (2026-11-12): the relay's added delay; with `reset`,
    /// the pad starts the counts again after this reply.
    pub fn relay_delay(&mut self, info: &PadInfo, seq: &mut Seq, reset: bool) -> Result<RelayDelayReply, ClientError> {
        if !info.has(Cap::RelayDelay) {
            return Err(ClientError::NoCap(Cap::RelayDelay));
        }
        let f = self.call(info.token, seq, &Request::RelayDelay(RelayDelay { reset }))?;
        match decode_reply_frame(&f) {
            Ok(Incoming::Reply(_, Reply::RelayDelay(r))) => Ok(r),
            other => Err(unexpected("RelayDelay", &other)),
        }
    }

    /// `GetCapture` in parts (2026-11-11): the whole capture log on the
    /// pad's flash, empty when the pad has none. A log that changes while
    /// it is read (a new capture) is read again from the start. The caller
    /// checks it with padii-proto's `capture::Capture::parse`.
    pub fn read_capture(&mut self, info: &PadInfo, seq: &mut Seq) -> Result<Vec<u8>, ClientError> {
        if !info.has(Cap::Capture) {
            return Err(ClientError::NoCap(Cap::Capture));
        }
        let mut again = 0;
        let mut log = Vec::new();
        let mut total = None;
        loop {
            let offset = u32::try_from(log.len()).map_err(|_| unexpected("GetCapture", &log.len()))?;
            let f = self.call(info.token, seq, &Request::GetCapture(GetCapture { offset }))?;
            let d = match decode_reply_frame(&f) {
                Ok(Incoming::Reply(_, Reply::GetCapture(d))) => d,
                other => return Err(unexpected("GetCapture", &other)),
            };
            let n = d.total as usize;
            if total.is_some_and(|t| t != n) && again < READ_AGAIN {
                // A new log: from the start.
                again += 1;
                log.clear();
                total = None;
                continue;
            }
            if d.offset != offset || total.is_some_and(|t| t != n) || log.len() + d.bytes.len() > n {
                return Err(unexpected("GetCapture", &d));
            }
            total = Some(n);
            log.extend_from_slice(d.bytes);
            if log.len() == n {
                return Ok(log);
            }
            if d.bytes.is_empty() {
                return Err(unexpected("GetCapture", &d));
            }
        }
    }

    /// `ClearCapture` (2026-11-11): erases the capture log on the pad's
    /// flash.
    pub fn clear_capture(&mut self, info: &PadInfo, seq: &mut Seq) -> Result<Done, ClientError> {
        if !info.has(Cap::Capture) {
            return Err(ClientError::NoCap(Cap::Capture));
        }
        let f = self.call(info.token, seq, &Request::ClearCapture(ClearCapture {}))?;
        done_of(&f, id::CLEAR_CAPTURE)
    }

    /// `ArmCapture` (2026-11-11): the pad writes the arm marker, and the
    /// next plug-in records a capture in the mode of that boot.
    pub fn arm_capture(&mut self, info: &PadInfo, seq: &mut Seq) -> Result<Done, ClientError> {
        if !info.has(Cap::CaptureArm) {
            return Err(ClientError::NoCap(Cap::CaptureArm));
        }
        let f = self.call(info.token, seq, &Request::ArmCapture(ArmCapture {}))?;
        done_of(&f, id::ARM_CAPTURE)
    }

    /// The arm marker is on the pad's flash (2026-11-11): one
    /// `GetCapture` of the log's start, its `armed`. A pad with no
    /// `CaptureArm` capability: false.
    pub fn capture_armed(&mut self, info: &PadInfo, seq: &mut Seq) -> Result<bool, ClientError> {
        if !info.has(Cap::CaptureArm) {
            return Ok(false);
        }
        let f = self.call(info.token, seq, &Request::GetCapture(GetCapture { offset: 0 }))?;
        match decode_reply_frame(&f) {
            Ok(Incoming::Reply(_, Reply::GetCapture(d))) => Ok(d.armed),
            other => Err(unexpected("GetCapture", &other)),
        }
    }

    /// What the pad says of its capture besides the log (2026-11-11): one
    /// `GetCapture` of the log's start. A pad with no `Capture`
    /// capability: nothing armed, nothing recording, and no request.
    pub fn capture_state(&mut self, info: &PadInfo, seq: &mut Seq) -> Result<CaptureState, ClientError> {
        if !info.has(Cap::Capture) {
            return Ok(CaptureState::default());
        }
        let f = self.call(info.token, seq, &Request::GetCapture(GetCapture { offset: 0 }))?;
        match decode_reply_frame(&f) {
            Ok(Incoming::Reply(_, Reply::GetCapture(d))) => Ok(CaptureState { armed: d.armed, recording: d.recording }),
            other => Err(unexpected("GetCapture", &other)),
        }
    }

    /// Submits `frame`; while the pad stalls it with `300 Busy`, again.
    ///
    /// `Status.last_result` is one value for all hosts. Between the stall
    /// and the `Status` read, another host's request can end and write its
    /// result there (often 0). A code that a Submit stall cannot have is
    /// that case: the pad did not take the frame, so submit it again.
    fn submit(&mut self, frame: &[u8]) -> Result<(), ClientError> {
        for _ in 0..TRIES {
            match self.dev.control_out(setup_submit(frame), frame) {
                Ok(()) => return Ok(()),
                Err(TransportError::Stall) => {
                    let code = self.status()?.last_result;
                    // Busy, or another host's result: again.
                    let Some(c) = Code::from_u16(code).filter(|&c| is_final_refusal(c)) else {
                        self.dev.pause();
                        continue;
                    };
                    return Err(ClientError::Refused(Box::new(padii_proto::Error::with_text(c))));
                }
                Err(e) => return Err(e.into()),
            }
        }
        Err(ProtocolError::StayedBusy.into())
    }
}

/// The codes other than `300 Busy` that a stalled Submit puts in
/// `Status.last_result` (the pad's `control_out`, design §8.11):
/// a refused header or a bad length.
fn is_final_refusal(c: Code) -> bool {
    matches!(c, Code::NoSession | Code::BadToken | Code::BadSeq | Code::TooLarge | Code::BadFrame)
}

/// A reply of another kind than `to` expects.
pub(crate) fn unexpected(to: &str, got: &impl core::fmt::Debug) -> ClientError {
    ProtocolError::Unexpected { to: to.into(), got: format!("{got:?}") }.into()
}

/// The CDDL name of a mode.
pub fn mode_name(m: Option<InputMode>) -> &'static str {
    m.map_or("unknown", InputMode::key)
}

/// A random u16 from the std hasher's keys (no dependency): the nonce
/// and the first seq.
///
/// Not on `wasm32`: it reads the system clock, which panics in a browser
/// (`wasm32-unknown-unknown`), and the hasher's keys there are fixed. A
/// web host gives its own nonce to [`Client::hello`] (for example from
/// `crypto.getRandomValues`).
#[cfg(not(target_arch = "wasm32"))]
pub fn random_u16() -> u16 {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos());
    // The low 16 bits of the hash, on purpose.
    h.finish() as u16
}

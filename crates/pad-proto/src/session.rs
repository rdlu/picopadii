//! The session and safe retries (design §8.2), as pure state machines the
//! firmware runs on either transport.
//!
//! **Session.** The first `Hello` after enumeration makes a token (from
//! the firmware's random source); each later `Hello` returns the same
//! token, until a bus reset. A submitted request needs that token; a
//! direct read needs a `Hello` first, but no token.
//!
//! **Safe retries.** The pad works on one request at a time and keeps the
//! reply to the last one. A request with the same seq **and the same
//! bytes** returns that reply and is not done again: a host that timed out
//! on `Apply`, `Save` or `Restart` sends it again and gets the first
//! answer. The bytes matter: a second program that starts again at seq 1
//! must not get the reply to another program's seq 1. The pad keeps a
//! CRC-32 of the request frame for that check.
//!
//! On EP0, the host collects a reply with `Collect { seq }`; while the
//! work runs, the pad answers with a Pending frame. On the vendor
//! interface the pad sends the reply when it is done.

use crate::error::Code;
use crate::frame::{Header, MAX_FRAME_LEN};
use pad_config::crc::crc32;

/// What to do with a submitted request.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Admit {
    /// A new request: do the work, then [`ReplyCache::finish`].
    Run,
    /// The same request again, and its reply is ready: send
    /// [`ReplyCache::reply`] again.
    Replay,
    /// The same request again, still in work: Pending (EP0), or nothing
    /// (the vendor interface sends the reply when done).
    InWork,
    /// Another request is in work: refuse this one with `300 Busy` (on
    /// EP0, stall the OUT), and keep the cache as it is.
    Busy,
}

/// What a `Collect { seq }` gets.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Collect<'a> {
    Reply(&'a [u8]),
    Pending,
    /// No request with that seq: `103 UnknownSeq`.
    Unknown,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    Empty,
    InWork { seq: u16, crc: u32 },
    Done { seq: u16, crc: u32, len: usize },
}

/// The last request and its reply frame.
pub struct ReplyCache {
    state: State,
    buf: [u8; MAX_FRAME_LEN],
}

impl Default for ReplyCache {
    fn default() -> Self {
        Self::new()
    }
}

impl ReplyCache {
    pub const fn new() -> Self {
        Self { state: State::Empty, buf: [0; MAX_FRAME_LEN] }
    }

    pub fn clear(&mut self) {
        self.state = State::Empty;
    }

    /// A submitted request frame with this seq.
    pub fn admit(&mut self, seq: u16, frame: &[u8]) -> Admit {
        let crc = crc32(frame);
        match self.state {
            State::InWork { seq: s, crc: c } if s == seq && c == crc => Admit::InWork,
            State::InWork { .. } => Admit::Busy,
            State::Done { seq: s, crc: c, .. } if s == seq && c == crc => Admit::Replay,
            _ => {
                self.state = State::InWork { seq, crc };
                Admit::Run
            }
        }
    }

    /// The work for `seq` is done; `reply` is the whole reply frame.
    /// `UnknownSeq` when `seq` is not the request in work, `TooLarge` when
    /// the frame is too long.
    pub fn finish(&mut self, seq: u16, reply: &[u8]) -> Result<(), Code> {
        match self.state {
            State::InWork { seq: s, .. } if s != seq => Err(Code::UnknownSeq),
            State::InWork { .. } if reply.len() > MAX_FRAME_LEN => Err(Code::TooLarge),
            State::InWork { crc, .. } => {
                self.buf[..reply.len()].copy_from_slice(reply);
                self.state = State::Done { seq, crc, len: reply.len() };
                Ok(())
            }
            _ => Err(Code::UnknownSeq),
        }
    }

    /// The reply of the last request, if it is done.
    pub fn reply(&self) -> Option<&[u8]> {
        match self.state {
            State::Done { len, .. } => Some(&self.buf[..len]),
            _ => None,
        }
    }

    pub fn collect(&self, seq: u16) -> Collect<'_> {
        match self.state {
            State::InWork { seq: s, .. } if s == seq => Collect::Pending,
            State::Done { seq: s, len, .. } if s == seq => Collect::Reply(&self.buf[..len]),
            _ => Collect::Unknown,
        }
    }
}

/// The session: the token, and the reply cache.
pub struct Session {
    token: Option<u32>,
    pub cache: ReplyCache,
}

impl Default for Session {
    fn default() -> Self {
        Self::new()
    }
}

impl Session {
    pub const fn new() -> Self {
        Self { token: None, cache: ReplyCache::new() }
    }

    /// A bus reset or a new configuration: the session ends.
    pub fn reset(&mut self) {
        self.token = None;
        self.cache.clear();
    }

    /// A `Hello`: the session's token. `random` makes one for the first
    /// `Hello`; a 0 from it is replaced (0 is never a token).
    pub fn hello(&mut self, random: impl FnOnce() -> u32) -> u32 {
        *self.token.get_or_insert_with(|| match random() {
            0 => 0x5EED_0001,
            t => t,
        })
    }

    pub const fn token(&self) -> Option<u32> {
        self.token
    }

    /// May a direct read run? It needs a `Hello` first (not for `Hello`).
    pub const fn check_direct(&self) -> Result<(), Code> {
        match self.token {
            Some(_) => Ok(()),
            None => Err(Code::NoSession),
        }
    }

    /// May a submitted request run? Checks the session, the token and the
    /// seq (0 is not a request's).
    pub const fn check_submit(&self, h: &Header) -> Result<(), Code> {
        match self.token {
            None => Err(Code::NoSession),
            Some(t) if t != h.token => Err(Code::BadToken),
            Some(_) if h.seq == 0 => Err(Code::BadSeq),
            Some(_) => Ok(()),
        }
    }
}

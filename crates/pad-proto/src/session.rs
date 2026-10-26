//! The session and safe retries (design §8.2, §8.10), as pure state
//! machines the firmware runs on either transport, and the host's
//! [`Seq`] counter.
//!
//! **Session and clients.** Each `Hello` starts a new *client*: its reply
//! has a token of its own, never 0. Every token handed out since the bus
//! reset stays valid, so waybar's `Hello` does not end the TUI's session,
//! and two programs never share a token. The pad keeps no table: a token
//! is the client's number mixed with a random secret of the USB session
//! ([`Session::hello`]), and the pad checks it by unmixing it. A bus reset
//! makes a new secret, so a token from before the reset is refused.
//! `Hello` and `Status` need no session; the other direct reads need a
//! `Hello` first but no token; a submitted request needs a token.
//!
//! **Safe retries.** The pad works on one request at a time and keeps the
//! reply to the last one. The cache key is the token, the seq and the
//! CRC-32 of the whole request frame (header included). A request with
//! the same key, that is the same client sending the same bytes with the
//! same seq, is a retry: it gets the cached reply and is not done again.
//! A host that timed out on `Apply`, `Save` or `Restart` sends it again
//! and gets the first answer. Anything else is a new request:
//!
//! - A program that starts again sends `Hello` and gets a new token, so
//!   its first request is never taken for the last program's, even with
//!   the same bytes and the same seq. Identical token, seq and bytes can
//!   only come from the same client (a token is never handed out twice in
//!   a USB session), so replaying them is safe.
//! - Two programs at once (the TUI and the CLI) have two tokens: neither
//!   can be given the other's reply as its own.
//!
//! **Collect.** On EP0 the host collects a reply with `Collect { seq }`;
//! the setup packet has no room for the token. The reply frame's header
//! carries the request's token and seq, and a host takes a collected frame
//! only when [`Header::answers`] its request. A frame for another token is
//! "no reply for this seq" (`103`): another client's request replaced
//! ours in the cache. While the work runs, the pad answers with a Pending
//! frame (with the same token and seq). On the vendor interface the pad
//! sends the reply when it is done, on the transport the request came on.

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
    /// The reply frame; its header has the request's token and seq.
    Reply(&'a [u8]),
    /// Send [`Header::pending`] with this token and the seq.
    Pending { token: u32 },
    /// No request with that seq: `103 UnknownSeq`.
    Unknown,
}

/// The cache key: the client, the seq, and the CRC-32 of the request
/// frame.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Key {
    token: u32,
    seq: u16,
    crc: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    Empty,
    InWork(Key),
    Done(Key, usize),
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

    /// A submitted request: its header (already checked with
    /// [`Session::check_submit`]) and its whole frame.
    pub fn admit(&mut self, header: &Header, frame: &[u8]) -> Admit {
        let key = Key { token: header.token, seq: header.seq, crc: crc32(frame) };
        match self.state {
            State::InWork(k) if k == key => Admit::InWork,
            State::InWork(_) => Admit::Busy,
            State::Done(k, _) if k == key => Admit::Replay,
            _ => {
                self.state = State::InWork(key);
                Admit::Run
            }
        }
    }

    /// The header of the reply to the request in work: the request's
    /// token and seq. `None` when no request is in work.
    pub const fn reply_header(&self) -> Option<Header> {
        match self.state {
            State::InWork(k) => Some(Header::reply(k.token, k.seq)),
            _ => None,
        }
    }

    /// The work is done; `reply` is the whole reply frame, with
    /// [`Self::reply_header`]. `UnknownSeq` when the header is not the
    /// request in work's, `TooLarge` when the frame is too long.
    pub fn finish(&mut self, reply: &[u8]) -> Result<(), Code> {
        let State::InWork(key) = self.state else {
            return Err(Code::UnknownSeq);
        };
        if reply.len() > MAX_FRAME_LEN {
            return Err(Code::TooLarge);
        }
        match crate::frame::split(reply) {
            Ok((h, _)) if h.token == key.token && h.seq == key.seq && h.is_reply() => {}
            _ => return Err(Code::UnknownSeq),
        }
        self.buf[..reply.len()].copy_from_slice(reply);
        self.state = State::Done(key, reply.len());
        Ok(())
    }

    /// The reply of the last request, if it is done.
    pub fn reply(&self) -> Option<&[u8]> {
        match self.state {
            State::Done(_, len) => Some(&self.buf[..len]),
            _ => None,
        }
    }

    /// EP0 `Collect { seq }`. The reply may be another client's with the
    /// same seq: the host checks the header ([`Header::answers`]).
    pub fn collect(&self, seq: u16) -> Collect<'_> {
        match self.state {
            State::InWork(k) if k.seq == seq => Collect::Pending { token: k.token },
            State::Done(k, len) if k.seq == seq => Collect::Reply(&self.buf[..len]),
            _ => Collect::Unknown,
        }
    }
}

/// An odd constant: the client number times it, mod 2^32, is a bijection.
const MIX: u32 = 0x9E37_79B1;

/// `MIX`'s inverse mod 2^32 (Newton's iteration; 3 good bits, doubled 4
/// times).
const UNMIX: u32 = {
    let mut x = MIX;
    let mut i = 0;
    while i < 4 {
        x = x.wrapping_mul(2u32.wrapping_sub(MIX.wrapping_mul(x)));
        i += 1;
    }
    x
};

/// The session: the clients' tokens, and the reply cache.
pub struct Session {
    /// The USB session's secret; 0 before the first `Hello`.
    secret: u32,
    /// The clients so far: tokens `1..=issued` are valid.
    issued: u32,
    pub cache: ReplyCache,
}

impl Default for Session {
    fn default() -> Self {
        Self::new()
    }
}

impl Session {
    pub const fn new() -> Self {
        Self { secret: 0, issued: 0, cache: ReplyCache::new() }
    }

    /// A bus reset or a new configuration: the session ends, and every
    /// token with it.
    pub fn reset(&mut self) {
        self.secret = 0;
        self.issued = 0;
        self.cache.clear();
    }

    /// A `Hello`: a new client, and its token (never 0, never one handed
    /// out before in this USB session). `random` makes the session's
    /// secret at the first `Hello`.
    pub fn hello(&mut self, random: impl FnOnce() -> u32) -> u32 {
        if self.secret == 0 {
            self.secret = match random() {
                0 => 0x5EED_0001,
                s => s,
            };
        }
        loop {
            self.issued = self.issued.wrapping_add(1);
            let t = self.secret ^ self.issued.wrapping_mul(MIX);
            if self.issued != 0 && t != 0 {
                return t;
            }
        }
    }

    /// A `Hello` came since the bus reset.
    pub const fn is_open(&self) -> bool {
        self.issued != 0
    }

    /// A token handed out in this USB session.
    pub const fn is_token(&self, token: u32) -> bool {
        if token == 0 || !self.is_open() {
            return false;
        }
        let n = (token ^ self.secret).wrapping_mul(UNMIX);
        n != 0 && n <= self.issued
    }

    /// May the direct read with this message ID run? `Hello` and `Status`
    /// always; the others after a `Hello` (no token).
    pub const fn check_direct(&self, id: u8) -> Result<(), Code> {
        use crate::envelope::id;
        match id {
            id::HELLO | id::STATUS => Ok(()),
            _ if self.is_open() => Ok(()),
            _ => Err(Code::NoSession),
        }
    }

    /// May a submitted request run? Checks the session, the token and the
    /// seq (0 is not a request's).
    pub const fn check_submit(&self, h: &Header) -> Result<(), Code> {
        if !self.is_open() {
            Err(Code::NoSession)
        } else if !self.is_token(h.token) {
            Err(Code::BadToken)
        } else if h.seq == 0 {
            Err(Code::BadSeq)
        } else {
            Ok(())
        }
    }
}

/// A host's request numbers: from a random start, never 0 (seq 0 is for
/// direct reads and pushes), wrapping from 65535 to 1. A retry sends the
/// same seq again with the same bytes; a new request takes [`Seq::next`].
///
/// A random start keeps two runs of a program that share a token (they
/// should not: each run sends `Hello`) from sending the same seq.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Seq(u16);

impl Seq {
    /// `random` is the first seq (a host's random source; this crate has
    /// none); 0 becomes 1.
    pub const fn new(random: u16) -> Self {
        Self(if random == 0 { 1 } else { random })
    }

    /// The seq for a new request.
    #[allow(clippy::should_implement_trait)] // never ends, never `None`
    pub const fn next(&mut self) -> u16 {
        let s = self.0;
        self.0 = match s.wrapping_add(1) {
            0 => 1,
            n => n,
        };
        s
    }

    /// The seq that [`Seq::next`] gives next.
    pub const fn peek(&self) -> u16 {
        self.0
    }
}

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
//! reply to the last request of a client in each of [`CLIENTS`] slots
//! (the least recently used out). This is the minimum: a host should
//! reach the pad through one program (gamepadii's daemon, which orders
//! the requests of the TUI, the CLI and waybar); several hosts at once
//! get only this safety. The cache key is the token, the seq
//! and the CRC-32 of the whole request frame (header included). A
//! request with the same key, that is the same client sending the same
//! bytes with the same seq, is a retry: it gets the cached reply and is
//! not done again. A host that timed out on `Apply`, `Save` or `Restart`
//! sends it again and gets the first answer. Anything else is a new
//! request:
//!
//! - A program that starts again sends `Hello` and gets a new token, so
//!   its first request is never taken for the last program's, even with
//!   the same bytes and the same seq. Identical token, seq and bytes can
//!   only come from the same client (a token is never handed out twice in
//!   a USB session), so replaying them is safe.
//! - Two programs at once (the TUI and the CLI) have two tokens and a
//!   reply each: the CLI's request does not push out the TUI's reply.
//!
//! **Eviction.** A client's new request replaces its own last reply. A
//! new client takes an empty entry, or the least recently used one that
//! has no request in work: an entry with a request in work is never
//! evicted, and with no entry free the request is `300 Busy`. The evicted
//! client's token and the seq of its reply go in a small list of markers
//! (one per client, at most [`EVICTED`], the oldest out). A `Collect` for
//! that seq, or the same request submitted again, then gets
//! `306 ReplyEvicted` ("the result is unknown: read `Status` and the
//! section, do not resend blindly"), not `103` ("never sent"), and the
//! request is never done twice.
//!
//! **Collect.** On EP0 the host collects a reply with `Collect { seq }`;
//! the setup packet has no room for the token. The reply frame's header
//! carries the request's token and seq, and a host takes a collected frame
//! only when [`Header::answers`] its request. When two clients have a
//! reply with the same seq (rare: seqs start at random), the pad sends the
//! most recently used one. A host that collects another token's frame
//! submits its request again (the same bytes: a retry, never done twice),
//! which makes its own entry the most recent, and collects again. While
//! the work runs, the pad answers with a Pending frame (with the same
//! token and seq). On the vendor interface the pad sends the reply when it
//! is done, on the transport the request came on.

use crate::error::Code;
use crate::frame::{Header, MAX_FRAME_LEN};
use padii_config::crc::crc32;

/// The reply slots: one client's last reply each, [`ReplyCache`]'s
/// default size (a const generic, so a build can change it). Two is the
/// minimum: the arbitration between programs is on the PC (one daemon
/// owns the pad), and a second slot keeps a stray second host from
/// pushing out the daemon's reply at once.
pub const CLIENTS: usize = 2;

/// The replaced replies the pad remembers (a token and a seq each), so
/// that their `Collect` gets `306`, not `103`.
pub const EVICTED: usize = 4;

/// The RAM of a [`ReplyCache`] of [`CLIENTS`] slots, in bytes: 532 per
/// slot (a 512-byte reply and its key), the markers and a counter (1104
/// with 2 slots). The same on the RP2040 and on a 64-bit host (no
/// `usize` inside).
pub const REPLY_CACHE_BYTES: usize = core::mem::size_of::<ReplyCache>();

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
    /// Another request is in work (or every entry has one): refuse this
    /// one with `300 Busy` (on EP0, stall the OUT), and keep the cache as
    /// it is.
    Busy,
    /// The token and seq of a request whose reply was evicted: do not do
    /// the work; [`ReplyCache::finish`] at once with error `306` (with
    /// [`ReplyCache::reply_header`]), as for a request that failed.
    Evicted,
}

/// What a `Collect { seq }` gets.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Collect<'a> {
    /// The reply frame; its header has the request's token and seq.
    Reply(&'a [u8]),
    /// Send [`Header::pending`] with this token and the seq.
    Pending { token: u32 },
    /// The reply to this token and seq was evicted: send error `306`
    /// with [`Header::reply`]`(token, seq)`.
    Evicted { token: u32 },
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
    InWork,
    /// The reply's length.
    Done(u16),
}

/// One client's last request and its reply frame.
#[derive(Clone, Copy)]
struct Entry {
    key: Key,
    state: State,
    /// When it was last used (admitted or finished): the LRU order.
    used: u32,
    buf: [u8; MAX_FRAME_LEN],
}

impl Entry {
    const EMPTY: Self =
        Self { key: Key { token: 0, seq: 0, crc: 0 }, state: State::Empty, used: 0, buf: [0; MAX_FRAME_LEN] };
}

/// An evicted client's last request: its token (0: none, never a token)
/// and its seq.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Marker {
    token: u32,
    seq: u16,
}

impl Marker {
    const NONE: Self = Self { token: 0, seq: 0 };
}

/// The last request and its reply frame of a client in each of `N`
/// slots. With `N` = [`CLIENTS`]: [`REPLY_CACHE_BYTES`] of RAM.
pub struct ReplyCache<const N: usize = CLIENTS> {
    entries: [Entry; N],
    evicted: [Marker; EVICTED],
    /// The marker to write next when none is free (the oldest).
    next_marker: u8,
    /// The use counter.
    clock: u32,
}

impl<const N: usize> Default for ReplyCache<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> ReplyCache<N> {
    pub const fn new() -> Self {
        Self { entries: [Entry::EMPTY; N], evicted: [Marker::NONE; EVICTED], next_marker: 0, clock: 0 }
    }

    /// Forget every reply and marker (a bus reset).
    pub fn clear(&mut self) {
        for e in &mut self.entries {
            e.state = State::Empty;
        }
        self.evicted = [Marker::NONE; EVICTED];
        self.next_marker = 0;
    }

    fn touch(&mut self, i: usize) {
        self.clock = self.clock.wrapping_add(1);
        self.entries[i].used = self.clock;
    }

    fn live(&self, i: usize) -> bool {
        self.entries[i].state != State::Empty
    }

    fn find(&self, token: u32) -> Option<usize> {
        (0..N).find(|&i| self.live(i) && self.entries[i].key.token == token)
    }

    fn in_work(&self) -> Option<usize> {
        (0..N).find(|&i| self.entries[i].state == State::InWork)
    }

    /// The most recently used of `which`.
    fn latest(&self, which: impl Fn(usize) -> bool) -> Option<usize> {
        (0..N).filter(|&i| self.live(i) && which(i)).max_by_key(|&i| self.entries[i].used)
    }

    /// Remember an evicted reply: over the client's marker, a free one,
    /// or the oldest.
    fn mark(&mut self, m: Marker) {
        let at = match self.evicted.iter().position(|o| o.token == m.token) {
            Some(i) => i,
            None => match self.evicted.iter().position(|o| *o == Marker::NONE) {
                Some(i) => i,
                None => {
                    let i = self.next_marker as usize;
                    #[allow(clippy::cast_possible_truncation, reason = "below EVICTED, 4")]
                    let next = ((i + 1) % EVICTED) as u8;
                    self.next_marker = next;
                    i
                }
            },
        };
        self.evicted[at] = m;
    }

    /// A submitted request: its header (already checked with
    /// [`Session::check_submit`]) and its whole frame.
    pub fn admit(&mut self, header: &Header, frame: &[u8]) -> Admit {
        self.admit_crc(header, crc32(frame))
    }

    /// [`Self::admit`] with the CRC-32 of the whole frame computed by the
    /// caller: the firmware computes it before it takes the lock that
    /// guards the cache, so the lock is held for a few word compares.
    pub fn admit_crc(&mut self, header: &Header, frame_crc: u32) -> Admit {
        let key = Key { token: header.token, seq: header.seq, crc: frame_crc };
        let own = self.find(key.token);
        if let Some(i) = own
            && self.entries[i].key == key
        {
            if self.entries[i].state == State::InWork {
                return Admit::InWork;
            }
            self.touch(i);
            return Admit::Replay;
        }
        // One request at a time.
        if self.in_work().is_some() {
            return Admit::Busy;
        }
        // The client's own entry, an empty one, or the least recently
        // used one with no request in work.
        let free = || (0..N).find(|&i| !self.live(i));
        let lru = || (0..N).filter(|&i| self.entries[i].state != State::InWork).min_by_key(|&i| self.entries[i].used);
        let Some(i) = own.or_else(free).or_else(lru) else {
            return Admit::Busy;
        };
        let old = self.entries[i];
        if old.key.token != key.token && matches!(old.state, State::Done(_)) {
            self.mark(Marker { token: old.key.token, seq: old.key.seq });
        }
        let evicted = self.evicted.contains(&Marker { token: key.token, seq: key.seq });
        self.entries[i].key = key;
        self.entries[i].state = State::InWork;
        self.touch(i);
        if evicted { Admit::Evicted } else { Admit::Run }
    }

    /// The header of the reply to the request in work: the request's
    /// token and seq. `None` when no request is in work.
    pub fn reply_header(&self) -> Option<Header> {
        self.in_work().map(|i| Header::reply(self.entries[i].key.token, self.entries[i].key.seq))
    }

    /// The work is done; `reply` is the whole reply frame, with
    /// [`Self::reply_header`]. `UnknownSeq` when the header is not the
    /// request in work's, `TooLarge` when the frame is too long.
    pub fn finish(&mut self, reply: &[u8]) -> Result<(), Code> {
        let Some(i) = self.in_work() else {
            return Err(Code::UnknownSeq);
        };
        if reply.len() > MAX_FRAME_LEN {
            return Err(Code::TooLarge);
        }
        let key = self.entries[i].key;
        match crate::frame::split(reply) {
            Ok((h, _)) if h.token == key.token && h.seq == key.seq && h.is_reply() => {}
            _ => return Err(Code::UnknownSeq),
        }
        let e = &mut self.entries[i];
        e.buf[..reply.len()].copy_from_slice(reply);
        #[allow(clippy::cast_possible_truncation, reason = "checked above: at most MAX_FRAME_LEN, 512")]
        let len = reply.len() as u16;
        e.state = State::Done(len);
        self.touch(i);
        Ok(())
    }

    /// The reply to the request admitted or finished last, if it is done
    /// (after [`Admit::Replay`], the reply to send again).
    pub fn reply(&self) -> Option<&[u8]> {
        let e = &self.entries[self.latest(|_| true)?];
        match e.state {
            State::Done(len) => Some(&e.buf[..len as usize]),
            _ => None,
        }
    }

    /// EP0 `Collect { seq }`. The reply may be another client's with the
    /// same seq (the most recently used one): the host checks the header
    /// ([`Header::answers`]).
    pub fn collect(&self, seq: u16) -> Collect<'_> {
        if let Some(i) = self.latest(|i| self.entries[i].key.seq == seq) {
            let e = &self.entries[i];
            return match e.state {
                State::Done(len) => Collect::Reply(&e.buf[..len as usize]),
                _ => Collect::Pending { token: e.key.token },
            };
        }
        match self.evicted.iter().find(|m| m.token != 0 && m.seq == seq) {
            Some(m) => Collect::Evicted { token: m.token },
            None => Collect::Unknown,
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

/// The session: the clients' tokens, and the reply cache of [`CLIENTS`]
/// clients.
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
/// should not: each run sends `Hello`) from sending the same seq, and two
/// clients from sharing a seq in the reply cache.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Seq(u16);

impl Seq {
    /// `random` is the first seq (a host's random source; this crate has
    /// none); 0 becomes 1.
    pub const fn new(random: u16) -> Self {
        Self(if random == 0 { 1 } else { random })
    }

    /// The seq for a new request.
    #[allow(clippy::should_implement_trait, reason = "never ends, never `None`")]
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

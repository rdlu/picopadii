//! The control channel's USB side (design §8.2, §8.10, §8.11): what the
//! EP0 handler and the vendor interface's endpoint tasks touch, on core 0.
//!
//! **The rule: the USB side only copies.** embassy-usb calls the EP0
//! handler from its device task and needs the answer at once; the input
//! task runs on the same core 0 executor, so any time spent here delays a
//! pass. Everything here is a copy of bytes or of a few words:
//!
//! - A **submitted request** (EP0 `Submit`, or a frame from the vendor
//!   OUT endpoint) is copied into an inbox ([`Front::control_out`],
//!   [`Front::vendor_frame`]). Core 1's config service takes it
//!   ([`Front::take_work`]), decodes it, does the work at a safe point,
//!   encodes the reply and puts it in the reply cache
//!   ([`Front::finish`]). The CRC-32 of the cache key is computed on core
//!   1 too ([`Front::admit`] takes it).
//! - A **direct read** on EP0 is answered from data that core 1 has
//!   already encoded ([`Front::publish_hello`], the profile and preset
//!   entries, the event ring), and from a few numbers (the status, the
//!   input state): the reply is those bytes with CBOR headers around
//!   them, written by the small writer below ([`Cbor`]): unsigned
//!   integers, booleans, array and map headers. No decode, no validation,
//!   no minicbor, no flash. A host test checks every reply against
//!   minicbor's encoding of the same message.
//! - `Collect` copies the reply out of the cache (or a Pending header).
//!
//! The cache and the inboxes are shared with core 1: the firmware keeps a
//! `Front` in a critical-section mutex, and each side holds the lock for
//! a copy only (core 1 computes CRCs, decodes and encodes outside it).
//!
//! Pure: no hardware types. The host tests include this file.

use padii_config::crc::crc32;
use padii_proto::choices;
use padii_proto::envelope::id;
use padii_proto::ep0::{Ep0Op, Setup};
use padii_proto::error::Code;
use padii_proto::frame::{FLAG_REPLY, HEADER_LEN, Header, MAX_FRAME_LEN, split};
use padii_proto::msg::{ListChoices, MAX_CHOICES};
use padii_proto::session::{Admit, Collect, Session};

/// Events the ring keeps (design §8.10: at least 64, about 1 s of fast
/// play).
pub const EVENTS: usize = 64;
/// The longest encoded event: an input edge with a two-element action and
/// `queued_us`, all numbers at their widest, is 30 bytes (host test).
pub const EVENT_BYTES: usize = 32;
/// The longest encoded profile entry (`{slot, 16-byte name, enabled,
/// hash}` and the three image hashes: 47 bytes) or preset entry
/// (padii-proto's `MAX_ENTRY_LEN`, a test there).
pub const ENTRY_BYTES: usize = padii_proto::MAX_ENTRY_LEN;
/// The most events in one batch (padii-proto's `MAX_EVENTS`).
pub const BATCH: usize = padii_proto::MAX_EVENTS;

/// The transport a request came on: its reply goes back on it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Transport {
    Ep0,
    Vendor,
}

/// A request frame for core 1.
#[derive(Clone)]
pub struct Work {
    pub transport: Transport,
    pub len: usize,
    pub frame: [u8; MAX_FRAME_LEN],
}

impl Work {
    pub fn bytes(&self) -> &[u8] {
        &self.frame[..self.len]
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Slot {
    Empty,
    /// Copied in, not taken yet.
    Queued,
    /// Taken by core 1, not finished (EP0 only: the vendor inbox frees at
    /// once, the endpoint holds the next frame back).
    InWork,
}

struct Inbox {
    slot: Slot,
    len: usize,
    frame: [u8; MAX_FRAME_LEN],
}

impl Inbox {
    const fn new() -> Self {
        Self { slot: Slot::Empty, len: 0, frame: [0; MAX_FRAME_LEN] }
    }

    fn bytes(&self) -> &[u8] {
        &self.frame[..self.len]
    }

    fn header(&self) -> Option<Header> {
        split(self.bytes()).ok().map(|(h, _)| h)
    }

    fn put(&mut self, frame: &[u8]) {
        self.frame[..frame.len()].copy_from_slice(frame);
        self.len = frame.len();
        self.slot = Slot::Queued;
    }
}

/// The status numbers core 1 publishes; `Status` adds the uptime and the
/// event seq.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct StatusFields {
    /// `InputMode` code of the running mode.
    pub mode: u8,
    pub profile: u8,
    pub flags: u32,
    pub config_gen: u32,
    pub profiles_gen: u32,
    pub last_result: u16,
    /// Bit `n`: profile slot `n` has unsaved changes.
    pub unsaved_profiles: u16,
    /// Bit `n`: LED preset slot `n` has unsaved changes.
    pub unsaved_presets: u16,
    /// `InputMode` code of the mode a `Restart { Pad }` would start.
    pub next_mode: u8,
    /// `InputMode` code of the global `default_mode` in RAM.
    pub default_mode: u8,
    pub presets_gen: u32,
    /// `config_gen` after the last channel request that changed it.
    pub channel_gen: u32,
    /// The CRC-32 of the game slot's labels, screen and splash sections
    /// (2026-11-06) and of its macros (2026-11-10): `Status` fields 14 to
    /// 17. `None`: no such part.
    pub game_hashes: [Option<u32>; 4],
    /// The storage's use (2026-11-10): `Status` field 18. `None`: not
    /// known.
    pub storage: Option<padii_proto::StorageUse>,
    /// The active variant, its CRC-32 and the variants area's use
    /// (2026-11-11): `Status` fields 19 to 21.
    pub variant: Option<u8>,
    pub variant_hash: Option<u32>,
    pub variants: Option<padii_proto::VariantUse>,
}

/// One pre-encoded list entry (a `ProfileEntry` or a `LedPresetEntry`),
/// by slot; `len` 0: the slot is empty.
#[derive(Clone, Copy)]
pub struct Entry {
    pub len: u8,
    pub bytes: [u8; ENTRY_BYTES],
}

impl Entry {
    pub const EMPTY: Self = Self { len: 0, bytes: [0; ENTRY_BYTES] };

    pub fn new(bytes: &[u8]) -> Option<Self> {
        let mut e = Self::EMPTY;
        e.bytes.get_mut(..bytes.len())?.copy_from_slice(bytes);
        e.len = bytes.len() as u8;
        Some(e)
    }

    fn bytes(&self) -> &[u8] {
        &self.bytes[..self.len as usize]
    }
}

#[derive(Clone, Copy)]
struct EventSlot {
    seq: u16,
    len: u8,
    bytes: [u8; EVENT_BYTES],
}

/// The encoded events, oldest first; core 1 writes them, the USB side
/// copies them into batches.
struct Ring {
    slots: [EventSlot; EVENTS],
    /// The index of the oldest.
    head: usize,
    count: usize,
    /// The seq the next event gets.
    next: u16,
}

impl Ring {
    const fn new() -> Self {
        Self { slots: [EventSlot { seq: 0, len: 0, bytes: [0; EVENT_BYTES] }; EVENTS], head: 0, count: 0, next: 0 }
    }

    fn push(&mut self, seq: u16, bytes: &[u8]) {
        let at = (self.head + self.count) % EVENTS;
        let s = &mut self.slots[at];
        s.seq = seq;
        s.len = bytes.len().min(EVENT_BYTES) as u8;
        s.bytes[..s.len as usize].copy_from_slice(&bytes[..s.len as usize]);
        if self.count == EVENTS {
            self.head = (self.head + 1) % EVENTS;
        } else {
            self.count += 1;
        }
        self.next = seq.wrapping_add(1);
    }

    fn get(&self, i: usize) -> &EventSlot {
        &self.slots[(self.head + i) % EVENTS]
    }

    /// The index of the first event at or after `since`: the oldest when
    /// `since` is older than the ring (a gap the host sees in the seqs),
    /// `count` when there is none yet.
    fn start(&self, since: u16) -> usize {
        if self.count == 0 {
            return 0;
        }
        let oldest = self.get(0).seq;
        let d = since.wrapping_sub(oldest) as usize;
        if d <= self.count { d } else { 0 }
    }
}

/// The parts of the `Hello` reply: everything but the nonce and the
/// token (indexes 3 and 4), encoded by core 1 once.
struct HelloParts {
    ready: bool,
    /// The envelope, the map header and indexes 0–2.
    head: [u8; 16],
    head_len: usize,
    /// Indexes 5–17.
    tail: [u8; MAX_FRAME_LEN],
    tail_len: usize,
}

/// What the EP0 handler reads at the moment of a direct read.
#[derive(Clone, Copy, Default, Debug)]
pub struct Now {
    pub uptime_ms: u64,
    /// The debounced pins (GPIO bits).
    pub pins: u32,
    /// padii-core `Buttons` bits: the bit is padii-config's `Button` code.
    pub buttons: u32,
    /// padii-core `Dpad` bits: the bit is padii-config's `Direction` code.
    pub dpad: u8,
}

/// What a submitted request gets from the cache (core 1, under the lock).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Admitted {
    /// The header was refused (`101`, `102`, `109`): not cached.
    Refused(Header, Code),
    /// The cache's answer; on `Replay` the reply is already there.
    Cache(Header, Admit),
}

/// How far back an event's time can be, and still get the last event's
/// time (a late key edge, [`Front::event_stamp`]): 1 s.
pub const MAX_HOLD_US: u32 = 1_000_000;

/// The control channel's state on the USB side.
pub struct Front {
    pub session: Session,
    ep0: Inbox,
    vendor: Inbox,
    /// A reply for the vendor IN endpoint (only one: the vendor inbox
    /// holds the next request back until it is sent).
    outbox: Option<(usize, [u8; MAX_FRAME_LEN])>,
    status: StatusFields,
    hello: HelloParts,
    profiles: [Entry; 16],
    presets: [Entry; 16],
    ring: Ring,
    /// The `time_us` of the last event pushed, for [`Self::event_stamp`].
    last_time: Option<u32>,
    /// The next event seq to push on the vendor IN endpoint.
    pushed: u16,
    /// A `Hello` came on the vendor interface since the bus reset: events
    /// are pushed only then (a host reads the endpoint).
    vendor_open: bool,
    /// GPIO → its key's bit in `InputState.keys` (0: no key), for
    /// `InputState`. Zero at start, so the `Front` is in `.bss`.
    keys_by_gpio: [u64; 32],
    /// A reply that must reach the host before a restart: its token and
    /// seq, and whether it has.
    awaiting: Option<(u32, u16)>,
    delivered: bool,
    /// Core 1's steps on the inboxes (a take, a finish, a release),
    /// wrapping: the core 1 stall watch (design §6.5.1).
    moves: u32,
}

/// What the core 1 stall watch reads of the inboxes ([`Front::progress`]).
#[cfg_attr(not(feature = "core1-watch"), allow(dead_code, reason = "only the core 1 stall watch reads it"))]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Progress {
    /// A request waits in an inbox, or EP0's request is in work.
    pub waiting: bool,
    /// Core 1's steps on the inboxes so far, wrapping.
    pub moves: u32,
}

impl Default for Front {
    fn default() -> Self {
        Self::new()
    }
}

/// `bRequest` of the MS OS 2.0 descriptor request is not the channel's:
/// the handler answers it from the identity's data.
const _: () = assert!(padii_proto::usb::MS_OS_20_VENDOR_CODE != padii_proto::usb::REQUEST);

impl Front {
    pub const fn new() -> Self {
        Self {
            session: Session::new(),
            ep0: Inbox::new(),
            vendor: Inbox::new(),
            outbox: None,
            status: StatusFields {
                mode: 0,
                profile: 0,
                flags: 0,
                config_gen: 0,
                profiles_gen: 0,
                last_result: 0,
                unsaved_profiles: 0,
                unsaved_presets: 0,
                next_mode: 0,
                default_mode: 0,
                presets_gen: 0,
                channel_gen: 0,
                game_hashes: [None; 4],
                storage: None,
                variant: None,
                variant_hash: None,
                variants: None,
            },
            hello: HelloParts { ready: false, head: [0; 16], head_len: 0, tail: [0; MAX_FRAME_LEN], tail_len: 0 },
            profiles: [Entry::EMPTY; 16],
            presets: [Entry::EMPTY; 16],
            ring: Ring::new(),
            last_time: None,
            pushed: 0,
            vendor_open: false,
            keys_by_gpio: [0; 32],
            awaiting: None,
            delivered: false,
            moves: 0,
        }
    }

    /// A bus reset or a new configuration: the session ends (every token,
    /// every cached reply), the inboxes and the outbox are dropped. The
    /// events stay (their seqs go on).
    pub fn reset(&mut self) {
        self.session.reset();
        self.ep0.slot = Slot::Empty;
        self.vendor.slot = Slot::Empty;
        self.outbox = None;
        self.vendor_open = false;
        self.pushed = self.ring.next;
    }

    // --- what core 1 publishes ---------------------------------------------

    /// The model's keys by GPIO, once at boot.
    pub fn set_keys(&mut self, keys: impl Iterator<Item = (u8, u8)>) {
        for (gpio, key) in keys {
            if let Some(k) = self.keys_by_gpio.get_mut(gpio as usize) {
                *k = 1u64.checked_shl(key.into()).unwrap_or(0);
            }
        }
    }

    /// The `Hello` reply of this boot, encoded with nonce `0xFFFF` and
    /// token `0xFFFF_FFFF` (the widest encodings): split around indexes 3
    /// and 4, which each `Hello` fills in. `false` if the bytes are not a
    /// Hello reply's.
    pub fn publish_hello(&mut self, message: &[u8]) -> bool {
        const MARK: [u8; 10] = [0x03, 0x19, 0xFF, 0xFF, 0x04, 0x1A, 0xFF, 0xFF, 0xFF, 0xFF];
        let Some(at) = message.windows(MARK.len()).position(|w| w == MARK) else { return false };
        let (head, tail) = (&message[..at], &message[at + MARK.len()..]);
        if head.len() > self.hello.head.len() || tail.len() > self.hello.tail.len() {
            return false;
        }
        self.hello.head[..head.len()].copy_from_slice(head);
        self.hello.head_len = head.len();
        self.hello.tail[..tail.len()].copy_from_slice(tail);
        self.hello.tail_len = tail.len();
        self.hello.ready = true;
        true
    }

    pub fn publish_status(&mut self, s: StatusFields) {
        self.status = s;
    }

    pub fn status(&self) -> StatusFields {
        self.status
    }

    /// Sets the last result (`Status.last_result`).
    pub fn set_last_result(&mut self, code: u16) {
        self.status.last_result = code;
    }

    pub fn publish_profile(&mut self, slot: u8, e: Entry) {
        if let Some(x) = self.profiles.get_mut(slot as usize) {
            *x = e;
        }
    }

    pub fn publish_preset(&mut self, slot: u8, e: Entry) {
        if let Some(x) = self.presets.get_mut(slot as usize) {
            *x = e;
        }
    }

    /// The seq the next event gets.
    pub fn event_seq(&self) -> u16 {
        self.ring.next
    }

    /// The seq and the `time_us` of the next event with `time_us`.
    /// `time_us` never goes back in seq order (design §8.10): an event
    /// whose time is before the last pushed event's time gets that time.
    /// That is a key edge that waited in core 1's queue while the config
    /// service pushed an event; the config service takes the queued edges
    /// first, so it is rare, and the edge is only some ms late. So
    /// "before" is at most [`MAX_HOLD_US`] back. A time more than that
    /// back is a new time after a long quiet period, not a late edge: the
    /// clock wraps after about 71 minutes, so after about 36 minutes with
    /// no event a new time looks "before" the last one. Without the limit,
    /// every later event kept that old time (gamepadii W2, 2026-11-06).
    pub fn event_stamp(&self, time_us: u32) -> (u16, u32) {
        let time = match self.last_time {
            Some(last) if last.wrapping_sub(time_us).wrapping_sub(1) < MAX_HOLD_US => last,
            Some(_) | None => time_us,
        };
        (self.event_seq(), time)
    }

    /// Adds an encoded event (core 1 encoded it with the seq and the time
    /// of [`Self::event_stamp`]).
    pub fn push_event(&mut self, seq: u16, time_us: u32, bytes: &[u8]) {
        self.ring.push(seq, bytes);
        self.last_time = Some(time_us);
    }

    // --- the inboxes, the cache and the outbox (core 1) -----------------

    /// The next request for core 1: EP0's first, then the vendor
    /// interface's. The EP0 inbox stays taken until [`Self::finish`].
    pub fn take_work(&mut self) -> Option<Work> {
        let (inbox, transport) = if self.ep0.slot == Slot::Queued {
            (&mut self.ep0, Transport::Ep0)
        } else if self.vendor.slot == Slot::Queued {
            (&mut self.vendor, Transport::Vendor)
        } else {
            return None;
        };
        let mut w = Work { transport, len: inbox.len, frame: [0; MAX_FRAME_LEN] };
        w.frame[..inbox.len].copy_from_slice(inbox.bytes());
        inbox.slot = if transport == Transport::Ep0 { Slot::InWork } else { Slot::Empty };
        self.moves = self.moves.wrapping_add(1);
        Some(w)
    }

    /// A submitted request's header against the session and the cache:
    /// `crc` is the CRC-32 of the whole frame (core 1 computes it before
    /// it takes the lock).
    pub fn admit(&mut self, h: Header, crc: u32) -> Admitted {
        match self.session.check_submit(&h) {
            Err(code) => Admitted::Refused(h, code),
            Ok(()) => Admitted::Cache(h, self.session.cache.admit_crc(&h, crc)),
        }
    }

    /// The work for the request in work is done: `reply` is its whole
    /// frame. EP0's inbox frees. `false` when the cache has no request in
    /// work (a bus reset came meanwhile): the reply is dropped.
    pub fn finish(&mut self, transport: Transport, reply: &[u8]) -> bool {
        if transport == Transport::Ep0 {
            self.ep0.slot = Slot::Empty;
        }
        self.moves = self.moves.wrapping_add(1);
        self.session.cache.finish(reply).is_ok()
    }

    /// EP0's request is done with no reply of its own (a replay: the
    /// cache has it; or a bus reset dropped it).
    pub fn release_ep0(&mut self) {
        if self.ep0.slot == Slot::InWork {
            self.ep0.slot = Slot::Empty;
        }
        self.moves = self.moves.wrapping_add(1);
    }

    /// For the core 1 stall watch (design §6.5.1): whether a request
    /// waits for core 1, and core 1's steps on the inboxes so far. A
    /// request that waits while the steps stay the same waits for a core
    /// 1 that does not serve the channel.
    #[cfg_attr(not(feature = "core1-watch"), allow(dead_code, reason = "only the core 1 stall watch reads it"))]
    pub fn progress(&self) -> Progress {
        Progress { waiting: self.ep0.slot != Slot::Empty || self.vendor.slot != Slot::Empty, moves: self.moves }
    }

    /// The cached reply admitted or finished last, into `out`.
    pub fn cached_reply(&self, out: &mut [u8; MAX_FRAME_LEN]) -> Option<usize> {
        let r = self.session.cache.reply()?;
        out[..r.len()].copy_from_slice(r);
        Some(r.len())
    }

    /// Queues a frame for the vendor IN endpoint. `false` while the last
    /// one has not gone out.
    pub fn send(&mut self, frame: &[u8]) -> bool {
        if self.outbox.is_some() || frame.len() > MAX_FRAME_LEN {
            return false;
        }
        let mut b = [0; MAX_FRAME_LEN];
        b[..frame.len()].copy_from_slice(frame);
        self.outbox = Some((frame.len(), b));
        true
    }

    /// The vendor interface's `Hello`: events are pushed from now on.
    pub fn open_vendor(&mut self) {
        if !self.vendor_open {
            self.vendor_open = true;
            self.pushed = self.ring.next;
        }
    }

    /// Watch for the reply with this token and seq to reach the host.
    pub fn await_delivery(&mut self, token: u32, seq: u16) {
        self.awaiting = Some((token, seq));
        self.delivered = false;
    }

    /// The awaited reply has reached the host.
    pub fn delivered(&self) -> bool {
        self.delivered
    }

    fn mark_delivered(&mut self, frame: &[u8]) {
        if let (Some((t, s)), Ok((h, _))) = (self.awaiting, split(frame))
            && h.token == t
            && h.seq == s
        {
            self.delivered = true;
        }
    }

    // --- the vendor interface's endpoints (core 0) --------------------------

    /// A whole frame from the OUT endpoint: copied into the vendor inbox.
    /// `false` while the inbox is full: the OUT task keeps the frame and
    /// reads no more packets, so the host's next write waits (USB NAKs).
    pub fn vendor_frame(&mut self, frame: &[u8]) -> bool {
        if self.vendor.slot != Slot::Empty || frame.len() > MAX_FRAME_LEN {
            return false;
        }
        self.vendor.put(frame);
        true
    }

    /// The next frame for the IN endpoint, into `out`: a reply first, then
    /// a batch of events (after a `Hello` on this interface).
    pub fn next_in(&mut self, out: &mut [u8; MAX_FRAME_LEN]) -> Option<usize> {
        if let Some((n, b)) = self.outbox.take() {
            out[..n].copy_from_slice(&b[..n]);
            self.mark_delivered(&b[..n]);
            return Some(n);
        }
        if !self.vendor_open {
            return None;
        }
        let start = self.ring.start(self.pushed);
        if start >= self.ring.count {
            return None;
        }
        let (n, next, _) = self.events_frame(Header::event(), start, out);
        self.pushed = next;
        Some(n)
    }

    // --- EP0 (core 0) -----------------------------------------------------

    /// A vendor IN request to the device on EP0: the reply in `out`, or
    /// `None` when it is not the channel's (the next handler, or a stall).
    /// `random` makes the session's secret at the first `Hello`.
    pub fn control_in(
        &mut self,
        setup: &Setup,
        now: &Now,
        random: impl FnOnce() -> u32,
        out: &mut [u8],
    ) -> Option<usize> {
        let op = Ep0Op::parse(setup)?;
        let out: &mut [u8; MAX_FRAME_LEN] = out.get_mut(..MAX_FRAME_LEN)?.try_into().ok()?;
        let n = match op {
            Ep0Op::Submit => return None,
            Ep0Op::Collect { seq } => self.collect(seq, out),
            Ep0Op::Hello(h) => self.hello(h.nonce, Header::reply(0, 0), random, out),
            op => {
                let msg_id = op.direct().map_or(0, |r| r.id());
                match self.session.check_direct(msg_id) {
                    Err(code) => error_frame(Header::reply(0, 0), code, out),
                    Ok(()) => self.direct(&op, Header::reply(0, 0), now, out),
                }
            }
        };
        Some(n.min(setup.length as usize))
    }

    /// A vendor OUT request to the device on EP0: `Some(true)` takes it,
    /// `Some(false)` stalls it, `None` when it is not the channel's.
    ///
    /// A `Submit` is copied into the EP0 inbox. It stalls (and `Status`'s
    /// `last_result` says why) when the header is refused (`101`, `102`,
    /// `109`), when the frame is too short or too long, and while another
    /// EP0 request waits or is in work (`300 Busy`). The same frame again
    /// (a retry) is taken and changes nothing.
    pub fn control_out(&mut self, setup: &Setup, data: &[u8]) -> Option<bool> {
        if Ep0Op::parse(setup)? != Ep0Op::Submit {
            return None;
        }
        let refuse = |s: &mut Self, code: Code| {
            s.status.last_result = code as u16;
            Some(false)
        };
        let Ok((h, _)) = split(data) else {
            return refuse(self, if data.len() > MAX_FRAME_LEN { Code::TooLarge } else { Code::BadFrame });
        };
        if let Err(code) = self.session.check_submit(&h) {
            return refuse(self, code);
        }
        if self.ep0.slot != Slot::Empty {
            return if self.ep0.bytes() == data { Some(true) } else { refuse(self, Code::Busy) };
        }
        self.ep0.put(data);
        Some(true)
    }

    fn collect(&mut self, seq: u16, out: &mut [u8; MAX_FRAME_LEN]) -> usize {
        // Submitted and not done yet: Pending, whatever the cache holds
        // for that seq (an older reply, an eviction mark). This includes
        // a request that core 1 took but did not admit yet: it computes
        // the CRC-32 out of the lock, between `take_work` and `admit`,
        // and the cache does not know the seq then (`103`, token 0, which
        // a host reads as `306`). The inbox frees in the same lock session
        // that puts the reply in the cache.
        if self.ep0.slot != Slot::Empty
            && let Some(h) = self.ep0.header()
            && h.seq == seq
        {
            return header_frame(Header::pending(h.token, seq), out);
        }
        match self.session.cache.collect(seq) {
            Collect::Reply(f) => {
                out[..f.len()].copy_from_slice(f);
                let n = f.len();
                self.mark_delivered(&out[..n]);
                n
            }
            Collect::Pending { token } => header_frame(Header::pending(token, seq), out),
            Collect::Evicted { token } => error_frame(Header::reply(token, seq), Code::ReplyEvicted, out),
            Collect::Unknown => error_frame(Header::reply(0, seq), Code::UnknownSeq, out),
        }
    }

    /// A `Hello`: a new client and its token. `300 Busy` until core 1 has
    /// published the reply (the first moments after boot).
    pub fn hello(
        &mut self,
        nonce: u16,
        header: Header,
        random: impl FnOnce() -> u32,
        out: &mut [u8; MAX_FRAME_LEN],
    ) -> usize {
        if !self.hello.ready {
            return error_frame(header, Code::Busy, out);
        }
        let token = self.session.hello(random);
        let mut w = Cbor::frame(header, out);
        // The head has the envelope `[1, {` and indexes 0–2.
        w.raw(&self.hello.head[..self.hello.head_len]);
        w.uint(3).uint(nonce as u64).uint(4).uint(token as u64);
        w.raw(&self.hello.tail[..self.hello.tail_len]);
        w.end()
    }

    /// A direct read other than `Hello` (the session is checked): its
    /// reply frame with `header`.
    pub fn direct(&self, op: &Ep0Op, header: Header, now: &Now, out: &mut [u8; MAX_FRAME_LEN]) -> usize {
        match op {
            Ep0Op::Status => {
                let s = &self.status;
                let mut w = Cbor::frame(header, out);
                let hashes = s.game_hashes.iter().filter(|h| h.is_some()).count();
                let storage = usize::from(s.storage.is_some());
                let variants = [s.variant.is_some(), s.variant_hash.is_some(), s.variants.is_some()];
                let variants = variants.iter().filter(|v| **v).count();
                w.raw(&[0x82, id::STATUS]).map((14 + hashes + storage + variants) as u64);
                w.uint(0).uint(s.mode as u64);
                w.uint(1).uint(s.profile as u64);
                w.uint(2).uint(s.flags as u64);
                w.uint(3).uint(now.uptime_ms);
                w.uint(4).uint(s.config_gen as u64);
                w.uint(5).uint(s.profiles_gen as u64);
                w.uint(6).uint(s.last_result as u64);
                w.uint(7).uint(self.ring.next as u64);
                w.uint(8).uint(s.unsaved_profiles as u64);
                w.uint(9).uint(s.unsaved_presets as u64);
                w.uint(10).uint(s.next_mode as u64);
                w.uint(11).uint(s.default_mode as u64);
                w.uint(12).uint(s.presets_gen as u64);
                w.uint(13).uint(s.channel_gen as u64);
                for (i, h) in (14u64..).zip(s.game_hashes) {
                    if let Some(h) = h {
                        w.uint(i).uint(u64::from(h));
                    }
                }
                if let Some(u) = s.storage {
                    // [used, capacity, largest, image_slots]: an array of 4.
                    w.uint(18).raw(&[0x84]);
                    w.uint(u64::from(u.used)).uint(u64::from(u.capacity));
                    w.uint(u64::from(u.largest)).uint(u64::from(u.image_slots));
                }
                if let Some(v) = s.variant {
                    w.uint(19).uint(u64::from(v));
                }
                if let Some(h) = s.variant_hash {
                    w.uint(20).uint(u64::from(h));
                }
                if let Some(u) = s.variants {
                    // [used, capacity, largest, count]: an array of 4.
                    w.uint(21).raw(&[0x84]);
                    w.uint(u64::from(u.used)).uint(u64::from(u.capacity));
                    w.uint(u64::from(u.largest)).uint(u64::from(u.count));
                }
                w.end()
            }
            Ep0Op::InputState => {
                let mut keys = 0u64;
                for (gpio, bit) in self.keys_by_gpio.iter().enumerate() {
                    if now.pins & (1 << gpio) != 0 {
                        keys |= bit;
                    }
                }
                let mut w = Cbor::frame(header, out);
                w.raw(&[0x82, id::INPUT_STATE]).map(4);
                w.uint(0).uint(keys);
                w.uint(1).uint(now.buttons as u64);
                w.uint(2).uint(now.dpad as u64);
                w.uint(3).uint(self.ring.next as u64);
                w.end()
            }
            Ep0Op::ListProfiles(l) => list_frame(header, id::LIST_PROFILES, &self.profiles, l.first, out),
            Ep0Op::ListLedPresets(l) => list_frame(header, id::LIST_LED_PRESETS, &self.presets, l.first, out),
            Ep0Op::ListChoices(l) => choices_frame(header, *l, out),
            Ep0Op::Events(e) => {
                let start = self.ring.start(e.since);
                self.events_frame(header, start, out).0
            }
            Ep0Op::Hello(_) | Ep0Op::Submit | Ep0Op::Collect { .. } => error_frame(header, Code::BadMessage, out),
        }
    }

    /// An `EventBatch` from the ring's index `start`: the frame's length,
    /// the next seq, and whether more wait.
    fn events_frame(&self, header: Header, start: usize, out: &mut [u8; MAX_FRAME_LEN]) -> (usize, u16, bool) {
        let n = (self.ring.count - start.min(self.ring.count)).min(BATCH);
        let next = if n > 0 { self.ring.get(start + n - 1).seq.wrapping_add(1) } else { self.ring.next };
        let more = start + n < self.ring.count;
        let mut w = Cbor::frame(header, out);
        w.raw(&[0x82, id::EVENTS]).map(3);
        w.uint(0).array(n as u64);
        for i in start..start + n {
            let e = self.ring.get(i);
            w.raw(&e.bytes[..e.len as usize]);
        }
        w.uint(1).uint(next as u64);
        w.uint(2).bool(more);
        (w.end(), next, more)
    }
}

/// A frame of the header only (a Pending reply).
fn header_frame(h: Header, out: &mut [u8; MAX_FRAME_LEN]) -> usize {
    out[..HEADER_LEN].copy_from_slice(&h.to_bytes());
    HEADER_LEN
}

/// `[0, {0: code}]`: padii-proto's `Error::new(code)`.
pub fn error_frame(h: Header, code: Code, out: &mut [u8; MAX_FRAME_LEN]) -> usize {
    let mut w = Cbor::frame(h, out);
    w.raw(&[0x82, id::ERROR]).map(1).uint(0).uint(code as u64);
    w.end()
}

/// A `ProfileList` or a `LedPresetList`: the entries from slot `first`
/// on that fit one frame, then `next` (the first slot not sent) when
/// some did not. Without image hashes all 16 fit; with them, at least 10
/// (2026-11-06).
fn list_frame(h: Header, msg: u8, entries: &[Entry; 16], first: u8, out: &mut [u8; MAX_FRAME_LEN]) -> usize {
    // The frame less the header, `[id, {0: [`, and `1: next`.
    const ROOM: usize = MAX_FRAME_LEN - HEADER_LEN - 2 - 1 - 1 - 1 - 2;
    let from = (first as usize).min(entries.len());
    let (mut n, mut used, mut next) = (0usize, 0usize, None);
    for (slot, e) in entries.iter().enumerate().skip(from).filter(|(_, e)| e.len > 0) {
        if used + e.bytes().len() > ROOM {
            next = Some(slot);
            break;
        }
        used += e.bytes().len();
        n += 1;
    }
    let mut w = Cbor::frame(h, out);
    w.raw(&[0x82, msg]).map(if next.is_some() { 2 } else { 1 }).uint(0).array(n as u64);
    for e in entries[from..].iter().filter(|e| e.len > 0).take(n) {
        w.raw(e.bytes());
    }
    if let Some(slot) = next {
        w.uint(1).uint(slot as u64);
    }
    w.end()
}

/// A `ChoiceList` (2026-10-29): padii-proto's `choices::list`, written
/// with [`Cbor`] (the USB side has no minicbor). The same bytes as the
/// encoder (a host test).
pub fn choices_frame(h: Header, l: ListChoices, out: &mut [u8; MAX_FRAME_LEN]) -> usize {
    let total = choices::total(l.kind);
    let from = usize::from(l.first).min(total);
    let to = (from + MAX_CHOICES).min(total);
    let mut w = Cbor::frame(h, out);
    w.raw(&[0x82, id::LIST_CHOICES]).map(if to < total { 4 } else { 3 });
    w.uint(0).uint(u64::from(l.kind));
    w.uint(1).uint(total as u64);
    w.uint(2).array((to - from) as u64);
    for i in from..to {
        let Some(e) = choices::entry(l.kind, i) else { continue };
        let parts = 3 + u64::from(e.params.is_some()) + u64::from(e.rgb.is_some()) + u64::from(e.colour.is_some());
        w.map(parts);
        w.uint(0).uint(u64::from(e.code));
        w.uint(1).text(wire_str(&e.name));
        if let Some(p) = e.params {
            w.uint(2).uint(u64::from(p));
        }
        if let Some(c) = e.rgb {
            w.uint(3).uint(u64::from(c.0));
        }
        if let Some(c) = e.colour {
            w.uint(4).uint(u64::from(c));
        }
        w.uint(5).text(wire_str(&e.key));
    }
    if to < total {
        w.uint(3).uint(to as u64);
    }
    w.end()
}

/// The text of a name from padii-config's tables (each fits: a test).
fn wire_str(t: &padii_proto::Name) -> &str {
    match t {
        padii_config::WireText::Ok(s) => s.as_str(),
        padii_config::WireText::TooLong(_) => "",
    }
}

/// A frame's header and the frame's CRC-32: core 1's cache key.
pub fn frame_key(frame: &[u8]) -> Option<(Header, u32)> {
    let (h, _) = split(frame).ok()?;
    (h.flags & FLAG_REPLY == 0).then(|| (h, crc32(frame)))
}

/// The small CBOR writer of the USB side: unsigned integers, booleans,
/// array and map headers, and bytes encoded before (RFC 8949 §3, the
/// shortest form, as minicbor writes them). It never fails: a write past
/// the buffer is dropped, and a reply that does not fit is cut (the
/// lists are sized so that every reply fits a frame; a host test checks).
pub struct Cbor<'a> {
    out: &'a mut [u8],
    at: usize,
}

impl<'a> Cbor<'a> {
    /// A frame: `h`, then the message.
    pub fn frame(h: Header, out: &'a mut [u8; MAX_FRAME_LEN]) -> Self {
        out[..HEADER_LEN].copy_from_slice(&h.to_bytes());
        Self { out: &mut out[..], at: HEADER_LEN }
    }

    pub fn raw(&mut self, b: &[u8]) -> &mut Self {
        if let Some(dst) = self.out.get_mut(self.at..self.at + b.len()) {
            dst.copy_from_slice(b);
            self.at += b.len();
        }
        self
    }

    fn head(&mut self, major: u8, v: u64) -> &mut Self {
        let m = major << 5;
        match v {
            0..=23 => self.raw(&[m | v as u8]),
            24..=0xFF => self.raw(&[m | 24, v as u8]),
            0x100..=0xFFFF => {
                let b = (v as u16).to_be_bytes();
                self.raw(&[m | 25, b[0], b[1]])
            }
            0x1_0000..=0xFFFF_FFFF => {
                let b = (v as u32).to_be_bytes();
                self.raw(&[m | 26, b[0], b[1], b[2], b[3]])
            }
            _ => {
                let b = v.to_be_bytes();
                self.raw(&[m | 27, b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]])
            }
        }
    }

    pub fn uint(&mut self, v: u64) -> &mut Self {
        self.head(0, v)
    }

    pub fn array(&mut self, n: u64) -> &mut Self {
        self.head(4, n)
    }

    pub fn map(&mut self, n: u64) -> &mut Self {
        self.head(5, n)
    }

    /// A text string (major type 3).
    pub fn text(&mut self, s: &str) -> &mut Self {
        self.head(3, s.len() as u64).raw(s.as_bytes())
    }

    pub fn bool(&mut self, b: bool) -> &mut Self {
        self.raw(&[if b { 0xF5 } else { 0xF4 }])
    }

    /// The length written.
    pub fn end(&self) -> usize {
        self.at
    }
}

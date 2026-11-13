//! The capture log (2026-11-11): what a USB host did to the pad's device
//! side, in the order it came. A pad records it in RAM while a capture
//! is armed, keeps it on its flash, and a host reads it with
//! [`GetCapture`](crate::GetCapture). The first use: the requests of a
//! Nintendo Switch to a Switch Pro Controller. Since the second step
//! (2026-11-11) a capture runs in every device mode.
//!
//! [`Recorder`] writes the log (no allocator, a bounded copy for each
//! entry); [`Capture`] reads it; [`Entry`] shows one entry as a text line
//! (`t_us dir ep len hex`).
//!
//! **The clock.** Each entry has its time in µs since the pad's boot, as
//! a `u32` (it wraps after about 71 minutes). The `attach` event is the
//! time when the device side came on the bus.
//!
//! **The log**, little-endian:
//!
//! | Bytes | Field |
//! |---|---|
//! | 0–3 | magic `"USBL"` |
//! | 4 | version (1) |
//! | 5 | why the recording stopped: a [`Stop`] code |
//! | 6 | the flags: bit 0 [`FLAG_XSM3`], bit 1 [`FLAG_PROXY`]; the other bits are 0 |
//! | 7 | 0 |
//! | 8–11 | the length of the entries, in bytes |
//! | 12–15 | the entries |
//! | 16–19 | the entries that did not fit: dropped |
//! | 20–23 | the stream reports that are not in the log in full |
//! | 24–27 | when the recording stopped, µs since the boot |
//! | 28–31 | CRC-32 of bytes 0–27 and of the entries |
//! | 32– | the entries |
//!
//! **An entry**: 1 byte kind, 1 byte payload length, the time (4 bytes),
//! then the payload:
//!
//! | Kind | Name | Payload |
//! |---|---|---|
//! | 0 | event | an [`Event`] code, then its arguments |
//! | 1 | setup | the 8 bytes of an EP0 SETUP packet |
//! | 2 | out | the endpoint address, the packet's length, its bytes |
//! | 3 | in | the endpoint address, the packet's length, its bytes |
//! | 4 | in length | the endpoint address, the packet's length (no bytes) |
//!
//! **The host port** (2026-11-11, the capture proxy's stage 2). Bit 7 of
//! the kind ([`HOST_PORT`]) marks an entry of the pad's host port: there
//! the pad is the host, so `setup` and `out` are what the pad sent to
//! the device on that port, and `in` is what the device sent back. The
//! entries of both sides share the clock. A log with host port entries
//! has [`FLAG_PROXY`] when the pad ran the proxy. A reader that does not
//! know the bit shows these entries as kinds `0x80` to `0x84`.
//!
//! An `out` or `in` packet keeps its bytes up to the last byte that is
//! not zero: the zeros after it are not in the log, and the length says
//! how many there were. An EP0 IN data stage has its length only.
//!
//! **The stream reports.** Each identity sends an input report at each
//! poll, about 1000 a second: its *stream reports*. The device mode gives
//! the recorder its [`Stream`]s (an endpoint, and a report ID or every
//! report there). The log keeps the first [`STREAM_KEPT`] of them in full
//! after each bus reset, then only counts them: before the next entry, a
//! `skipped` event gives the count and the time of the first one. The
//! other IN packets (the Switch Pro's `0x21` and `0x81` replies) are
//! always in full.
//!
//! **The repeated OUT packets.** An OUT packet on an endpoint other than
//! EP0 that is the same as the last one on that endpoint (its length and
//! its bytes) is only counted: before the next entry, a `repeated` event
//! gives the endpoint, the count and the time of the first one. The first
//! packet of a run is in full. A bus reset starts again.
//!
//! **A full log** stops: an entry that does not fit is dropped and
//! counted, and so is each one after it. The start of the log is the
//! point (the order of the first requests).
//!
//! **The arm marker** ([`ARM_MARKER`], 2026-11-11): 16 bytes at the start
//! of the last flash page of the capture area. A pad that finds it at a
//! plug-in arms a capture for that boot; the arming erases the area and
//! the marker with it. The log never reaches that page.

use core::fmt;
use minicbor::{Decode, Encode};
use padii_config::crc::Crc32;

// --- the requests ------------------------------------------------------------

/// Reads the capture log on the pad's flash, in parts: the reply has at
/// most [`CHUNK_LEN`](crate::CHUNK_LEN) bytes from `offset`, and the
/// log's length.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct GetCapture {
    #[n(0)]
    pub offset: u32,
}

/// The reply to [`GetCapture`]: a part of the log. A host joins the
/// parts, then checks the whole log with [`Capture::parse`] (its CRC).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(map)]
pub struct CaptureData<'a> {
    /// The log's length with its header; 0: no log on the pad.
    #[n(0)]
    pub total: u32,
    #[n(1)]
    pub offset: u32,
    #[b(2)]
    #[cbor(with = "minicbor::bytes")]
    pub bytes: &'a [u8],
    /// The arm marker is on the flash (2026-11-11, [`ArmCapture`]): the
    /// next plug-in records a capture. Not there: false (an older pad).
    #[n(3)]
    #[cbor(default)]
    pub armed: bool,
    /// A capture of this boot is not on the flash yet (2026-11-11): it
    /// records, or its save runs. The entries in its log now. `None`: no
    /// capture in this boot, or it is saved (or an older pad).
    #[n(4)]
    pub recording: Option<u32>,
}

/// Erases the capture log on the pad's flash, and the arm marker. The
/// reply is a `Done`.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct ClearCapture {}

/// Arms a capture for the next plug-in (2026-11-11): the pad writes the
/// arm marker ([`ARM_MARKER`]) to the capture's flash area. The reply is
/// a `Done`. The last log stays, unless it reaches the marker's page.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct ArmCapture {}

// --- the log -----------------------------------------------------------------

/// The first 4 bytes of a log.
pub const MAGIC: [u8; 4] = *b"USBL";
/// The log format's version. A new format bumps it.
pub const VERSION: u8 = 1;
/// The header's length.
pub const HEADER_LEN: usize = 32;
/// The header's bytes before the CRC.
pub const HEAD_LEN: usize = 28;
/// An entry's head: the kind, the payload length, the time.
pub const ENTRY_HEAD: usize = 6;
/// The longest packet in a log: a full-speed interrupt or EP0 packet.
pub const MAX_PACKET: usize = 64;
/// The stream reports in full after each bus reset.
pub const STREAM_KEPT: u8 = 4;
/// The most [`Stream`]s that a recorder takes.
pub const MAX_STREAMS: usize = 2;
/// The OUT endpoints whose last packet the recorder keeps, to count the
/// repeated ones. An identity has at most two OUT endpoints besides EP0.
pub const OUT_SLOTS: usize = 4;

/// Header byte 6, bit 0: the firmware had the XSM3 responder (the `xsm3`
/// build). The log can hold the console's XSM3 challenges: keep it
/// private.
pub const FLAG_XSM3: u8 = 0x01;
/// Header byte 6, bit 1 (2026-11-11): the pad ran the capture proxy. It
/// passed the reports between its device side and the device on its
/// host port, and the log has the entries of both sides
/// ([`HOST_PORT`]). The log can hold Bluetooth addresses (the device's,
/// the console's): keep it private.
pub const FLAG_PROXY: u8 = 0x02;

/// The arm marker: at the start of the capture area's last flash page.
pub const ARM_MARKER: [u8; 16] = *b"USBA\x01\0\0\0arm-next";
/// The flash page of the arm marker, the last one of the area: the log
/// ends before it.
pub const MARKER_PAGE_LEN: usize = 256;

/// `page` starts with the arm marker.
pub fn is_arm_marker(page: &[u8]) -> bool {
    page.get(..ARM_MARKER.len()) == Some(&ARM_MARKER[..])
}

/// The stream reports of an identity: the IN packets on `ep` that start
/// with the report ID `id`, or every IN packet on `ep` (`id` `None`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Stream {
    pub ep: u8,
    pub id: Option<u8>,
}

impl Stream {
    /// `data` on `ep` is one of these stream reports. EP0 never is.
    pub fn matches(&self, ep: u8, data: &[u8]) -> bool {
        ep == self.ep && ep != EP0_IN && self.id.is_none_or(|id| data.first() == Some(&id))
    }
}

/// A [`Stream`] in the recorder: all zeros when not used (`ep` 0), so a
/// static recorder stays in `.bss`.
#[derive(Clone, Copy)]
struct StreamSlot {
    ep: u8,
    id: u8,
    every: bool,
}

impl StreamSlot {
    const NONE: Self = Self { ep: 0, id: 0, every: false };

    fn matches(&self, ep: u8, data: &[u8]) -> bool {
        self.ep != 0 && Stream { ep: self.ep, id: if self.every { None } else { Some(self.id) } }.matches(ep, data)
    }
}

/// The last OUT packet on one endpoint of one side, and the run of the
/// same packet after it. All zeros when free (`ep` 0: EP0 is never here).
#[derive(Clone, Copy)]
struct OutSlot {
    ep: u8,
    /// The host port's endpoint, not the device side's.
    host: bool,
    len: u8,
    data: [u8; MAX_PACKET],
    /// The packets the same as `data` since the last entry: the count,
    /// the first's time, the last's time.
    count: u32,
    first_us: u32,
    last_us: u32,
}

impl OutSlot {
    const FREE: Self = Self { ep: 0, host: false, len: 0, data: [0; MAX_PACKET], count: 0, first_us: 0, last_us: 0 };

    fn same(&self, data: &[u8]) -> bool {
        usize::from(self.len) == data.len() && self.data[..data.len()] == *data
    }

    fn is(&self, side: Side, ep: u8) -> bool {
        self.ep == ep && self.host == (side == Side::Host)
    }
}

/// Which USB link an entry is of (2026-11-11, the capture proxy's stage
/// 2).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    /// The pad's device side: the host is the console or the PC.
    Device,
    /// The pad's host port: the pad is the host of the device there. The
    /// entry's kind has bit 7 ([`HOST_PORT`]).
    Host,
}

impl Side {
    const fn index(self) -> usize {
        match self {
            Self::Device => 0,
            Self::Host => 1,
        }
    }

    /// The bit of the entry's kind.
    const fn bit(self) -> u8 {
        match self {
            Self::Device => 0,
            Self::Host => HOST_PORT,
        }
    }
}

/// Bit 7 of an entry's kind: the entry is of the host port ([`Side::Host`]).
pub const HOST_PORT: u8 = 0x80;

/// The endpoint address of EP0's OUT data stage and of a SETUP packet.
pub const EP0_OUT: u8 = 0x00;
/// The endpoint address of EP0's IN data stage.
pub const EP0_IN: u8 = 0x80;

const KIND_EVENT: u8 = 0;
const KIND_SETUP: u8 = 1;
const KIND_OUT: u8 = 2;
const KIND_IN: u8 = 3;
const KIND_IN_LEN: u8 = 4;

/// Why the recording stopped: an open code. A code is never used again.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stop {
    /// The log was full.
    Full,
    /// The time after the host's first `SET_CONFIGURATION` ran out.
    Time,
    /// The host did not configure the pad in the time after the boot.
    NoConfiguration,
}

impl Stop {
    pub const ALL: [Stop; 3] = [Self::Full, Self::Time, Self::NoConfiguration];

    pub const fn code(self) -> u8 {
        match self {
            Self::Full => 1,
            Self::Time => 2,
            Self::NoConfiguration => 3,
        }
    }

    /// `None`: a code that this host does not know.
    pub fn from_code(code: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.code() == code)
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::Time => "time",
            Self::NoConfiguration => "no-configuration",
        }
    }
}

/// A bus or EP0 event: an open code. A code is never used again.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Event {
    /// The device side came on the bus (the pull-up on).
    Attach,
    /// The device side left the bus.
    Detach,
    /// A bus reset. The stream count starts again.
    Reset,
    /// The host suspended the bus.
    Suspend,
    /// The bus resumed.
    Resume,
    /// The USB power came.
    PowerOn,
    /// The USB power went.
    PowerOff,
    /// The status stage of `SET_ADDRESS`: the new address.
    Address(u8),
    /// The host configured the pad (`SET_CONFIGURATION` with a value).
    Configured,
    /// The pad lost its configuration.
    Deconfigured,
    /// The pad accepted a control OUT transfer (its status stage).
    Ack,
    /// The pad stalled a control transfer: it refused the request.
    Stall,
    /// An EP0 data stage did not finish: the host stopped it (a new
    /// SETUP or a bus reset).
    Abort,
    /// Stream reports that are not in the log: `count`, the first at
    /// `first_us`, the last at the entry's time.
    Skipped { count: u32, first_us: u32 },
    /// OUT packets on `ep` that are not in the log: each the same as the
    /// last one in the log on `ep`. `count`, the first at `first_us`, the
    /// last at the entry's time.
    Repeated { ep: u8, count: u32, first_us: u32 },
}

impl Event {
    pub const fn code(self) -> u8 {
        match self {
            Self::Attach => 0,
            Self::Detach => 1,
            Self::Reset => 2,
            Self::Suspend => 3,
            Self::Resume => 4,
            Self::PowerOn => 5,
            Self::PowerOff => 6,
            Self::Address(_) => 7,
            Self::Configured => 8,
            Self::Deconfigured => 9,
            Self::Ack => 10,
            Self::Stall => 11,
            Self::Abort => 12,
            Self::Skipped { .. } => 13,
            Self::Repeated { .. } => 14,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Attach => "attach",
            Self::Detach => "detach",
            Self::Reset => "reset",
            Self::Suspend => "suspend",
            Self::Resume => "resume",
            Self::PowerOn => "power-on",
            Self::PowerOff => "power-off",
            Self::Address(_) => "address",
            Self::Configured => "configured",
            Self::Deconfigured => "deconfigured",
            Self::Ack => "ack",
            Self::Stall => "stall",
            Self::Abort => "abort",
            Self::Skipped { .. } => "skipped",
            Self::Repeated { .. } => "repeated",
        }
    }

    /// The payload: the code and the arguments. Returns the length.
    fn encode(self, out: &mut [u8; EVENT_LEN]) -> usize {
        out[0] = self.code();
        match self {
            Self::Address(a) => {
                out[1] = a;
                2
            }
            Self::Skipped { count, first_us } => {
                out[1..5].copy_from_slice(&count.to_le_bytes());
                out[5..9].copy_from_slice(&first_us.to_le_bytes());
                9
            }
            Self::Repeated { ep, count, first_us } => {
                out[1] = ep;
                out[2..6].copy_from_slice(&count.to_le_bytes());
                out[6..10].copy_from_slice(&first_us.to_le_bytes());
                10
            }
            Self::Attach
            | Self::Detach
            | Self::Reset
            | Self::Suspend
            | Self::Resume
            | Self::PowerOn
            | Self::PowerOff
            | Self::Configured
            | Self::Deconfigured
            | Self::Ack
            | Self::Stall
            | Self::Abort => 1,
        }
    }

    /// `None`: a code that this host does not know, or a short payload.
    fn decode(p: &[u8]) -> Option<Self> {
        let u32_at = |at: usize| Some(u32::from_le_bytes(p.get(at..at + 4)?.try_into().ok()?));
        Some(match *p.first()? {
            0 => Self::Attach,
            1 => Self::Detach,
            2 => Self::Reset,
            3 => Self::Suspend,
            4 => Self::Resume,
            5 => Self::PowerOn,
            6 => Self::PowerOff,
            7 => Self::Address(*p.get(1)?),
            8 => Self::Configured,
            9 => Self::Deconfigured,
            10 => Self::Ack,
            11 => Self::Stall,
            12 => Self::Abort,
            13 => Self::Skipped { count: u32_at(1)?, first_us: u32_at(5)? },
            14 => Self::Repeated { ep: *p.get(1)?, count: u32_at(2)?, first_us: u32_at(6)? },
            _ => return None,
        })
    }
}

/// The longest event payload: `repeated`.
const EVENT_LEN: usize = 10;

/// The bytes of `data` up to its last byte that is not zero.
fn trimmed(data: &[u8]) -> &[u8] {
    let end = data.iter().rposition(|&b| b != 0).map_or(0, |i| i + 1);
    &data[..end]
}

/// The log in RAM, `N` bytes with the header's room. A bounded copy for
/// each entry; nothing blocks.
///
/// Each side ([`Side`]) has its own stream reports, its own count of the
/// stream reports kept, its own stream run and its own OUT slots. The
/// methods without `side` in their name are the device side's.
pub struct Recorder<const N: usize> {
    buf: [u8; N],
    /// The entries' bytes (after the header's room). All the fields
    /// start at 0, so a static recorder is in `.bss`, not `.data`.
    len: usize,
    entries: u32,
    dropped: u32,
    skipped: u32,
    /// The stream reports kept in full since the last bus reset (the
    /// device side) or the last attach or bus reset (the host port).
    kept: [u8; 2],
    /// The stream reports not kept since the last entry: the count, the
    /// first's time, the last's time.
    run: [Option<(u32, u32, u32)>; 2],
    full: bool,
    stopped: bool,
    /// The stream reports of each side ([`Self::set_side_streams`]).
    streams: [[StreamSlot; MAX_STREAMS]; 2],
    /// The last OUT packet of each endpoint, and its run.
    outs: [OutSlot; OUT_SLOTS],
    /// The OUT packets counted, not in full.
    repeated: u32,
    /// Header byte 6 ([`FLAG_XSM3`], [`FLAG_PROXY`]).
    flags: u8,
}

impl<const N: usize> Default for Recorder<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> Recorder<N> {
    const ROOM: () = assert!(N >= HEADER_LEN);

    pub const fn new() -> Self {
        let () = Self::ROOM;
        Self {
            buf: [0; N],
            len: 0,
            entries: 0,
            dropped: 0,
            skipped: 0,
            kept: [0; 2],
            run: [None; 2],
            full: false,
            stopped: false,
            streams: [[StreamSlot::NONE; MAX_STREAMS]; 2],
            outs: [OutSlot::FREE; OUT_SLOTS],
            repeated: 0,
            flags: 0,
        }
    }

    /// The device side's stream reports: at most [`MAX_STREAMS`] (the
    /// rest do not count). None: every IN packet is in full.
    pub fn set_streams(&mut self, streams: &[Stream]) {
        self.set_side_streams(Side::Device, streams);
    }

    /// The stream reports of `side`, as [`Self::set_streams`]. On the
    /// host port they are IN packets of the device there (2026-11-11).
    pub fn set_side_streams(&mut self, side: Side, streams: &[Stream]) {
        let slots = &mut self.streams[side.index()];
        *slots = [StreamSlot::NONE; MAX_STREAMS];
        for (slot, s) in slots.iter_mut().zip(streams) {
            *slot = StreamSlot { ep: s.ep, id: s.id.unwrap_or(0), every: s.id.is_none() };
        }
    }

    /// Header byte 6: [`FLAG_XSM3`], [`FLAG_PROXY`].
    pub fn set_flags(&mut self, flags: u8) {
        self.flags = flags;
    }

    /// Empties the log. The buffer stays in place (no copy of it). The
    /// streams and the flags stay.
    pub fn clear(&mut self) {
        self.len = 0;
        self.entries = 0;
        self.dropped = 0;
        self.skipped = 0;
        self.kept = [0; 2];
        self.run = [None; 2];
        self.full = false;
        self.stopped = false;
        self.outs = [OutSlot::FREE; OUT_SLOTS];
        self.repeated = 0;
    }

    /// An entry did not fit: the log keeps only what came before it.
    pub fn is_full(&self) -> bool {
        self.full
    }

    pub fn entries(&self) -> u32 {
        self.entries
    }

    pub fn dropped(&self) -> u32 {
        self.dropped
    }

    /// The stream reports not in full.
    pub fn skipped(&self) -> u32 {
        self.skipped
    }

    /// The repeated OUT packets not in full.
    pub fn repeated(&self) -> u32 {
        self.repeated
    }

    /// The log's bytes: the header's room (or the header after
    /// [`seal`](Self::seal)) and the entries.
    pub fn bytes(&self) -> &[u8] {
        &self.buf[..HEADER_LEN + self.len]
    }

    /// Writes one entry, or counts it as dropped.
    fn put(&mut self, kind: u8, t_us: u32, parts: [&[u8]; 2]) {
        let len = parts[0].len() + parts[1].len();
        let end = HEADER_LEN + self.len + ENTRY_HEAD + len;
        if self.full || end > N {
            self.full = true;
            self.dropped = self.dropped.saturating_add(1);
            return;
        }
        // At most 2 + 64 bytes: the callers cut the packets.
        let Ok(len8) = u8::try_from(len) else {
            self.dropped = self.dropped.saturating_add(1);
            return;
        };
        let at = HEADER_LEN + self.len;
        self.buf[at] = kind;
        self.buf[at + 1] = len8;
        self.buf[at + 2..at + ENTRY_HEAD].copy_from_slice(&t_us.to_le_bytes());
        let mut p = at + ENTRY_HEAD;
        for part in parts {
            self.buf[p..p + part.len()].copy_from_slice(part);
            p += part.len();
        }
        self.len = end - HEADER_LEN;
        self.entries += 1;
    }

    fn put_event(&mut self, side: Side, t_us: u32, e: Event) {
        let mut p = [0u8; EVENT_LEN];
        let n = e.encode(&mut p);
        self.put(KIND_EVENT | side.bit(), t_us, [&p[..n], &[]]);
    }

    /// The `skipped` event of each side's stream reports since the last
    /// entry, then a `repeated` event for each endpoint with a run.
    fn flush_run(&mut self) {
        for side in [Side::Device, Side::Host] {
            if let Some((count, first_us, last_us)) = self.run[side.index()].take() {
                self.put_event(side, last_us, Event::Skipped { count, first_us });
            }
        }
        for i in 0..OUT_SLOTS {
            let o = &mut self.outs[i];
            if o.count > 0 {
                let side = if o.host { Side::Host } else { Side::Device };
                let (e, t) = (Event::Repeated { ep: o.ep, count: o.count, first_us: o.first_us }, o.last_us);
                o.count = 0;
                self.put_event(side, t, e);
            }
        }
    }

    /// A new entry: the runs first. `false`: no more entries.
    fn open(&mut self) -> bool {
        if self.stopped {
            return false;
        }
        self.flush_run();
        true
    }

    /// The runs of `side` start again: its stream count and its OUT slots.
    fn restart_side(&mut self, side: Side) {
        self.kept[side.index()] = 0;
        for o in self.outs.iter_mut().filter(|o| o.ep != 0 && o.host == (side == Side::Host)) {
            *o = OutSlot::FREE;
        }
    }

    /// An event of the device side. A bus reset starts its runs again.
    pub fn event(&mut self, t_us: u32, e: Event) {
        self.side_event(Side::Device, t_us, e);
    }

    /// An event of `side`. On the device side a bus reset, on the host
    /// port an attach or a bus reset, starts the side's runs again.
    pub fn side_event(&mut self, side: Side, t_us: u32, e: Event) {
        if !self.open() {
            return;
        }
        let restart = match side {
            Side::Device => e == Event::Reset,
            Side::Host => matches!(e, Event::Reset | Event::Attach),
        };
        if restart {
            self.restart_side(side);
        }
        self.put_event(side, t_us, e);
    }

    pub fn setup(&mut self, t_us: u32, packet: &[u8; 8]) {
        self.side_setup(Side::Device, t_us, packet);
    }

    /// A SETUP packet of `side`: on the host port, one that the pad sent.
    pub fn side_setup(&mut self, side: Side, t_us: u32, packet: &[u8; 8]) {
        if self.open() {
            self.put(KIND_SETUP | side.bit(), t_us, [packet, &[]]);
        }
    }

    /// A packet from the host on endpoint `ep` (EP0's data stage:
    /// [`EP0_OUT`]). At most [`MAX_PACKET`] bytes are kept. A packet on
    /// another endpoint that is the same as the last one there is only
    /// counted.
    pub fn out(&mut self, t_us: u32, ep: u8, data: &[u8]) {
        self.side_out(Side::Device, t_us, ep, data);
    }

    /// An OUT packet of `side`, as [`Self::out`]: on the host port, one
    /// that the pad sent to the device there.
    pub fn side_out(&mut self, side: Side, t_us: u32, ep: u8, data: &[u8]) {
        if self.stopped {
            return;
        }
        let data = &data[..data.len().min(MAX_PACKET)];
        if ep != EP0_OUT
            && let Some(o) = self.outs.iter_mut().find(|o| o.is(side, ep) && o.same(data))
        {
            if o.count == 0 {
                o.first_us = t_us;
            }
            o.count = o.count.saturating_add(1);
            o.last_us = t_us;
            self.repeated = self.repeated.saturating_add(1);
            return;
        }
        self.flush_run();
        if ep != EP0_OUT {
            // The endpoint's slot, or a free one. With none free the
            // packets of that endpoint are all in full.
            let at = self.outs.iter().position(|o| o.is(side, ep)).or_else(|| self.outs.iter().position(|o| o.ep == 0));
            if let Some(o) = at.map(|i| &mut self.outs[i]) {
                o.ep = ep;
                o.host = side == Side::Host;
                // At most MAX_PACKET (64): it fits.
                o.len = u8::try_from(data.len()).unwrap_or(u8::MAX);
                o.data[..data.len()].copy_from_slice(data);
            }
        }
        self.packet(KIND_OUT | side.bit(), t_us, ep, data);
    }

    /// A packet to the host on endpoint `ep`, as the pad armed it. A
    /// stream report ([`Self::set_streams`]) after the first
    /// [`STREAM_KEPT`] since the bus reset is only counted. At most
    /// [`MAX_PACKET`] bytes are kept.
    pub fn input(&mut self, t_us: u32, ep: u8, data: &[u8]) {
        self.side_input(Side::Device, t_us, ep, data);
    }

    /// An IN packet of `side`, as [`Self::input`]: on the host port, one
    /// that the pad took from the device there.
    pub fn side_input(&mut self, side: Side, t_us: u32, ep: u8, data: &[u8]) {
        if self.stopped {
            return;
        }
        let i = side.index();
        if self.streams[i].iter().any(|s| s.matches(ep, data)) {
            if self.kept[i] >= STREAM_KEPT {
                self.skipped = self.skipped.saturating_add(1);
                self.run[i] = Some(match self.run[i] {
                    Some((count, first, _)) => (count.saturating_add(1), first, t_us),
                    None => (1, t_us, t_us),
                });
                return;
            }
            self.kept[i] += 1;
        }
        self.flush_run();
        self.packet(KIND_IN | side.bit(), t_us, ep, data);
    }

    /// A packet to the host on endpoint `ep`, its length only (EP0's IN
    /// data stage).
    pub fn input_len(&mut self, t_us: u32, ep: u8, len: usize) {
        if self.open() {
            let len = u8::try_from(len.min(MAX_PACKET)).unwrap_or(u8::MAX);
            self.put(KIND_IN_LEN, t_us, [&[ep, len], &[]]);
        }
    }

    fn packet(&mut self, kind: u8, t_us: u32, ep: u8, data: &[u8]) {
        let data = &data[..data.len().min(MAX_PACKET)];
        // MAX_PACKET is 64: it fits.
        let len = u8::try_from(data.len()).unwrap_or(u8::MAX);
        self.put(kind, t_us, [&[ep, len], trimmed(data)]);
    }

    /// Stops the recording: the stream run goes into the log, and no
    /// entry comes after it.
    pub fn stop(&mut self) {
        if !self.stopped {
            self.flush_run();
            self.stopped = true;
        }
    }

    pub fn is_stopped(&self) -> bool {
        self.stopped
    }

    /// The header's bytes before the CRC.
    pub fn head(&self, stop: Stop, stop_us: u32) -> [u8; HEAD_LEN] {
        let mut h = [0u8; HEAD_LEN];
        h[0..4].copy_from_slice(&MAGIC);
        h[4] = VERSION;
        h[5] = stop.code();
        h[6] = self.flags;
        // At most N: the RAM of a pad.
        let len = u32::try_from(self.len).unwrap_or(u32::MAX);
        h[8..12].copy_from_slice(&len.to_le_bytes());
        h[12..16].copy_from_slice(&self.entries.to_le_bytes());
        h[16..20].copy_from_slice(&self.dropped.to_le_bytes());
        h[20..24].copy_from_slice(&self.skipped.to_le_bytes());
        h[24..28].copy_from_slice(&stop_us.to_le_bytes());
        h
    }

    /// Puts the header and its CRC (of `head` and the entries, as
    /// [`crc_start`] and the entries give it) in the header's room.
    pub fn seal(&mut self, head: &[u8; HEAD_LEN], crc: u32) {
        self.buf[..HEAD_LEN].copy_from_slice(head);
        self.buf[HEAD_LEN..HEADER_LEN].copy_from_slice(&crc.to_le_bytes());
    }

    /// Stops, and puts the header with its CRC: the log is
    /// [`bytes`](Self::bytes). The firmware does the same in steps.
    pub fn finish(&mut self, stop: Stop, stop_us: u32) -> &[u8] {
        self.stop();
        let head = self.head(stop, stop_us);
        let mut c = crc_start(&head);
        c.update(&self.buf[HEADER_LEN..HEADER_LEN + self.len]);
        self.seal(&head, c.finish());
        self.bytes()
    }
}

/// The log's CRC after the header's bytes: add the entries, then
/// `finish`.
pub fn crc_start(head: &[u8; HEAD_LEN]) -> Crc32 {
    let mut c = Crc32::new();
    c.update(head);
    c
}

/// Why a log does not read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CaptureError {
    /// Shorter than its header, or than the header's length says.
    TooShort,
    /// Not a log: no magic.
    Magic,
    /// A version that this host does not know.
    Version(u8),
    /// The CRC-32 does not match.
    Crc,
}

impl fmt::Display for CaptureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooShort => f.write_str("the capture is shorter than its header says"),
            Self::Magic => f.write_str("not a capture (no USBL magic)"),
            Self::Version(v) => write!(f, "a capture of version {v}, this host knows {VERSION}"),
            Self::Crc => f.write_str("the capture fails its CRC-32"),
        }
    }
}

/// A log, as read.
#[derive(Clone, Copy, Debug)]
pub struct Capture<'a> {
    /// Why the recording stopped; `None`: a code this host does not know.
    pub stop: Option<Stop>,
    pub stop_us: u32,
    pub entries: u32,
    pub dropped: u32,
    /// The stream reports not in full.
    pub skipped: u32,
    /// Header byte 6: [`FLAG_XSM3`].
    pub flags: u8,
    body: &'a [u8],
}

impl<'a> Capture<'a> {
    /// Reads and checks a log. Bytes after its entries do not count.
    pub fn parse(bytes: &'a [u8]) -> Result<Self, CaptureError> {
        let word = |at: usize| u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
        if bytes.len() < HEADER_LEN {
            return Err(CaptureError::TooShort);
        }
        if bytes[..4] != MAGIC {
            return Err(CaptureError::Magic);
        }
        if bytes[4] != VERSION {
            return Err(CaptureError::Version(bytes[4]));
        }
        let len = usize::try_from(word(8)).map_err(|_| CaptureError::TooShort)?;
        let body = bytes.get(HEADER_LEN..HEADER_LEN.saturating_add(len)).ok_or(CaptureError::TooShort)?;
        let mut head = [0u8; HEAD_LEN];
        head.copy_from_slice(&bytes[..HEAD_LEN]);
        let mut c = crc_start(&head);
        c.update(body);
        if c.finish() != word(HEAD_LEN) {
            return Err(CaptureError::Crc);
        }
        Ok(Self {
            stop: Stop::from_code(bytes[5]),
            stop_us: word(24),
            entries: word(12),
            dropped: word(16),
            skipped: word(20),
            flags: bytes[6],
            body,
        })
    }

    /// The log's length with its header.
    pub fn len(&self) -> usize {
        HEADER_LEN + self.body.len()
    }

    pub fn is_empty(&self) -> bool {
        self.body.is_empty()
    }

    pub fn iter(&self) -> Entries<'a> {
        Entries { rest: self.body }
    }

    /// A firmware with the XSM3 responder made the log ([`FLAG_XSM3`]).
    pub fn is_xsm3(&self) -> bool {
        self.flags & FLAG_XSM3 != 0
    }

    /// The pad ran the capture proxy ([`FLAG_PROXY`]).
    pub fn is_proxy(&self) -> bool {
        self.flags & FLAG_PROXY != 0
    }

    /// The repeated OUT packets not in full: the sum of the `repeated`
    /// events, up to a broken entry.
    pub fn repeated(&self) -> u32 {
        self.iter()
            .map_while(Result::ok)
            .filter_map(
                |e| if let EntryKind::Event(Event::Repeated { count, .. }) = e.kind { Some(count) } else { None },
            )
            .fold(0, u32::saturating_add)
    }
}

/// What an entry is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EntryKind<'a> {
    Event(Event),
    /// An event code that this host does not know.
    OtherEvent(u8),
    Setup([u8; 8]),
    /// A packet from the host: the endpoint, its length, its bytes up to
    /// the last byte that is not zero.
    Out {
        ep: u8,
        len: u8,
        data: &'a [u8],
    },
    /// A packet to the host, as `Out`.
    In {
        ep: u8,
        len: u8,
        data: &'a [u8],
    },
    /// A packet to the host, its length only.
    InLen {
        ep: u8,
        len: u8,
    },
    /// A kind that this host does not know.
    Other(u8),
}

/// One entry of a log.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Entry<'a> {
    pub t_us: u32,
    /// The device side, or the host port ([`HOST_PORT`] in the kind).
    pub side: Side,
    pub kind: EntryKind<'a>,
}

/// The entries of a log, in order. A broken entry ends them with an
/// error.
pub struct Entries<'a> {
    rest: &'a [u8],
}

impl<'a> Iterator for Entries<'a> {
    type Item = Result<Entry<'a>, CaptureError>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.rest.is_empty() {
            return None;
        }
        let Some((head, rest)) = self.rest.split_first_chunk::<ENTRY_HEAD>() else {
            self.rest = &[];
            return Some(Err(CaptureError::TooShort));
        };
        let Some((p, rest)) = rest.split_at_checked(usize::from(head[1])) else {
            self.rest = &[];
            return Some(Err(CaptureError::TooShort));
        };
        self.rest = rest;
        let t_us = u32::from_le_bytes([head[2], head[3], head[4], head[5]]);
        let packet = || -> Option<(u8, u8, &'a [u8])> { Some((*p.first()?, *p.get(1)?, &p[2..])) };
        let side = if head[0] & HOST_PORT != 0 { Side::Host } else { Side::Device };
        let kind_code = head[0] & !HOST_PORT;
        let kind = match kind_code {
            KIND_EVENT => match Event::decode(p) {
                Some(e) => EntryKind::Event(e),
                None => EntryKind::OtherEvent(p.first().copied().unwrap_or(u8::MAX)),
            },
            KIND_SETUP => match p.try_into() {
                Ok(s) => EntryKind::Setup(s),
                Err(_) => return Some(Err(CaptureError::TooShort)),
            },
            KIND_OUT | KIND_IN | KIND_IN_LEN => {
                let Some((ep, len, data)) = packet() else { return Some(Err(CaptureError::TooShort)) };
                match kind_code {
                    KIND_OUT => EntryKind::Out { ep, len, data },
                    KIND_IN => EntryKind::In { ep, len, data },
                    _ => EntryKind::InLen { ep, len },
                }
            }
            _ => EntryKind::Other(head[0]),
        };
        Some(Ok(Entry { t_us, side, kind }))
    }
}

/// The bytes in hex with no spaces, and `len - data.len()` zeros after
/// them.
/// The start of a line: the time, a space, and `h-` for the host port.
struct Mark(u32, Side);

impl fmt::Display for Mark {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.1 {
            Side::Device => write!(f, "{} ", self.0),
            Side::Host => write!(f, "{} h-", self.0),
        }
    }
}

fn hex(f: &mut fmt::Formatter<'_>, data: &[u8], len: u8) -> fmt::Result {
    for b in data {
        write!(f, "{b:02x}")?;
    }
    for _ in data.len()..usize::from(len) {
        f.write_str("00")?;
    }
    Ok(())
}

/// One line: `t_us dir ep len hex`. `dir` is `setup`, `out`, `in` or
/// `event`; on the host port `h-setup`, `h-out`, `h-in` or `h-event`
/// (2026-11-11). `ep` is the endpoint address in hex; the hex has no
/// spaces. A packet with its length only has `-` for its bytes. An
/// event has `-` for `ep` and `len`, and its name (and its arguments)
/// for the hex.
impl fmt::Display for Entry<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The time and the host port's mark: `t h-`.
        let t = Mark(self.t_us, self.side);
        match self.kind {
            EntryKind::Event(e) => {
                write!(f, "{t}event - - {}", e.name())?;
                match e {
                    Event::Address(a) => write!(f, " {a}"),
                    Event::Skipped { count, first_us } => write!(f, " count={count} first={first_us}"),
                    Event::Repeated { ep, count, first_us } => {
                        write!(f, " ep={ep:02x} count={count} first={first_us}")
                    }
                    Event::Attach
                    | Event::Detach
                    | Event::Reset
                    | Event::Suspend
                    | Event::Resume
                    | Event::PowerOn
                    | Event::PowerOff
                    | Event::Configured
                    | Event::Deconfigured
                    | Event::Ack
                    | Event::Stall
                    | Event::Abort => Ok(()),
                }
            }
            EntryKind::OtherEvent(code) => write!(f, "{t}event - - event-{code}"),
            EntryKind::Setup(s) => {
                write!(f, "{t}setup 00 8 ")?;
                hex(f, &s, 8)
            }
            EntryKind::Out { ep, len, data } => {
                write!(f, "{t}out {ep:02x} {len} ")?;
                hex(f, data, len)
            }
            EntryKind::In { ep, len, data } => {
                write!(f, "{t}in {ep:02x} {len} ")?;
                hex(f, data, len)
            }
            EntryKind::InLen { ep, len } => write!(f, "{t}in {ep:02x} {len} -"),
            EntryKind::Other(kind) => write!(f, "{t}kind-{kind} - - -"),
        }
    }
}

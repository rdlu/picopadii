//! The frame (design §8.2): an 8-byte header and one CBOR message.
//!
//! ```text
//! offset 0  token  u32 LE   the session token from Hello (0 in a direct read)
//! offset 4  seq    u16 LE   the request's number; the reply has the same
//! offset 6  flags  u16 LE   FLAG_*
//! offset 8  the message: CBOR [id, body] (empty in a Pending reply)
//! ```
//!
//! A frame is at most [`MAX_FRAME_LEN`] bytes on both transports: one
//! EP0 control transfer, or one transfer of the vendor interface's
//! interrupt endpoints, which [`Packets`] splits into 64-byte packets and
//! [`Reassembler`] joins.
//!
//! A reply's header has the request's token and seq ([`Header::answers`]);
//! a direct read's reply and an event push have token 0 and seq 0.
//!
//! **64-byte packets: the USB short packet ends a frame.** A frame goes
//! out as packets of [`PACKET_LEN`](crate::usb::PACKET_LEN) bytes; the
//! last one is shorter, and a frame whose length is a multiple of 64 ends
//! with a zero-length packet. This is how USB itself ends a transfer: a
//! host reads one frame with one transfer of [`MAX_FRAME_LEN`] bytes
//! (libusb, WinUSB, WebUSB `transferIn` all complete on the short
//! packet), and needs no reassembly code. It costs no bytes, unlike a
//! length prefix, and it resyncs by itself: a reader that starts in the
//! middle of a frame gets a tail that fails to decode, and the next
//! transfer starts at a frame. A length prefix would need a marker in each
//! packet to resync.

use core::fmt;

/// The header's length.
pub const HEADER_LEN: usize = 8;

/// A frame, header included, on EP0 (one control transfer) and on the
/// interrupt endpoints. A fixed buffer of this length holds any frame.
pub const MAX_FRAME_LEN: usize = 512;

/// The length of a host's read on the interrupt IN endpoint: longer than
/// any frame, so the short packet (a zero-length one after a 512-byte
/// frame) always ends it. A multiple of the packet length.
pub const HOST_READ_LEN: usize = MAX_FRAME_LEN + crate::usb::PACKET_LEN;

/// The longest message after the header.
pub const MAX_MESSAGE_LEN: usize = MAX_FRAME_LEN - HEADER_LEN;

/// The frame is from the pad and answers the request with the same seq.
pub const FLAG_REPLY: u16 = 1 << 0;
/// A reply with no message: the work for this seq is not done yet; ask
/// again (EP0 only; the vendor interface sends the reply when it is done).
pub const FLAG_PENDING: u16 = 1 << 1;
/// The frame is an event batch that the pad pushed on its own (the vendor
/// interface). Its seq and token are 0.
pub const FLAG_EVENT: u16 = 1 << 2;
/// The flags this version knows. A request with any other bit set is
/// refused (`106`), so a new flag can carry a meaning later.
pub const KNOWN_FLAGS: u16 = FLAG_REPLY | FLAG_PENDING | FLAG_EVENT;

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Header {
    pub token: u32,
    pub seq: u16,
    pub flags: u16,
}

impl Header {
    pub const fn request(token: u32, seq: u16) -> Self {
        Self { token, seq, flags: 0 }
    }

    pub const fn reply(token: u32, seq: u16) -> Self {
        Self { token, seq, flags: FLAG_REPLY }
    }

    pub const fn pending(token: u32, seq: u16) -> Self {
        Self { token, seq, flags: FLAG_REPLY | FLAG_PENDING }
    }

    pub const fn event() -> Self {
        Self { token: 0, seq: 0, flags: FLAG_REPLY | FLAG_EVENT }
    }

    pub const fn is_reply(&self) -> bool {
        self.flags & FLAG_REPLY != 0
    }

    pub const fn is_pending(&self) -> bool {
        self.flags & FLAG_PENDING != 0
    }

    pub const fn is_event(&self) -> bool {
        self.flags & FLAG_EVENT != 0
    }

    /// This frame from the pad (a reply or a Pending) answers `request`:
    /// the same token and seq. A host takes a collected frame only then
    /// (another client's reply with the same seq is not its own).
    pub const fn answers(&self, request: &Header) -> bool {
        self.is_reply() && !self.is_event() && self.token == request.token && self.seq == request.seq
    }

    pub const fn to_bytes(&self) -> [u8; HEADER_LEN] {
        let t = self.token.to_le_bytes();
        let s = self.seq.to_le_bytes();
        let f = self.flags.to_le_bytes();
        [t[0], t[1], t[2], t[3], s[0], s[1], f[0], f[1]]
    }

    pub const fn from_bytes(b: &[u8; HEADER_LEN]) -> Self {
        Self {
            token: u32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            seq: u16::from_le_bytes([b[4], b[5]]),
            flags: u16::from_le_bytes([b[6], b[7]]),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FrameError {
    /// Shorter than the header.
    Short,
    /// Longer than [`MAX_FRAME_LEN`].
    TooLarge,
    /// The output buffer is too short.
    BufferTooSmall,
}

impl fmt::Display for FrameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Short => "frame shorter than its header",
            Self::TooLarge => "frame too large",
            Self::BufferTooSmall => "buffer too small",
        })
    }
}

impl core::error::Error for FrameError {}

/// Splits a frame into its header and its message.
pub fn split(frame: &[u8]) -> Result<(Header, &[u8]), FrameError> {
    if frame.len() > MAX_FRAME_LEN {
        return Err(FrameError::TooLarge);
    }
    let (h, rest) = frame.split_first_chunk::<HEADER_LEN>().ok_or(FrameError::Short)?;
    Ok((Header::from_bytes(h), rest))
}

/// Writes `header` and `message` into `buf`; returns the frame's length.
pub fn join(header: Header, message: &[u8], buf: &mut [u8]) -> Result<usize, FrameError> {
    let n = HEADER_LEN + message.len();
    if n > MAX_FRAME_LEN {
        return Err(FrameError::TooLarge);
    }
    let out = buf.get_mut(..n).ok_or(FrameError::BufferTooSmall)?;
    out[..HEADER_LEN].copy_from_slice(&header.to_bytes());
    out[HEADER_LEN..].copy_from_slice(message);
    Ok(n)
}

/// The packets of one frame on an interrupt endpoint: 64 bytes each, the
/// last one shorter, and a zero-length packet after a frame whose length
/// is a multiple of 64 (an empty frame is one zero-length packet).
pub struct Packets<'a> {
    rest: &'a [u8],
    done: bool,
}

impl<'a> Packets<'a> {
    pub const fn new(frame: &'a [u8]) -> Self {
        Self { rest: frame, done: false }
    }
}

impl<'a> Iterator for Packets<'a> {
    type Item = &'a [u8];

    fn next(&mut self) -> Option<&'a [u8]> {
        if self.done {
            return None;
        }
        let n = self.rest.len().min(crate::usb::PACKET_LEN);
        let (p, rest) = self.rest.split_at(n);
        self.rest = rest;
        // A short packet (zero-length included) is the last one.
        self.done = n < crate::usb::PACKET_LEN;
        Some(p)
    }
}

/// What [`Reassembler::push`] found.
#[derive(PartialEq, Eq, Debug)]
pub enum Assembled<'a> {
    /// More packets to come.
    More,
    /// A whole frame.
    Frame(&'a [u8]),
    /// The frame was longer than [`MAX_FRAME_LEN`]: it is dropped, and the
    /// next frame starts after the short packet that ended it.
    Overflow,
}

/// Joins the 64-byte packets of an interrupt endpoint into frames. For
/// the pad's OUT endpoint, and for a host that reads packet by packet.
pub struct Reassembler {
    buf: [u8; MAX_FRAME_LEN],
    len: usize,
    overflow: bool,
}

impl Default for Reassembler {
    fn default() -> Self {
        Self::new()
    }
}

impl Reassembler {
    pub const fn new() -> Self {
        Self { buf: [0; MAX_FRAME_LEN], len: 0, overflow: false }
    }

    /// Drops a partial frame (after a bus reset or a new configuration).
    pub fn reset(&mut self) {
        self.len = 0;
        self.overflow = false;
    }

    /// Adds one packet as the USB stack received it.
    pub fn push(&mut self, packet: &[u8]) -> Assembled<'_> {
        let last = packet.len() < crate::usb::PACKET_LEN;
        if !self.overflow {
            match self.buf.get_mut(self.len..self.len + packet.len()) {
                Some(dst) => {
                    dst.copy_from_slice(packet);
                    self.len += packet.len();
                }
                None => self.overflow = true,
            }
        }
        if !last {
            return Assembled::More;
        }
        let n = self.len;
        let overflow = self.overflow;
        self.reset();
        if overflow { Assembled::Overflow } else { Assembled::Frame(&self.buf[..n]) }
    }
}

//! The channel on EP0 (design §8.2, §8.10): which request a setup packet
//! is, and the setup packet of each request.
//!
//! | `bmRequestType` | `bRequest` | `wIndex` | `wValue` | data |
//! |---|---|---|---|---|
//! | `0xC0` IN | `0x70` | `0x7001` Hello | host nonce | reply frame |
//! | `0xC0` IN | `0x70` | `0x7002` Status | 0 | reply frame |
//! | `0xC0` IN | `0x70` | `0x7003` ListProfiles | first slot | reply frame |
//! | `0xC0` IN | `0x70` | `0x7004` Events | `since` seq | reply frame |
//! | `0xC0` IN | `0x70` | `0x7005` InputState | 0 | reply frame |
//! | `0xC0` IN | `0x70` | `0x7014` ListLedPresets | first slot | reply frame |
//! | `0xC0` IN | `0x70` | `0x7015` ListChoices | kind, first entry << 8 | reply frame |
//! | `0x40` OUT | `0x70` | `0x7020` Submit | 0 | request frame |
//! | `0xC0` IN | `0x70` | `0x7021` Collect | seq | reply frame |
//!
//! A direct read (all but Submit and Collect) is answered at once from
//! RAM, with a header of token 0 and seq 0. `Hello` and `Status` need no
//! session; the others need a `Hello` first (`101 NoSession`). `wLength`
//! is [`MAX_FRAME_LEN`] or more; the pad sends at most that.
//!
//! Collect has the seq only: the reply's header has the request's token,
//! and the host takes it only when it [answers](crate::Header::answers)
//! its request (see [`session`](crate::session)).
//!
//! [`MAX_FRAME_LEN`]: crate::frame::MAX_FRAME_LEN

use crate::msg::{Events, Hello, InputState, ListChoices, ListLedPresets, ListProfiles, Status};
use crate::usb::{REQUEST, REQUEST_TYPE_IN, REQUEST_TYPE_OUT, WINDEX_TAG};

/// The low byte of `wIndex`. A direct read's op is its message ID.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ep0Op {
    Hello(Hello),
    Status,
    ListProfiles(ListProfiles),
    Events(Events),
    InputState,
    ListLedPresets(ListLedPresets),
    ListChoices(ListChoices),
    /// OUT: one request frame (§8.2, submit then collect).
    Submit,
    /// IN: the reply to `seq`, or a Pending frame.
    Collect {
        seq: u16,
    },
}

pub const OP_SUBMIT: u8 = 0x20;
pub const OP_COLLECT: u8 = 0x21;

/// A setup packet's fields, as the USB stack gives them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Setup {
    pub request_type: u8,
    pub request: u8,
    pub value: u16,
    pub index: u16,
    pub length: u16,
}

impl Setup {
    /// The 8 bytes on the wire.
    pub const fn to_bytes(&self) -> [u8; 8] {
        let v = self.value.to_le_bytes();
        let i = self.index.to_le_bytes();
        let l = self.length.to_le_bytes();
        [self.request_type, self.request, v[0], v[1], i[0], i[1], l[0], l[1]]
    }
}

impl Ep0Op {
    /// The channel request of a setup packet; `None` when it is not ours
    /// (then the pad stalls it, or hands it to the identity).
    pub const fn parse(setup: &Setup) -> Option<Self> {
        let [op, tag] = setup.index.to_le_bytes();
        if setup.request != REQUEST || tag != WINDEX_TAG {
            return None;
        }
        let v = setup.value;
        match setup.request_type {
            REQUEST_TYPE_IN => match op {
                1 => Some(Self::Hello(Hello { nonce: v })),
                2 => Some(Self::Status),
                3 => match v.to_le_bytes() {
                    [first, 0] => Some(Self::ListProfiles(ListProfiles { first })),
                    _ => None,
                },
                4 => Some(Self::Events(Events { since: v })),
                5 => Some(Self::InputState),
                20 => match v.to_le_bytes() {
                    [first, 0] => Some(Self::ListLedPresets(ListLedPresets { first })),
                    _ => None,
                },
                21 => {
                    let [kind, first] = v.to_le_bytes();
                    Some(Self::ListChoices(ListChoices { kind, first }))
                }
                OP_COLLECT => Some(Self::Collect { seq: v }),
                _ => None,
            },
            REQUEST_TYPE_OUT if op == OP_SUBMIT => Some(Self::Submit),
            _ => None,
        }
    }

    /// The setup packet of this request; `length` is `wLength` (the frame
    /// length for Submit).
    pub const fn setup(&self, length: u16) -> Setup {
        let (op, value) = match *self {
            Self::Hello(h) => (1, h.nonce),
            Self::Status => (2, 0),
            Self::ListProfiles(l) => (3, l.first as u16),
            Self::Events(e) => (4, e.since),
            Self::InputState => (5, 0),
            Self::ListLedPresets(l) => (20, l.first as u16),
            Self::ListChoices(l) => (21, u16::from_le_bytes([l.kind, l.first])),
            Self::Submit => (OP_SUBMIT, 0),
            Self::Collect { seq } => (OP_COLLECT, seq),
        };
        let request_type = if matches!(self, Self::Submit) { REQUEST_TYPE_OUT } else { REQUEST_TYPE_IN };
        Setup { request_type, request: REQUEST, value, index: (WINDEX_TAG as u16) << 8 | op as u16, length }
    }

    /// The request of a direct read, as the same message would come over
    /// the vendor interface.
    pub const fn direct(&self) -> Option<crate::Request<'static>> {
        use crate::Request as R;
        match *self {
            Self::Hello(h) => Some(R::Hello(h)),
            Self::Status => Some(R::Status(Status {})),
            Self::ListProfiles(l) => Some(R::ListProfiles(l)),
            Self::Events(e) => Some(R::Events(e)),
            Self::InputState => Some(R::InputState(InputState {})),
            Self::ListLedPresets(l) => Some(R::ListLedPresets(l)),
            Self::ListChoices(l) => Some(R::ListChoices(l)),
            Self::Submit | Self::Collect { .. } => None,
        }
    }
}

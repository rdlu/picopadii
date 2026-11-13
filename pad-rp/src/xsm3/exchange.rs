//! The XSM3 exchange on EP0 (console authentication §4.1, §4.4): the
//! state that core 0's EP0 handler and core 1's signer share.
//!
//! **Core 0 only copies.** The console's requests come to the security
//! interface (vendor, recipient interface, `wIndex` [`WINDEX`]). An OUT
//! request (0x82 init, 0x87 verify) copies the challenge, sets the state
//! to busy and gives core 1 the work ([`Exchange::control_out`]). An IN
//! request copies out what is there ([`Exchange::control_in`]): the
//! identification packet (0x81), the state (0x86), the last answer
//! (0x83), no data (0x84). Nothing on core 0 computes: an init is
//! milliseconds, and core 0 has the 1 ms input pass.
//!
//! **Core 1 computes** ([`Exchange::take`], then [`Exchange::finish`]):
//! the init or the verify step with the xsm3 crate, then the answer, and
//! the state is ready. A refused step keeps the state busy and leaves no
//! answer, so 0x83 stalls (the proposal of the xsm3 crate,
//! `docs/picopadii.md`; the console test decides).
//!
//! **A ticket for each challenge.** A new challenge or a bus reset takes
//! a new ticket, so a step that ends after them does not publish an old
//! answer. A bus reset also starts a new connection: core 1 makes a new
//! session ([`Work::connection`]).
//!
//! **No keys, no exchange.** Until [`Exchange::start`] (the firmware calls
//! it at boot in XInput when the pad has the key material), every
//! request stalls, as before the responder.
//!
//! `wValue` is not checked: the console's values are in §4.1, and the
//! lengths come from the answer and `wLength`.
//!
//! Pure: no hardware types. The host tests include this file.

/// `wIndex` of the console's requests: interface 3, the security
/// interface (class `0xFF`, subclass `0xFD`, protocol `0x13`).
pub const WINDEX: u16 = 0x0103;

/// The console's requests (`bRequest`).
pub mod request {
    /// IN: the identification packet.
    pub const IDENTIFICATION: u8 = 0x81;
    /// OUT: the init challenge.
    pub const INIT: u8 = 0x82;
    /// IN: the answer to the last challenge.
    pub const ANSWER: u8 = 0x83;
    /// IN, no data: "all good".
    pub const KEEP_ALIVE: u8 = 0x84;
    /// IN: the state, a `u16`.
    pub const STATE: u8 = 0x86;
    /// OUT: a verify challenge.
    pub const VERIFY: u8 = 0x87;
}

pub const IDENTIFICATION_LEN: usize = 29;
pub const INIT_LEN: usize = 34;
pub const INIT_ANSWER_LEN: usize = 46;
pub const VERIFY_LEN: usize = 22;
pub const VERIFY_ANSWER_LEN: usize = 22;

/// The state (0x86): no answer is there (a step runs, a step was
/// refused, or no challenge came yet).
pub const BUSY: u16 = 1;
/// The state (0x86): the answer to the last challenge is there. It stays
/// until the next challenge or a bus reset. GP2040-CE, known to work on a
/// 360, answers 1 at connect and 2 only with an answer ready (xsm3
/// session, 2026-11-04, `XInputDriver.cpp`); the pad does the same.
pub const READY: u16 = 2;

/// A challenge for core 1.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    Init([u8; INIT_LEN]),
    Verify([u8; VERIFY_LEN]),
}

/// A step's answer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Answer {
    Init([u8; INIT_ANSWER_LEN]),
    Verify([u8; VERIFY_ANSWER_LEN]),
}

impl Answer {
    fn bytes(&self) -> &[u8] {
        match self {
            Self::Init(a) => a,
            Self::Verify(a) => a,
        }
    }
}

/// The work core 1 takes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Work {
    pub step: Step,
    /// Gives the answer back ([`Exchange::finish`]).
    pub ticket: u32,
    /// Goes up at each bus reset: a new value needs a new session.
    pub connection: u32,
}

/// What the signer did since the boot.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Counts {
    pub answered: u32,
    pub refused: u32,
    /// The code of the last refusal (padii-proto's `XSM3_REFUSALS`, from 1).
    pub last_refusal: Option<u8>,
    /// The longest step's compute, in µs.
    pub longest_us: Option<u32>,
}

/// The shared state. The firmware keeps it in a critical-section mutex;
/// each side holds the lock for a copy only.
pub struct Exchange {
    /// The identification packet; `None`: no keys or another mode, every
    /// request stalls.
    identification: Option<[u8; IDENTIFICATION_LEN]>,
    /// A challenge came and has no answer yet.
    busy: bool,
    /// The challenge that waits for core 1.
    work: Option<Step>,
    ticket: u32,
    connection: u32,
    answer: Option<Answer>,
    counts: Counts,
}

/// What [`Exchange::control_out`] did.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Out {
    /// Taken: wake core 1.
    Work,
    /// Stall.
    Refused,
}

impl Exchange {
    pub const fn new() -> Self {
        Self {
            identification: None,
            busy: false,
            work: None,
            ticket: 0,
            connection: 0,
            answer: None,
            counts: Counts { answered: 0, refused: 0, last_refusal: None, longest_us: None },
        }
    }

    /// The exchange runs: the pad has the key material, and this is the
    /// identification packet (the xsm3 crate's, with the pad's serial).
    pub fn start(&mut self, identification: [u8; IDENTIFICATION_LEN]) {
        self.identification = Some(identification);
    }

    /// The signer runs.
    pub const fn running(&self) -> bool {
        self.identification.is_some()
    }

    pub const fn counts(&self) -> Counts {
        self.counts
    }

    /// Core 0: an IN request to the security interface. The bytes of the
    /// data stage, at most `buf`'s length (the caller gives `wLength`
    /// bytes); `None`: stall.
    pub fn control_in(&self, request: u8, buf: &mut [u8]) -> Option<usize> {
        let id = self.identification.as_ref()?;
        let data: &[u8] = match request {
            request::IDENTIFICATION => id,
            request::STATE => &(if self.answer.is_some() { READY } else { BUSY }).to_le_bytes(),
            request::ANSWER => self.answer.as_ref()?.bytes(),
            request::KEEP_ALIVE => &[],
            _ => return None,
        };
        let n = data.len().min(buf.len());
        buf[..n].copy_from_slice(&data[..n]);
        Some(n)
    }

    /// Core 0: an OUT request to the security interface with its data. A
    /// challenge of the right length replaces any challenge or answer
    /// before it.
    pub fn control_out(&mut self, request: u8, data: &[u8]) -> Out {
        if self.identification.is_none() {
            return Out::Refused;
        }
        let step = match request {
            request::INIT => data.try_into().ok().map(Step::Init),
            request::VERIFY => data.try_into().ok().map(Step::Verify),
            _ => None,
        };
        let Some(step) = step else { return Out::Refused };
        self.ticket = self.ticket.wrapping_add(1);
        self.work = Some(step);
        self.answer = None;
        self.busy = true;
        Out::Work
    }

    /// Core 0: a bus reset ends the connection. A step in work publishes
    /// nothing; the next challenge gets a new session.
    pub fn reset(&mut self) {
        self.ticket = self.ticket.wrapping_add(1);
        self.connection = self.connection.wrapping_add(1);
        self.work = None;
        self.answer = None;
        self.busy = false;
    }

    /// Core 1: the challenge that waits, once.
    pub fn take(&mut self) -> Option<Work> {
        let step = self.work.take()?;
        Some(Work { step, ticket: self.ticket, connection: self.connection })
    }

    /// Core 1: the result of `ticket`'s step. `Err` is the refusal's code;
    /// the state stays busy and 0x83 stalls. `took_us`: the compute time.
    /// A step of an old ticket counts, and publishes nothing.
    pub fn finish(&mut self, ticket: u32, result: Result<Answer, u8>, took_us: u32) {
        self.counts.longest_us = Some(self.counts.longest_us.map_or(took_us, |l| l.max(took_us)));
        match result {
            Ok(answer) => {
                self.counts.answered = self.counts.answered.wrapping_add(1);
                if ticket == self.ticket {
                    self.answer = Some(answer);
                    self.busy = false;
                }
            }
            Err(code) => {
                self.counts.refused = self.counts.refused.wrapping_add(1);
                self.counts.last_refusal = Some(code);
            }
        }
    }
}

impl Default for Exchange {
    fn default() -> Self {
        Self::new()
    }
}

/// The 12 serial letters of the identification packet (`A` to `Z`) from
/// the flash's unique ID: its 64 bits as a number, in base 26, the
/// lowest digit first. One pad always gets the same serial; two pads
/// almost never get the same one. Not the USB serial string (`PADP`).
pub fn serial_of(uid: [u8; 8]) -> [u8; 12] {
    let mut n = u64::from_le_bytes(uid);
    core::array::from_fn(|_| {
        // `n % 26` is below 26: a letter.
        let letter = b'A' + (n % 26) as u8;
        n /= 26;
        letter
    })
}

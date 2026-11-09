//! picopadii patch (2026-11-09, the warm attach diagnostics): what made a
//! control transfer fail. Pure: the host tests include this file.

/// The device's last answer in the stage that failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// No packet came back in the receive window.
    NoAnswer,
    /// A NAK: the device was busy until the transfer's time limit.
    Nak,
    /// A STALL: the device refused the request.
    Stall,
    /// A packet whose PID is not the expected one (the PID byte).
    BadPid(u8),
    /// A DATA packet with a bad CRC16.
    BadCrc,
    /// A DATA packet of the wrong data toggle.
    Toggle,
    /// More data than the buffer, or a packet over the bus limit.
    Overflow,
}

/// The stage of a control transfer (USB 2.0 §8.5.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Setup,
    Data,
    Status,
}

/// A failed control transfer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ControlFault {
    /// The device address of the transfer.
    pub addr: u8,
    /// `bRequest` of the SETUP packet.
    pub request: u8,
    /// The high byte of `wValue`: the descriptor type of a
    /// `GET_DESCRIPTOR`.
    pub value_hi: u8,
    /// The stage that failed.
    pub step: Step,
    /// The device's last answer there.
    pub answer: Answer,
    /// The SETUP packets sent (a stage with no answer sends the SETUP
    /// again until the time limit).
    pub setups: u16,
    /// The transfer's time, in ms, until it failed.
    pub ms: u16,
}

impl ControlFault {
    /// A fault of the transfer with the SETUP packet `setup`.
    pub const fn of(addr: u8, setup: &[u8; 8], step: Step, answer: Answer, setups: u16, ms: u16) -> Self {
        Self { addr, request: setup[1], value_hi: setup[3], step, answer, setups, ms }
    }
}

//! The session end before the relay's restart (2026-11-09; design
//! §10.3.3, "The session end"): what the host task sends to the device
//! on the host port, its time limits, and the note that the next boot
//! reads.
//!
//! **Why.** After a restart in the middle of a Switch session, the 8BitDo
//! Pro 3 receiver takes each SETUP at address 0 and NAKs each data stage
//! for about 8 s, until it detaches by itself (the relay improvements
//! round, G2 and G5). With no session it answers at once (G1). So the
//! host task ends the session before the restart: the USB command that
//! ends the USB-only mode, then a port reset, then one read of the device
//! descriptor that shows whether the device serves again.
//!
//! **The note.** The steps of the end go into the hand-off region
//! (`restart.rs`), after the hand-off record. The reset keeps that RAM;
//! the next boot reads the note once and puts its steps first in the
//! attach trace (`padctl host`). A power cut leaves any bytes: the CRC
//! tells.
//!
//! Pure: no hardware types. The host tests include this file.

use pad_config::crc::Crc32;
use pad_proto::List;
use pad_proto::host::{HostFailure, HostSendResult};
use pad_proto::host_trace::{HostAnswer, HostStep};

/// The USB commands that can end the session (dekuNukem,
/// `USB-HID-Notes.md`: the `80 xx` commands of the Switch host).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EndCommand {
    /// `80 05`: "Allows the Joy-Con or Pro Controller to time out and talk
    /// Bluetooth again": the end of the USB-only mode that the handshake's
    /// `80 04` started.
    AllowTimeout,
    /// `80 06`: "Possibly resets?" (the notes; it sends a UART command to
    /// the radio chip). The fallback: it can break the controller's radio
    /// link.
    #[allow(dead_code, reason = "the fallback: END_COMMAND picks it for a round")]
    Reset,
}

impl EndCommand {
    /// The command's two bytes.
    pub const fn bytes(self) -> [u8; 2] {
        match self {
            Self::AllowTimeout => [0x80, 0x05],
            Self::Reset => [0x80, 0x06],
        }
    }

    /// The two bytes as one number, for the trace (`8005`).
    pub const fn code(self) -> u16 {
        u16::from_be_bytes(self.bytes())
    }
}

/// The command of this build (2026-11-09: `80 05`). A compile-time
/// choice, for the rounds: no config field and no padctl knob.
pub const END_COMMAND: EndCommand = EndCommand::AllowTimeout;

/// After the command, the polls look for its reply this long.
pub const END_REPLY_MS: u64 = 100;
/// The read of the device descriptor after the port reset waits this
/// long for each stage: a NAK until then is "not idle".
pub const END_PROBE_MS: u64 = 300;

/// Why the device did not take the command, for the trace: the failure,
/// the last answer, a bad PID. `None`: it took it.
pub type Refusal = (HostFailure, Option<HostAnswer>, Option<u8>);

/// The send's result as a [`Refusal`] (`bad_pid` from the send's counts).
pub fn refusal(result: HostSendResult, bad_pid: Option<u8>) -> Option<Refusal> {
    match result {
        HostSendResult::Sent => None,
        HostSendResult::NakTimeout => Some((HostFailure::Timeout, Some(HostAnswer::Nak), None)),
        HostSendResult::NoAnswer => Some((HostFailure::Timeout, Some(HostAnswer::NoAnswer), None)),
        HostSendResult::BadHandshake => Some((HostFailure::BadPacket, Some(HostAnswer::BadPid), bad_pid)),
        HostSendResult::Stall => Some((HostFailure::Stall, Some(HostAnswer::Stall), None)),
        HostSendResult::TooLarge => Some((HostFailure::TooLarge, None, None)),
        HostSendResult::NoDevice | HostSendResult::NoOutEndpoint => Some((HostFailure::NoPipe, None, None)),
        HostSendResult::Busy | HostSendResult::Failed => Some((HostFailure::Other, None, None)),
    }
}

/// A reply to an `80 xx` command: `81 xx`. Its first two bytes, as the
/// trace keeps them.
pub fn reply_code(report: &[u8]) -> Option<u16> {
    match report {
        [0x81, b, ..] => Some(u16::from_be_bytes([0x81, *b])),
        _ => None,
    }
}

/// The `idProduct` of a device descriptor (bytes 10 and 11), when the
/// read got that far.
pub fn product_id(descriptor: &[u8]) -> Option<u16> {
    match descriptor {
        [0x12, 0x01, _, _, _, _, _, _, _, _, lo, hi, ..] => Some(u16::from_le_bytes([*lo, *hi])),
        _ => None,
    }
}

/// The most steps of an end: the command, its reply, the reset's read.
pub const MAX_END_STEPS: usize = 3;
/// The steps of one end.
pub type EndSteps = List<HostStep, MAX_END_STEPS>;

pub const NOTE_MAGIC: u32 = u32::from_le_bytes(*b"PCSE");
const HEADER: usize = 10;
/// The note's room in the hand-off region: three steps of the largest
/// size (23 bytes each) and the header fit.
pub const NOTE_LEN: usize = 96;

/// Writes the note of `steps` into `out`.
pub fn write_note(steps: &EndSteps, out: &mut [u8; NOTE_LEN]) {
    out.fill(0);
    let mut cur = minicbor::encode::write::Cursor::new(&mut out[HEADER..]);
    // Three steps always fit (a host test); else the note stays empty.
    if minicbor::encode(steps, &mut cur).is_err() {
        return;
    }
    let n = cur.position();
    let crc = crc(&out[HEADER..HEADER + n]);
    out[0..4].copy_from_slice(&NOTE_MAGIC.to_le_bytes());
    // At most NOTE_LEN: fits a u16.
    out[4..6].copy_from_slice(&(n as u16).to_le_bytes());
    out[6..10].copy_from_slice(&crc.to_le_bytes());
}

/// The steps of a note that checks (magic, length, CRC), else `None`.
pub fn read_note(rec: &[u8; NOTE_LEN]) -> Option<EndSteps> {
    if u32::from_le_bytes([rec[0], rec[1], rec[2], rec[3]]) != NOTE_MAGIC {
        return None;
    }
    let n = usize::from(u16::from_le_bytes([rec[4], rec[5]]));
    let body = rec.get(HEADER..HEADER + n)?;
    if u32::from_le_bytes([rec[6], rec[7], rec[8], rec[9]]) != crc(body) {
        return None;
    }
    minicbor::decode(body).ok()
}

fn crc(bytes: &[u8]) -> u32 {
    let mut c = Crc32::new();
    c.update(bytes);
    c.finish()
}

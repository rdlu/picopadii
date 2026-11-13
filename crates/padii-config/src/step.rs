//! A step (design §7.1.1, decision 2026-11-10): the inputs that the pad
//! presses for a time, then a time with no input. A macro is a list of
//! steps ([`crate::macros`]); the combo trainer (M10) reads the same
//! steps, with the hold time as a time window.
//!
//! **The inputs** are the pad's logical outputs, in the input numbers of
//! the game screen ([`crate::images`]): bit *n* of `buttons` is input
//! *n*, the [`Button`] code *n*; bit *d* of `dpad` is input 32 + *d*,
//! the [`Direction`] code *d*. These are also the bits of the channel's
//! `InputState` reply. No input is a pause.
//!
//! **CBOR**: an array, not a map, so that a long macro fits its section:
//! `[buttons, dpad, hold]`, or `[buttons, dpad, hold, wait]` when the
//! wait is not 0. A reader skips the items after the fourth: a later
//! item goes at the end. A step with fewer than three items does not
//! decode.

use crate::codes::{Button, Direction};
use minicbor::decode::{self, Decoder};
use minicbor::encode::{self, Encoder, Write};
use padii_core::{Buttons, Dpad};

/// The buttons that this build knows: one bit for each [`Button`] code.
pub const KNOWN_BUTTONS: u32 = {
    let mut m = 0u32;
    let mut i = 0;
    while i < Button::ALL.len() {
        m |= 1 << Button::ALL[i] as u32;
        i += 1;
    }
    m
};

/// The directions that this build knows: one bit for each [`Direction`]
/// code.
pub const KNOWN_DPAD: u8 = {
    let mut m = 0u8;
    let mut i = 0;
    while i < Direction::ALL.len() {
        m |= 1 << Direction::ALL[i] as u8;
        i += 1;
    }
    m
};

/// The first input number of the D-pad directions (the game screen's).
const INPUT_DPAD: u8 = crate::images::INPUT_DPAD;

/// One step: `buttons` and `dpad` held for `hold_ms`, then nothing for
/// `wait_ms`.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Step {
    /// Bit *n*: the [`Button`] code *n* (input number *n*).
    pub buttons: Buttons,
    /// Bit *d*: the [`Direction`] code *d* (input number 32 + *d*).
    pub dpad: Dpad,
    /// How long the inputs stay pressed, in ms: 1 to 65535. A pause holds
    /// no input for this time.
    pub hold_ms: u16,
    /// The time with no input after the hold, in ms. 0: the next step
    /// starts at once.
    pub wait_ms: u16,
}

/// Why a step is not valid (the check of a write).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StepError {
    /// A button bit that this build does not know (an input number
    /// 17–31).
    UnknownButton,
    /// A direction bit that this build does not know (bits 4–7).
    UnknownDirection,
    /// A hold of 0 ms: the step would press nothing.
    ZeroHold,
}

impl Step {
    /// A pause of `ms`: no input.
    pub const fn pause(ms: u16) -> Self {
        Self { buttons: Buttons(0), dpad: Dpad(0), hold_ms: ms, wait_ms: 0 }
    }

    /// The step with input number `input` pressed too; `None` for a
    /// number that is no button or direction of this build.
    pub const fn with_input(self, input: u8) -> Option<Self> {
        if input < INPUT_DPAD {
            if KNOWN_BUTTONS & (1 << input) == 0 {
                return None;
            }
            Some(Self { buttons: Buttons(self.buttons.0 | 1 << input), ..self })
        } else if input - INPUT_DPAD < 8 {
            let bit = 1u8 << (input - INPUT_DPAD);
            if KNOWN_DPAD & bit == 0 {
                return None;
            }
            Some(Self { dpad: Dpad(self.dpad.0 | bit), ..self })
        } else {
            None
        }
    }

    /// The input numbers that the step presses, in ascending order.
    pub fn inputs(&self) -> impl Iterator<Item = u8> + '_ {
        let buttons = (0..INPUT_DPAD).filter(|n| self.buttons.0 & (1 << n) != 0);
        let dpad = (0..8u8).filter(|d| self.dpad.0 & (1 << d) != 0).map(|d| INPUT_DPAD + d);
        buttons.chain(dpad)
    }

    /// A pause: the step presses no input.
    pub const fn is_pause(&self) -> bool {
        self.buttons.0 == 0 && self.dpad.0 == 0
    }

    /// The step from the start of its hold to the start of the next step,
    /// in ms.
    pub const fn total_ms(&self) -> u32 {
        self.hold_ms as u32 + self.wait_ms as u32
    }

    /// The check of a write: every input is known to this build and the
    /// hold is not 0. A stored step is not checked: the player ignores an
    /// unknown bit.
    pub const fn check(&self) -> Result<(), StepError> {
        if self.buttons.0 & !KNOWN_BUTTONS != 0 {
            Err(StepError::UnknownButton)
        } else if self.dpad.0 & !KNOWN_DPAD != 0 {
            Err(StepError::UnknownDirection)
        } else if self.hold_ms == 0 {
            Err(StepError::ZeroHold)
        } else {
            Ok(())
        }
    }

    /// Writes the step's array.
    pub fn encode<W: Write>(&self, e: &mut Encoder<W>) -> Result<(), encode::Error<W::Error>> {
        let wait = self.wait_ms != 0;
        e.array(if wait { 4 } else { 3 })?;
        e.u32(self.buttons.0)?.u8(self.dpad.0)?.u16(self.hold_ms)?;
        if wait {
            e.u16(self.wait_ms)?;
        }
        Ok(())
    }

    /// Reads one step's array.
    pub fn decode(d: &mut Decoder<'_>) -> Result<Self, decode::Error> {
        let n = d.array()?.ok_or_else(|| decode::Error::message("a step of indefinite length"))?;
        if n < 3 {
            return Err(decode::Error::message("a step has fewer than 3 items"));
        }
        let mut s = Self { buttons: Buttons(d.u32()?), dpad: Dpad(d.u8()?), hold_ms: d.u16()?, wait_ms: 0 };
        if n > 3 {
            s.wait_ms = d.u16()?;
        }
        for _ in 4..n {
            d.skip()?;
        }
        Ok(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use minicbor::encode::write::Cursor;

    fn bytes(s: &Step) -> std::vec::Vec<u8> {
        let mut buf = [0u8; 32];
        let mut e = Encoder::new(Cursor::new(&mut buf[..]));
        s.encode(&mut e).unwrap();
        let n = e.into_writer().position();
        buf[..n].to_vec()
    }

    #[test]
    fn the_known_inputs() {
        assert_eq!(KNOWN_BUTTONS, 0x1_FFFF);
        assert_eq!(KNOWN_DPAD, 0x0F);
    }

    #[test]
    fn inputs_by_number() {
        // Down + Right + West (input numbers 33, 35, 2).
        let s = Step::pause(17).with_input(33).and_then(|s| s.with_input(35)).and_then(|s| s.with_input(2)).unwrap();
        assert_eq!(s.buttons, Buttons(0b100));
        assert_eq!(s.dpad, Dpad(0b1010));
        assert_eq!(s.inputs().collect::<std::vec::Vec<_>>(), [2, 33, 35]);
        assert!(!s.is_pause());
        assert!(Step::pause(5).is_pause());
        // Kept numbers and numbers past the D-pad are no input.
        assert_eq!(Step::pause(1).with_input(17), None);
        assert_eq!(Step::pause(1).with_input(31), None);
        assert_eq!(Step::pause(1).with_input(36), None);
        assert_eq!(Step::pause(1).with_input(255), None);
    }

    /// The bytes, by hand from RFC 8949: an array head `0x83` / `0x84`,
    /// then the unsigned integers in their shortest form.
    #[test]
    fn the_encoding() {
        let s = Step { buttons: Buttons(0b100), dpad: Dpad(0b1010), hold_ms: 17, wait_ms: 0 };
        assert_eq!(bytes(&s), [0x83, 0x04, 0x0A, 0x11]);
        let s = Step { buttons: Buttons(1 << 16), dpad: Dpad(0), hold_ms: 1000, wait_ms: 33 };
        assert_eq!(bytes(&s), [0x84, 0x1A, 0x00, 0x01, 0x00, 0x00, 0x00, 0x19, 0x03, 0xE8, 0x18, 0x21]);
        for s in [s, Step::pause(65535)] {
            assert_eq!(Step::decode(&mut Decoder::new(&bytes(&s))).unwrap(), s);
        }
    }

    #[test]
    fn later_items_are_skipped_and_short_steps_refused() {
        // [1, 0, 5, 0, "x"]
        let five = [0x85, 0x01, 0x00, 0x05, 0x00, 0x61, b'x'];
        let mut d = Decoder::new(&five);
        assert_eq!(Step::decode(&mut d).unwrap(), Step { buttons: Buttons(1), hold_ms: 5, ..Step::default() });
        assert_eq!(d.position(), five.len());
        // [1, 0]
        assert!(Step::decode(&mut Decoder::new(&[0x82, 0x01, 0x00])).is_err());
        // A hold over u16.
        assert!(Step::decode(&mut Decoder::new(&[0x83, 0x00, 0x00, 0x1A, 0x00, 0x01, 0x00, 0x00])).is_err());
    }

    #[test]
    fn the_check() {
        let ok = Step { buttons: Buttons(KNOWN_BUTTONS), dpad: Dpad(KNOWN_DPAD), hold_ms: 1, wait_ms: 0 };
        assert_eq!(ok.check(), Ok(()));
        assert_eq!(Step { buttons: Buttons(1 << 17), ..ok }.check(), Err(StepError::UnknownButton));
        assert_eq!(Step { dpad: Dpad(1 << 4), ..ok }.check(), Err(StepError::UnknownDirection));
        assert_eq!(Step { hold_ms: 0, ..ok }.check(), Err(StepError::ZeroHold));
        assert_eq!(Step { wait_ms: 9, ..ok }.total_ms(), 10);
    }
}

//! The analog sticks (padii-core `analog`) through the identities: from
//! raw 12-bit ADC values to the stick bytes of each report.
//!
//! The expected bytes come from the specs, written here by hand:
//!
//! - XInput: `XINPUT_GAMEPAD` (Microsoft's XInput reference): each thumb
//!   axis is an `i16` from −32768 to 32767, 0 at the centre, positive to
//!   the right and up. Report bytes 6–13: LX, LY, RX, RY, little endian.
//!   The encoder turns Y over: full down is −32767 (the frame's 0xFFFF
//!   is one count short of the 0x10000 that −32768 needs).
//! - The HID gamepad: its report descriptor gives each stick axis a
//!   logical range of 0 to 255 (`hid_gamepad.rs`); HID Y grows
//!   downwards (HID Usage Tables §4.2). The centre is 0x80. Bytes 3–6.
//! - The Switch Pro: the factory calibration in its SPI image declares
//!   the centre 0x800 and 0x600 to each end (M4 plan, "the SPI image"),
//!   so the ends are 0x200 and 0xE00; Y grows upwards (the RE notes).
//!   The 12-bit packing of the RE notes: `x = b0 | (b1 & 0xF) << 8`,
//!   `y = b1 >> 4 | b2 << 4`.
//!
//! The stick here is the C-AS's and the X Series Analog's: both axes
//! inverted in the board file (the ADC value goes down as the stick
//! moves right or down).

use padii_core::analog::{ADC_MAX, ADC_MID, AnalogStick, Tuning, combine};
use padii_core::{DpadMode, Frame};
use padii_identity::{hid_gamepad, switch_pro, xinput};

/// The left stick at the ADC values `raw`, in a frame of the digital
/// D-pad mode.
fn frame(raw: (u16, u16)) -> Frame {
    let mut stick = AnalogStick::with_centre(true, true, Tuning::DEFAULT, (ADC_MID, ADC_MID));
    let mut f = Frame::default();
    combine(&mut f, DpadMode::Digital, Some(stick.update(raw)), None, false);
    f
}

fn xinput_left(raw: (u16, u16)) -> (i16, i16) {
    let r = xinput::encode(&frame(raw));
    (i16::from_le_bytes([r[6], r[7]]), i16::from_le_bytes([r[8], r[9]]))
}

fn hid_left(raw: (u16, u16)) -> (u8, u8) {
    let r = hid_gamepad::encode(&frame(raw));
    (r[3], r[4])
}

fn switch_left(raw: (u16, u16)) -> (u16, u16) {
    let s = switch_pro::encode_state(&frame(raw));
    let (b0, b1, b2) = (u16::from(s[3]), u16::from(s[4]), u16::from(s[5]));
    (b0 | (b1 & 0xF) << 8, b1 >> 4 | b2 << 4)
}

// Inverted axes: a low ADC value is right (x) and down (y).
const CENTRE: (u16, u16) = (ADC_MID, ADC_MID);
const RIGHT: (u16, u16) = (0, ADC_MID);
const LEFT: (u16, u16) = (ADC_MAX, ADC_MID);
const UP: (u16, u16) = (ADC_MID, ADC_MAX);
const DOWN: (u16, u16) = (ADC_MID, 0);

#[test]
fn xinput_ends_and_centre() {
    assert_eq!(xinput_left(CENTRE), (0, 0));
    assert_eq!(xinput_left(RIGHT), (32767, 0));
    assert_eq!(xinput_left(LEFT), (-32768, 0));
    assert_eq!(xinput_left(UP), (0, 32767));
    assert_eq!(xinput_left(DOWN), (0, -32767));
}

#[test]
fn hid_gamepad_ends_and_centre() {
    assert_eq!(hid_left(CENTRE), (0x80, 0x80));
    assert_eq!(hid_left(RIGHT), (0xFF, 0x80));
    assert_eq!(hid_left(LEFT), (0x00, 0x80));
    assert_eq!(hid_left(UP), (0x80, 0x00));
    assert_eq!(hid_left(DOWN), (0x80, 0xFF));
}

#[test]
fn switch_pro_ends_and_centre() {
    assert_eq!(switch_left(CENTRE), (0x800, 0x800));
    assert_eq!(switch_left(RIGHT), (0xE00, 0x800));
    assert_eq!(switch_left(LEFT), (0x200, 0x800));
    assert_eq!(switch_left(UP), (0x800, 0xE00));
    assert_eq!(switch_left(DOWN), (0x800, 0x200));
}

#[test]
fn the_dead_zone_is_the_centre_on_every_identity() {
    // 150 counts from the middle: inside the dead zone of 160.
    let near = (ADC_MID - 150, ADC_MID + 30);
    assert_eq!(xinput_left(near), (0, 0));
    assert_eq!(hid_left(near), (0x80, 0x80));
    assert_eq!(switch_left(near), (0x800, 0x800));
}

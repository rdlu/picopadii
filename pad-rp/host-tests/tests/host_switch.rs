//! The Switch host's glue (2026-11-07, M6 part 3): which devices get the
//! handshake, the automatic handshake, the rumble that the channel sets,
//! and the record as the channel's reply. The handshake's own tests are
//! in `crates/pad-identity/tests/switch_host.rs`, with the bytes of the
//! 8BitDo receivers.

#![cfg(feature = "host-port")]

use pad_identity::switch_pro::host::Out;
use pad_proto::{HostSwitch, SwitchState, SwitchStop};
use pad_rp_host_tests::host_switch::{SwitchHost, is_switch_pro};

/// The Pro 3 receiver's replies (`docs/m6-rounds.md` and the usbmon
/// capture of `crates/pad-identity/tests/switch_host.rs`), 64 bytes each.
fn r64(head: &[u8]) -> Vec<u8> {
    let mut v = head.to_vec();
    v.resize(64, 0);
    v
}

const STATUS: [u8; 10] = [0x81, 0x01, 0x00, 0x03, 0xE4, 0x17, 0xD8, 0xA5, 0x95, 0xD3];
/// A full report at rest (the capture's first 32 bytes).
const FULL: [u8; 32] = [
    0x30, 0x30, 0x60, 0x00, 0x00, 0x00, 0xFA, 0xE7, 0x80, 0xE6, 0x37, 0x83, 0x0B, 0x4D, 0xFC, 0xFC, 0xFF, 0x9B, 0x0F,
    0xFE, 0xFF, 0xED, 0xFF, 0xED, 0xFF, 0x4C, 0xFC, 0xF7, 0xFF, 0x99, 0x0F, 0xFE,
];

#[test]
fn which_devices() {
    assert!(is_switch_pro(0x057E, 0x2009), "a Pro Controller, and the 8BitDo receivers in Switch mode");
    assert!(!is_switch_pro(0x2DC8, 0x3106), "the 8BitDo receiver in XInput mode");
    assert!(!is_switch_pro(0x1D50, 0x615E), "the Sofle keyboard");
    assert!(!is_switch_pro(0x045E, 0x028E), "a wired 360 pad");
}

/// The Sofle keyboard gets no handshake: idle, nothing to do.
#[test]
fn a_keyboard_is_idle() {
    let mut s = SwitchHost::new();
    s.enumerated(0x1D50, 0x615E, 0);
    assert_eq!(s.next(0), None);
    assert_eq!(s.reply(0).state, Some(SwitchState::Idle));
}

/// A Switch Pro device: the handshake starts with the string reads; the
/// record has the state, the step and the MAC.
#[test]
fn a_switch_pro_device_starts_the_handshake() {
    let mut s = SwitchHost::new();
    s.enumerated(0x057E, 0x2009, 1000);
    assert_eq!(s.next(1000), Some(Out::ReadString(1)));
    let r = s.reply(1000);
    assert_eq!((r.state, r.step, r.attempts, r.auto), (Some(SwitchState::Strings), Some(0x0301), 1, true));
    s.string_read(1, None, 1000);
    assert_eq!(s.next(1000), Some(Out::ReadString(2)));
    s.string_read(2, Some(&[0x06, 0x03, b'P', 0, b'r', 0]), 1000);
    assert_eq!(s.next(1000), Some(Out::ReadString(3)));
    s.string_read(3, Some(&[0x04, 0x03, b'0', 0]), 1000);
    s.input(&r64(&STATUS), 1013);
    let r = s.reply(1013);
    assert_eq!(r.mac, Some([0xE4, 0x17, 0xD8, 0xA5, 0x95, 0xD3]));
    assert_eq!(r.product.unwrap().as_slice(), b"Pr");
    let Some(Out::Report(out)) = s.next(1016) else { panic!() };
    assert_eq!(out[..2], [0x80, 0x01]);
    assert_eq!(s.reply(1016).state, Some(SwitchState::Usb));
}

/// A full report goes into the record: the buttons, the sticks, the IMU.
#[test]
fn the_record_of_a_full_report() {
    let mut s = SwitchHost::new();
    s.enumerated(0x057E, 0x2009, 0);
    s.input(&r64(&FULL), 500);
    let r = s.reply(500);
    assert_eq!(r.reports, 1);
    assert_eq!(r.buttons, Some(0));
    assert_eq!(r.raw_sticks.0.as_slice(), [0x7FA, 0x80E, 0x7E6, 0x833]);
    // No SPI calibration read yet: the centre default (0x800, 0x600).
    assert!(!r.stick_cal);
    // (raw - 0x800) * 32767 / 0x600, toward zero.
    assert_eq!(r.sticks.0.as_slice(), [-127, 298, -554, 1087]);
    // The latest sample is the third: zeros in the 32 captured bytes.
    assert_eq!(r.accel.0.as_slice(), [0, 0, 0]);
    assert_eq!((r.battery, r.timer, r.last_ms), (Some(0x60), Some(0x30), Some(500)));
}

/// The automatic handshake off: no handshake, the state `off`; on again
/// with the device attached: it starts.
#[test]
fn the_automatic_handshake() {
    let mut s = SwitchHost::new();
    let off = HostSwitch { rumble: None, auto: Some(false) };
    let r = s.request(&off, 0);
    assert!(!r.auto);
    s.enumerated(0x057E, 0x2009, 10);
    assert_eq!(s.next(10), None);
    assert_eq!(s.reply(10).state, Some(SwitchState::Off));
    let on = HostSwitch { rumble: None, auto: Some(true) };
    let r = s.request(&on, 20);
    assert_eq!(r.state, Some(SwitchState::Strings));
    assert_eq!(s.next(20), Some(Out::ReadString(1)));
    // Off in the middle stops it.
    s.request(&off, 30);
    assert_eq!(s.next(30), None);
}

/// The rumble the PC sets: in the record, and kept across an attach.
#[test]
fn the_rumble_is_kept() {
    let mut s = SwitchHost::new();
    let buzz = [0x28, 0x88, 0x60, 0x61, 0x28, 0x88, 0x60, 0x61];
    let r = s.request(&HostSwitch { rumble: Some(buzz), auto: None }, 0);
    assert_eq!(r.rumble, Some(buzz));
    s.enumerated(0x057E, 0x2009, 10);
    assert_eq!(s.reply(10).rumble, Some(buzz));
    let neutral = pad_proto::host_switch::NEUTRAL_RUMBLE;
    assert_eq!(s.request(&HostSwitch { rumble: Some(neutral), auto: None }, 20).rumble, None);
}

/// A detach: the handshake stops, the record stays until the next
/// enumeration; a re-enumeration starts it again from the beginning.
#[test]
fn a_detach_and_a_new_enumeration() {
    let mut s = SwitchHost::new();
    s.enumerated(0x057E, 0x2009, 0);
    s.input(&r64(&STATUS), 5);
    s.detach();
    let r = s.reply(10);
    assert_eq!((r.state, r.stop), (Some(SwitchState::Stopped), Some(SwitchStop::Detached)));
    assert_eq!(r.mac, Some([0xE4, 0x17, 0xD8, 0xA5, 0x95, 0xD3]));
    assert_eq!(s.next(10), None);
    s.enumerated(0x057E, 0x2009, 20);
    let r = s.reply(20);
    assert_eq!((r.state, r.mac, r.attempts), (Some(SwitchState::Strings), None, 1));
    // Another device after it: idle.
    s.detach();
    s.enumerated(0x2DC8, 0x3106, 30);
    assert_eq!(s.reply(30).state, Some(SwitchState::Idle));
}

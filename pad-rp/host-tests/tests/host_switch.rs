//! The Switch host's glue (2026-11-07, M6 part 3): which devices get the
//! handshake, the automatic handshake, the rumble that the channel sets,
//! and the record as the channel's reply. The handshake's own tests are
//! in `crates/padii-identity/tests/switch_host.rs`, with the bytes of the
//! 8BitDo receivers.

#![cfg(feature = "host-port")]

use pad_rp_host_tests::host_switch::{SwitchHost, is_switch_pro};
use padii_identity::switch_pro::host::Out;
use padii_proto::{HostSwitch, SwitchState, SwitchStop};

/// The Pro 3 receiver's replies (`docs/m6-rounds.md` and the usbmon
/// capture of `crates/padii-identity/tests/switch_host.rs`), 64 bytes each.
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

/// A Switch Pro device: the handshake starts at once with the string
/// reads (no listen time since 2026-11-09); the record has the state, the
/// step and the MAC. Then the pause of a Switch 1 (2026-11-11): the first
/// report, `00 00`, goes 1524 ms after the serial read.
#[test]
fn a_switch_pro_device_starts_the_handshake() {
    let mut s = SwitchHost::new();
    s.enumerated(0x057E, 0x2009, 0);
    assert_eq!(s.next(0), Some(Out::ReadString(1)));
    let r = s.reply(0);
    assert_eq!((r.state, r.step, r.attempts, r.auto), (Some(SwitchState::Strings), Some(0x0301), 1, true));
    s.string_read(1, None, 0);
    assert_eq!(s.next(0), Some(Out::ReadString(2)));
    s.string_read(2, Some(&[0x06, 0x03, b'P', 0, b'r', 0]), 0);
    assert_eq!(s.next(0), Some(Out::ReadString(3)));
    s.string_read(3, Some(&[0x04, 0x03, b'0', 0]), 0);
    s.input(&r64(&STATUS), 13);
    let r = s.reply(13);
    assert_eq!(r.mac, Some([0xE4, 0x17, 0xD8, 0xA5, 0x95, 0xD3]));
    assert_eq!(r.product.unwrap().as_slice(), b"Pr");
    assert_eq!(s.next(16), None, "the pause");
    let r = s.reply(16);
    assert_eq!((r.state, r.step), (Some(SwitchState::Usb), Some(0x0000)));
    assert_eq!(s.next(1523), None);
    let Some(Out::Report(out)) = s.next(1524) else { panic!() };
    assert_eq!(out.as_slice(), [0x00, 0x00]);
}

/// A genuine Pro Controller (2026-11-09): an unprompted status reply at
/// the attach. Not a placeholder: the handshake runs, with the MAC of it,
/// in the order of a Switch 1 (the pause, then `00 00`).
#[test]
fn a_status_reply_at_the_attach_starts_no_placeholder() {
    let mut s = SwitchHost::new();
    s.enumerated(0x057E, 0x2009, 0);
    s.input(&r64(&STATUS), 3);
    assert_eq!(s.reply(3).state, Some(SwitchState::Strings));
    assert_eq!(s.reply(3).mac, Some([0xE4, 0x17, 0xD8, 0xA5, 0x95, 0xD3]));
    for n in 1..=3 {
        assert_eq!(s.next(4), Some(Out::ReadString(n)));
        s.string_read(n, Some(&[0x02, 0x03]), 4);
    }
    assert_eq!(s.next(5), None);
    let Some(Out::Report(out)) = s.next(1528) else { panic!() };
    assert_eq!(out.as_slice(), [0x00, 0x00]);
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
    assert_eq!(s.next(1020), Some(Out::ReadString(1)));
    // Off in the middle stops it.
    s.request(&off, 1030);
    assert_eq!(s.next(1030), None);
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
    let neutral = padii_proto::host_switch::NEUTRAL_RUMBLE;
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

// --- the relay (2026-11-08) ----------------------------------------------------

use pad_rp_host_tests::host_switch::{HostState, RelayFacts};
use pad_rp_host_tests::relay::ReportBox;
use padii_config::Added;

/// A streaming controller's full reports go to core 0; the replies and
/// the reports before the stream do not.
#[test]
fn only_the_streams_full_reports_go_to_the_relay() {
    let mut s = SwitchHost::new();
    s.enumerated(0x057E, 0x2009, 0);
    assert!(!s.input(&r64(&FULL), 10), "not streaming");
    assert_eq!(s.view(10).state, HostState::Linking);
    let mut s = SwitchHost::new();
    s.enumerated(0x2DC8, 0x3106, 0);
    assert!(!s.input(&r64(&FULL), 10), "not a Switch Pro device");
    assert_eq!(s.view(10).state, HostState::Device);
    assert_eq!(SwitchHost::new().view(0).state, HostState::None);
}

/// A device that takes no OUT report of the first commands (the Adapter 2
/// with no linked controller, finding T8, 2026-11-12): the host waits,
/// the screen shows `Waiting` and the channel `waiting` at `00 00`, with
/// one attempt; the step goes again each second. A detach ends it.
#[test]
fn a_device_that_takes_no_command_waits() {
    let mut s = SwitchHost::new();
    s.enumerated(0x057E, 0x2009, 0);
    let mut refused = 0;
    for now in (0..10_000).step_by(8) {
        while let Some(out) = s.next(now) {
            match out {
                Out::ReadString(n) => s.string_read(n, Some(&[0x02, 0x03]), now),
                Out::Report(_) => {
                    refused += 1;
                    s.sent(false, now);
                }
            }
        }
    }
    assert_eq!(s.view(10_000).state, HostState::Waiting);
    let r = s.reply(10_000);
    assert_eq!((r.state, r.stop, r.step, r.attempts), (Some(SwitchState::Waiting), None, Some(0x0000), 1));
    assert!((8..=9).contains(&refused), "one try a second after the pause: {refused}");
    assert_eq!(r.send_failures, refused);
    s.detach();
    assert_eq!(s.view(10_000).state, HostState::None);
}

/// A device whose enumeration times out (a sleeping Pro Controller,
/// 2026-11-12): the screen shows `Asleep` until it enumerates or goes.
#[test]
fn a_sleeping_device() {
    let mut s = SwitchHost::new();
    s.set_asleep(true);
    assert_eq!(s.view(0).state, HostState::Asleep);
    s.enumerated(0x057E, 0x2009, 10);
    assert_eq!(s.view(10).state, HostState::Linking);
    s.set_asleep(true);
    s.detach();
    assert_eq!(s.view(20).state, HostState::None);
    s.set_asleep(true);
    s.set_asleep(false);
    assert_eq!(s.view(30).state, HostState::None, "another failure: not asleep");
}

/// The host's rumble through the relay: a change counts; the channel's
/// rumble wins while it is not neutral.
#[test]
fn the_relays_rumble_goes_forward() {
    let mut s = SwitchHost::new();
    s.enumerated(0x057E, 0x2009, 0);
    let buzz = [0x28, 0x88, 0x60, 0x61, 0x28, 0x88, 0x60, 0x61];
    s.relay_rumble(buzz);
    s.relay_rumble(buzz);
    assert_eq!(s.relay_rumbles(), (buzz, 1), "the same bytes again change nothing");
    let facts = RelayFacts { added: Added::Relay, switch_pro: true, handed: None, sent: (5, 2) };
    let rl = s.relay_record(&facts, 30);
    assert_eq!((rl.active, rl.fresh, rl.relayed, rl.neutral, rl.rumbles), (true, false, 5, 2, 1));
    assert_eq!(rl.rumble, Some(buzz));
    let neutral = padii_proto::host_switch::NEUTRAL_RUMBLE;
    s.relay_rumble(neutral);
    assert_eq!(s.relay_record(&facts, 40).rumble, None);
}

/// The record's age and freshness come from the handed report.
#[test]
fn the_relay_record_of_a_handed_report() {
    let s = SwitchHost::new();
    let b = ReportBox::new();
    b.put(&FULL, 1000, 1_000_000);
    let facts = RelayFacts { added: Added::Relay, switch_pro: false, handed: b.get(), sent: (0, 0) };
    let rl = s.relay_record(&facts, 1050);
    assert_eq!((rl.added, rl.active, rl.fresh, rl.age_ms), (Some(Added::Relay), false, true, Some(50)));
    let rl = s.relay_record(&facts, 1100);
    assert!(!rl.fresh, "100 ms old: not fresh");
}

/// The relay gets the calibration once both SPI reads came, before the
/// end of the handshake (2026-11-11: the order of a Switch 1 has 0.6 s
/// and four steps after them). The replies are a model's: an ack for
/// each subcommand, erased flash for each SPI read but the two
/// calibrations.
#[test]
fn the_calibration_goes_before_the_end() {
    let mut s = SwitchHost::new();
    s.enumerated(0x057E, 0x2009, 0);
    let mut queue: Vec<Vec<u8>> = Vec::new();
    let mut cal_at = None;
    for now in (0..4000).step_by(8) {
        for r in queue.drain(..) {
            s.input(&r, now);
        }
        while let Some(out) = s.next(now) {
            match out {
                Out::ReadString(n) => s.string_read(n, Some(&[0x02, 0x03]), now),
                Out::Report(r) => {
                    s.sent(true, now);
                    let reply = match (r[0], r[1]) {
                        (0x80, 0x01) => Some(STATUS.to_vec()),
                        (0x80, 0x02) => Some(vec![0x81, 0x02]),
                        (0x01, _) if r[10] == 0x10 => {
                            let mut v = vec![0x21, 0, 0x40, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x09, 0x90, 0x10];
                            v.extend(&r[11..16]);
                            let fill = if r[11..13] == [0x20, 0x60] || r[11..13] == [0x3D, 0x60] { 0x40 } else { 0xFF };
                            v.extend(std::iter::repeat_n(fill, usize::from(r[15])));
                            Some(v)
                        }
                        (0x01, _) => Some(vec![0x21, 0, 0x40, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x09, 0x80, r[10]]),
                        _ => None,
                    };
                    if let Some(v) = reply {
                        queue.push(r64(&v));
                    }
                }
            }
        }
        if cal_at.is_none()
            && let Some(c) = s.take_cal()
        {
            assert_eq!(c.imu, Some([0x40; 24]));
            assert_eq!(c.sticks, Some([0x40; 18]));
            cal_at = Some((now, s.reply(now).state, s.reply(now).step));
        }
    }
    let (t, state, step) = cal_at.unwrap();
    assert_eq!(state, Some(SwitchState::Subcommands));
    assert_eq!(step, Some(0x0140), "at `40 01`, before the pause");
    // The capture: the reply of `0x6020` 1829 ms after the serial read.
    assert!((1820..1900).contains(&t), "{t}");
    assert_eq!(s.take_cal(), None, "once for each attach");
}

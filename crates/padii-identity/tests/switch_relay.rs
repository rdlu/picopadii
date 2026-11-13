//! The relay on the Switch Pro identity (2026-11-08, M6 part 3 step 2a):
//! the controller's full report goes out as it came, but the timer byte;
//! no report gives a neutral one; the SPI reads give the controller's
//! calibration.
//!
//! The golden bytes are the 8BitDo Pro 3 receiver's, from the usbmon
//! capture on Linux (the owner's 8BitDo investigation, 2026-11-07; the
//! same bytes as `switch_host.rs`): a full report at rest (usbmon keeps 32
//! bytes; the rest is zeros here), the IMU calibration and the stick
//! calibration `f0 07 7f` ×6 of the investigation's notes.

use padii_core::Frame;
use padii_identity::switch_pro::{Calibration, REPORT_LEN, Source, SwitchPro};

fn hex(s: &str) -> Vec<u8> {
    s.split_whitespace().map(|b| u8::from_str_radix(b, 16).unwrap()).collect()
}

fn r64(head: &[u8]) -> [u8; REPORT_LEN] {
    let mut v = [0u8; REPORT_LEN];
    v[..head.len()].copy_from_slice(head);
    v
}

/// A full report of the Pro 3 at rest (the capture).
const FULL_REST: &str =
    "30 30 60 00 00 00 fa e7 80 e6 37 83 0b 4d fc fc ff 9b 0f fe ff ed ff ed ff 4c fc f7 ff 99 0f fe";
/// The same controller, the owner moving it (the capture).
const FULL_MOVING: &str =
    "30 2a 60 00 00 00 f8 37 80 e4 f7 82 0b 56 fb 27 00 18 0e c7 29 ae f0 a9 f9 f4 f9 8a 06 67 0c eb";
const IMU_CAL: &str = "99 00 49 00 27 01 00 40 00 40 00 40 f4 ff 00 00 ff ff e7 3b e7 3b e7 3b";

fn cal() -> Calibration {
    let imu: [u8; 24] = hex(IMU_CAL).try_into().unwrap();
    let mut sticks = [0u8; 18];
    for c in sticks.chunks_mut(3) {
        c.copy_from_slice(&[0xF0, 0x07, 0x7F]);
    }
    Calibration { imu: Some(imu), sticks: Some(sticks) }
}

/// A device side that streams: the host sent `80 04`.
fn streaming() -> SwitchPro {
    let mut p = SwitchPro::new([0x02, 0, 0, 0, 0, 1]);
    p.output(&r64(&[0x80, 0x04]));
    assert!(p.streaming());
    p
}

fn relay(p: &mut SwitchPro, report: Option<&[u8; REPORT_LEN]>, cal: &Calibration) -> [u8; REPORT_LEN] {
    let mut out = [0u8; REPORT_LEN];
    assert!(p.next_report_from(Source::Relay { report, cal }, &mut out));
    out
}

/// The golden case: the Pro 3's report in, the same 64 bytes out but byte
/// 1, the identity's timer.
#[test]
fn the_report_goes_as_it_came_but_the_timer() {
    let mut p = streaming();
    let c = cal();
    for (i, text) in [FULL_REST, FULL_MOVING, FULL_REST].iter().enumerate() {
        let report = r64(&hex(text));
        let out = relay(&mut p, Some(&report), &c);
        assert_eq!(out[0], 0x30);
        assert_eq!(out[1], u8::try_from(i).unwrap(), "the identity's timer: one count for each report");
        assert_eq!(&out[2..], &report[2..], "bytes 2 to 63 as they came");
    }
}

/// No fresh report: a neutral full report. No button, both sticks at the
/// centre of the controller's calibration (`f0 07 7f`), no IMU.
#[test]
fn no_report_is_neutral() {
    let mut p = streaming();
    let out = relay(&mut p, None, &cal());
    let mut want = r64(&hex("30 00 81 00 00 00 f0 07 7f f0 07 7f 70"));
    want[1] = 0;
    assert_eq!(out, want);
    // With no calibration known: the image's centre, 0x800.
    let out = relay(&mut p, None, &Calibration::default());
    assert_eq!(&out[..13], hex("30 01 81 00 00 00 00 08 80 00 08 80 70").as_slice());
    assert!(out[13..].iter().all(|&b| b == 0));
}

/// A subcommand reply in the relay carries the controller's state (bytes
/// 2 to 12), and the timer goes on across the replies and the reports.
#[test]
fn the_replies_carry_the_controllers_state() {
    let mut p = streaming();
    let c = cal();
    let report = r64(&hex(FULL_MOVING));
    let mut sub = r64(&hex("01 00 00 01 40 40 00 01 40 40 48 01"));
    sub[0] = 0x01;
    p.output(&sub);
    let out = relay(&mut p, Some(&report), &c);
    assert_eq!((out[0], out[1], out[13], out[14]), (0x21, 0, 0x80, 0x48));
    assert_eq!(&out[2..13], &report[2..13]);
    assert!(p.vibration_enabled());
    let out = relay(&mut p, Some(&report), &c);
    assert_eq!((out[0], out[1]), (0x30, 1));
}

/// The SPI reads of the host's handshake (hid-nintendo and the Switch read
/// `0x6020` and `0x603D`): the controller's bytes. Other addresses: the
/// image. The reply is read when it goes, so a calibration that comes
/// after the request still counts.
#[test]
fn the_spi_reads_give_the_controllers_calibration() {
    let mut p = streaming();
    let c = cal();
    p.output(&r64(&hex("01 00 00 01 40 40 00 01 40 40 10 20 60 00 00 18")));
    assert_eq!(p.pending_spi(), Some((0x6020, 0x18)));
    assert!(Calibration::covers(0x6020, 0x18));
    let out = relay(&mut p, None, &c);
    assert_eq!(&out[13..20], hex("90 10 20 60 00 00 18").as_slice());
    assert_eq!(&out[20..44], hex(IMU_CAL).as_slice());
    assert_eq!(p.pending_spi(), None);
    p.output(&r64(&hex("01 00 00 01 40 40 00 01 40 40 10 3d 60 00 00 19")));
    let out = relay(&mut p, None, &c);
    assert_eq!(&out[13..20], hex("90 10 3d 60 00 00 19").as_slice());
    for i in 0..6 {
        assert_eq!(&out[20 + 3 * i..23 + 3 * i], [0xF0, 0x07, 0x7F]);
    }
    // 0x604F: erased; then the image's colours (the body: 32 32 32).
    assert_eq!(&out[38..42], hex("ff 32 32 32").as_slice());
    // The user calibration: none (no magic), as the S16's own.
    p.output(&r64(&hex("01 00 00 01 40 40 00 01 40 40 10 10 80 00 00 16")));
    let out = relay(&mut p, None, &c);
    assert!(out[20..42].iter().all(|&b| b == 0xFF));
    // With the pad's keys: the image's calibration, as before the relay.
    p.output(&r64(&hex("01 00 00 01 40 40 00 01 40 40 10 20 60 00 00 18")));
    let mut out = [0u8; REPORT_LEN];
    assert!(p.next_report(&Frame::default(), &mut out));
    assert_eq!(&out[20..26], &[0; 6], "the image's accelerometer origin");
}

/// The merge (owner, 2026-11-13): the pad's own state (bytes 2 to 12 as
/// for its keys), and in bytes 13 to 48 the controller's IMU as it came
/// in its full report, once the host turned the IMU on (`01 … 40 01`, the
/// kernel's `joycon_enable_imu`). Before that, zeros: a Pro Controller
/// sends none with the IMU off.
#[test]
fn the_merge_sends_the_controllers_imu() {
    use padii_identity::switch_pro::IMU_LEN;
    let mut p = streaming();
    let moving = r64(&hex(FULL_MOVING));
    let imu: [u8; IMU_LEN] = moving[13..13 + IMU_LEN].try_into().unwrap();
    let f = Frame::default();
    let mut keys = [0u8; REPORT_LEN];
    let mut out = [0u8; REPORT_LEN];
    // The IMU is off: as the pad's own report.
    let mut plain = p.clone();
    assert!(plain.next_report_from(Source::Keys(&f), &mut keys));
    assert!(p.next_report_from(Source::Merge { frame: &f, imu: Some(&imu) }, &mut out));
    assert_eq!(out, keys);
    // The host turns the IMU on; its ACK goes first.
    let mut on = [0u8; REPORT_LEN];
    on[..12].copy_from_slice(&[0x01, 0x00, 0, 1, 0x40, 0x40, 0, 1, 0x40, 0x40, 0x40, 0x01]);
    p.output(&on);
    assert!(p.imu_enabled());
    assert!(p.next_report_from(Source::Merge { frame: &f, imu: Some(&imu) }, &mut out));
    assert_eq!(out[0], 0x21, "the ACK of 40 01");
    assert!(p.next_report_from(Source::Merge { frame: &f, imu: Some(&imu) }, &mut out));
    assert_eq!(out[0], 0x30);
    assert_eq!(&out[2..13], &keys[2..13], "the pad's state");
    assert_eq!(&out[13..49], &moving[13..49], "the controller's IMU as it came");
    assert!(out[49..].iter().all(|&b| b == 0));
    // No IMU (gyro off, or no fresh record): zeros.
    assert!(p.next_report_from(Source::Merge { frame: &f, imu: None }, &mut out));
    assert!(out[13..].iter().all(|&b| b == 0));
}

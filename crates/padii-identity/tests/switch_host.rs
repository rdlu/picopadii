//! The Switch Pro host (M6 part 3, 2026-11-07): the decoder and the
//! handshake against the bytes of a Switch 1 and of the 8BitDo receivers.
//!
//! The sources of the golden bytes:
//!
//! - **The capture round, stage 1** (`docs/m6-rounds.md`, 2026-11-11): a
//!   Switch 1's reports to the S16's Switch Pro device side, and the
//!   S16's replies. The order, the bytes and the times of the handshake
//!   ([`SWITCH_1`]). One change: the console's Bluetooth address in
//!   `01 04` is the made-up `60:6B:FF:00:00:01` of the host's table, not
//!   the address in the capture.
//! - **The S16 rounds** (`docs/m6-rounds.md`, the long-packet round and
//!   "The new 8BitDo dongles at the desk"): the status replies of the Pro 3
//!   receiver (`81 01 00 03 e4 17 d8 a5 95 d3`) and of the Ultimate
//!   receiver (`… e4 17 d8 80 3d fb`).
//! - **A usbmon capture on Linux** (the owner's 8BitDo investigation,
//!   2026-11-07, `usbmon-20261107-142916.txt`): hid_nintendo with the Pro
//!   3 receiver, and the Ultimate receiver in `usbmon-20261107-133637.txt`.
//!   usbmon keeps the first 32 bytes of each 64-byte report; the rest is
//!   zeros here.
//! - **The investigation's notes** (`docs/dongle-switch-mode.md` there):
//!   the 24 bytes of the IMU calibration at `0x6020` and the stick
//!   calibration `f0 07 7f` ×6 at `0x603D`, of which the capture has only
//!   a part.

use padii_identity::switch_pro::decode::{self, DEFAULT_STICK_CAL, ImuCal, ImuSample, StickCal};
use padii_identity::switch_pro::host::{
    BACK_OFF_MS, CONNECT_BUZZ, CONNECT_BUZZ_RIGHT, FIRST_COMMANDS, GAP_MS, Host, MAX_ATTEMPTS, Out, Phase, REPLY_MS,
    RUMBLE_PERIOD_MS, STEPS, STREAM_MS, Stop, WAIT_RETRY_MS,
};
use padii_identity::switch_pro::{NEUTRAL_RUMBLE, REPORT_LEN, button, rumble_bytes};

/// 64 bytes: `head`, then zeros.
fn r64(head: &[u8]) -> Vec<u8> {
    let mut v = head.to_vec();
    v.resize(REPORT_LEN, 0);
    v
}

/// Hex text to bytes: `"81 01 00"`.
fn hex(s: &str) -> Vec<u8> {
    s.split_whitespace().map(|b| u8::from_str_radix(b, 16).unwrap()).collect()
}

const PRO3_STATUS: &str = "81 01 00 03 e4 17 d8 a5 95 d3";
const ULTIMATE_STATUS: &str = "81 01 00 03 e4 17 d8 80 3d fb";
/// The device info reply of the Pro 3 receiver (the capture).
const PRO3_INFO: &str =
    "21 12 40 00 00 00 e6 27 78 ab d7 76 00 82 02 03 48 03 02 d3 95 a5 d8 17 e4 03 01 00 00 00 00 00";
/// The same of the Ultimate receiver (the capture).
const ULTIMATE_INFO: &str =
    "21 02 40 00 00 00 e6 27 78 ab d7 76 00 82 02 03 48 03 02 fb 3d 80 d8 17 e4 03 01 00 00 00 00 00";
/// The IMU calibration (the notes; the capture has its first 12 bytes).
const IMU_CAL: &str = "99 00 49 00 27 01 00 40 00 40 00 40 f4 ff 00 00 ff ff e7 3b e7 3b e7 3b";
/// The subcommand acks of the usbmon capture: `03 30`, `48 01`, `40 01`,
/// `30 01`.
const ACK_03: &str = "21 22 40 00 00 00 df 67 79 c0 27 75 09 80 03";
const ACK_48: &str = "21 26 40 00 00 00 ee 07 79 aa f7 74 09 80 48";
const ACK_40: &str = "21 20 40 00 00 00 dd e7 78 aa 07 75 0b 80 40";
const ACK_30: &str = "21 2a 40 00 00 00 e2 47 78 a6 17 75 0a 80 30";
/// A full report at rest, flat on the desk (the capture, first 32 bytes).
const FULL_REST: &str =
    "30 30 60 00 00 00 fa e7 80 e6 37 83 0b 4d fc fc ff 9b 0f fe ff ed ff ed ff 4c fc f7 ff 99 0f fe";
/// A full report while the owner moved the controller (the capture's
/// largest gyro sample).
const FULL_MOVING: &str =
    "30 2a 60 00 00 00 f8 37 80 e4 f7 82 0b 56 fb 27 00 18 0e c7 29 ae f0 a9 f9 f4 f9 8a 06 67 0c eb";
/// The first full report, before the controller's data came: sticks at
/// 0 and 0xFFF, no IMU.
const FULL_FIRST: &str = "30 24 60 00 00 00 00 f0 ff 00 f0 ff 0b";

/// The SPI reply of `0x603D`, `0x19` bytes: the notes' stick calibration,
/// then 7 bytes that no source gives (`ff` here).
fn stick_cal_reply() -> Vec<u8> {
    let mut v = hex("21 18 40 00 00 00 fe f7 76 a9 17 75 0a 90 10 3d 60 00 00 19");
    for _ in 0..6 {
        v.extend(hex("f0 07 7f"));
    }
    v.extend([0xFF; 7]);
    r64(&v)
}

fn imu_cal_reply() -> Vec<u8> {
    let mut v = hex("21 1e 40 00 00 00 fe f7 76 a9 17 75 0a 90 10 20 60 00 00 18");
    v.extend(hex(IMU_CAL));
    r64(&v)
}

/// String 2 of both receivers, "Pro Controller", as a string descriptor.
fn product_string() -> Vec<u8> {
    let text = "Pro Controller";
    let mut v = vec![(2 + 2 * text.len()) as u8, 3];
    for c in text.encode_utf16() {
        v.extend(c.to_le_bytes());
    }
    v
}

// --- the decoder -----------------------------------------------------------

#[test]
fn a_full_report_at_rest() {
    let f = decode::full(&r64(&hex(FULL_REST))).unwrap();
    assert_eq!(f.timer, 0x30);
    assert_eq!(f.battery, 0x60, "battery 6, connection 0");
    assert_eq!(f.buttons, 0);
    assert_eq!(f.left, [0x7FA, 0x80E]);
    assert_eq!(f.right, [0x7E6, 0x833]);
    assert_eq!(f.vibrator, 0x0B);
    // Flat on the desk: about 1 g on Z (the notes: accel ≈ (−945, 0,
    // 3990), gyro ≈ (−2, −19, −21)).
    assert_eq!(f.imu[0], ImuSample { accel: [-947, -4, 3995], gyro: [-2, -19, -19] });
    // The capture ends inside sample 2; sample 3 is the zeros of `r64`.
    assert_eq!(f.imu[1].accel, [-948, -9, 3993]);
    assert_eq!(f.latest(), ImuSample::default());
}

#[test]
fn a_full_report_in_motion() {
    let f = decode::full(&r64(&hex(FULL_MOVING))).unwrap();
    assert_eq!(f.imu[0], ImuSample { accel: [-1194, 39, 3608], gyro: [10695, -3922, -1623] });
    assert_eq!(f.left, [0x7F8, 0x803]);
    assert_eq!(f.right, [0x7E4, 0x82F]);
}

#[test]
fn the_first_report_and_short_reports() {
    let f = decode::full(&r64(&hex(FULL_FIRST))).unwrap();
    assert_eq!((f.left, f.right), ([0, 0xFFF], [0, 0xFFF]));
    assert!(decode::full(&hex(FULL_REST)).is_none(), "32 bytes: the IMU block is cut");
    assert!(decode::full(&r64(&hex(ACK_03))).is_none(), "a subcommand reply");
}

#[test]
fn the_buttons_are_the_device_sides_bits() {
    // Bytes 3 to 5 as one value: Y (byte 3 bit 0), Home (byte 4 bit 4),
    // ZL (byte 5 bit 7). The device side's `button` bits.
    let mut r = r64(&hex(FULL_REST));
    r[3] = 0x01;
    r[4] = 0x10;
    r[5] = 0x80;
    assert_eq!(decode::full(&r).unwrap().buttons, button::Y | button::HOME | button::ZL);
}

/// The merge's map by position (owner, 2026-11-13). The bits are the RE
/// notes' byte layout ("Standard input report - buttons"): byte 3 Y X B
/// A SR SL R ZR, byte 4 − + RS LS Home Capture − grip, byte 5 Down Up
/// Right Left SR SL L ZL, bit 0 first.
#[test]
fn the_merge_maps_the_buttons_by_position() {
    use padii_core::{Buttons, Dpad};
    let bit = |byte: usize, b: u32| 1u32 << ((byte - 3) * 8 + b as usize);
    let cases = [
        (bit(3, 0), Buttons::WEST),   // Y
        (bit(3, 1), Buttons::NORTH),  // X
        (bit(3, 2), Buttons::SOUTH),  // B
        (bit(3, 3), Buttons::EAST),   // A
        (bit(3, 6), Buttons::TR),     // R
        (bit(3, 7), Buttons::TR2),    // ZR
        (bit(4, 0), Buttons::SELECT), // −
        (bit(4, 1), Buttons::START),  // +
        (bit(4, 2), Buttons::THUMBR), // right stick
        (bit(4, 3), Buttons::THUMBL), // left stick
        (bit(4, 4), Buttons::MODE),   // Home
        (bit(4, 5), Buttons::MISC1),  // Capture
        (bit(5, 6), Buttons::TL),     // L
        (bit(5, 7), Buttons::TL2),    // ZL
    ];
    for (b, want) in cases {
        assert_eq!(decode::logical(b), (want, Dpad::NONE), "{b:#08x}");
    }
    let dirs = [(bit(5, 0), Dpad::DOWN), (bit(5, 1), Dpad::UP), (bit(5, 2), Dpad::RIGHT), (bit(5, 3), Dpad::LEFT)];
    for (b, want) in dirs {
        assert_eq!(decode::logical(b), (Buttons::NONE, want), "{b:#08x}");
    }
    // SR, SL (both sides) and the grip bit: nothing.
    for b in [bit(3, 4), bit(3, 5), bit(4, 7), bit(5, 4), bit(5, 5)] {
        assert_eq!(decode::logical(b), (Buttons::NONE, Dpad::NONE), "{b:#08x}");
    }
    // A full report's bytes: B + L + Up + Home.
    let mut r = r64(&hex(FULL_REST));
    r[3] = 0x04;
    r[4] = 0x10;
    r[5] = 0x42;
    let f = decode::full(&r).unwrap();
    assert_eq!(decode::logical(f.buttons), (Buttons(Buttons::SOUTH.0 | Buttons::TL.0 | Buttons::MODE.0), Dpad::UP));
}

#[test]
fn the_replies() {
    assert_eq!(decode::status_mac(&r64(&hex(PRO3_STATUS))), Some([0xE4, 0x17, 0xD8, 0xA5, 0x95, 0xD3]));
    assert_eq!(decode::status_mac(&r64(&hex("81 02"))), None);
    assert_eq!(decode::usb_reply(&r64(&hex("81 03"))), Some(0x03));
    let info = r64(&hex(PRO3_INFO));
    let info = decode::subcmd_reply(&info).unwrap();
    assert_eq!((info.ack, info.id), (0x82, 0x02));
    let d = decode::device_info(info.data).unwrap();
    assert_eq!(d.firmware, [0x03, 0x48]);
    assert_eq!(d.kind, 3, "a Pro Controller");
    // Reversed here, in display order in `81 01`.
    assert_eq!(d.mac, [0xD3, 0x95, 0xA5, 0xD8, 0x17, 0xE4]);
    let spi = imu_cal_reply();
    let s = decode::spi_data(decode::subcmd_reply(&spi).unwrap().data).unwrap();
    assert_eq!((s.addr, s.bytes.len()), (0x6020, 24));
}

#[test]
fn the_calibrations() {
    let reply = stick_cal_reply();
    let s = decode::spi_data(decode::subcmd_reply(&reply).unwrap().data).unwrap();
    let left = StickCal::left(s.bytes[..9].try_into().unwrap());
    let right = StickCal::right(s.bytes[9..18].try_into().unwrap());
    // `f0 07 7f`: 0x7F0 for each value (the 8BitDo's "synthetic default").
    for c in [left, right] {
        assert_eq!(c, StickCal { centre: [0x7F0; 2], below: [0x7F0; 2], above: [0x7F0; 2] });
        assert!(c.valid());
    }
    // Erased flash is not valid; the default is.
    assert!(!StickCal::left(&[0xFF; 9]).valid());
    assert!(DEFAULT_STICK_CAL.valid());
    // The rest position of the capture, near the centre.
    assert_eq!(left.apply([0x7FA, 0x80E]), [161, 483]);
    assert_eq!(left.apply([0x7F0 + 0x7F0, 0]), [32767, -32767]);
    assert_eq!(left.apply([0xFFF, 0x7F0]), [32767, 0], "beyond the end: cut");
    let cal = ImuCal::parse(hex(IMU_CAL).as_slice().try_into().unwrap());
    assert_eq!(cal.accel_origin, [0x99, 0x49, 0x127]);
    assert_eq!(cal.accel_sensitivity, [0x4000; 3]);
    assert_eq!(cal.gyro_origin, [-12, 0, -1]);
    assert_eq!(cal.gyro_sensitivity, [0x3BE7; 3]);
}

// --- the order of a Switch 1 (2026-11-11) --------------------------------------

/// The capture round, stage 1 (`docs/m6-rounds.md`, 2026-11-11): a Switch
/// 1 and the S16 in Switch Pro mode, from the first `00 00` to the reply
/// to `30 01`. `(t_us, dir, len, hex)`: `out` the Switch's report on EP 1
/// OUT, `in` the S16's reply; the trailing zeros are cut, `len` is the
/// packet's length. The `0x30` reports between them are not here.
const SWITCH_1: [(u32, &str, usize, &str); 46] = [
    (2323082, "out", 2, ""),
    (2330748, "out", 2, ""),
    (2339399, "out", 2, "80 05"),
    (2347295, "out", 2, ""),
    (2355437, "out", 2, "80 01"),
    (2356385, "in", 64, "81 01 00 03 2e 36 35 38 08 72"),
    (2386856, "out", 2, "80 02"),
    (2387429, "in", 64, "81 02"),
    (2403246, "out", 49, "01 00 00 00 00 00 00 00 00 00 03 30"),
    (2404215, "in", 64, "21 00 81 00 00 00 00 08 80 00 08 80 70 80 03"),
    (2419013, "out", 2, "80 04"),
    (2442873, "out", 49, "01 06 00 00 00 00 00 00 00 00 48"),
    (2443888, "in", 64, "21 05 81 00 00 00 00 08 80 00 08 80 70 80 48"),
    (2450798, "out", 49, "01 07 00 00 00 00 00 00 00 00 02"),
    (2451707, "in", 64, "21 06 81 00 00 00 00 08 80 00 08 80 70 82 02 03 48 03 02 72 08 38 35 36 2e 01 01"),
    (2466845, "out", 49, "01 08 00 00 00 00 00 00 00 00 08"),
    (2467764, "in", 64, "21 08 81 00 00 00 00 08 80 00 08 80 70 80 08"),
    (2483096, "out", 49, "01 09 00 00 00 00 00 00 00 00 10 00 60 00 00 10"),
    (
        2484488,
        "in",
        64,
        "21 0a 81 00 00 00 00 08 80 00 08 80 70 90 10 00 60 00 00 10 ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff",
    ),
    (2498910, "out", 49, "01 0a 00 00 00 00 00 00 00 00 10 50 60 00 00 0d"),
    (
        2500325,
        "in",
        64,
        "21 0c 81 00 00 00 00 08 80 00 08 80 70 90 10 50 60 00 00 0d 32 32 32 ff ff ff 32 32 32 32 32 32 ff",
    ),
    (
        2515500,
        "out",
        49,
        "01 0b 00 00 00 00 00 00 00 00 01 04 01 00 00 ff 6b 60 00 04 3c 4e 69 6e 74 65 6e 64 6f 20 53 77 69 74 63 68 00 00 00 00 00 68",
    ),
    (2517062, "in", 64, "21 0e 81 00 00 00 00 08 80 00 08 80 70 81 01 04"),
    (2530880, "out", 49, "01 0c 00 00 00 00 00 00 00 00 03 30"),
    (2531752, "in", 64, "21 10 81 00 00 00 00 08 80 00 08 80 70 80 03"),
    (2546901, "out", 49, "01 0d 00 00 00 00 00 00 00 00 04"),
    (2548260, "in", 64, "21 12 81 00 00 00 00 08 80 00 08 80 70 83 04"),
    (2563086, "out", 49, "01 0e 00 00 00 00 00 00 00 00 10 80 60 00 00 18"),
    (
        2564270,
        "in",
        64,
        "21 14 81 00 00 00 00 08 80 00 08 80 70 90 10 80 60 00 00 18 50 fd 00 00 c6 0f 19 d0 4c ae 40 e1 ee e2 2e ee e2 2e b4 4a ab 96 64 49",
    ),
    (2579072, "out", 49, "01 0f 00 00 00 00 00 00 00 00 10 98 60 00 00 12"),
    (
        2580624,
        "in",
        64,
        "21 16 81 00 00 00 00 08 80 00 08 80 70 90 10 98 60 00 00 12 19 d0 4c ae 40 e1 ee e2 2e ee e2 2e b4 4a ab 96 64 49",
    ),
    (2595487, "out", 49, "01 00 00 00 00 00 00 00 00 00 10 10 80 00 00 18"),
    (
        2597556,
        "in",
        64,
        "21 18 81 00 00 00 00 08 80 00 08 80 70 90 10 10 80 00 00 18 ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff ff",
    ),
    (2610850, "out", 49, "01 01 00 00 00 00 00 00 00 00 10 3d 60 00 00 19"),
    (
        2612031,
        "in",
        64,
        "21 1a 81 00 00 00 00 08 80 00 08 80 70 90 10 3d 60 00 00 19 00 06 60 00 08 80 00 06 60 00 08 80 00 06 60 00 06 60 ff 32 32 32 ff ff ff",
    ),
    (2626849, "out", 49, "01 02 00 00 00 00 00 00 00 00 10 20 60 00 00 18"),
    (
        2628084,
        "in",
        64,
        "21 1c 81 00 00 00 00 08 80 00 08 80 70 90 10 20 60 00 00 18 00 00 00 00 00 00 00 40 00 40 00 40 00 00 00 00 00 00 3b 34 3b 34 3b 34",
    ),
    (2650960, "out", 49, "01 03 00 00 00 00 00 00 00 00 40 01"),
    (2651945, "in", 64, "21 1f 81 00 00 00 00 08 80 00 08 80 70 80 40"),
    (3235584, "out", 49, "01 04 00 01 40 40 00 01 40 40 48 01"),
    (3237214, "in", 64, "21 68 81 08 00 00 00 08 80 00 08 80 70 80 48"),
    (3250908, "out", 49, "01 05 00 01 40 40 00 01 40 40 21 21"),
    (3251838, "in", 64, "21 6a 81 08 00 00 00 08 80 00 08 80 70 a0 21"),
    (3259317, "out", 10, "10 06 00 01 40 72"),
    (3266869, "out", 49, "01 07 00 01 40 40 00 00 00 00 30 01"),
    (3267777, "in", 64, "21 6c 81 08 00 00 00 08 80 00 08 80 70 80 30"),
];
/// The capture's SETUP of the string 3 read: the Switch's pause counts
/// from it.
const SWITCH_1_SERIAL_US: u32 = 798_915;
/// The S16's first full report in the capture (after `03 30`).
const S16_FULL: &str = "30 01 81 00 00 00 00 08 80 00 08 80 70";

/// `hex`, then zeros up to `len`.
fn padded(s: &str, len: usize) -> Vec<u8> {
    let mut v = hex(s);
    v.resize(len, 0);
    v
}

/// The host against the S16's device side of the capture: each OUT report
/// the host sends is the capture's next one, byte for byte and with its
/// length; the device answers with the capture's reply. The time from
/// one send to the next is the capture's, to one poll (8 ms). Then the
/// controller is ready, and the host sends a rumble report each 64 ms.
#[test]
fn the_switch_1_order() {
    // The capture as (time, report, reply).
    let mut want: Vec<(u32, Vec<u8>, Option<Vec<u8>>)> = Vec::new();
    for (t, dir, len, h) in SWITCH_1 {
        match dir {
            "out" => want.push((t, padded(h, len), None)),
            _ => want.last_mut().unwrap().2 = Some(padded(h, len)),
        }
    }
    let mut host = Host::new(0);
    let mut queue: std::collections::VecDeque<Vec<u8>> = Default::default();
    let mut got: Vec<(u32, Vec<u8>)> = Vec::new();
    let mut strings = Vec::new();
    let mut serial_at = None;
    let mut streams = false;
    let mut now = 0;
    while now < 4000 {
        if let Some(r) = queue.pop_front() {
            host.input(&r, now);
        } else if streams {
            host.input(&r64(&hex(S16_FULL)), now);
        }
        while let Some(out) = host.next(now) {
            match out {
                Out::ReadString(n) => {
                    strings.push(n);
                    if n == 3 {
                        serial_at = Some(now);
                    }
                    host.string_read(n, Some(&product_string()), now);
                }
                Out::Report(r) => {
                    host.sent(true, now);
                    let k = got.len();
                    got.push((now, r.to_vec()));
                    if let Some((_, w, reply)) = want.get(k) {
                        assert_eq!(r.as_slice(), w.as_slice(), "report {k}");
                        if let Some(reply) = reply {
                            queue.push_back(reply.clone());
                        }
                        // The S16 streams after the first `03 30`.
                        streams |= w[0] == 0x01 && w[10] == 0x03;
                    }
                }
            }
        }
        now += 8;
    }
    assert_eq!(strings, [1, 2, 3]);
    assert_eq!(host.phase(), Phase::Streaming);
    assert!(got.len() > want.len(), "{} reports", got.len());
    // The times: each gap is the capture's, to one poll.
    let serial_at = serial_at.unwrap();
    let mut before = (serial_at, SWITCH_1_SERIAL_US);
    for (k, ((t, _), (tc, _, _))) in got.iter().zip(&want).enumerate() {
        let gap = t - before.0;
        let capture = (tc - before.1) / 1000;
        assert!(
            gap >= capture.saturating_sub(1) && gap <= capture + 8,
            "report {k}: {gap} ms, the capture {capture} ms"
        );
        before = (*t, *tc);
    }
    // After `30 01`: the right actuator's buzz 56 ms later (the capture's
    // `10 0b`, counter 8 here), then a neutral rumble each 64 ms.
    let buzz = &got[want.len()];
    assert_eq!(buzz.1, [&[0x10, 8][..], &CONNECT_BUZZ_RIGHT[..]].concat());
    assert_eq!(buzz.0 - got[want.len() - 1].0, 56);
    let after: Vec<&(u32, Vec<u8>)> = got[want.len() + 1..].iter().collect();
    assert!(after.iter().all(|(_, r)| r.len() == 10 && r[0] == 0x10 && r[2..10] == NEUTRAL_RUMBLE));
    assert_eq!(after[0].1[1], 9);
    assert!(after.windows(2).all(|w| w[1].0 - w[0].0 == RUMBLE_PERIOD_MS || w[1].0 - w[0].0 == RUMBLE_PERIOD_MS + 8));
    // What the host learned from the S16.
    let l = host.learned();
    assert_eq!(l.mac, Some([0x2E, 0x36, 0x35, 0x38, 0x08, 0x72]));
    assert_eq!(l.info.map(|i| (i.firmware, i.kind)), Some(([0x03, 0x48], 3)));
    assert_eq!(host.counts().resends, 0);
    assert_eq!(host.counts().attempts, 1);
}

// --- the handshake with models of the receivers ---------------------------------

/// What a model of a receiver does.
#[derive(Clone, Copy)]
struct Receiver {
    /// Its status reply.
    status: &'static str,
    info: &'static str,
    /// It streams full reports after `03 30` (the Pro 3), or never (the
    /// Ultimate with the order of hid-nintendo).
    streams: bool,
    /// It ignores this many `03 30` before it answers (the Linux bind just
    /// after the plug-in).
    ignore_report_mode: u8,
    /// Its replies come only after the serial read (both receivers).
    gate_open: bool,
    /// It sends its status reply after the serial read (both receivers;
    /// the Adapter 2 with a linked controller does not).
    status_on_serial: bool,
    /// It answers nothing: the USB Adapter 2's placeholder (the 8BitDo
    /// session's Linux tests).
    placeholder: bool,
    /// It sends an unprompted status reply at the first poll: the
    /// Adapter 2's placeholder, and a genuine Pro Controller (2026-11-09).
    status_at_attach: bool,
    /// It takes no OUT report: each try gets a NAK (the Adapter 2 with no
    /// linked controller, the stage 2 capture T8, 2026-11-12).
    naks_out: bool,
}

const PRO3: Receiver = Receiver {
    status: PRO3_STATUS,
    info: PRO3_INFO,
    streams: true,
    ignore_report_mode: 0,
    gate_open: false,
    status_on_serial: true,
    placeholder: false,
    status_at_attach: false,
    naks_out: false,
};
const ULTIMATE: Receiver = Receiver { status: ULTIMATE_STATUS, info: ULTIMATE_INFO, streams: false, ..PRO3 };
/// The status reply of the Adapter 2's placeholder: the adapter's own MAC
/// (a made-up one: the session's notes do not give it).
const ADAPTER2_STATUS: &str = "81 01 00 03 98 b6 e9 12 34 56";
/// The Adapter 2's placeholder (no controller linked).
const ADAPTER2_PLACEHOLDER: Receiver = Receiver {
    status: ADAPTER2_STATUS,
    streams: false,
    gate_open: true,
    placeholder: true,
    status_at_attach: true,
    ..PRO3
};
/// A genuine wired Pro Controller (2026-11-09, the owner's desk test):
/// an unprompted status reply at the attach, no gate, no status reply
/// after the serial read; it answers every step and streams. Its MAC is
/// a made-up one (the round did not write it down).
const GENUINE_PRO: Receiver = Receiver {
    status: "81 01 00 03 98 b6 e9 ab cd ef",
    gate_open: true,
    status_on_serial: false,
    status_at_attach: true,
    ..PRO3
};
/// The Adapter 2 with the controller linked: silent, no gate; each step
/// gets its reply.
const ADAPTER2_LINKED: Receiver =
    Receiver { status: ADAPTER2_STATUS, gate_open: true, status_on_serial: false, ..PRO3 };
/// The Adapter 2 with no linked controller, as the stage 2 capture (T8,
/// 2026-11-12) shows it: it answers the string reads, sends `81 01` by
/// itself, and takes no OUT report (NAK).
const ADAPTER2_UNLINKED: Receiver = Receiver { naks_out: true, ..ADAPTER2_PLACEHOLDER };

/// A subcommand's ack with no data: `21`, a timer, the battery, then the
/// ack byte and the ID at bytes 13 and 14.
fn ack(id: u8) -> Vec<u8> {
    let mut v = hex("21 00 40 00 00 00 00 00 00 00 00 00 09");
    v.extend([0x80, id]);
    v
}

/// The reply to an SPI read that is not a calibration: erased flash.
fn spi_erased(report: &[u8]) -> Vec<u8> {
    let mut v = hex("21 00 40 00 00 00 00 00 00 00 00 00 09 90 10");
    v.extend(&report[11..16]);
    v.extend(std::iter::repeat_n(0xFF, usize::from(report[15])));
    v
}

/// The host and the receiver on one clock, the IN endpoint polled each 8
/// ms (its bInterval).
struct Bench {
    host: Host,
    dev: Receiver,
    now: u32,
    queue: std::collections::VecDeque<Vec<u8>>,
    streaming: bool,
    next_full: u32,
    timer: u8,
    /// Each OUT report that went, with its time.
    sent: Vec<(u32, Vec<u8>)>,
    /// Each string read, with its time.
    strings: Vec<u8>,
    serial_at: Option<u32>,
    /// The serial read fails (the gate never opens).
    serial_fails: bool,
    /// Each OUT report that the device did not take, with its time.
    refused: Vec<(u32, Vec<u8>)>,
}

impl Bench {
    fn new(dev: Receiver) -> Self {
        Self {
            host: Host::new(0),
            dev,
            now: 0,
            queue: Default::default(),
            streaming: false,
            next_full: 0,
            timer: 0,
            sent: Vec::new(),
            strings: Vec::new(),
            serial_at: None,
            serial_fails: false,
            refused: Vec::new(),
        }
    }

    fn reply(&mut self, report: &[u8]) {
        if !self.dev.gate_open || self.dev.placeholder {
            return;
        }
        let r = match (report[0], report[1]) {
            (0x80, 0x01) => Some(hex(self.dev.status)),
            // `80 04` gets `81 02` too (the 8BitDo capture on Linux).
            (0x80, 0x02 | 0x04) => Some(hex("81 02")),
            (0x01, _) => match report[10] {
                0x02 => Some(hex(self.dev.info)),
                0x10 if report[11..13] == [0x20, 0x60] => Some(imu_cal_reply()),
                0x10 if report[11..13] == [0x3D, 0x60] => Some(stick_cal_reply()),
                0x10 => Some(spi_erased(report)),
                0x03 if self.dev.ignore_report_mode > 0 => {
                    self.dev.ignore_report_mode -= 1;
                    None
                }
                0x03 => {
                    if !self.streaming {
                        self.streaming = self.dev.streams;
                        self.next_full = self.now + 8;
                    }
                    Some(hex(ACK_03))
                }
                0x48 => Some(hex(ACK_48)),
                0x40 => Some(hex(ACK_40)),
                0x30 => Some(hex(ACK_30)),
                // No model answers the MCU configuration.
                0x21 => None,
                id => Some(ack(id)),
            },
            _ => None,
        };
        if let Some(r) = r {
            self.queue.push_back(r64(&r));
        }
    }

    /// Runs until `until` ms.
    fn run(&mut self, until: u32) {
        while self.now < until {
            // The unprompted status reply, at the first poll.
            if self.dev.status_at_attach && self.now == 0 {
                self.queue.push_back(r64(&hex(self.dev.status)));
            }
            // One poll: a queued reply first, else a full report when due.
            if let Some(r) = self.queue.pop_front() {
                self.host.input(&r, self.now);
            } else if self.streaming && self.now >= self.next_full {
                let mut r = r64(&hex(FULL_REST));
                r[1] = self.timer;
                self.timer = self.timer.wrapping_add(1);
                self.host.input(&r, self.now);
                self.next_full += 12;
            }
            while let Some(out) = self.host.next(self.now) {
                match out {
                    Out::ReadString(n) => {
                        self.strings.push(n);
                        if n == 3 && self.serial_fails {
                            self.host.string_read(n, None, self.now);
                            continue;
                        }
                        if n == 3 {
                            self.serial_at = Some(self.now);
                        }
                        if n == 3 && self.dev.status_on_serial {
                            // The gate opens: the status reply 13 ms later.
                            self.dev.gate_open = true;
                            self.queue.push_back(r64(&hex(self.dev.status)));
                        }
                        let s = product_string();
                        self.host.string_read(n, Some(&s), self.now);
                    }
                    Out::Report(r) if self.dev.naks_out => {
                        self.refused.push((self.now, r.to_vec()));
                        self.host.sent(false, self.now);
                    }
                    Out::Report(r) => {
                        self.sent.push((self.now, r.to_vec()));
                        self.host.sent(true, self.now);
                        self.reply(&r);
                    }
                }
            }
            self.now += 8;
        }
    }

    /// The OUT reports that went, as their first `n` bytes at most.
    fn heads(&self, n: usize) -> Vec<Vec<u8>> {
        self.sent.iter().map(|(_, r)| r[..n.min(r.len())].to_vec()).collect()
    }

    /// The reports of the handshake: not the rumble reports `10` of the
    /// stream (the one rumble report of the handshake has counter 6 and
    /// the connection buzz).
    fn handshake(&self) -> Vec<Vec<u8>> {
        self.sent
            .iter()
            .filter(|(_, r)| r[0] != 0x10 || r[2..10] == CONNECT_BUZZ || r[2..10] == CONNECT_BUZZ_RIGHT)
            .map(|(_, r)| r.clone())
            .collect()
    }
}

/// The OUT reports of one handshake (no reply lost) as their heads: the
/// report ID, then the USB command or the subcommand.
fn handshake_heads() -> Vec<Vec<u8>> {
    [
        "00 00", "00 00", "80 05", "00 00", "80 01", "80 02", "01 03", "80 04", "01 48", "01 02", "01 08", "01 10",
        "01 10", "01 01", "01 03", "01 04", "01 10", "01 10", "01 10", "01 10", "01 10", "01 40", "01 48", "01 21",
        "10 00", "01 30", "10 00",
    ]
    .iter()
    .map(|h| hex(h))
    .collect()
}

/// The head of a report: its ID, then byte 1 for a USB command, byte 10
/// for a subcommand, `00` for a rumble report.
fn head(r: &[u8]) -> Vec<u8> {
    match r[0] {
        0x01 => vec![0x01, r[10]],
        0x10 => vec![0x10, 0x00],
        _ => r[..2].to_vec(),
    }
}

/// The Pro 3 receiver: the order of the Switch, and it streams.
#[test]
fn the_pro3_receiver_streams() {
    let mut b = Bench::new(PRO3);
    b.run(4000);
    assert_eq!(b.host.phase(), Phase::Streaming);
    assert_eq!(b.strings, [1, 2, 3]);
    let heads: Vec<Vec<u8>> = b.handshake().iter().map(|r| head(r)).collect();
    assert_eq!(heads, handshake_heads());
    // The pause: the first report 1.5 s after the serial read.
    let first = b.sent[0].0 - b.serial_at.unwrap();
    assert!((1524..=1532).contains(&first), "{first}");
    let l = b.host.learned();
    assert_eq!(l.mac, Some([0xE4, 0x17, 0xD8, 0xA5, 0x95, 0xD3]));
    let info = l.info.unwrap();
    assert_eq!((info.firmware, info.kind), ([0x03, 0x48], 3));
    assert_eq!(l.imu_cal.unwrap().as_slice(), hex(IMU_CAL));
    assert!(l.stick_cal.is_some(), "the 8BitDo's calibration is valid");
    assert_eq!(&l.product[..usize::from(l.product_len)], b"Pro Controller");
    let c = *b.host.counts();
    assert_eq!(c.attempts, 1);
    // `21 21` has one try and no reply: no resend.
    assert_eq!(c.resends, 0);
    assert!((80..=90).contains(&b.host.rate(b.now)), "{}", c.rate);
    assert_eq!(c.gaps, 0);
    let (f, _) = b.host.last().unwrap();
    assert_eq!(f.imu[0].gyro, [-2, -19, -19]);
    // (raw - 0x7F0) * 32767 / 0x7F0 on each axis.
    assert_eq!(b.host.sticks(), Some([161, 483, -161, 1080]));
    assert_eq!(b.host.step(), None);
}

/// A receiver that answers every step but never streams: the handshake
/// stops with `no-stream`, starts again after the back-off, and gives up
/// after [`MAX_ATTEMPTS`].
#[test]
fn a_receiver_that_never_streams() {
    let mut b = Bench::new(ULTIMATE);
    b.run(3000);
    assert_eq!(b.host.phase(), Phase::WaitStream);
    b.run(4000);
    assert_eq!(b.host.phase(), Phase::Stopped(Stop::NoStream));
    assert_eq!(b.host.step().unwrap().code(), 0x3000);
    assert_eq!(b.host.learned().mac, Some([0xE4, 0x17, 0xD8, 0x80, 0x3D, 0xFB]));
    b.run(30_000);
    assert_eq!(b.host.counts().attempts, MAX_ATTEMPTS);
    assert_eq!(b.host.phase(), Phase::Stopped(Stop::NoStream));
    let sends = b.sent.len();
    assert_eq!(
        sends,
        handshake_heads().len() * usize::from(MAX_ATTEMPTS),
        "each attempt sends the whole handshake once"
    );
    b.run(60_000);
    assert_eq!(b.sent.len(), sends, "no more tries");
    b.host.detach();
    assert_eq!(b.host.phase(), Phase::Stopped(Stop::Detached));
    assert_eq!(b.host.next(70_000), None);
}

/// No serial read, no replies (both receivers hold them): `80 01` goes 3
/// times and is skipped, `80 02` goes 3 times, then the host waits at it
/// (2026-11-12: a first command does not stop the handshake).
#[test]
fn the_held_replies() {
    let mut b = Bench::new(PRO3);
    b.serial_fails = true;
    b.run(3500);
    assert_eq!(b.host.phase(), Phase::Waiting);
    assert_eq!(b.host.step().unwrap().code(), 0x8002);
    assert_eq!(b.strings, [1, 2, 3, 3], "the serial read goes twice");
    let want: Vec<Vec<u8>> = ["00 00", "00 00", "80 05", "00 00", "80 01", "80 01", "80 01", "80 02", "80 02", "80 02"]
        .iter()
        .map(|h| hex(h))
        .collect();
    assert_eq!(b.heads(2), want);
    assert_eq!(b.host.learned().mac, None);
}

/// The Linux bind just after the plug-in: no reply to `03 30` at first.
/// The subcommand goes again 200 ms later, up to 3 times.
#[test]
fn a_late_report_mode_reply() {
    let mut b = Bench::new(Receiver { ignore_report_mode: 2, ..PRO3 });
    b.run(5000);
    assert_eq!(b.host.phase(), Phase::Streaming);
    let modes: Vec<(u32, u8)> =
        b.sent.iter().filter(|(_, r)| r[0] == 0x01 && r[10] == 0x03).map(|(t, r)| (*t, r[1])).collect();
    // Three tries of the first, then the second `03 30` of the order.
    assert_eq!(modes.len(), 4);
    assert!(modes[..3].windows(2).all(|w| (200..=208).contains(&(w[1].0 - w[0].0))), "{modes:?}");
    assert_eq!(b.host.counts().resends, 2);
    // Each try has its own counter value; `48 00` skips 5 after them.
    assert_eq!(modes[..3].iter().map(|m| m.1).collect::<Vec<_>>(), [0, 1, 2]);
    let vib = b.sent.iter().find(|(_, r)| r[0] == 0x01 && r[10] == 0x48).unwrap();
    assert_eq!(vib.1[1], 8);
    // Three ignored: the handshake stops at `03 30`.
    let mut b = Bench::new(Receiver { ignore_report_mode: 3, ..PRO3 });
    b.run(3000);
    assert_eq!(b.host.phase(), Phase::Stopped(Stop::NoReply));
    assert_eq!(b.host.step().unwrap().code(), 0x0103);
    // The next attempt, after the back-off, streams (its `03 30` is the
    // fourth).
    b.run(9000);
    assert_eq!(b.host.phase(), Phase::Streaming);
    assert_eq!(b.host.counts().attempts, 2);
}

/// A repeated `81 02` does not move the handshake.
#[test]
fn a_repeated_81_02_changes_nothing() {
    let mut b = Bench::new(PRO3);
    // Until the device info went.
    while !b.sent.iter().any(|(_, r)| r[0] == 0x01 && r[10] == 0x02) {
        b.run(b.now + 8);
    }
    let step = b.host.step().unwrap().code();
    for _ in 0..5 {
        b.host.input(&r64(&hex("81 02")), b.now);
    }
    assert_eq!(b.host.step().unwrap().code(), step);
    b.run(5000);
    assert_eq!(b.host.phase(), Phase::Streaming);
    assert_eq!(b.handshake().len(), handshake_heads().len(), "the handshake once");
}

/// The rumble while streaming: a report each 64 ms (neutral too), and a
/// change at once.
#[test]
fn the_rumble() {
    let mut b = Bench::new(PRO3);
    // A rumble before the stream waits for it.
    let buzz = rumble_bytes(68, 68);
    b.host.set_rumble(buzz);
    b.run(4000);
    assert_eq!(b.host.phase(), Phase::Streaming);
    let rumbles = |b: &Bench| {
        b.sent
            .iter()
            .filter(|(_, r)| r[0] == 0x10 && r[2..10] != CONNECT_BUZZ && r[2..10] != CONNECT_BUZZ_RIGHT)
            .cloned()
            .collect::<Vec<_>>()
    };
    let first = rumbles(&b);
    assert!(!first.is_empty());
    assert_eq!(&first[0].1[2..10], &buzz);
    assert_eq!(first[0].1.len(), 10);
    assert_eq!(first[0].1[1], 9, "the counter goes on after the handshake");
    // One each 64 ms (the polls are 8 ms apart).
    let start = b.now;
    let before = rumbles(&b).len();
    b.run(start + 1024);
    let n = rumbles(&b).len() - before;
    assert_eq!(n, 16, "{n} in 1024 ms at {RUMBLE_PERIOD_MS} ms");
    // A change goes at once.
    b.host.set_rumble(NEUTRAL_RUMBLE);
    let before = rumbles(&b).len();
    b.run(b.now + 8);
    let after = rumbles(&b);
    assert_eq!(after.len(), before + 1);
    assert_eq!(&after[before].1[2..10], &NEUTRAL_RUMBLE);
    // Neutral goes on each 64 ms too (the Switch's keepalive).
    b.run(b.now + 1024);
    assert_eq!(rumbles(&b).len(), before + 1 + 16);
    assert!(rumbles(&b)[before..].iter().all(|(_, r)| r[2..10] == NEUTRAL_RUMBLE));
    assert_eq!(b.host.counts().rumbles as usize, rumbles(&b).len());
}

#[test]
fn a_detach_in_the_handshake() {
    let mut b = Bench::new(PRO3);
    b.run(1600);
    assert_eq!(b.host.phase(), Phase::Usb);
    b.host.detach();
    assert_eq!(b.host.phase(), Phase::Stopped(Stop::Detached));
    assert_eq!(b.host.next(10_000), None, "no restart after a detach");
}

#[test]
fn gaps_and_the_rate() {
    let mut b = Bench::new(PRO3);
    b.run(4000);
    let gaps = b.host.counts().gaps;
    // The stream stops for 100 ms, then goes on.
    b.streaming = false;
    b.run(b.now + 100);
    b.streaming = true;
    b.next_full = b.now;
    b.run(b.now + 100);
    assert_eq!(b.host.counts().gaps, gaps + 1);
    // No report for a second: the rate is 0.
    b.streaming = false;
    b.run(b.now + 1100);
    assert_eq!(b.host.rate(b.now), 0);
    const { assert!(GAP_MS < 100 && STREAM_MS > 0 && BACK_OFF_MS > 0) };
}

/// A full report while the handshake stopped (a lost reply): streaming
/// after all.
#[test]
fn a_stream_after_a_stop() {
    let mut b = Bench::new(Receiver { ignore_report_mode: 3, ..PRO3 });
    b.run(3000);
    assert_eq!(b.host.phase(), Phase::Stopped(Stop::NoReply));
    b.host.input(&r64(&hex(FULL_REST)), b.now);
    assert_eq!(b.host.phase(), Phase::Streaming);
}

#[test]
fn the_step_codes() {
    let codes: Vec<u16> = STEPS.iter().map(padii_identity::switch_pro::host::Step::code).collect();
    assert_eq!(
        codes,
        [
            0x0301, 0x0302, 0x0303, 0x0000, 0x0000, 0x8005, 0x0000, 0x8001, 0x8002, 0x0103, 0x8004, 0x0148, 0x0102,
            0x0108, 0x0110, 0x0110, 0x0101, 0x0103, 0x0104, 0x0110, 0x0110, 0x0110, 0x0110, 0x0110, 0x0140, 0x0148,
            0x0121, 0x1000, 0x0130, 0x1000, 0x3000
        ]
    );
}

// --- an unprompted status reply (2026-11-09) ----------------------------------

/// A genuine wired Pro Controller: an unprompted `81 01` at the attach
/// gives the MAC; the handshake runs in full (`80 01` too) and streams.
#[test]
fn a_genuine_pro_controller_streams() {
    let mut b = Bench::new(GENUINE_PRO);
    b.run(4000);
    assert_eq!(b.host.phase(), Phase::Streaming);
    assert_eq!(b.strings, [1, 2, 3]);
    assert_eq!(b.host.learned().mac, Some([0x98, 0xB6, 0xE9, 0xAB, 0xCD, 0xEF]));
    let heads: Vec<Vec<u8>> = b.handshake().iter().map(|r| head(r)).collect();
    assert_eq!(heads, handshake_heads());
    let c = b.host.counts();
    assert_eq!((c.attempts, c.resends), (1, 0));
}

/// The Adapter 2's placeholder (no controller linked; it takes the OUT
/// reports and answers nothing): the host waits at `80 02` and sends it
/// again, one try each [`WAIT_RETRY_MS`] after its timeout, with no
/// attempt limit and no new string reads (2026-11-12). The detach ends
/// it.
#[test]
fn the_adapter2_placeholder_waits_at_80_02() {
    let mut b = Bench::new(ADAPTER2_PLACEHOLDER);
    b.run(3500);
    assert_eq!(b.host.phase(), Phase::Waiting);
    assert_eq!(b.host.step().unwrap().code(), 0x8002);
    assert_eq!(b.strings, [1, 2, 3]);
    assert_eq!(b.host.learned().mac, Some([0x98, 0xB6, 0xE9, 0x12, 0x34, 0x56]), "the adapter's own MAC");
    let tries = |b: &Bench| b.sent.iter().filter(|(_, r)| r[..2] == [0x80, 0x02]).map(|(t, _)| *t).collect::<Vec<_>>();
    assert_eq!(tries(&b).len(), 3);
    b.run(60_000);
    let t = tries(&b);
    // After the first three: one try each 1 s after the reply's timeout.
    let pace = WAIT_RETRY_MS + REPLY_MS;
    assert!(t[2..].windows(2).all(|w| (pace..=pace + 8).contains(&(w[1] - w[0]))), "{t:?}");
    assert!(t.len() >= 3 + 45, "{}", t.len());
    assert_eq!(b.host.phase(), Phase::Waiting);
    assert_eq!(b.host.counts().attempts, 1, "no restart");
    assert_eq!(b.strings, [1, 2, 3], "no new string reads");
    b.host.detach();
    assert_eq!(b.host.phase(), Phase::Stopped(Stop::Detached));
    assert_eq!(b.host.next(70_000), None);
}

/// The Adapter 2 with no linked controller, as in the stage 2 capture
/// (T8): it takes no OUT report. The first `00 00` is not taken: the host
/// waits at it and tries it once each [`WAIT_RETRY_MS`], for as long as
/// the adapter stays. A sync makes the adapter detach and attach again:
/// the new attach's host runs the whole handshake and streams.
#[test]
fn the_adapter2_with_no_link_waits_then_streams_after_its_new_attach() {
    let mut b = Bench::new(ADAPTER2_UNLINKED);
    b.run(1600);
    assert_eq!(b.host.phase(), Phase::Waiting);
    assert_eq!(b.host.step().unwrap().code(), 0x0000);
    assert_eq!(b.refused.len(), 1, "one try, then the wait");
    b.run(30_000);
    assert_eq!(b.host.phase(), Phase::Waiting);
    assert!(b.sent.is_empty());
    let t: Vec<u32> = b.refused.iter().map(|(t, _)| *t).collect();
    assert!(t.windows(2).all(|w| (WAIT_RETRY_MS..=WAIT_RETRY_MS + 8).contains(&(w[1] - w[0]))), "{t:?}");
    assert!(b.refused.iter().all(|(_, r)| r[..] == [0, 0]), "the same step");
    let c = *b.host.counts();
    assert_eq!(c.attempts, 1);
    assert_eq!(c.send_failures as usize, b.refused.len());
    assert_eq!(b.strings, [1, 2, 3]);
    // The sync: the adapter detaches, then attaches with its controller.
    b.host.detach();
    let mut b = Bench::new(ADAPTER2_LINKED);
    b.run(4000);
    assert_eq!(b.host.phase(), Phase::Streaming);
    let heads: Vec<Vec<u8>> = b.handshake().iter().map(|r| head(r)).collect();
    assert_eq!(heads, handshake_heads());
}

/// The wait ends when the device answers: the placeholder starts to
/// answer while the host waits at `80 02`; the next try gets `81 02` and
/// the handshake goes on to the stream. A report of the device in the
/// wait (an unprompted `81 01`) makes the next try go at once.
#[test]
fn the_wait_ends_when_the_device_answers() {
    let mut b = Bench::new(ADAPTER2_PLACEHOLDER);
    b.run(3500);
    assert_eq!(b.host.phase(), Phase::Waiting);
    assert_eq!(b.host.next(b.now), None, "the next try waits");
    b.host.input(&r64(&hex(ADAPTER2_STATUS)), b.now);
    b.dev.placeholder = false;
    b.dev.streams = true;
    let before = b.sent.len();
    b.run(b.now + 8);
    assert_eq!(b.heads(2)[before..], [vec![0x80, 0x02]], "at once");
    b.run(b.now + 5000);
    assert_eq!(b.host.phase(), Phase::Streaming);
    assert_eq!(b.host.counts().attempts, 1);
    // The subcommands went once each.
    let after: Vec<Vec<u8>> = b.handshake().iter().map(|r| head(r)).filter(|h| h[0] == 0x01).collect();
    let want: Vec<Vec<u8>> = handshake_heads().into_iter().filter(|h| h[0] == 0x01).collect();
    assert_eq!(after, want);
    assert!(FIRST_COMMANDS < STEPS.len() && STEPS[FIRST_COMMANDS].code() == 0x8002);
}

/// After `80 02`, a needed step with no reply stops the handshake as
/// before: the wait is for the first commands only.
#[test]
fn a_later_step_still_stops() {
    let mut b = Bench::new(Receiver { ignore_report_mode: 9, ..PRO3 });
    b.run(3000);
    assert_eq!(b.host.phase(), Phase::Stopped(Stop::NoReply));
    assert_eq!(b.host.step().unwrap().code(), 0x0103);
}

/// The Adapter 2 with a linked controller: silent after the serial read;
/// `80 01` gets the status reply, and it streams.
#[test]
fn the_adapter2_linked_streams() {
    let mut b = Bench::new(ADAPTER2_LINKED);
    b.run(4000);
    assert_eq!(b.host.phase(), Phase::Streaming);
    assert_eq!(b.strings, [1, 2, 3], "the serial read first, as for the receivers");
    let heads: Vec<Vec<u8>> = b.handshake().iter().map(|r| head(r)).collect();
    assert_eq!(heads, handshake_heads());
    assert_eq!(b.host.learned().mac, Some([0x98, 0xB6, 0xE9, 0x12, 0x34, 0x56]), "the reply to 80 01");
    assert_eq!(b.host.counts().attempts, 1);
}

/// The carried session (2026-11-09): a host after the pad's restart goes
/// on with what the host before it learned. No handshake report goes: the
/// first full report makes it stream, and one rumble report goes at once
/// with the counter that the host before left.
#[test]
fn a_carried_session_streams_with_no_handshake() {
    let mut b = Bench::new(PRO3);
    b.run(4000);
    assert_eq!(b.host.phase(), Phase::Streaming);
    let (learned, counter) = (*b.host.learned(), b.host.counter());
    // The restart: a new host, the receiver streams on.
    let start = b.now + 500;
    b.host = Host::resume(start, learned, counter);
    b.now = start;
    b.next_full = start + 4;
    b.sent.clear();
    b.strings.clear();
    assert_eq!(b.host.phase(), Phase::WaitStream);
    assert_eq!(b.host.step().unwrap().code(), 0x3000);
    let l = b.host.learned();
    assert_eq!(l.mac, Some([0xE4, 0x17, 0xD8, 0xA5, 0x95, 0xD3]));
    assert!(l.stick_cal.is_some(), "made again from the raw bytes");
    b.run(start + 40);
    assert_eq!(b.host.phase(), Phase::Streaming);
    assert!(b.strings.is_empty());
    assert_eq!(b.heads(2), [vec![0x10, counter]], "one neutral rumble, the counter goes on");
    assert_eq!(&b.sent[0].1[2..10], &NEUTRAL_RUMBLE);
    assert_eq!(b.host.sticks(), Some([161, 483, -161, 1080]));
    assert_eq!(b.host.counts().attempts, 1);
}

/// A carried session whose device does not stream: after [`STREAM_MS`]
/// the host stops, and the handshake starts again after the back-off, on
/// the same USB session.
#[test]
fn a_carried_session_with_no_stream_starts_the_handshake_again() {
    let mut b = Bench::new(Receiver { gate_open: true, ..PRO3 });
    b.host = Host::resume(0, padii_identity::switch_pro::host::Learned::default(), 3);
    b.run(STREAM_MS + 8);
    assert_eq!(b.host.phase(), Phase::Stopped(Stop::NoStream));
    b.run(STREAM_MS + BACK_OFF_MS + 3500);
    assert_eq!(b.strings, [1, 2, 3]);
    assert_eq!(b.host.phase(), Phase::Streaming);
    assert_eq!(b.host.counts().attempts, 2);
}

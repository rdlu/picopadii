//! The Switch Pro host (M6 part 3, 2026-11-07): the decoder and the
//! handshake against the bytes of the 8BitDo receivers.
//!
//! The sources of the golden bytes:
//!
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

use pad_identity::switch_pro::decode::{self, DEFAULT_STICK_CAL, ImuCal, ImuSample, StickCal};
use pad_identity::switch_pro::host::{
    BACK_OFF_MS, GAP_MS, Host, MAX_ATTEMPTS, Out, Phase, RUMBLE_PERIOD_MS, STEPS, STREAM_MS, Stop,
};
use pad_identity::switch_pro::{NEUTRAL_RUMBLE, REPORT_LEN, button, rumble_bytes};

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
/// The subcommand acks of the capture: `03 30`, `48 01`, `40 01`, `30 01`,
/// `38 01` (the last one after the home light: byte 2 `71`).
const ACK_03: &str = "21 22 40 00 00 00 df 67 79 c0 27 75 09 80 03";
const ACK_48: &str = "21 26 40 00 00 00 ee 07 79 aa f7 74 09 80 48";
const ACK_40: &str = "21 20 40 00 00 00 dd e7 78 aa 07 75 0b 80 40";
const ACK_30: &str = "21 2a 40 00 00 00 e2 47 78 a6 17 75 0a 80 30";
const ACK_38: &str = "21 2e 71 00 80 00 9d 57 73 54 28 7c 09 80 38";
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

// --- the handshake -----------------------------------------------------------

/// What a model of a receiver does.
#[derive(Clone, Copy)]
struct Receiver {
    /// Its status reply.
    status: &'static str,
    info: &'static str,
    /// It streams full reports after `03 30` (the Pro 3), or never (the
    /// Ultimate).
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
/// The Adapter 2 with the controller linked: silent, no gate; `80 02` gets
/// `81 02`, and the whole handshake passes.
const ADAPTER2_LINKED: Receiver =
    Receiver { status: ADAPTER2_STATUS, gate_open: true, status_on_serial: false, ..PRO3 };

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
    strings: Vec<u8>,
    /// The serial read fails (the gate never opens).
    serial_fails: bool,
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
            serial_fails: false,
        }
    }

    fn reply(&mut self, report: &[u8]) {
        if !self.dev.gate_open || self.dev.placeholder {
            return;
        }
        let r = match (report[0], report[1]) {
            (0x80, 0x01) => Some(hex(self.dev.status)),
            // `80 04` gets `81 02` too (the capture).
            (0x80, 0x02 | 0x04) => Some(hex("81 02")),
            (0x80, 0x03) => Some(hex("81 03")),
            (0x01, _) => match report[10] {
                0x02 => Some(hex(self.dev.info)),
                0x10 if report[11] == 0x20 => Some(imu_cal_reply()),
                0x10 => Some(stick_cal_reply()),
                0x03 if self.dev.ignore_report_mode > 0 => {
                    self.dev.ignore_report_mode -= 1;
                    None
                }
                0x03 => {
                    self.streaming = self.dev.streams;
                    self.next_full = self.now + 8;
                    Some(hex(ACK_03))
                }
                0x48 => Some(hex(ACK_48)),
                0x40 => Some(hex(ACK_40)),
                0x30 => Some(hex(ACK_30)),
                0x38 => Some(hex(ACK_38)),
                _ => None,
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
                        if n == 3 && self.dev.status_on_serial {
                            // The gate opens: the status reply 13 ms later.
                            self.dev.gate_open = true;
                            self.queue.push_back(r64(&hex(self.dev.status)));
                        }
                        let s = product_string();
                        self.host.string_read(n, Some(&s), self.now);
                    }
                    Out::Report(r) => {
                        self.sent.push((self.now, r.to_vec()));
                        self.host.sent(true);
                        self.reply(&r);
                    }
                }
            }
            self.now += 8;
        }
    }

    /// The OUT reports that went, as their first `n` bytes.
    fn heads(&self, n: usize) -> Vec<Vec<u8>> {
        self.sent.iter().map(|(_, r)| r[..n].to_vec()).collect()
    }
}

/// The OUT reports of the handshake, in order: the task's sequence, each
/// subcommand with the neutral rumble and the 4-bit counter.
#[test]
fn the_pro3_receiver_streams() {
    let mut b = Bench::new(PRO3);
    b.run(3000);
    assert_eq!(b.host.phase(), Phase::Streaming);
    assert_eq!(b.strings, [1, 2, 3]);
    let rumble = "00 01 40 40 00 01 40 40";
    let sub = |n: u8, rest: &str| {
        let mut v = vec![0x01, n];
        v.extend(hex(rumble));
        v.extend(hex(rest));
        v
    };
    // The order of hid-nintendo (the usbmon capture of its bind; its
    // source for the lights): no `80 01`.
    let expected = [
        hex("80 02"),
        hex("80 03"),
        hex("80 02"),
        hex("80 04"),
        sub(0, "02"),
        sub(1, "10 3d 60 00 00 19"),
        sub(2, "10 20 60 00 00 18"),
        sub(3, "40 01"),
        sub(4, "03 30"),
        sub(5, "48 01"),
        sub(6, "30 01"),
        sub(7, "38 01 f0 ff 11 11"),
    ];
    assert_eq!(b.sent.len(), expected.len(), "{:02x?}", b.heads(12));
    for ((_, got), want) in b.sent.iter().zip(&expected) {
        assert_eq!(got.len(), REPORT_LEN, "64 bytes, zero-padded");
        assert_eq!(&got[..want.len()], want.as_slice());
        assert!(got[want.len()..].iter().all(|&x| x == 0));
    }
    let l = b.host.learned();
    assert_eq!(l.mac, Some([0xE4, 0x17, 0xD8, 0xA5, 0x95, 0xD3]));
    let info = l.info.unwrap();
    assert_eq!((info.firmware, info.kind), ([0x03, 0x48], 3));
    assert_eq!(l.imu_cal.unwrap().as_slice(), hex(IMU_CAL));
    assert!(l.stick_cal.is_some(), "the 8BitDo's calibration is valid");
    assert_eq!(&l.product[..usize::from(l.product_len)], b"Pro Controller");
    // The stream: one full report each 12 ms, about 83 a second.
    let c = *b.host.counts();
    assert_eq!(c.attempts, 1);
    assert_eq!(c.resends, 0);
    // The model catches up the reports that the replies delayed: a little
    // more than 83 in the first second.
    assert!((80..=90).contains(&b.host.rate(b.now)), "{}", c.rate);
    assert_eq!(c.gaps, 0);
    let (f, _) = b.host.last().unwrap();
    assert_eq!(f.imu[0].gyro, [-2, -19, -19]);
    // (raw - 0x7F0) * 32767 / 0x7F0 on each axis.
    assert_eq!(b.host.sticks(), Some([161, 483, -161, 1080]));
    assert_eq!(b.host.step(), None);
}

/// The Ultimate receiver answers every step but never streams: the
/// handshake stops with `no-stream`, starts again after the back-off, and
/// gives up after [`MAX_ATTEMPTS`].
#[test]
fn the_ultimate_receiver_never_streams() {
    let mut b = Bench::new(ULTIMATE);
    b.run(1000);
    assert_eq!(b.host.phase(), Phase::WaitStream);
    b.run(2000);
    assert_eq!(b.host.phase(), Phase::Stopped(Stop::NoStream));
    assert_eq!(b.host.step().unwrap().code(), 0x3000);
    assert_eq!(b.host.learned().mac, Some([0xE4, 0x17, 0xD8, 0x80, 0x3D, 0xFB]));
    b.run(20_000);
    assert_eq!(b.host.counts().attempts, MAX_ATTEMPTS);
    assert_eq!(b.host.phase(), Phase::Stopped(Stop::NoStream));
    let sends = b.sent.len();
    assert_eq!(sends, 12 * usize::from(MAX_ATTEMPTS), "each attempt sends the whole handshake once");
    b.run(60_000);
    assert_eq!(b.sent.len(), sends, "no more tries");
    // On the S16 it detaches 3.1 s after the serial read.
    b.host.detach();
    assert_eq!(b.host.phase(), Phase::Stopped(Stop::Detached));
    assert_eq!(b.host.next(70_000), None);
}

/// No serial read, no replies (both receivers hold them): `80 02` goes 3
/// times, then the handshake stops at it.
#[test]
fn the_held_replies() {
    let mut b = Bench::new(PRO3);
    b.serial_fails = true;
    b.run(1500);
    assert_eq!(b.host.phase(), Phase::Stopped(Stop::NoReply));
    assert_eq!(b.host.step().unwrap().code(), 0x8002);
    assert_eq!(b.strings, [1, 2, 3, 3], "the serial read goes twice");
    // No status reply after the serial read: on from `80 02` (2026-11-08).
    assert_eq!(b.heads(2), [hex("80 02"), hex("80 02"), hex("80 02")]);
    assert_eq!(b.host.learned().mac, None);
}

/// The Linux bind just after the plug-in: no reply to `03 30` at first.
/// The subcommand goes again 200 ms later, up to 3 times.
#[test]
fn a_late_report_mode_reply() {
    let mut b = Bench::new(Receiver { ignore_report_mode: 2, ..PRO3 });
    b.run(4000);
    assert_eq!(b.host.phase(), Phase::Streaming);
    let modes: Vec<u32> = b.sent.iter().filter(|(_, r)| r[0] == 0x01 && r[10] == 0x03).map(|(t, _)| *t).collect();
    assert_eq!(modes.len(), 3);
    assert!(modes.windows(2).all(|w| (200..=216).contains(&(w[1] - w[0]))), "{modes:?}");
    assert_eq!(b.host.counts().resends, 2);
    // Each try has its own counter value.
    let counters: Vec<u8> = b.sent.iter().filter(|(_, r)| r[0] == 0x01 && r[10] == 0x03).map(|(_, r)| r[1]).collect();
    assert_eq!(counters, [4, 5, 6]);
    // Three ignored: the handshake stops at `03 30`.
    let mut b = Bench::new(Receiver { ignore_report_mode: 3, ..PRO3 });
    b.run(1500);
    assert_eq!(b.host.phase(), Phase::Stopped(Stop::NoReply));
    assert_eq!(b.host.step().unwrap().code(), 0x0103);
    // The next attempt, after the back-off, streams (its `03 30` is the
    // fourth).
    b.run(5000);
    assert_eq!(b.host.phase(), Phase::Streaming);
    assert_eq!(b.host.counts().attempts, 2);
}

/// A repeated `81 02` (a loop on Linux) does not start the burst again.
#[test]
fn a_repeated_81_02_changes_nothing() {
    let mut b = Bench::new(PRO3);
    // Until the device info went.
    while !b.sent.iter().any(|(_, r)| r[0] == 0x01) {
        b.run(b.now + 8);
    }
    let step = b.host.step().unwrap().code();
    let sends = b.sent.len();
    for _ in 0..5 {
        b.host.input(&r64(&hex("81 02")), b.now);
    }
    assert_eq!(b.host.step().unwrap().code(), step);
    b.run(4000);
    assert_eq!(b.host.phase(), Phase::Streaming);
    assert_eq!(b.sent.len(), 12, "the handshake once: {sends} before the 81 02s");
    assert_eq!(b.heads(2).iter().filter(|h| h[0] == 0x80).count(), 4);
}

#[test]
fn the_rumble() {
    let mut b = Bench::new(PRO3);
    // A rumble before the stream waits for it.
    let buzz = rumble_bytes(68, 68);
    b.host.set_rumble(buzz, 0);
    b.run(2000);
    assert_eq!(b.host.phase(), Phase::Streaming);
    let rumbles = |b: &Bench| b.sent.iter().filter(|(_, r)| r[0] == 0x10).cloned().collect::<Vec<_>>();
    let first = rumbles(&b);
    assert!(!first.is_empty());
    assert_eq!(&first[0].1[2..10], &buzz);
    assert_eq!(first[0].1[1], 8, "the counter goes on after the subcommands");
    // While not neutral: one each 50 ms (the polls are 8 ms apart).
    let start = b.now;
    let before = rumbles(&b).len();
    b.run(start + 1000);
    let n = rumbles(&b).len() - before;
    assert!((17..=21).contains(&n), "{n} in 1 s at {RUMBLE_PERIOD_MS} ms");
    // Neutral: once, then nothing.
    b.host.set_rumble(NEUTRAL_RUMBLE, b.now);
    let before = rumbles(&b).len();
    b.run(b.now + 1000);
    let after = rumbles(&b);
    assert_eq!(after.len(), before + 1);
    assert_eq!(&after[before].1[2..10], &NEUTRAL_RUMBLE);
    assert_eq!(b.host.counts().rumbles as usize, after.len());
    // Neutral again: nothing more.
    b.host.set_rumble(NEUTRAL_RUMBLE, b.now);
    b.run(b.now + 200);
    assert_eq!(rumbles(&b).len(), after.len());
}

#[test]
fn a_detach_in_the_handshake() {
    let mut b = Bench::new(PRO3);
    b.run(16);
    assert_eq!(b.host.phase(), Phase::Usb);
    b.host.detach();
    assert_eq!(b.host.phase(), Phase::Stopped(Stop::Detached));
    assert_eq!(b.host.next(10_000), None, "no restart after a detach");
}

#[test]
fn gaps_and_the_rate() {
    let mut b = Bench::new(PRO3);
    b.run(3000);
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

/// A full report while the handshake stopped (a lost `03 30` reply):
/// streaming after all.
#[test]
fn a_stream_after_a_stop() {
    let mut b = Bench::new(Receiver { ignore_report_mode: 3, ..PRO3 });
    b.run(1500);
    assert_eq!(b.host.phase(), Phase::Stopped(Stop::NoReply));
    b.host.input(&r64(&hex(FULL_REST)), b.now);
    assert_eq!(b.host.phase(), Phase::Streaming);
}

#[test]
fn the_step_codes() {
    let codes: Vec<u16> = STEPS.iter().map(pad_identity::switch_pro::host::Step::code).collect();
    assert_eq!(
        codes,
        [
            0x0301, 0x0302, 0x0303, 0x8101, 0x8002, 0x8003, 0x8002, 0x8004, 0x0102, 0x0110, 0x0110, 0x0140, 0x0103,
            0x0148, 0x0130, 0x0138, 0x3000
        ]
    );
}

// --- an unprompted status reply (2026-11-09) ----------------------------------

/// A genuine wired Pro Controller: an unprompted `81 01` at the attach.
/// It is no placeholder (the rule of 2026-11-08 is gone): the handshake
/// runs, the status reply counts as the status step's, and it streams.
#[test]
fn a_genuine_pro_controller_streams() {
    let mut b = Bench::new(GENUINE_PRO);
    b.run(3000);
    assert_eq!(b.host.phase(), Phase::Streaming);
    assert_eq!(b.strings, [1, 2, 3]);
    assert_eq!(b.host.learned().mac, Some([0x98, 0xB6, 0xE9, 0xAB, 0xCD, 0xEF]));
    let usb: Vec<Vec<u8>> = b.heads(2).into_iter().filter(|h| h[0] == 0x80).collect();
    assert_eq!(usb, [hex("80 02"), hex("80 03"), hex("80 02"), hex("80 04")]);
    // No wait for a second status reply: `80 02` right after the strings.
    assert!(b.sent[0].0 < 50, "{}", b.sent[0].0);
    let c = b.host.counts();
    assert_eq!((c.attempts, c.resends), (1, 0));
}

/// The Adapter 2's placeholder (no controller linked; it answers
/// nothing): the handshake runs and stops at `80 02` with no reply. On
/// Linux it drops at once after an `80 02`; the detach then ends it.
#[test]
fn the_adapter2_placeholder_gets_the_handshake() {
    let mut b = Bench::new(ADAPTER2_PLACEHOLDER);
    b.run(1500);
    assert_eq!(b.host.phase(), Phase::Stopped(Stop::NoReply));
    assert_eq!(b.host.step().unwrap().code(), 0x8002);
    assert_eq!(b.strings, [1, 2, 3]);
    assert_eq!(b.host.learned().mac, Some([0x98, 0xB6, 0xE9, 0x12, 0x34, 0x56]), "the adapter's own MAC");
    b.host.detach();
    assert_eq!(b.host.phase(), Phase::Stopped(Stop::Detached));
}

/// The Adapter 2 with a linked controller: silent after the serial read.
/// The status step ends at its timeout; the handshake goes on from `80
/// 02` and streams.
#[test]
fn the_adapter2_linked_streams_from_80_02() {
    let mut b = Bench::new(ADAPTER2_LINKED);
    b.run(3000);
    assert_eq!(b.host.phase(), Phase::Streaming);
    assert_eq!(b.strings, [1, 2, 3], "the serial read first, as for the receivers");
    let usb: Vec<Vec<u8>> = b.heads(2).into_iter().filter(|h| h[0] == 0x80).collect();
    assert_eq!(usb, [hex("80 02"), hex("80 03"), hex("80 02"), hex("80 04")]);
    // `80 02` goes after the status wait.
    let (t, _) = b.sent[0];
    assert!(t >= 200, "{t}");
    assert_eq!(b.host.learned().mac, None, "no status reply");
    assert_eq!(b.host.counts().attempts, 1);
}

/// The receivers: the serial read, `81 01`, then `80 02`, at once after
/// the enumeration (`the_pro3_receiver_streams` checks each report).
#[test]
fn the_receivers_keep_their_order() {
    for dev in [PRO3, ULTIMATE] {
        let mut b = Bench::new(dev);
        b.run(1000);
        assert_eq!(b.strings, [1, 2, 3]);
        assert_eq!(&b.heads(2)[..2], [hex("80 02"), hex("80 03")]);
        assert!(b.sent[0].0 < 50);
    }
}

/// The carried session (2026-11-09): a host after the pad's restart goes
/// on with what the host before it learned. No handshake report goes: the
/// first full report makes it stream, and one neutral rumble goes with the
/// counter that the host before left.
#[test]
fn a_carried_session_streams_with_no_handshake() {
    let mut b = Bench::new(PRO3);
    b.run(3000);
    assert_eq!(b.host.phase(), Phase::Streaming);
    let (learned, counter) = (*b.host.learned(), b.host.counter());
    assert_eq!(counter, 8, "eight subcommands went");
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
    b.run(start + 100);
    assert_eq!(b.host.phase(), Phase::Streaming);
    assert!(b.strings.is_empty());
    assert_eq!(b.heads(2), [vec![0x10, 8]], "one neutral rumble, the counter goes on");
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
    b.host = Host::resume(0, pad_identity::switch_pro::host::Learned::default(), 3);
    b.run(STREAM_MS + 8);
    assert_eq!(b.host.phase(), Phase::Stopped(Stop::NoStream));
    b.run(STREAM_MS + BACK_OFF_MS + 2500);
    assert_eq!(b.strings, [1, 2, 3]);
    assert_eq!(b.host.phase(), Phase::Streaming);
    assert_eq!(b.host.counts().attempts, 2);
}

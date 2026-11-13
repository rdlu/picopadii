//! The host port's receive path (the vendored rp-pio-usb-host,
//! `rx_driver.rs` and `rx_pio.rs`; design §10.3.7, the bad CRC).
//!
//! 1. **The CRC16 check.** The receive loop updates a CRC16 with each
//!    byte after the PID, and at the EOP compares it with a residue. The
//!    expected values come from the CRC catalogue's CRC-16/USB (check
//!    `0xB4C8` for the ASCII bytes "123456789", residue `0xB001`; the
//!    USB CRC paper gives the residue as `1000000000001101`, sent first
//!    to last, which is `0xB001` read LSB first) and from USB analyser
//!    captures (`tests/pio_usb.rs`): `80 06 00 01 00 00 40 00` has the
//!    CRC16 bytes `DD 94`.
//! 2. **A cycle model of the two receive programs** (`rx_pio.rs`): the
//!    edge detector at 96 MHz, with the fractional divider of
//!    `tests/pio_clock.rs`, and the NRZI decoder at clk_sys. The model
//!    comes from the programs' text and the RP2040 datasheet (the PIO:
//!    one instruction a cycle, the delay cycles, an IRQ flag seen in the
//!    next cycle; the GPIO: two clk_sys cycles of input synchroniser, the
//!    input inversion), not from the code under test. The device's packet
//!    comes from the USB 2.0 rules (§7.1.8 NRZI, §7.1.9 bit stuffing; the
//!    EOP is two bit times of SE0, then J).
//!
//! The surveys (`--ignored`) print the limits of the model: the skew
//! between D+ and D- and the jitter of the edges that the receive path
//! takes at 96, 120, 132 and 144 MHz (design §10.3.7 has the numbers).

use pad_rp_host_tests::pio_usb::{
    CRC16_RESIDUE, USB_PID_DATA0, USB_PID_DATA1, USB_SYNC, clkdiv_bits, crc16, crc16_update,
};

/// The CRC-16/USB of `data`, bit by bit (USB 2.0 §8.3.5: the polynomial
/// x¹⁶ + x¹⁵ + x² + 1, `0x8005`, here reflected as `0xA001`; all ones at
/// the start; the remainder inverted).
fn reference_crc16(data: &[u8]) -> u16 {
    let mut c: u16 = 0xFFFF;
    for &b in data {
        c ^= u16::from(b);
        for _ in 0..8 {
            c = if c & 1 != 0 { (c >> 1) ^ 0xA001 } else { c >> 1 };
        }
    }
    !c
}

/// The receive loop's decision at the EOP (`rx_driver.rs`, `receive`):
/// four bytes or more, the running CRC16 of the bytes after the PID at
/// the residue, and a DATA0 or DATA1 PID. `packet` is `[SYNC, PID,
/// payload…, CRC16]` as the decoder gave it.
fn valid_data(packet: &[u8]) -> bool {
    let mut crc: u16 = 0xFFFF;
    for &b in packet.iter().skip(2) {
        crc = crc16_update(crc, b);
    }
    packet.len() >= 4 && crc == CRC16_RESIDUE && (packet[1] == USB_PID_DATA0 || packet[1] == USB_PID_DATA1)
}

/// A device's DATA packet: SYNC, the PID, the payload, its CRC16 (low
/// byte first, USB 2.0 §8.3.5.2).
fn data_packet(pid: u8, payload: &[u8]) -> Vec<u8> {
    let mut p = vec![USB_SYNC, pid];
    p.extend_from_slice(payload);
    p.extend_from_slice(&crc16(payload).to_le_bytes());
    p
}

/// Bytes with long runs of ones and of zeros, as an IMU report has (a
/// linear congruential generator; the same bytes in each run).
fn report_bytes(seed: u32, n: usize) -> Vec<u8> {
    let mut s = seed;
    (0..n)
        .map(|_| {
            s = s.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (s >> 16) as u8
        })
        .collect()
}

// --- 1. The CRC16 check ---------------------------------------------------------

#[test]
fn the_crc16_has_the_catalogue_values() {
    assert_eq!(reference_crc16(b"123456789"), 0xB4C8);
    assert_eq!(crc16(b"123456789"), 0xB4C8);
    // The table of the driver against the bit-by-bit CRC.
    for b in 0..=255u8 {
        assert_eq!(crc16(&[b]), reference_crc16(&[b]), "{b:02x}");
    }
    // The capture.
    assert_eq!(crc16(&[0x80, 0x06, 0x00, 0x01, 0x00, 0x00, 0x40, 0x00]).to_le_bytes(), [0xDD, 0x94]);
}

#[test]
fn the_receive_residue_is_the_catalogue_residue() {
    assert_eq!(CRC16_RESIDUE, 0xB001);
    // The capture's packet as the decoder gives it.
    assert!(valid_data(&[USB_SYNC, USB_PID_DATA0, 0x80, 0x06, 0x00, 0x01, 0x00, 0x00, 0x40, 0x00, 0xDD, 0x94]));
    // A zero-length packet: the CRC16 of no bytes is 0000.
    assert!(valid_data(&[USB_SYNC, USB_PID_DATA1, 0x00, 0x00]));
    for len in [1, 8, 9, 49, 63, 64] {
        assert!(valid_data(&data_packet(USB_PID_DATA1, &report_bytes(len as u32, len))), "{len}");
    }
}

#[test]
fn each_bad_packet_fails_the_check() {
    let good = data_packet(USB_PID_DATA0, &report_bytes(7, 64));
    // Each one-bit error in the payload or the CRC16 (a CRC16 finds each
    // one).
    for i in 2..good.len() {
        for bit in 0..8 {
            let mut p = good.clone();
            p[i] ^= 1 << bit;
            assert!(!valid_data(&p), "byte {i}, bit {bit}");
        }
    }
    // A packet that lost its last bytes (an early EOP) or got one more.
    for keep in 2..good.len() {
        assert!(!valid_data(&good[..keep]), "{keep} bytes");
    }
    let mut longer = good.clone();
    longer.push(0x00);
    assert!(!valid_data(&longer));
    // A handshake (NAK, `5A`) or a wrong PID with a good CRC16 is no data.
    let mut nak = good.clone();
    nak[1] = 0x5A;
    assert!(!valid_data(&nak));
    assert!(!valid_data(&[USB_SYNC, 0x5A]));
}

// --- 2. The cycle model of the receive programs ------------------------------

/// A level of the line (USB 2.0 §7.1.7, full speed: J is D+ high).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Level {
    J,
    K,
    Se0,
}

impl Level {
    /// D+ and D- of the level.
    const fn lines(self) -> (bool, bool) {
        match self {
            Self::J => (true, false),
            Self::K => (false, true),
            Self::Se0 => (false, false),
        }
    }
    const fn dp(self) -> bool {
        self.lines().0
    }
    const fn dm(self) -> bool {
        self.lines().1
    }
}

/// The levels of `bytes` on the line, one for each bit time: LSB first,
/// a stuffed zero after six ones from the SYNC on (§7.1.9), NRZI from
/// the idle J (a zero changes the level, §7.1.8); then the EOP, two bit
/// times of SE0 and one of J.
fn levels(bytes: &[u8]) -> Vec<Level> {
    let mut out = Vec::new();
    let mut level = Level::J;
    let mut ones = 0;
    let put = |bit: bool, out: &mut Vec<Level>, level: &mut Level| {
        if !bit {
            *level = if *level == Level::J { Level::K } else { Level::J };
        }
        out.push(*level);
    };
    for &b in bytes {
        for i in 0..8 {
            let bit = (b >> i) & 1 == 1;
            put(bit, &mut out, &mut level);
            ones = if bit { ones + 1 } else { 0 };
            if ones == 6 {
                put(false, &mut out, &mut level);
                ones = 0;
            }
        }
    }
    out.extend([Level::Se0, Level::Se0, Level::J]);
    out
}

/// The delay of each line's edges on the way to the RP2040's pins, in ns,
/// for a rise and a fall: the skew between D+ and D- (a cable, a hub, the
/// device's driver, the pins' thresholds). And a jitter: each edge of
/// each line moves by a random time from `-jitter` to `+jitter` ns (the
/// same random times for the same `seed`).
#[derive(Clone, Copy, Debug, Default)]
struct Skew {
    dp_rise: f64,
    dp_fall: f64,
    dm_rise: f64,
    dm_fall: f64,
    jitter: f64,
    seed: u32,
}

/// One line (D+ or D-): its level from each time on, from idle.
struct Wire {
    edges: Vec<(f64, bool)>,
    idle: bool,
}

impl Wire {
    fn at(&self, t: f64) -> bool {
        let i = self.edges.partition_point(|&(at, _)| at <= t);
        if i == 0 { self.idle } else { self.edges[i - 1].1 }
    }
}

/// The two lines of a packet whose SOP is at `sop_ns`, with bits of
/// `bit_ns`.
fn wires(levels: &[Level], sop_ns: f64, bit_ns: f64, skew: Skew) -> (Wire, Wire) {
    let mut dp = Wire { edges: Vec::new(), idle: true };
    let mut dm = Wire { edges: Vec::new(), idle: false };
    let (mut was_dp, mut was_dm) = (true, false);
    let mut rng = skew.seed.wrapping_mul(2_654_435_761).wrapping_add(1);
    let mut jitter = || {
        rng = rng.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (f64::from(rng >> 8) / f64::from(1u32 << 24) * 2.0 - 1.0) * skew.jitter
    };
    for (i, l) in levels.iter().enumerate() {
        let t = sop_ns + i as f64 * bit_ns;
        if l.dp() != was_dp {
            dp.edges.push((t + jitter() + if l.dp() { skew.dp_rise } else { skew.dp_fall }, l.dp()));
            was_dp = l.dp();
        }
        if l.dm() != was_dm {
            dm.edges.push((t + jitter() + if l.dm() { skew.dm_rise } else { skew.dm_fall }, l.dm()));
            was_dm = l.dm();
        }
    }
    dp.edges.sort_by(|a, b| a.0.total_cmp(&b.0));
    dm.edges.sort_by(|a, b| a.0.total_cmp(&b.0));
    (dp, dm)
}

/// What the model of the receive programs caught.
#[derive(Debug, Default)]
struct Caught {
    /// The bytes that the decoder pushed before the EOP.
    bytes: Vec<u8>,
    /// The edge detector raised its packet start (`IRQ_RX_START`).
    start: bool,
    /// The edge detector raised its EOP (`IRQ_RX_EOP`).
    eop: bool,
    /// For each decoder sample: the time in the bit, 0 to 1, of the line
    /// that it read (from the SOP, `bit_ns` a bit).
    phases: Vec<f64>,
}

/// One run of the model.
#[derive(Clone, Copy)]
struct Run {
    clk_mhz: u32,
    /// The fraction's sum at the detector's first cycle (0 to 255).
    acc0: u64,
    /// The SOP's time after the detector's start.
    sop_ns: f64,
    bit_ns: f64,
}

/// Runs the edge detector (SM1, at the driver's divider for 96 MHz) and
/// the NRZI decoder (SM2, each clk_sys cycle) until two bit times after
/// the packet's EOP. Both start as `prepare_for_receive` and
/// `start_receive` leave them: the detector at `start`, the decoder at
/// `start` with X at 0.
fn receive(dp: &Wire, dm: &Wire, bits_on_line: usize, run: Run) -> Caught {
    let Run { clk_mhz, acc0, sop_ns, bit_ns } = run;
    let clk_hz = clk_mhz * 1_000_000;
    let div_bits = clkdiv_bits(clk_hz, 96_000_000);
    let ns = sop_ns + (bits_on_line as f64 + 2.0) * bit_ns;
    let tsys = 1e9 / f64::from(clk_hz);
    let (int, frac) = (div_bits >> 8, div_bits & 0xFF);
    let mut caught = Caught::default();
    // The detector.
    let (mut pc1, mut delay1, mut isr1, mut x1) = (1u8, 0u64, 0u32, 0u32);
    let mut next_enable = 0u64;
    let mut acc = acc0;
    // The decoder.
    let (mut pc2, mut x2, mut y2) = (0u8, false, 0u32);
    let (mut bits, mut nbits) = (0u32, 0u32);
    // IRQ 4, the decoder's trigger: set by the detector in one cycle, seen
    // by the decoder in the next.
    let (mut trigger, mut trigger_next) = (false, false);
    let cycles = (ns / tsys) as u64;
    for n in 0..cycles {
        // The input synchroniser: the pins as they were 2 clk_sys cycles
        // ago. Both inputs are inverted.
        let seen = (n as f64 - 2.0) * tsys;
        let inv_dp = !dp.at(seen);
        let inv_dm = !dm.at(seen);
        // SM1: `jmp pin` reads D- (the JMP pin), `in pins` reads D+.
        if n == next_enable && !caught.eop {
            acc += frac;
            next_enable = n + int + acc / 256;
            acc %= 256;
            if delay1 > 0 {
                delay1 -= 1;
            } else {
                match pc1 {
                    0 => caught.eop = true,
                    1 => pc1 = if inv_dm { 1 } else { 2 },
                    2 => {
                        caught.start = true;
                        delay1 = 1;
                        pc1 = 3;
                    }
                    3 => {
                        trigger_next = true;
                        delay1 = 1;
                        pc1 = 4;
                    }
                    4..=9 => {
                        pc1 = if inv_dm {
                            12
                        } else if pc1 == 9 {
                            3
                        } else {
                            pc1 + 1
                        }
                    }
                    10 => {
                        x1 = isr1;
                        delay1 = 1;
                        pc1 = 11;
                    }
                    11 => pc1 = if x1 != 0 { 0 } else { 12 },
                    12 => {
                        isr1 = 0;
                        delay1 = 1;
                        pc1 = 13;
                    }
                    13 => {
                        trigger_next = true;
                        pc1 = 14;
                    }
                    14 => {
                        isr1 = (isr1 << 1) | u32::from(inv_dp);
                        pc1 = 15;
                    }
                    15 => pc1 = if inv_dm { 10 } else { 16 },
                    16 => pc1 = 6,
                    _ => unreachable!(),
                }
            }
        }
        // SM2: `jmp pin` reads D+.
        let mut push = |bit: u32, caught: &mut Caught| {
            bits |= bit << nbits;
            nbits += 1;
            if nbits == 8 {
                caught.bytes.push(bits as u8);
                (bits, nbits) = (0, 0);
            }
        };
        match pc2 {
            0 => {
                y2 = 6;
                pc2 = 1;
            }
            1 => {
                if trigger {
                    trigger = false;
                    pc2 = 2;
                }
            }
            2 => pc2 = if y2 == 0 { 6 } else { 3 },
            3 => {
                if !caught.eop {
                    let phase = ((seen - sop_ns) / bit_ns).rem_euclid(1.0);
                    caught.phases.push(phase);
                }
                pc2 = if inv_dp { 7 } else { 4 };
            }
            4 => pc2 = if x2 { 5 } else { 8 },
            5 => {
                push(0, &mut caught);
                pc2 = 6;
            }
            6 => {
                x2 = !x2;
                pc2 = 0;
            }
            7 => pc2 = if x2 { 8 } else { 5 },
            8 => {
                push(1, &mut caught);
                pc2 = 9;
            }
            9 => {
                assert!(y2 != 0, "the decoder's Y is never 0 here");
                y2 -= 1;
                pc2 = 1;
            }
            _ => unreachable!(),
        }
        if trigger_next {
            trigger = true;
            trigger_next = false;
        }
    }
    caught
}

/// The full-speed bit time, in ns, with the device's clock `ppm` off.
fn bit_ns(ppm: f64) -> f64 {
    1e9 / 12e6 / (1.0 + ppm * 1e-6)
}

/// How the driver takes a reply (`bus.rs`, `in_once`): its counters.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Outcome {
    /// Good data: ACKed and given to the poll.
    Good,
    /// Other bytes with a good CRC16: ACKed and given to the poll. An
    /// early EOP after two zero bytes of the payload gives a packet of no
    /// bytes with the CRC16 `00 00`, which is good.
    OtherData,
    /// No packet start (`Ok(None)`, not counted).
    NoReply,
    /// A DATA PID with a bad CRC16, a short packet or no EOP in time
    /// (`in_bad_crc`).
    BadCrc,
    /// More than 68 bytes before the EOP, or another PID
    /// (`in_bad_packets`).
    BadPacket,
}

/// One packet through the model, as the driver counts it.
fn outcome(packet: &[u8], run: Run, skew: Skew) -> Outcome {
    let lv = levels(packet);
    let (dp, dm) = wires(&lv, run.sop_ns, run.bit_ns, skew);
    let c = receive(&dp, &dm, lv.len(), run);
    if !c.start || c.bytes.len() < 2 {
        return Outcome::NoReply;
    }
    if c.bytes.len() > 68 {
        return Outcome::BadPacket;
    }
    let data = c.bytes[1] == USB_PID_DATA0 || c.bytes[1] == USB_PID_DATA1;
    if c.eop && valid_data(&c.bytes) {
        // The SYNC byte is not checked: a late start reads it in part.
        if c.bytes[1..] == packet[1..] { Outcome::Good } else { Outcome::OtherData }
    } else if data {
        Outcome::BadCrc
    } else {
        Outcome::BadPacket
    }
}

/// The packets of a run: a Switch Pro report of 64 bytes (IMU-like
/// bytes), all zeros (each bit a transition), all ones (each sixth bit
/// stuffed), and a short one.
fn packets() -> Vec<Vec<u8>> {
    vec![
        data_packet(USB_PID_DATA1, &report_bytes(30, 64)),
        data_packet(USB_PID_DATA0, &report_bytes(31, 64)),
        data_packet(USB_PID_DATA0, &[0x00; 64]),
        data_packet(USB_PID_DATA1, &[0xFF; 64]),
        data_packet(USB_PID_DATA1, &[0x7F; 64]),
        data_packet(USB_PID_DATA0, &[0x30, 0x81, 0x91]),
    ]
}

/// How many runs: the surveys take more phases than the tests.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Detail {
    /// The SOP at each half of a clk_sys cycle in one bit time, at three
    /// starts of the divider's fraction.
    Test,
    /// The SOP at each quarter of a clk_sys cycle, at five starts.
    Survey,
}

/// The runs at `clk_mhz`.
fn runs(clk_mhz: u32, ppm: f64, detail: Detail) -> Vec<Run> {
    let tsys = 1e3 / f64::from(clk_mhz);
    let (fractions, steps): (&[u64], usize) = match detail {
        Detail::Test => (&[0, 96, 224], 2),
        Detail::Survey => (&[0, 32, 96, 160, 224], 4),
    };
    let mut out = Vec::new();
    for &acc0 in fractions {
        for k in 0..((83.4 / tsys) as usize * steps) {
            out.push(Run { clk_mhz, acc0, sop_ns: 300.0 + k as f64 * tsys / steps as f64, bit_ns: bit_ns(ppm) });
        }
    }
    out
}

/// The outcomes of every packet at every run that are not good, counted.
fn not_good(clk_mhz: u32, ppm: f64, skew: Skew, detail: Detail) -> Vec<(Outcome, usize)> {
    let mut counts: Vec<(Outcome, usize)> = Vec::new();
    for (i, p) in packets().iter().enumerate() {
        for (k, run) in runs(clk_mhz, ppm, detail).into_iter().enumerate() {
            let seed = u32::try_from(i * 100_000 + k).expect("a few runs");
            let o = outcome(p, run, Skew { seed, ..skew });
            if o == Outcome::Good {
                continue;
            }
            match counts.iter_mut().find(|(k, _)| *k == o) {
                Some((_, n)) => *n += 1,
                None => counts.push((o, 1)),
            }
        }
    }
    counts
}

#[test]
fn the_model_reads_its_own_line() {
    let p = data_packet(USB_PID_DATA1, &report_bytes(30, 64));
    let lv = levels(&p);
    // The SYNC on the line: KJKJKJKK (§8.2).
    assert_eq!(&lv[..8], [Level::K, Level::J, Level::K, Level::J, Level::K, Level::J, Level::K, Level::K]);
    // At 96 MHz (a whole divider) with a clean line.
    let run = Run { clk_mhz: 96, acc0: 0, sop_ns: 300.0, bit_ns: bit_ns(0.0) };
    assert_eq!(outcome(&p, run, Skew::default()), Outcome::Good);
}

/// The fractional divider alone does not make a bad packet: with a
/// clean line, each clock decodes each packet at each phase, also with a
/// device clock at the edge of the full-speed rate (±2500 ppm, USB 2.0
/// §7.1.11).
#[test]
fn the_fractional_divider_alone_loses_no_bit() {
    for mhz in [96, 120, 132, 144] {
        assert_eq!(not_good(mhz, 0.0, Skew::default(), Detail::Test), [], "{mhz} MHz");
    }
    for mhz in [132, 144] {
        for ppm in [-2500.0, 2500.0] {
            assert_eq!(not_good(mhz, ppm, Skew::default(), Detail::Test), [], "{mhz} MHz, {ppm} ppm");
        }
    }
}

/// Where the decoder reads each bit: the earliest and the latest point in
/// the bit, of all its samples at all phases, at `mhz`, clean line.
fn sample_window(mhz: u32, detail: Detail) -> (f64, f64) {
    let (mut lo, mut hi) = (1.0f64, 0.0f64);
    for p in packets() {
        let lv = levels(&p);
        for run in runs(mhz, 0.0, detail) {
            let (dp, dm) = wires(&lv, run.sop_ns, run.bit_ns, Skew::default());
            let c = receive(&dp, &dm, lv.len(), run);
            // The first sample is the SOP's: the detector's start, not an
            // edge.
            for &ph in c.phases.iter().skip(1) {
                lo = lo.min(ph);
                hi = hi.max(ph);
            }
        }
    }
    (lo, hi)
}

/// The decoder reads each bit late in the bit. The detector follows the
/// K-to-J edges of D- only (`pin_went_high`); its trigger comes 3 of its
/// cycles after the edge it saw, and the decoder reads D+ 3 clk_sys
/// cycles after the trigger. At 132 MHz the samples are at 0.65 to 0.81
/// of the bit: the next edge of D+ is 16 to 29 ns away. At 144 MHz they
/// are at 0.59 to 0.73 (22 to 34 ns).
#[test]
fn the_decoder_reads_late_in_the_bit() {
    let (lo, hi) = sample_window(132, Detail::Test);
    assert!(lo > 0.62 && hi < 0.82, "132 MHz: {lo:.3} to {hi:.3}");
    let (lo, hi) = sample_window(144, Detail::Test);
    assert!(lo > 0.56 && hi < 0.75, "144 MHz: {lo:.3} to {hi:.3}");
}

/// A jitter of the edges (each edge of each line moves on its own) loses
/// packets past about ±8 ns at 132 MHz, and most of them are bad CRCs:
/// the payload is the most of a packet. 144 MHz loses fewer.
#[test]
fn a_jitter_of_the_edges_gives_bad_crcs() {
    let jitter = |j: f64| Skew { jitter: j, ..Skew::default() };
    assert_eq!(not_good(132, 0.0, jitter(7.0), Detail::Test), []);
    let count = |v: &[(Outcome, usize)], o: Outcome| v.iter().find(|(k, _)| *k == o).map_or(0, |(_, n)| *n);
    let lost = |v: &[(Outcome, usize)]| v.iter().map(|(_, n)| n).sum::<usize>();
    let at132 = not_good(132, 0.0, jitter(12.0), Detail::Test);
    let at144 = not_good(144, 0.0, jitter(12.0), Detail::Test);
    assert!(count(&at132, Outcome::BadCrc) * 4 > lost(&at132) * 3, "{at132:?}");
    assert!(lost(&at144) * 2 < lost(&at132), "132 MHz {at132:?}, 144 MHz {at144:?}");
}

/// A kind of skew: its name, and the skew at `s` ns.
type SkewKind = (&'static str, fn(f64) -> Skew);

/// The kinds of skew between D+ and D- of the survey.
const SKEWS: [SkewKind; 4] = [
    ("D+ late", |s| Skew { dp_rise: s, dp_fall: s, ..Skew::default() }),
    ("D- late", |s| Skew { dm_rise: s, dm_fall: s, ..Skew::default() }),
    ("D- rises late (SE0 at J to K)", |s| Skew { dm_rise: s, ..Skew::default() }),
    ("D+ rises late (SE0 at K to J)", |s| Skew { dp_rise: s, ..Skew::default() }),
];

/// The largest skew of one kind, in steps of 1 ns to 60, at which every
/// packet is still good; and the outcomes 1 ns over it.
fn skew_limit(mhz: u32, kind: fn(f64) -> Skew) -> (u32, Vec<(Outcome, usize)>) {
    for s in 0..=60u32 {
        let bad = not_good(mhz, 0.0, kind(f64::from(s)), Detail::Survey);
        if !bad.is_empty() {
            return (s.saturating_sub(1), bad);
        }
    }
    (60, Vec::new())
}

/// The packets of the runs that are not good at a jitter of each edge.
#[test]
#[ignore = "a survey, some minutes: cargo test --release -p pad-rp-host-tests --test pio_rx -- --ignored --nocapture"]
fn survey_of_the_jitter() {
    let total = packets().len();
    for mhz in [96, 120, 132, 144] {
        let n = total * runs(mhz, 0.0, Detail::Survey).len();
        for j in [6.0, 8.0, 10.0, 12.0, 14.0, 16.0] {
            let bad = not_good(mhz, 0.0, Skew { jitter: j, ..Skew::default() }, Detail::Survey);
            println!("{mhz} MHz, jitter ±{j} ns: {n} packets, not good: {bad:?}");
        }
    }
}

#[test]
#[ignore = "a survey, some minutes: cargo test --release -p pad-rp-host-tests --test pio_rx -- --ignored --nocapture"]
fn survey_of_the_skew_limits() {
    for mhz in [96, 120, 132, 144] {
        let (lo, hi) = sample_window(mhz, Detail::Survey);
        println!("{mhz} MHz: samples at {lo:.3} to {hi:.3} of the bit");
        for (name, kind) in SKEWS {
            let (s, bad) = skew_limit(mhz, kind);
            println!("  {name}: good up to {s} ns; 1 ns more: {bad:?}");
        }
    }
}

/// A late start (`start_receive` after the device's SOP) gives no bad
/// CRC. A start in the SYNC's first K (about 1.2 bit times) still reads
/// the packet: the SYNC byte is not checked. A later start loses SYNC
/// bits, so the PID byte is wrong: a bad packet. In steps of 1 ns over
/// the SYNC's first 3 bit times.
#[test]
fn a_late_start_gives_no_bad_crc() {
    for mhz in [132, 144] {
        let mut changes: Vec<(i32, Outcome)> = Vec::new();
        for late in 0..250 {
            let run = Run { clk_mhz: mhz, acc0: 0, sop_ns: -f64::from(late), bit_ns: bit_ns(0.0) };
            let o = outcome(&packets()[0], run, Skew::default());
            if changes.last().is_none_or(|(_, last)| *last != o) {
                changes.push((late, o));
            }
        }
        assert_eq!(changes.len(), 2, "{mhz} MHz: {changes:?}");
        assert_eq!(changes[0], (0, Outcome::Good), "{mhz} MHz");
        assert!((83..=110).contains(&changes[1].0), "{mhz} MHz: {changes:?}");
        assert_eq!(changes[1].1, Outcome::BadPacket, "{mhz} MHz");
    }
}

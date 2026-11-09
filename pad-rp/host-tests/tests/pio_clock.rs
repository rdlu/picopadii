//! The host port's PIO clock dividers at each candidate system clock,
//! and what a fractional divider does to the full-speed bits on the
//! line (design §10.3.1, the 144 MHz test build, 2026-11-09). Also the
//! boot2 of that build (`pad-rp/src/boot2.rs`).
//!
//! The rates come from the vendored driver: the send program at 48 MHz
//! (`tx_driver.rs`, 4 PIO cycles for each 12 Mbit/s bit), the receive
//! program at 96 MHz (`rx_driver.rs`, 8 cycles for each bit) and the
//! resume's EOP at 6 MHz (`line.rs`). The expected dividers are worked
//! by hand: clk_sys ÷ rate, in 16.8 fixed point, rounded.
//!
//! The model of a fractional divider is a first-order accumulator: each
//! PIO cycle lasts the integer part in clk_sys cycles, plus one when the
//! sum of the 8 fraction bits overflows. That is a jitter of one clk_sys
//! cycle, as the RP2040 datasheet says of the PIO's fractional divider.
//! A logic analyser on the line checks it (not done).

use pad_rp_host_tests::boot2;
use pad_rp_host_tests::pio_usb::{EOP_CLOCK_HZ, clkdiv_bits};

const TX_HZ: u32 = 48_000_000;
const RX_HZ: u32 = 96_000_000;
/// The full-speed bit rate (USB 2.0 §7.1.11).
const FS_BIT_HZ: u32 = 12_000_000;
const TX_CYCLES_PER_BIT: usize = 4;
const RX_CYCLES_PER_BIT: usize = 8;

const MHZ: u32 = 1_000_000;

/// One candidate: the system clock and its dividers (TX, RX, EOP) in
/// 16.8 fixed point, by hand.
struct Candidate {
    mhz: u32,
    tx: u64,
    rx: u64,
    eop: u64,
}

/// The table of design §10.3.1. 125: 125 / 48 = 2.6042 → 2 + 155/256;
/// 125 / 96 = 1.3021 → 1 + 77/256; 125 / 6 = 20.833 → 20 + 213/256.
const CANDIDATES: [Candidate; 7] = [
    Candidate { mhz: 96, tx: 2 << 8, rx: 1 << 8, eop: 16 << 8 },
    Candidate { mhz: 120, tx: (2 << 8) + 128, rx: (1 << 8) + 64, eop: 20 << 8 },
    Candidate { mhz: 125, tx: (2 << 8) + 155, rx: (1 << 8) + 77, eop: (20 << 8) + 213 },
    Candidate { mhz: 132, tx: (2 << 8) + 192, rx: (1 << 8) + 96, eop: 22 << 8 },
    Candidate { mhz: 144, tx: 3 << 8, rx: (1 << 8) + 128, eop: 24 << 8 },
    Candidate { mhz: 150, tx: (3 << 8) + 32, rx: (1 << 8) + 144, eop: 25 << 8 },
    Candidate { mhz: 192, tx: 4 << 8, rx: 2 << 8, eop: 32 << 8 },
];

#[test]
fn the_dividers_of_each_candidate() {
    for c in &CANDIDATES {
        let clk = c.mhz * MHZ;
        assert_eq!(clkdiv_bits(clk, TX_HZ), c.tx, "{} MHz, TX", c.mhz);
        assert_eq!(clkdiv_bits(clk, RX_HZ), c.rx, "{} MHz, RX", c.mhz);
        assert_eq!(clkdiv_bits(clk, EOP_CLOCK_HZ), c.eop, "{} MHz, EOP", c.mhz);
    }
}

/// The 144 MHz test build: whole numbers and a half, nothing rounded.
#[test]
fn the_dividers_at_144_mhz() {
    assert_eq!(clkdiv_bits(144 * MHZ, TX_HZ), 3 << 8);
    assert_eq!(clkdiv_bits(144 * MHZ, RX_HZ), 384); // 1.5
    assert_eq!(clkdiv_bits(144 * MHZ, EOP_CLOCK_HZ), 24 << 8);
    for rate in [TX_HZ, RX_HZ, EOP_CLOCK_HZ] {
        // Exact: the divider gives the rate with no rounding.
        assert_eq!(u64::from(144 * MHZ) << 8, clkdiv_bits(144 * MHZ, rate) * u64::from(rate));
    }
}

/// The length in clk_sys cycles of each PIO cycle, for `n` cycles, from
/// the accumulator model.
fn pio_cycles(div_bits: u64, n: usize) -> Vec<u64> {
    let (int, frac) = (div_bits >> 8, div_bits & 0xFF);
    let mut acc = 0;
    (0..n)
        .map(|_| {
            acc += frac;
            if acc >= 256 {
                acc -= 256;
                int + 1
            } else {
                int
            }
        })
        .collect()
}

/// The length of each bit in clk_sys cycles: `per_bit` PIO cycles each,
/// over 256 bits (every phase of the accumulator).
fn bit_lengths(div_bits: u64, per_bit: usize) -> Vec<u64> {
    pio_cycles(div_bits, 256 * per_bit).chunks(per_bit).map(|c| c.iter().sum()).collect()
}

/// The worst error, in ps, of the time from one edge to an edge 1 to 7
/// bits later (NRZI with bit stuffing: at most 7 bits between two
/// transitions), against the ideal 12 Mbit/s. USB 2.0 Table 7-9 (TDJ1,
/// the source's jitter to the next transition): ±3.5 ns.
fn worst_edge_error_ps(clk_hz: u32, bits: &[u64]) -> u64 {
    let ps_per_clk = 1e12 / f64::from(clk_hz);
    let ideal_bit_ps = 1e12 / f64::from(FS_BIT_HZ);
    let mut worst = 0.0f64;
    for start in 0..bits.len() - 7 {
        let mut clks = 0;
        for (n, len) in bits[start..start + 7].iter().enumerate() {
            clks += len;
            let error = (clks as f64 * ps_per_clk - (n + 1) as f64 * ideal_bit_ps).abs();
            worst = worst.max(error);
        }
    }
    worst.round() as u64
}

fn distinct(mut v: Vec<u64>) -> Vec<u64> {
    v.sort_unstable();
    v.dedup();
    v
}

/// A clock that is a multiple of 12 MHz gives each full-speed bit the
/// same whole number of clk_sys cycles, at TX and at RX, even when the
/// divider is fractional (132 MHz: 2.75, the PIO cycles are 3, 3, 3, 2;
/// four of them are one bit, 11 cycles). The send program changes the
/// line only at the start of a bit, so the line has no jitter from the
/// divider. 125 and 150 MHz are not multiples of 12 MHz: their bits
/// differ by one clk_sys cycle.
#[test]
fn the_full_speed_bits_on_the_line() {
    // (MHz, the TX bit lengths, the RX bit lengths, the worst TX edge error in ps)
    let expected: [(u32, &[u64], &[u64], u64); 7] = [
        (96, &[8], &[8], 0),
        (120, &[10], &[10], 0),
        (125, &[10, 11], &[10, 11], 7333),
        (132, &[11], &[11], 0),
        (144, &[12], &[12], 0),
        (150, &[12, 13], &[12, 13], 3333),
        (192, &[16], &[16], 0),
    ];
    for (mhz, tx_bits, rx_bits, worst_ps) in expected {
        let clk = mhz * MHZ;
        let tx = bit_lengths(clkdiv_bits(clk, TX_HZ), TX_CYCLES_PER_BIT);
        let rx = bit_lengths(clkdiv_bits(clk, RX_HZ), RX_CYCLES_PER_BIT);
        assert_eq!(distinct(tx.clone()), tx_bits, "{mhz} MHz, TX");
        assert_eq!(distinct(rx), rx_bits, "{mhz} MHz, RX");
        assert_eq!(worst_edge_error_ps(clk, &tx), worst_ps, "{mhz} MHz, TX edges");
    }
}

/// Inside one bit the PIO cycles differ at 132 MHz (3, 3, 3, 2) and not
/// at 144 MHz (3, 3, 3, 3). Only the RX's sample points see that.
#[test]
fn the_pio_cycles_inside_a_bit() {
    assert_eq!(distinct(pio_cycles(clkdiv_bits(132 * MHZ, TX_HZ), 64)), [2, 3]);
    assert_eq!(distinct(pio_cycles(clkdiv_bits(144 * MHZ, TX_HZ), 64)), [3]);
    assert_eq!(distinct(pio_cycles(clkdiv_bits(144 * MHZ, RX_HZ), 64)), [1, 2]);
}

/// The CRC of boot2 is the one that pico-sdk's `pad_checksum` wrote into
/// each `rp2040-boot2` blob (the golden value: the blobs' own last
/// word).
#[test]
fn the_boot2_crc_is_the_boot_roms() {
    for blob in [
        rp2040_boot2::BOOT_LOADER_GENERIC_03H,
        rp2040_boot2::BOOT_LOADER_W25Q080,
        rp2040_boot2::BOOT_LOADER_AT25SF128A,
        rp2040_boot2::BOOT_LOADER_GD25Q64CS,
        rp2040_boot2::BOOT_LOADER_IS25LP080,
        rp2040_boot2::BOOT_LOADER_W25X10CL,
        rp2040_boot2::BOOT_LOADER_RAM_MEMCPY,
    ] {
        assert!(boot2::crc_ok(&blob));
    }
}

/// The default build's boot2 reads the flash at clk_sys ÷ 2 (its source
/// says 4; `rp2040-boot2` assembles it with 2): `movs r1, #2` at offset
/// 8 (the bytes `02 21`, then `str r1, [r3, #0x14]`, `59 61`).
#[test]
fn the_generic_boot2_divides_by_two() {
    let blob = rp2040_boot2::BOOT_LOADER_GENERIC_03H;
    assert_eq!(blob[8..12], [0x02, 0x21, 0x59, 0x61]);
    assert_eq!(boot2::divider_at(&blob), 8);
    assert_eq!(boot2::divider(&blob), 2);
}

/// The 144 MHz build's boot2: only the divider and the CRC change.
#[test]
fn the_144_boot2_divides_by_four() {
    let old = rp2040_boot2::BOOT_LOADER_GENERIC_03H;
    let new = boot2::with_divider(old, boot2::DIVIDER_144);
    assert_eq!(boot2::DIVIDER_144, 4);
    assert_eq!(new[8], 4);
    assert!(boot2::crc_ok(&new));
    let changed: Vec<usize> = (0..boot2::SIZE).filter(|&i| old[i] != new[i]).collect();
    assert_eq!(changed[0], 8);
    assert!(changed[1..].iter().all(|&i| i >= 252), "{changed:?}");
    // 144 / 4 = 36 MHz on the flash's SPI clock.
    assert_eq!(144 / u32::from(boot2::DIVIDER_144), 36);
}

#[test]
#[should_panic(expected = "even")]
fn an_odd_divider_fails() {
    boot2::with_divider(rp2040_boot2::BOOT_LOADER_GENERIC_03H, 3);
}

#[test]
#[should_panic(expected = "bad CRC")]
fn a_bad_crc_fails() {
    let mut blob = rp2040_boot2::BOOT_LOADER_GENERIC_03H;
    blob[100] ^= 1;
    boot2::with_divider(blob, 4);
}

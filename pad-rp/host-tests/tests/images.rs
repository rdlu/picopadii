//! The image region's sector format and write steps
//! (`pad-rp/src/image_sector.rs`, configuration §7.2.1).
//!
//! The mock flash of padii-store covers 64 KB at the settings storage's
//! offsets and panics outside them. The image functions take any region,
//! so these tests place the image region there: the same size, 16
//! sectors.

#[path = "../../../crates/padii-store/tests/common/mod.rs"]
mod mock;

use mock::{BASE, CUTS, MockFlash, block_on};
use pad_rp_host_tests::image_sector::*;

const REGION: core::ops::Range<u32> = BASE..BASE + REGION_LEN;

/// CRC-32 (IEEE 802.3, reflected, bit by bit): the reference for the
/// header's CRC, written from the spec, not the table of the code under
/// test.
fn reference_crc(parts: &[&[u8]]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for b in parts.iter().flat_map(|p| p.iter()) {
        c ^= u32::from(*b);
        for _ in 0..8 {
            c = if c & 1 != 0 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 };
        }
    }
    !c
}

fn bytes(seed: u8, len: usize) -> Vec<u8> {
    (0..len).map(|i| (i as u8).wrapping_mul(31).wrapping_add(seed)).collect()
}

struct Owned {
    labels: Vec<u8>,
    screen: Vec<u8>,
    splash: Option<Vec<u8>>,
}

impl Owned {
    fn new(seed: u8, labels: usize, screen: usize, splash: bool) -> Self {
        Self {
            labels: bytes(seed, labels),
            screen: bytes(seed ^ 0x55, screen),
            splash: splash.then(|| bytes(seed ^ 0xAA, SPLASH_LEN)),
        }
    }
    fn parts(&self) -> Parts<'_> {
        Parts { labels: &self.labels, screen: &self.screen, splash: self.splash.as_deref() }
    }
}

fn sector(flash: &MockFlash, slot: usize) -> &[u8] {
    let at = (sector_of(REGION.start, slot) - BASE) as usize;
    &flash.data[at..at + SECTOR as usize]
}

fn write(flash: &mut MockFlash, slot: usize, parts: Parts<'_>) -> Result<(), mock::Off> {
    let header = parts.header().expect("parts fit");
    block_on(write_slot(flash, sector_of(REGION.start, slot), |page, out| parts.fill(&header, page * PAGE, out)))
}

#[test]
fn the_region_and_the_layout() {
    assert_eq!(RP2040_REGION, 0x1E_0000..0x1F_0000);
    assert_eq!(RP2040_REGION.end, padii_store::RP2040_REGION.start);
    assert_eq!(region(4 * 1024 * 1024), 0x3E_0000..0x3F_0000);
    assert_eq!(SLOTS, 16);
    assert_eq!((LABELS_AT, SCREEN_AT, SPLASH_AT, USED_LEN), (16, 1040, 1360, 2384));
    assert_eq!(PAGES, 10);
    // 10 × 10 icon (2 pages), 8 × 8 icon (1 page), 64 × 32 zen logo
    // (4 pages), in the SSD1306 page layout: 284 bytes, in the screen
    // part's 320.
    assert_eq!(MAX_SCREEN, 320);
}

#[test]
fn the_header_bytes() {
    let o = Owned::new(1, 300, 284, true);
    let h = o.parts().header().expect("fits");
    assert_eq!(&h[0..4], b"PIMG");
    assert_eq!(h[4], 1);
    assert_eq!(h[5], 0);
    assert_eq!(h[6..8], 300u16.to_le_bytes());
    assert_eq!(h[8..10], 284u16.to_le_bytes());
    assert_eq!(h[10..12], 1024u16.to_le_bytes());
    let splash = o.splash.as_deref().expect("splash");
    let crc = reference_crc(&[&h[..12], &o.labels, &o.screen, splash]);
    assert_eq!(h[12..16], crc.to_le_bytes());
    assert_eq!(reference_crc(&[b"123456789"]), 0xCBF4_3926);

    let none = Owned::new(2, 5, 0, false);
    let h = none.parts().header().expect("fits");
    assert_eq!(h[10..12], [0, 0]);
    assert_eq!(h[12..16], reference_crc(&[&h[..12], &none.labels]).to_le_bytes());
}

#[test]
fn a_part_too_long_is_refused() {
    let long = vec![0u8; MAX_LABELS + 1];
    let screen = vec![0u8; MAX_SCREEN + 1];
    let short_splash = vec![0u8; SPLASH_LEN - 1];
    assert_eq!(Parts { labels: &long, ..Parts::default() }.header(), Err(TooLong::Labels));
    assert_eq!(Parts { screen: &screen, ..Parts::default() }.header(), Err(TooLong::Screen));
    assert_eq!(Parts { splash: Some(&short_splash), ..Parts::default() }.header(), Err(TooLong::Splash));
    assert!(Parts::default().is_empty());
}

#[test]
fn erased_zero_and_foreign_sectors_have_no_images() {
    assert_eq!(check(&[0xFF; SECTOR as usize]), None);
    assert_eq!(check(&[0x00; SECTOR as usize]), None);
    // Leftovers of another firmware: any bytes.
    assert_eq!(check(&bytes(7, SECTOR as usize)), None);
    // Too short to hold the parts.
    assert_eq!(check(&[0xFF; 8]), None);
}

#[test]
fn the_header_checks_its_fields() {
    let o = Owned::new(3, 10, 10, false);
    let h = o.parts().header().expect("fits");
    let mut s = vec![0xFF; SECTOR as usize];
    o.parts().fill(&h, 0, &mut s);
    assert_eq!(check(&s), Some(o.parts()));
    let bad = |at: usize, v: u8| {
        let mut t = s.clone();
        t[at] = v;
        check(&t).map(|p| (p.labels.to_vec(), p.screen.to_vec(), p.splash.is_some()))
    };
    let good = Some((o.labels.clone(), o.screen.clone(), false));
    assert_eq!(bad(4, 2), None, "version");
    assert_eq!(bad(5, 1), None, "byte 5");
    assert_eq!(bad(11, 4), None, "labels 1024 + 10: over the room");
    assert_eq!(bad(10, 5), None, "a splash of 5 bytes");
    assert_eq!(bad(LABELS_AT + 3, s[LABELS_AT + 3] ^ 0x10), None, "a flipped bit in the labels");
    assert_eq!(bad(SCREEN_AT, s[SCREEN_AT] ^ 1), None, "a flipped bit in the screen part");
    assert_eq!(bad(13, s[13] ^ 0x80), None, "a flipped bit in the CRC");
    // A byte after a part is not in the CRC: the room is free.
    assert_eq!(bad(LABELS_AT + 20, 0), good);
}

#[test]
fn fill_in_pages_is_fill_in_one() {
    let o = Owned::new(4, MAX_LABELS, MAX_SCREEN, true);
    let h = o.parts().header().expect("fits");
    let mut whole = vec![0u8; PAGES * PAGE];
    o.parts().fill(&h, 0, &mut whole);
    let mut paged = vec![0u8; PAGES * PAGE];
    for (i, page) in paged.chunks_mut(PAGE).enumerate() {
        o.parts().fill(&h, i * PAGE, page);
    }
    assert_eq!(whole, paged);
    assert!(whole[USED_LEN..].iter().all(|&b| b == 0xFF));
}

#[test]
fn write_and_read_at_every_size() {
    let cases = [
        (0, 0, true),
        (1, 0, false),
        (0, 1, false),
        (MAX_LABELS, MAX_SCREEN, true),
        (MAX_LABELS, MAX_SCREEN, false),
        (240, 284, false),
        (241, 7, true),
    ];
    let mut flash = MockFlash::new();
    for (i, &(labels, screen, splash)) in cases.iter().enumerate() {
        let slot = i % SLOTS;
        let o = Owned::new(i as u8, labels, screen, splash);
        write(&mut flash, slot, o.parts()).expect("write");
        assert_eq!(check(sector(&flash, slot)), Some(o.parts()), "case {i}");
    }
}

#[test]
fn the_write_steps() {
    // The largest parts: 1 erase, 10 programs.
    let mut flash = MockFlash::new();
    let o = Owned::new(5, MAX_LABELS, MAX_SCREEN, true);
    write(&mut flash, 3, o.parts()).expect("write");
    assert_eq!(flash.steps, 1 + PAGES);
    assert_eq!(flash.erases.iter().sum::<u64>(), 1);
    assert_eq!(flash.erases[3], 1);
    // Small labels, no screen part, no splash: page 0 only.
    let mut flash = MockFlash::new();
    let o = Owned::new(6, 100, 0, false);
    write(&mut flash, 0, o.parts()).expect("write");
    assert_eq!(flash.steps, 2);
    assert_eq!(flash.bytes_written, PAGE as u64);
    // No splash: pages 6 to 9 (from 1360) are not programmed.
    let mut flash = MockFlash::new();
    let o = Owned::new(7, MAX_LABELS, MAX_SCREEN, false);
    write(&mut flash, 0, o.parts()).expect("write");
    assert_eq!(flash.steps, 1 + SPLASH_AT.div_ceil(PAGE));
}

/// A power cut at every step of a write, each way: the slot reads as its
/// old images, none, or the new ones, and the other slots keep theirs.
#[test]
fn a_power_cut_in_a_write() {
    let mut base = MockFlash::new();
    let others: Vec<Owned> = (0..SLOTS).map(|s| Owned::new(0x40 + s as u8, 50 + s * 37, s * 11, s % 2 == 0)).collect();
    for (s, o) in others.iter().enumerate() {
        write(&mut base, s, o.parts()).expect("write");
    }
    let slot = 5;
    let old = others[slot].parts();
    for (labels, screen, splash) in [(MAX_LABELS, MAX_SCREEN, true), (100, 0, false), (600, 284, false)] {
        let new = Owned::new(0x99, labels, screen, splash);
        let mut whole = base.power_on();
        whole.steps = 0;
        write(&mut whole, slot, new.parts()).expect("write");
        let steps = whole.steps;
        for at in 0..steps {
            for cut in CUTS {
                let mut flash = base.power_on();
                flash.steps = 0;
                flash.cut_at = Some((at, cut));
                assert!(write(&mut flash, slot, new.parts()).is_err());
                let flash = flash.power_on();
                let got = check(sector(&flash, slot));
                let last = at == steps - 1;
                match got {
                    None => {}
                    Some(p) if p == old => assert!(at == 0 && cut == mock::Cut::Before, "old images after step {at}"),
                    Some(p) if p == new.parts() => assert!(last, "new images before the header, step {at} {cut:?}"),
                    Some(_) => panic!("mixed images after a cut at step {at}, {cut:?}"),
                }
                if last && cut == mock::Cut::After {
                    assert_eq!(got, Some(new.parts()));
                }
                for (s, o) in others.iter().enumerate() {
                    if s != slot {
                        assert_eq!(check(sector(&flash, s)), Some(o.parts()), "slot {s} after a cut in slot {slot}");
                    }
                }
            }
        }
    }
}

#[test]
fn a_clear_erases_one_slot() {
    let mut flash = MockFlash::new();
    let a = Owned::new(8, 30, 30, true);
    let b = Owned::new(9, 40, 0, false);
    write(&mut flash, 0, a.parts()).expect("write");
    write(&mut flash, 1, b.parts()).expect("write");
    flash.steps = 0;
    block_on(clear_slot(&mut flash, sector_of(REGION.start, 0))).expect("clear");
    assert_eq!(flash.steps, 1);
    assert_eq!(check(sector(&flash, 0)), None);
    assert_eq!(check(sector(&flash, 1)), Some(b.parts()));
}

#[test]
fn the_factory_reset_erases_every_slot() {
    let mut flash = MockFlash::new();
    let all: Vec<Owned> = (0..SLOTS).map(|s| Owned::new(s as u8, 10 + s, 3, true)).collect();
    for (s, o) in all.iter().enumerate() {
        write(&mut flash, s, o.parts()).expect("write");
    }
    let before = flash.erases.clone();
    flash.steps = 0;
    block_on(erase_all(&mut flash, REGION)).expect("erase all");
    assert_eq!(flash.steps, SLOTS, "one step per sector");
    for (s, n) in before.iter().enumerate() {
        assert_eq!(check(sector(&flash, s)), None, "slot {s}");
        assert_eq!(flash.erases[s], n + 1);
    }
    assert!(flash.data.iter().all(|&b| b == 0xFF));
}

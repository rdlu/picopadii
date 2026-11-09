//! The OLED's flush and a cut transfer (2026-11-09, the relay round's
//! finding 2; `pad-rp/src/oled_flush.rs`).
//!
//! The panel model follows the SSD1306 datasheet (§8.1.5.2, the I2C
//! control byte; §10.1.3, the page addressing mode): after a control byte
//! with Co = 1 one byte follows, a command or a data byte; after one with
//! Co = 0 every byte to the STOP is of that kind. A data byte goes to the
//! column pointer, which then goes up by one.

use pad_rp_host_tests::oled_flush::{PAGES, Pages, TRANSFER_MAX, WIDTH, transfer};

/// The panel's RAM and its parser, across the I2C transactions.
struct Panel {
    ram: [[u8; WIDTH]; PAGES],
    page: usize,
    col: usize,
    /// In a transaction: `Some(true)` data to the STOP, `Some(false)`
    /// commands to the STOP, `None` a control byte comes next.
    run: Option<bool>,
    /// After a Co = 1 control byte: the one byte's kind.
    one: Option<bool>,
}

impl Panel {
    fn new() -> Self {
        Self { ram: [[0; WIDTH]; PAGES], page: 0, col: 0, run: None, one: None }
    }

    fn command(&mut self, b: u8) {
        match b {
            0xB0..=0xB7 => self.page = usize::from(b & 0x07),
            0x00..=0x0F => self.col = (self.col & 0xF0) | usize::from(b),
            0x10..=0x1F => self.col = (self.col & 0x0F) | usize::from(b & 0x0F) << 4,
            _ => {}
        }
    }

    fn data(&mut self, b: u8) {
        if self.col < WIDTH {
            self.ram[self.page][self.col] = b;
        }
        self.col += 1;
    }

    /// The bytes of a transaction's body (after the address).
    fn bytes(&mut self, bytes: &[u8]) {
        for &b in bytes {
            if let Some(is_data) = self.one.take() {
                if is_data {
                    self.data(b)
                } else {
                    self.command(b)
                }
                continue;
            }
            match self.run {
                Some(true) => self.data(b),
                Some(false) => self.command(b),
                None => {
                    let co = b & 0x80 != 0;
                    let is_data = b & 0x40 != 0;
                    if co {
                        self.one = Some(is_data);
                    } else {
                        self.run = Some(is_data);
                    }
                }
            }
        }
    }

    fn stop(&mut self) {
        self.run = None;
        self.one = None;
    }
}

/// A frame: each page a different pattern.
fn frame(seed: u8) -> [[u8; WIDTH]; PAGES] {
    let mut f = [[0; WIDTH]; PAGES];
    for (p, page) in f.iter_mut().enumerate() {
        for (x, b) in page.iter_mut().enumerate() {
            *b = (x as u8).wrapping_mul(7).wrapping_add(p as u8 * 31).wrapping_add(seed);
        }
    }
    f
}

/// One flush as the firmware does it: each page's transfer from
/// `Pages::span`, a STOP after each. `cut`: the transfer of that page
/// stops after so many bytes, with no STOP (the timeout's drop), and the
/// flush ends. Returns whether the flush ended complete.
fn flush(
    panel: &mut Panel,
    pages: &mut Pages,
    shown: &mut [[u8; WIDTH]; PAGES],
    new: &[[u8; WIDTH]; PAGES],
    cut: Option<(usize, usize)>,
) -> bool {
    for page in 0..PAGES {
        let Some((first, last)) = pages.span(page, &new[page], &shown[page]) else { continue };
        let mut buf = [0u8; TRANSFER_MAX];
        let n = transfer(0, page, first, &new[page][first..=last], &mut buf);
        if let Some((p, after)) = cut
            && p == page
        {
            panel.bytes(&buf[..after.min(n)]);
            return false;
        }
        panel.bytes(&buf[..n]);
        panel.stop();
        shown[page][first..=last].copy_from_slice(&new[page][first..=last]);
        pages.sent(page);
    }
    true
}

/// A first flush sends every page; a second one only the changed columns;
/// the panel then has the frame.
#[test]
fn a_flush_sends_the_changes() {
    let (mut panel, mut pages, mut shown) = (Panel::new(), Pages::new(), [[0; WIDTH]; PAGES]);
    let a = frame(1);
    assert!(flush(&mut panel, &mut pages, &mut shown, &a, None));
    assert_eq!(panel.ram, a);
    let mut b = a;
    b[3][40..44].copy_from_slice(&[1, 2, 3, 4]);
    assert_eq!(pages.span(3, &b[3], &shown[3]), Some((40, 43)));
    assert_eq!(pages.span(2, &b[2], &shown[2]), None);
    assert!(flush(&mut panel, &mut pages, &mut shown, &b, None));
    assert_eq!(panel.ram, b);
}

/// The old way, reproduced: a write cut in its data (no STOP), and the
/// next write in the same transaction. Its commands land as data, the
/// flush marks the pages as known, and the panel keeps the garbage.
#[test]
fn a_cut_transfer_then_more_bytes_leaves_garbage() {
    let (mut panel, mut pages, mut shown) = (Panel::new(), Pages::new(), [[0; WIDTH]; PAGES]);
    let a = frame(1);
    assert!(flush(&mut panel, &mut pages, &mut shown, &a, None));
    // A menu page: every column changes. Page 0 (the title) is cut.
    let b = frame(90);
    assert!(!flush(&mut panel, &mut pages, &mut shown, &b, Some((0, 60))));
    // The old flush marked only the cut page as unknown; the next frame
    // goes on in the open transaction (no STOP, no new control byte).
    let mut old = Pages::new();
    for p in 1..PAGES {
        old.sent(p);
    }
    assert!(flush(&mut panel, &mut old, &mut shown, &b, None));
    assert_ne!(panel.ram, b, "the model must show the fault");
    assert!(panel.ram[0] != b[0], "the title page has garbage");
}

/// The fix: after the cut, a STOP (the abort) and `Pages::lost`; the next
/// flush sends every page in full, and the panel has the frame.
#[test]
fn after_a_cut_the_next_flush_mends_the_panel() {
    let (mut panel, mut pages, mut shown) = (Panel::new(), Pages::new(), [[0; WIDTH]; PAGES]);
    let a = frame(1);
    assert!(flush(&mut panel, &mut pages, &mut shown, &a, None));
    let b = frame(90);
    for cut_page in 0..PAGES {
        for after in [1, 2, 5, 7, 60, TRANSFER_MAX - 1] {
            assert!(!flush(&mut panel, &mut pages, &mut shown, &b, Some((cut_page, after))));
            // The abort: the controller sends a STOP.
            panel.stop();
            pages.lost();
            assert!((0..PAGES).all(|p| !pages.known(p)));
            assert!(flush(&mut panel, &mut pages, &mut shown, &b, None));
            assert_eq!(panel.ram, b, "cut in page {cut_page} after {after} bytes");
            // Back to frame a for the next case.
            assert!(flush(&mut panel, &mut pages, &mut shown, &a, None));
            assert_eq!(panel.ram, a);
        }
    }
}

/// The transfer's bytes: the page, the column (SH1106: from column 2),
/// the data control byte, then the columns.
#[test]
fn the_transfer_bytes() {
    let mut buf = [0u8; TRANSFER_MAX];
    let n = transfer(2, 5, 20, &[0xAA, 0x55], &mut buf);
    assert_eq!(&buf[..n], &[0x80, 0xB5, 0x80, 0x06, 0x80, 0x11, 0x40, 0xAA, 0x55]);
    // Data past the page's end is cut.
    let n = transfer(0, 0, 127, &[1, 2, 3], &mut buf);
    assert_eq!(&buf[..n], &[0x80, 0xB0, 0x80, 0x0F, 0x80, 0x17, 0x40, 1]);
}

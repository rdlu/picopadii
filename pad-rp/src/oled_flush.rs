//! The OLED's flush (design §6.8.6): which columns of each page go out,
//! and the bytes of one page's transfer. Pure: the host tests include
//! this file.
//!
//! **A cut transfer** (2026-11-09, the relay round's finding 2: garbage
//! on the OLED, mostly on the title). A page's transfer is one I2C write:
//! the page and column commands, then the data byte `0x40`, then the
//! columns. After `0x40`, the panel takes every byte to the STOP as
//! display data. When a write times out, the screen task drops its
//! future. embassy-rp sends no STOP then: the controller holds the bus
//! with its FIFO empty. The next write's setup disables the controller
//! and enables it again at once, without the wait that the RP2040
//! datasheet asks (IC_ENABLE_STATUS). So the next write can go on in the
//! same transaction: its commands and columns land as data at the old
//! column. The flush also marks the page as known when the write
//! returns. The garbage stays until those columns change. The top pages
//! (the title) go first in each flush, so they get it first.
//!
//! The fix: after any failed frame, the screen task aborts the transfer
//! (IC_ENABLE.ABORT: a STOP, and the FIFO flushed), and [`Pages::lost`]
//! makes the next flush send every page in full, each in a new
//! transaction with its page and column commands.

/// The panel's pages of 8 rows (128 × 64).
pub const PAGES: usize = 8;
/// The panel's columns.
pub const WIDTH: usize = 128;
/// The control byte: one command follows (Co = 1, D/C = 0).
pub const ONE_CMD: u8 = 0x80;
/// The control byte: display data to the STOP (Co = 0, D/C = 1).
pub const DATA: u8 = 0x40;
/// The page and column commands of a transfer, with their control
/// bytes, and the data control byte.
pub const HEAD: usize = 7;
/// The longest page transfer.
pub const TRANSFER_MAX: usize = HEAD + WIDTH;

/// Which pages of the display's RAM the firmware knows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pages {
    known: [bool; PAGES],
}

impl Default for Pages {
    fn default() -> Self {
        Self::new()
    }
}

impl Pages {
    /// At boot: no page is known.
    pub const fn new() -> Self {
        Self { known: [false; PAGES] }
    }

    /// The columns of `page` to send, first and last: the changed ones
    /// of a known page, else all. `None`: the page is the same.
    pub fn span(&self, page: usize, new: &[u8; WIDTH], old: &[u8; WIDTH]) -> Option<(usize, usize)> {
        if !self.known.get(page).copied().unwrap_or(false) {
            return Some((0, WIDTH - 1));
        }
        let first = (0..WIDTH).find(|&x| new[x] != old[x])?;
        let last = (first..WIDTH).rfind(|&x| new[x] != old[x]).unwrap_or(first);
        Some((first, last))
    }

    /// The transfer of `page` went out complete: the display has it.
    pub fn sent(&mut self, page: usize) {
        if let Some(k) = self.known.get_mut(page) {
            *k = true;
        }
    }

    /// A transfer failed or was cut: the bytes after it may have landed
    /// anywhere, so no page is known. The next flush sends all of them.
    pub fn lost(&mut self) {
        self.known = [false; PAGES];
    }

    /// Whether `page` is known.
    #[allow(dead_code, reason = "the host tests read it")]
    pub fn known(&self, page: usize) -> bool {
        self.known.get(page).copied().unwrap_or(false)
    }
}

/// Writes the transfer of `page`'s columns `first..` (`data`) into `buf`:
/// the page command, the column commands (`column0` is the panel's first
/// RAM column: 0 on the SSD1306, 2 on the SH1106), the data control
/// byte, then the data. Returns its length. `data` is cut to the
/// columns from `first` to the end of the page.
pub fn transfer(column0: u8, page: usize, first: usize, data: &[u8], buf: &mut [u8; TRANSFER_MAX]) -> usize {
    let first = first.min(WIDTH - 1);
    let n = data.len().min(WIDTH - first);
    // `first` is below 128 and `column0` at most 2: the sum fits a byte.
    let col = column0.wrapping_add(first as u8);
    // `page` is below 8: it fits the command's low bits.
    let head = [ONE_CMD, 0xB0 | (page as u8 & 0x07), ONE_CMD, col & 0x0F, ONE_CMD, 0x10 | col >> 4, DATA];
    buf[..HEAD].copy_from_slice(&head);
    buf[HEAD..HEAD + n].copy_from_slice(&data[..n]);
    HEAD + n
}

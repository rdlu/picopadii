//! A stack's high-water mark (2026-11-13; design §6.8.3, the Stats
//! page's `Stack 0` and `Stack 1` rows): the most of the stack that its
//! core used since the boot.
//!
//! The boot paints the free part of each stack with
//! [`STACK_PAINT`] (`memory.rs`). A stack grows down, so the lowest word
//! that does not hold the paint is the high-water mark. [`Scan`] finds it
//! from the bottom up, at most a budget of words at each [`Scan::step`],
//! so that one step never holds core 1 long.
//!
//! The mark only goes down. A pass ends at the first changed word, or at
//! the last pass's mark: the words above that mark were changed before.
//! The next pass starts at the bottom again. Until the first pass ends,
//! the mark is not known.
//!
//! Pure: no hardware types. The host tests include this file.

pub use crate::stall::STACK_PAINT;

/// The words that one [`Scan::step`] reads at most: 4 KB, about 50 µs
/// of core 1 at 125 MHz. The screen steps once a frame (20 ms): a pass
/// over the RP2040's core 0 stack takes at most 9 frames, over the
/// RP2350's about 70.
pub const STEP_WORDS: usize = 1024;

/// The scan of one stack: `words` words, the word 0 at the bottom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scan {
    pub words: usize,
    /// The next word to read.
    pub cursor: usize,
    /// The lowest changed word that a whole pass found; `None` before
    /// the first pass ends.
    pub mark: Option<usize>,
}

impl Scan {
    pub const fn new(words: usize) -> Self {
        Self { words, cursor: 0, mark: None }
    }

    /// Reads at most `budget` words from the cursor up with `read` (word
    /// `i` of the stack). Stops at the first changed word, or at the last
    /// mark: either ends the pass.
    pub fn step(&mut self, budget: usize, mut read: impl FnMut(usize) -> u32) {
        let limit = self.mark.unwrap_or(self.words).min(self.words);
        let stop = self.cursor.saturating_add(budget).min(limit);
        for i in self.cursor..stop {
            if read(i) != STACK_PAINT {
                self.mark = Some(i);
                self.cursor = 0;
                return;
            }
        }
        if stop >= limit {
            // No change below the last mark (or the whole stack is still
            // painted): the mark stays.
            self.mark = Some(limit);
            self.cursor = 0;
        } else {
            self.cursor = stop;
        }
    }

    /// The bytes from the mark to the top: the most that the core used.
    /// `None` before the first pass ends.
    pub fn used_bytes(&self) -> Option<usize> {
        self.mark.map(|m| self.words.saturating_sub(m).saturating_mul(4))
    }
}

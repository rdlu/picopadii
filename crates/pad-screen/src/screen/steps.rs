//! The main screen's draw in short steps (design §6.8.6).
//!
//! Core 1 of the pad runs the OLED, the LEDs, the config service and the
//! input events on one cooperative executor. The input events must not
//! wait for a whole draw, so the firmware draws a frame in steps and
//! lets the other tasks run between them. [`Steps`] keeps what a step
//! hands to the next: the history's measures, the first entry that fits
//! and the pen. The steps give the same pixels as [`MainScreen::draw`].
//!
//! Each step is at most about 3000 Cortex-M0 instructions (QEMU) in
//! every theme, with a full history: about 0.4 ms on the pad.

use super::*;

/// The model keys of one step: 8 keys are about 2300 instructions.
const KEYS_PER_STEP: usize = 8;
/// The history entries that one step measures: about 2200 instructions.
const MEASURES_PER_STEP: usize = 3;

/// The part that the next step draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    /// The clear, and the bar's fill or rule.
    Clear,
    /// The first half of the bar's title.
    Title,
    /// The second half of the bar's title, and the unsaved icon.
    TitleTail,
    /// The keys from this model index.
    Keys(u8),
    /// This sidebar line.
    Sidebar(u8),
    /// The history's measures from this entry.
    Measure(u8),
    /// The history's rule, and the first entry that fits.
    Rule,
    /// The history's entry at this index: one entry is up to about
    /// 2800 instructions.
    Entries(u8),
    Done,
}

/// The state of one frame's step-by-step draw: make a new one for each
/// frame, then call [`MainScreen::draw_step`] until it returns false.
/// The view and the history must not change between the steps.
#[derive(Clone, Debug)]
pub struct Steps {
    next: Step,
    measures: [Measure; CAPACITY],
    /// The first entry that fits, from [`Step::Rule`].
    first: u8,
    /// The pen after the title's first half; then the pen of the next
    /// history entry.
    x: i32,
}

impl Default for Steps {
    fn default() -> Self {
        Self::new()
    }
}

impl Steps {
    pub const fn new() -> Self {
        Self { next: Step::Clear, measures: [Measure::EMPTY; CAPACITY], first: 0, x: 2 }
    }

    /// All steps are drawn.
    pub fn done(&self) -> bool {
        self.next == Step::Done
    }
}

/// `n` as a step index. The indices are at most [`MAX_KEYS`] and
/// [`CAPACITY`], so they fit in a byte.
fn index(n: usize) -> u8 {
    u8::try_from(n).unwrap_or(u8::MAX)
}

impl MainScreen {
    /// Draws the next step of the main screen (as [`draw`](Self::draw):
    /// the history at the bottom with the theme's mark). Returns true
    /// while steps remain. The steps: the clear and the bar's fill; the
    /// bar's title in two halves; the keys, [`KEYS_PER_STEP`] at a time; each sidebar
    /// line; the history's measures, [`MEASURES_PER_STEP`] at a time; the
    /// history's rule; each of its entries.
    pub fn draw_step<D: Canvas>(&self, target: &mut D, view: &View, steps: &mut Steps) -> Result<bool, D::Error> {
        let entries = view.history.entries();
        steps.next = match steps.next {
            Step::Clear => {
                target.clear(BinaryColor::Off)?;
                draw_bar_back(target, &self.theme, self.layout.bar_h)?;
                Step::Title
            }
            Step::Title => {
                steps.x = self.draw_title_head(target, view)?;
                Step::TitleTail
            }
            Step::TitleTail => {
                self.draw_title_tail(target, view, steps.x)?;
                Step::Keys(0)
            }
            Step::Keys(from) => {
                let from = usize::from(from);
                let to = from + KEYS_PER_STEP;
                self.draw_keys(target, view, from..to)?;
                if to < self.model.keys.len().min(MAX_KEYS) { Step::Keys(index(to)) } else { Step::Sidebar(0) }
            }
            Step::Sidebar(line) => {
                let line = usize::from(line);
                self.draw_sidebar(target, view, line..line + 1)?;
                if line + 1 < self.layout.sidebar_lines.min(SIDEBAR_LINES) {
                    Step::Sidebar(index(line + 1))
                } else {
                    Step::Measure(0)
                }
            }
            Step::Measure(from) => {
                let from = usize::from(from);
                let to = (from + MEASURES_PER_STEP).min(entries.len());
                self.measure_entries(entries, &mut steps.measures, from..to);
                if to < entries.len() { Step::Measure(index(to)) } else { Step::Rule }
            }
            Step::Rule => {
                let band = self.band_at(self.theme.held, HEIGHT);
                hline(target, 0, WIDTH - 1, band.top, BinaryColor::On)?;
                let first = fit(entries, &steps.measures);
                steps.first = index(first);
                steps.x = 2;
                if first < entries.len() { Step::Entries(index(first)) } else { Step::Done }
            }
            Step::Entries(at) => {
                let band = self.band_at(self.theme.held, HEIGHT);
                let (at, first) = (usize::from(at), usize::from(steps.first));
                if let (Some(e), Some(m)) = (entries.get(at), steps.measures.get(at)) {
                    steps.x = self.draw_entry(target, &band, e, m, at > first, steps.x)?;
                }
                if at + 1 < entries.len() { Step::Entries(index(at + 1)) } else { Step::Done }
            }
            Step::Done => Step::Done,
        };
        Ok(!steps.done())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buffer::FrameBuffer;
    use crate::golden;

    /// Step by step, the frame is the same as one [`MainScreen::draw`],
    /// in every main screen of the golden test with more histories; and
    /// the steps end.
    #[test]
    fn the_steps_draw_the_same_frame() {
        let mut cases = 0;
        golden::main_cases(|name, s, view| {
            let mut whole = FrameBuffer::new();
            s.draw(&mut whole, view).expect("infallible");
            // Another frame under it: the first step clears it.
            let mut stepped = FrameBuffer([[0xA5; 128]; 8]);
            let mut steps = Steps::new();
            let mut n = 1;
            while s.draw_step(&mut stepped, view, &mut steps).expect("infallible") {
                n += 1;
                assert!(n < 64, "{name}: the steps do not end");
            }
            assert!(steps.done());
            assert!(!s.draw_step(&mut stepped, view, &mut steps).expect("infallible"), "{name}: done stays done");
            assert!(whole == stepped, "{name}: the steps draw another frame");
            cases += 1;
        });
        assert!(cases > 1000, "{cases} cases");
    }
}

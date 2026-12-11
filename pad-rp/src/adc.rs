//! The ADC of the analog sticks (design §6.4 step 2; M4 plan, part F),
//! on core 0 without a wait in the input pass.
//!
//! One burst per pass. At the end of a pass, [`Adc::arm`] starts the
//! ADC in round-robin from the first stick channel (`START_MANY`), with
//! the FIFO on. The ADC converts back to back (2 µs each); the FIFO
//! keeps the first values and drops the others (`FCS.OVER`), so after
//! 8 µs it holds one burst in channel order. At the start of the next
//! pass, [`Adc::take`] stops the ADC and reads the burst. Neither step
//! waits for the ADC:
//!
//! - `take` gives nothing when the FIFO has fewer values than a burst;
//!   the sticks keep their last values.
//! - `arm` starts nothing while a conversion still runs (`CS.READY` is
//!   0: the one in progress when `take` stopped the ADC); the next pass
//!   arms it. So a burst comes every pass, at worst every second pass.
//!
//! The FIFO has four places on the RP2040, so a burst has at most four
//! channels (`sticks::MAX_CHANNELS`).
//!
//! Only on a board with sticks: the input loop calls this behind
//! `board::HAS_STICKS`. No board with sticks is built yet; on the COSMOX
//! the compiler checks this code and drops it.

use crate::board;
use crate::sticks::{MAX_CHANNELS, Plan, Positions, Sticks};
use embassy_rp::Peri;
use embassy_rp::adc;
use embassy_rp::mode::Blocking;
use embassy_rp::pac;
use embassy_rp::peripherals::ADC;
use padii_core::analog::combine;
use padii_core::{DpadMode, Frame};

/// The burst of the board's sticks.
const PLAN: Plan = Plan::of(board::STICKS);

/// The number of [`StickPass`]es of the input loop: 1 on a board with
/// sticks, 0 on the others. An array of none is empty (no bytes in the
/// input task), and a loop over it is no code.
pub const PASSES: usize = if board::HAS_STICKS { 1 } else { 0 };

/// The sticks' part of each input pass: the ADC, the sticks' state, and
/// their last positions.
pub struct StickPass {
    adc: Adc,
    sticks: Sticks,
    burst: [u16; MAX_CHANNELS],
    /// The sticks' last positions.
    last: Positions,
}

impl StickPass {
    pub fn new(adc: Peri<'static, ADC>) -> Self {
        Self {
            adc: Adc::new(adc),
            sticks: Sticks::new(board::STICKS),
            burst: [0; MAX_CHANNELS],
            last: Positions::default(),
        }
    }

    /// At the start of a pass: the burst of the last pass, if it came.
    pub fn read(&mut self) {
        if self.adc.take(&mut self.burst) {
            self.last = self.sticks.update(&self.burst);
        }
    }

    /// After the pipeline: the sticks into `frame` (`analog::combine`:
    /// the D-pad mode's stick per axis, a neutral pass stays centred),
    /// then the next burst.
    pub fn apply(&mut self, frame: &mut Frame, mode: DpadMode, neutral: bool) {
        combine(frame, mode, self.last.left, self.last.right, neutral);
        self.adc.arm();
    }
}

/// The ADC, owned by the input loop.
pub struct Adc {
    /// Keeps the ADC on (its drop turns it off).
    _adc: adc::Adc<'static, Blocking>,
    /// A burst was started at the end of the last pass.
    armed: bool,
}

impl Adc {
    /// Turns the ADC on (a reset and a wait for `READY`: once, at boot)
    /// and sets the stick pins for analog input: no digital input, no
    /// output, no pulls.
    pub fn new(adc: Peri<'static, ADC>) -> Self {
        for stick in board::STICKS {
            for gpio in [stick.x.gpio, stick.y.gpio] {
                pac::PADS_BANK0.gpio(usize::from(gpio)).modify(|w| {
                    #[cfg(feature = "rp235x")]
                    w.set_iso(false);
                    w.set_ie(false);
                    w.set_od(true);
                    w.set_pue(false);
                    w.set_pde(false);
                });
            }
        }
        let a = adc::Adc::new_blocking(adc, adc::Config::default());
        // The FIFO on, no DMA, the 12-bit values.
        pac::ADC.fcs().write(|w| w.set_en(true));
        Self { _adc: a, armed: false }
    }

    /// At the start of a pass: stops the ADC and gives the burst that the
    /// last pass armed, in channel order. `false` when there is none.
    pub fn take(&mut self, burst: &mut [u16; MAX_CHANNELS]) -> bool {
        let r = pac::ADC;
        r.cs().modify(|w| w.set_start_many(false));
        if !core::mem::take(&mut self.armed) {
            return false;
        }
        // The values that the FIFO lacks for a whole burst.
        if PLAN.count.saturating_sub(usize::from(r.fcs().read().level())) != 0 {
            return false;
        }
        for value in burst.iter_mut().take(PLAN.count) {
            *value = r.fifo().read().val();
        }
        true
    }

    /// At the end of a pass: starts the next burst, when the ADC is idle.
    pub fn arm(&mut self) {
        let r = pac::ADC;
        if !r.cs().read().ready() {
            return;
        }
        // Empty the FIFO: the rest of the last burst. Bounded: the FIFO
        // is at most 15 deep (`FCS.LEVEL` has 4 bits).
        for _ in 0..16 {
            if r.fcs().read().empty() {
                break;
            }
            r.fifo().read();
        }
        // Clear the sticky flags (write 1).
        r.fcs().modify(|w| {
            w.set_over(true);
            w.set_under(true);
        });
        r.cs().modify(|w| {
            w.set_ainsel(PLAN.first);
            set_rrobin(w, PLAN.mask);
            w.set_start_many(true);
        });
        self.armed = true;
    }
}

/// The round-robin mask: 5 bits on the RP2040, 9 on the RP2350.
#[cfg(not(feature = "rp235x"))]
fn set_rrobin(w: &mut pac::adc::regs::Cs, mask: u16) {
    // The plan's channels come from GPIO 26 to 29: channels 0 to 3.
    w.set_rrobin(u8::try_from(mask).unwrap_or(0));
}

#[cfg(feature = "rp235x")]
fn set_rrobin(w: &mut pac::adc::regs::Cs, mask: u16) {
    w.set_rrobin(mask);
}

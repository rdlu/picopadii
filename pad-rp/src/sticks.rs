//! The analog sticks of a board (design §6.4 step 2; M4 plan, part F):
//! which ADC channels a burst reads, and from a burst to the two sticks
//! of the frame.
//!
//! The ADC (`adc.rs`) reads the board's stick channels once per pass in
//! one round-robin burst. The ADC moves to the next channel of its
//! round-robin mask in channel order, so the burst holds the values in
//! ascending channel order: [`Plan`] gives the place of each axis in
//! it. [`Sticks`] turns a burst into the left and the right stick with
//! `padii_core::analog` (the centre, the inversion, the dead zone).
//!
//! On a board with no stick (the COSMOX), the plan is empty and nothing
//! of this runs: the input loop tests [`crate::board::HAS_STICKS`], a
//! const.
//!
//! Pure data and const fns, no hardware types: the host tests in
//! `pad-rp/host-tests` include this file and check it with the boards
//! that have sticks.

use padii_boards::{Stick, StickSide};
use padii_core::analog::{AnalogStick, Tuning};

/// The most channels in a burst: two sticks of two axes. The ADC FIFO
/// keeps the first values of a burst, and it has four places on the
/// RP2040.
pub const MAX_CHANNELS: usize = 4;

/// The burst of a board's sticks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Plan {
    /// The ADC channels to read, one bit each: the round-robin mask.
    pub mask: u16,
    /// The number of channels: the length of a burst.
    pub count: usize,
    /// The first channel: the burst starts there.
    pub first: u8,
    /// For each stick in board order: the place of its X and its Y in
    /// the burst.
    pub places: [(usize, usize); 2],
}

impl Plan {
    /// The plan of `sticks`. A board file has at most one stick on each
    /// side (`padii-boards` checks it), so at most two.
    pub const fn of(sticks: &[Stick]) -> Plan {
        assert!(sticks.len() <= 2, "more than two sticks");
        let mut mask = 0u16;
        let mut i = 0;
        while i < sticks.len() {
            let (x, y) = (sticks[i].x.channel, sticks[i].y.channel);
            assert!(x < 16 && y < 16, "an ADC channel past 15");
            assert!(mask & (1 << x | 1 << y) == 0 && x != y, "an ADC channel used twice");
            mask |= 1 << x | 1 << y;
            i += 1;
        }
        let count = mask.count_ones() as usize;
        assert!(count <= MAX_CHANNELS, "more ADC channels than the FIFO keeps");
        let mut places = [(0, 0); 2];
        let mut i = 0;
        while i < sticks.len() {
            places[i] = (place(mask, sticks[i].x.channel), place(mask, sticks[i].y.channel));
            i += 1;
        }
        // On a board with no stick, `first` is 16 and unused.
        let first = mask.trailing_zeros() as u8;
        Plan { mask, count, first, places }
    }
}

/// The place of `channel` in a burst of `mask`: the channels below it.
const fn place(mask: u16, channel: u8) -> usize {
    (mask & ((1 << channel) - 1)).count_ones() as usize
}

/// The positions of the left and the right stick on the frame's scale;
/// `None` for a side with no stick.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Positions {
    pub left: Option<(u16, u16)>,
    pub right: Option<(u16, u16)>,
}

/// The analog sticks of a board, and their state.
#[derive(Clone, Copy, Debug)]
pub struct Sticks {
    plan: Plan,
    sides: [StickSide; 2],
    sticks: [AnalogStick; 2],
    len: usize,
}

impl Sticks {
    /// The sticks of a board file, each finding its centre at boot, with
    /// the default tuning.
    pub const fn new(sticks: &[Stick]) -> Self {
        let plan = Plan::of(sticks);
        let mut sides = [StickSide::Left, StickSide::Right];
        let mut state = [AnalogStick::new(false, false, Tuning::DEFAULT); 2];
        let mut i = 0;
        while i < sticks.len() {
            sides[i] = sticks[i].side;
            state[i] = AnalogStick::new(sticks[i].x.invert, sticks[i].y.invert, Tuning::DEFAULT);
            i += 1;
        }
        Self { plan, sides, sticks: state, len: sticks.len() }
    }

    /// One burst of ADC values (in channel order, `plan().count` of
    /// them) to the positions of the sticks.
    pub fn update(&mut self, burst: &[u16; MAX_CHANNELS]) -> Positions {
        let mut out = Positions::default();
        for i in 0..self.len.min(2) {
            let (px, py) = self.plan.places[i];
            let raw = (burst.get(px).copied().unwrap_or(0), burst.get(py).copied().unwrap_or(0));
            let position = self.sticks[i].update(raw);
            match self.sides[i] {
                StickSide::Left => out.left = Some(position),
                StickSide::Right => out.right = Some(position),
            }
        }
        out
    }
}

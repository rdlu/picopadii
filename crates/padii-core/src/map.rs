//! The `map` stage: pin sample × pin map → frame.

use crate::{Buttons, Dpad, Frame};

/// The debounced state of every GPIO, one bit per pin, 1 = pressed.
/// 64 bits cover the 48 GPIOs of the RP2350B (design §6.3).
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct PinSample(pub u64);

impl PinSample {
    pub const fn is_pressed(self, pin: usize) -> bool {
        self.0 & (1 << pin) != 0
    }
}

/// What one GPIO does. M0 has only buttons and directions.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Action {
    #[default]
    None,
    Button(Buttons),
    Dpad(Dpad),
}

/// The GPIOs that a [`PinMap`] covers: the 48 of the RP2350B.
pub const PINS: usize = 48;

/// The action of each GPIO: one profile.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PinMap(pub [Action; PINS]);

impl Default for PinMap {
    fn default() -> Self {
        Self([Action::None; 48])
    }
}

impl PinMap {
    /// Sets the action of one pin. For building maps in `const` contexts.
    pub const fn with(mut self, pin: usize, action: Action) -> Self {
        self.0[pin] = action;
        self
    }

    pub const fn empty() -> Self {
        Self([Action::None; 48])
    }
}

/// Maps the pressed pins to buttons and D-pad directions, and copies the
/// directions to `raw_dpad`. The sticks and the triggers stay as they are
/// in `frame`.
///
/// Cost: one step per pressed pin (not per pin), plus one table read.
pub fn map(sample: PinSample, pins: &PinMap, frame: &mut Frame) {
    let mut buttons = Buttons::NONE;
    let mut dpad = Dpad::NONE;
    let mut bits = sample.0;
    while bits != 0 {
        let pin = bits.trailing_zeros() as usize;
        bits &= bits - 1;
        match pins.0.get(pin) {
            Some(Action::Button(b)) => buttons |= *b,
            Some(Action::Dpad(d)) => dpad |= *d,
            Some(Action::None) | None => {}
        }
    }
    frame.buttons = buttons;
    frame.dpad = dpad;
    frame.raw_dpad = dpad;
}

/// [`map`] with two tables: the pins in `shifted` take `shift` (the
/// profile's shift layer, [`crate::fnkey`]), the pins in `sample` take
/// `pins`. The two masks do not overlap. The same cost as [`map`].
pub fn map_layered(sample: PinSample, shifted: PinSample, pins: &PinMap, shift: &PinMap, frame: &mut Frame) {
    let mut buttons = Buttons::NONE;
    let mut dpad = Dpad::NONE;
    let mut bits = sample.0 | shifted.0;
    while bits != 0 {
        let pin = bits.trailing_zeros() as usize;
        bits &= bits - 1;
        let table = if shifted.0 >> pin & 1 == 1 { shift } else { pins };
        match table.0.get(pin) {
            Some(Action::Button(b)) => buttons |= *b,
            Some(Action::Dpad(d)) => dpad |= *d,
            Some(Action::None) | None => {}
        }
    }
    frame.buttons = buttons;
    frame.dpad = dpad;
    frame.raw_dpad = dpad;
}

#[cfg(test)]
mod tests {
    use super::*;

    const PINS: PinMap = PinMap::empty()
        .with(2, Action::Dpad(Dpad::UP))
        .with(27, Action::Dpad(Dpad::UP))
        .with(6, Action::Button(Buttons::SOUTH))
        .with(18, Action::Button(Buttons::THUMBL))
        .with(26, Action::Button(Buttons::THUMBL));

    #[test]
    fn nothing_pressed_gives_an_empty_frame() {
        let mut f = Frame::default();
        map(PinSample(0), &PINS, &mut f);
        assert_eq!(f.buttons, Buttons::NONE);
        assert_eq!(f.dpad, Dpad::NONE);
    }

    #[test]
    fn two_pins_for_one_button_give_the_button_once() {
        let mut f = Frame::default();
        map(PinSample(1 << 18 | 1 << 26), &PINS, &mut f);
        assert_eq!(f.buttons, Buttons::THUMBL);
    }

    #[test]
    fn unmapped_and_high_pins_are_ignored() {
        let mut f = Frame::default();
        map(PinSample(1 << 3 | 1 << 63), &PINS, &mut f);
        assert_eq!(f, Frame::default());
    }

    #[test]
    fn layered_takes_the_shift_table_for_shifted_pins() {
        let shift = PINS.with(6, Action::Button(Buttons::NORTH)).with(27, Action::None);
        let mut f = Frame::default();
        map_layered(PinSample(1 << 2), PinSample(1 << 6 | 1 << 27), &PINS, &shift, &mut f);
        assert_eq!((f.buttons, f.dpad), (Buttons::NORTH, Dpad::UP));
        map_layered(PinSample(1 << 6), PinSample(0), &PINS, &shift, &mut f);
        assert_eq!((f.buttons, f.dpad), (Buttons::SOUTH, Dpad::NONE));
    }

    #[test]
    fn buttons_and_directions_combine() {
        let mut f = Frame::default();
        map(PinSample(1 << 6 | 1 << 27), &PINS, &mut f);
        assert_eq!(f.buttons, Buttons::SOUTH);
        assert_eq!(f.dpad, Dpad::UP);
        assert_eq!(f.raw_dpad, Dpad::UP);
    }
}

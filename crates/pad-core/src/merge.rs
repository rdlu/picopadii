//! The merge (owner, 2026-11-13; design §6.4): the input of an added
//! controller joins the pad's own keys in one frame.
//!
//! The caller gives each pass the newest input of the added controller
//! ([`Merge::set`]), already in neutral terms ([`Added`]): the logical
//! buttons by position, the D-pad, and the two sticks after the
//! controller's own calibration. `None` is no controller, or input that
//! is too old: the merge then adds nothing.
//!
//! Two places in the pass:
//!
//! 1. **The buttons and the D-pad** ([`Merge::keys`]), in
//!    [`map_keys`](crate::Pipeline::map_keys), with the macro's inputs:
//!    after the map, before the direction stages. A press on either side
//!    counts (an OR), so a press of the pad is never lost. The direction
//!    stages (invert, 4-way, SOCD, the D-pad mode) then see one D-pad:
//!    SOCD cleans a left on the pad with a right on the controller as it
//!    cleans two keys of the pad. Turbo never drops them.
//! 2. **The sticks** ([`Merge::sticks`]), after the analog sticks
//!    ([`crate::analog::combine`]). A stick of the controller that is out
//!    of the dead zone takes the place of the frame's stick: the pad's
//!    D-pad as a stick and its analog stick. In the dead zone the frame
//!    keeps the pad's own stick. So the merge is the last word on the
//!    sticks, and it runs last.
//!
//! [`Setup`] is the profile's part: the buttons on or off, the sticks
//! on, off or swapped, the dead zone in percent.
//!
//! **Cost.** With no input (`None`: the default build, `added` not at
//! merge, no controller) each place is one test of an `Option`. With
//! input: a few ORs, and two squares for each stick.

use crate::frame::STICK_CENTER;
use crate::{Buttons, Dpad, Frame};

/// The largest value of a calibrated stick axis: full right or full up.
pub const AXIS_MAX: i16 = 32767;
/// The largest dead zone, in percent of a full deflection.
pub const MAX_DEAD_ZONE: u8 = 50;
/// The dead zone when the profile sets none (owner, 2026-11-13).
pub const DEFAULT_DEAD_ZONE: u8 = 10;

/// The added controller's input for one pass, in neutral terms.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Added {
    /// The buttons by position: the controller's bottom face button is
    /// [`Buttons::SOUTH`].
    pub buttons: Buttons,
    /// The D-pad as pressed.
    pub dpad: Dpad,
    /// The left stick, X then Y, after the controller's calibration:
    /// `-32767` to `32767`, right and up are positive.
    pub left: [i16; 2],
    /// The right stick, as `left`.
    pub right: [i16; 2],
}

/// Where the controller's sticks go.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Sticks {
    /// Nowhere: the frame keeps the pad's sticks.
    Off,
    /// Left to left, right to right.
    #[default]
    On,
    /// Left to right, right to left.
    Swap,
}

/// The profile's settings of the merge.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Setup {
    /// The controller's buttons and D-pad join the frame.
    pub buttons: bool,
    pub sticks: Sticks,
    /// The radius of the dead zone, in percent of a full deflection
    /// (`0` to [`MAX_DEAD_ZONE`]; more counts as the maximum).
    pub dead_zone: u8,
}

impl Setup {
    /// The defaults (owner, 2026-11-13): the buttons on, the sticks on, a
    /// dead zone of 10 %.
    pub const DEFAULT: Setup = Setup { buttons: true, sticks: Sticks::On, dead_zone: DEFAULT_DEAD_ZONE };
}

impl Default for Setup {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// The merge stage: the setup and this pass's input.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Merge {
    pub setup: Setup,
    input: Option<Added>,
}

impl Default for Merge {
    fn default() -> Self {
        Self::new()
    }
}

impl Merge {
    /// No input, the default setup.
    pub const fn new() -> Self {
        Self { setup: Setup::DEFAULT, input: None }
    }

    /// The input for the next pass; `None`: none (no controller, or its
    /// input is too old).
    #[inline]
    pub fn set(&mut self, input: Option<Added>) {
        self.input = input;
    }

    /// The input of this pass.
    pub const fn input(&self) -> Option<Added> {
        self.input
    }

    /// What the controller adds to the buttons and to the D-pad as
    /// pressed. Nothing with no input or with the buttons off.
    #[inline]
    pub fn keys(&self) -> (Buttons, Dpad) {
        match self.input {
            Some(a) if self.setup.buttons => (a.buttons, a.dpad),
            Some(_) | None => (Buttons::NONE, Dpad::NONE),
        }
    }

    /// The controller's sticks into `frame` (after the analog sticks): each
    /// one out of the dead zone takes the place of the frame's stick on its
    /// side ([`Setup::sticks`]). A neutral pass (a layer is open) keeps its
    /// centred sticks.
    #[inline]
    pub fn sticks(&self, frame: &mut Frame, neutral: bool) {
        let Some(a) = self.input else { return };
        if neutral {
            return;
        }
        let (to_left, to_right) = match self.setup.sticks {
            Sticks::Off => return,
            Sticks::On => (a.left, a.right),
            Sticks::Swap => (a.right, a.left),
        };
        let r = dead_zone_radius(self.setup.dead_zone);
        if out_of_dead_zone(to_left, r) {
            frame.left = position(to_left);
        }
        if out_of_dead_zone(to_right, r) {
            frame.right = position(to_right);
        }
    }
}

/// The dead zone's radius in calibrated units: `percent` of
/// [`AXIS_MAX`], cut at [`MAX_DEAD_ZONE`].
pub const fn dead_zone_radius(percent: u8) -> u32 {
    let p = if percent > MAX_DEAD_ZONE { MAX_DEAD_ZONE } else { percent };
    p as u32 * AXIS_MAX.unsigned_abs() as u32 / 100
}

/// The stick is further than `radius` from the centre (a circle).
pub const fn out_of_dead_zone(stick: [i16; 2], radius: u32) -> bool {
    let x = stick[0].unsigned_abs() as u32;
    let y = stick[1].unsigned_abs() as u32;
    // Each square is at most 32768², the sum below 2³²: no overflow.
    x * x + y * y > radius * radius
}

/// A calibrated stick on the frame's scale: X to the right, Y down (the
/// controller's up is the frame's `0`).
pub const fn position(stick: [i16; 2]) -> (u16, u16) {
    (axis(stick[0]), axis(negate(stick[1])))
}

/// `-v`, with `-32768` taken as `-32767`.
const fn negate(v: i16) -> i16 {
    if v == i16::MIN { AXIS_MAX } else { -v }
}

/// One calibrated axis (`-32767` to `32767`) on the frame's scale: `0`
/// at `-32767`, [`STICK_CENTER`] at `0`, `0xFFFF` at `32767`. `-32768` is
/// `-32767`.
pub const fn axis(v: i16) -> u16 {
    if v >= 0 {
        // At most 0x8000 + 0x7FFF = 0xFFFF.
        STICK_CENTER + v.unsigned_abs()
    } else {
        let a = if v == i16::MIN { AXIS_MAX.unsigned_abs() } else { v.unsigned_abs() };
        #[allow(clippy::cast_possible_truncation, reason = "a is at most 32767, so the step is at most 0x8000")]
        let step = (a as u32 * 0x8000 / AXIS_MAX.unsigned_abs() as u32) as u16;
        STICK_CENTER - step
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::{STICK_MAX, STICK_MIN};
    use crate::map::{Action, PinMap, PinSample};
    use crate::test_util::Lcg;
    use crate::{DpadMode, KeyPass, Pipeline, Settings, SocdMode};
    use std::vec::Vec;

    // The pad's keys in the pipeline tests: four directions and four
    // buttons on pins 1 to 8.
    const PINS: PinMap = PinMap::empty()
        .with(1, Action::Dpad(Dpad::UP))
        .with(2, Action::Dpad(Dpad::DOWN))
        .with(3, Action::Dpad(Dpad::LEFT))
        .with(4, Action::Dpad(Dpad::RIGHT))
        .with(5, Action::Button(Buttons::SOUTH))
        .with(6, Action::Button(Buttons::EAST))
        .with(7, Action::Button(Buttons::TL))
        .with(8, Action::Button(Buttons::START));
    const KEY_BUTTONS: u32 = Buttons::SOUTH.0 | Buttons::EAST.0 | Buttons::TL.0 | Buttons::START.0;
    const SOCD_MODES: [SocdMode; 5] =
        [SocdMode::Neutral, SocdMode::LastWins, SocdMode::UpPriority, SocdMode::FirstWins, SocdMode::Off];

    /// One `map_keys` pass with the pins `pins` held and `added` merged.
    fn pass(p: &mut Pipeline, pins: u64, added: Option<Added>, t: u64) -> Frame {
        p.merge.set(added);
        let mut f = Frame::default();
        let kp = KeyPass { game: PinSample(pins), ..KeyPass::default() };
        p.map_keys(&kp, t, &PINS, &PinMap::empty(), &mut f);
        p.merge.sticks(&mut f, kp.neutral);
        f
    }

    /// The buttons that the pins of `pins` map to.
    fn key_buttons(pins: u64) -> u32 {
        (5..=8).filter(|i| pins >> i & 1 == 1).fold(0, |m, i| match i {
            5 => m | Buttons::SOUTH.0,
            6 => m | Buttons::EAST.0,
            7 => m | Buttons::TL.0,
            _ => m | Buttons::START.0,
        })
    }

    /// Property: the frame's buttons are exactly the pad's and the
    /// controller's (an OR): a press of the pad is never lost, and nothing
    /// else comes in. With the buttons off, the pad's only.
    #[test]
    fn an_or_never_loses_a_press_of_the_pad() {
        let mut rng = Lcg(0xADD5);
        for buttons_on in [true, false] {
            let mut p = Pipeline::new(Settings::new(), 0);
            p.merge.setup.buttons = buttons_on;
            for t in 0..4000 {
                let pins = u64::from(rng.next()) & 0x1E0;
                let added = Added { buttons: Buttons(rng.next() & 0x3FFF), ..Added::default() };
                let f = pass(&mut p, pins, Some(added), t);
                let want = if buttons_on { key_buttons(pins) | added.buttons.0 } else { key_buttons(pins) };
                assert_eq!(f.buttons.0, want, "pins {pins:#x} added {:#x}", added.buttons.0);
                assert_eq!(f.buttons.0 & KEY_BUTTONS & key_buttons(pins), key_buttons(pins));
            }
        }
    }

    /// Property: for every SOCD mode but off, the D-pad after the OR has no
    /// opposing pair, for every combination of the pad's and the
    /// controller's directions, in any order. With off, the frame's D-pad
    /// is the OR as pressed.
    #[test]
    fn socd_after_the_or_gives_a_valid_direction() {
        for mode in SOCD_MODES {
            let mut p = Pipeline::new(Settings { socd: mode, ..Settings::new() }, 0);
            let mut rng = Lcg(0x50CD);
            // From rest, every pair of 4-bit D-pads; then a random walk.
            let all = (0u8..16).flat_map(|a| (0u8..16).map(move |b| (a, b)));
            let walk = (0..4000).map(|_| (rng.next() as u8 & 0x0F, rng.next() as u8 & 0x0F)).collect::<Vec<_>>();
            for (t, (keys, ctrl)) in all.chain(walk).enumerate() {
                let pins = (0..4).filter(|i| keys >> i & 1 == 1).fold(0u64, |m, i| m | 1 << (i + 1));
                // Pin 1 is up, 2 down, 3 left, 4 right: the D-pad bits in
                // the same order.
                let keys_dpad = Dpad(keys);
                let added = Added { dpad: Dpad(ctrl), ..Added::default() };
                let f = pass(&mut p, pins, Some(added), t as u64);
                assert_eq!(f.raw_dpad, Dpad(keys_dpad.0 | ctrl), "{mode:?}");
                if mode == SocdMode::Off {
                    assert_eq!(f.dpad, Dpad(keys_dpad.0 | ctrl), "{mode:?}");
                } else {
                    assert!(!f.dpad.has_opposing(), "{mode:?}: keys {keys:#x} ctrl {ctrl:#x} -> {:#x}", f.dpad.0);
                }
            }
        }
    }

    /// The controller's left and the pad's right: SOCD cleans the pair as
    /// two keys of the pad.
    #[test]
    fn a_pair_across_the_two_is_cleaned() {
        let mut p = Pipeline::new(Settings { socd: SocdMode::LastWins, ..Settings::new() }, 0);
        let left = Some(Added { dpad: Dpad::LEFT, ..Added::default() });
        assert_eq!(pass(&mut p, 0, left, 0).dpad, Dpad::LEFT);
        // Right on the pad after: last wins gives right.
        assert_eq!(pass(&mut p, 1 << 4, left, 1).dpad, Dpad::RIGHT);
        let mut n = Pipeline::new(Settings::new(), 0);
        assert_eq!(pass(&mut n, 1 << 4, left, 0).dpad, Dpad::NONE);
    }

    /// The D-pad mode takes the controller's D-pad as it takes the pad's.
    #[test]
    fn the_dpad_mode_takes_the_controllers_dpad() {
        let mut p = Pipeline::new(Settings { dpad_mode: DpadMode::LeftStick, ..Settings::new() }, 0);
        let f = pass(&mut p, 0, Some(Added { dpad: Dpad::UP, ..Added::default() }), 0);
        assert_eq!((f.dpad, f.left), (Dpad::NONE, (STICK_CENTER, STICK_MIN)));
    }

    /// Turbo's off half never drops the controller's buttons.
    #[test]
    fn turbo_keeps_the_controllers_buttons() {
        let mut p = Pipeline::new(Settings::new(), 0);
        p.turbo.set(1 << 5, 30);
        let added = Some(Added { buttons: Buttons::SOUTH, ..Added::default() });
        for t in (0..200_000).step_by(1000) {
            assert!(pass(&mut p, 1 << 5, added, t).buttons.contains(Buttons::SOUTH), "{t}");
        }
    }

    /// Out of the dead zone the controller's stick wins; in it the pad's
    /// stick (here the D-pad as the left stick) stays. Swap and off.
    #[test]
    fn the_sticks_win_out_of_the_dead_zone() {
        let s = Settings { dpad_mode: DpadMode::LeftStick, ..Settings::new() };
        let mut p = Pipeline::new(s, 0);
        let right_full = Added { left: [32767, 0], right: [0, 32767], ..Added::default() };
        let small = Added { left: [3000, 0], right: [0, -3000], ..Added::default() };
        // Down held on the pad: the D-pad's stick is down.
        let down = 1 << 2;
        let f = pass(&mut p, down, Some(small), 0);
        assert_eq!((f.left, f.right), ((STICK_CENTER, STICK_MAX), (STICK_CENTER, STICK_CENTER)));
        let f = pass(&mut p, down, Some(right_full), 1);
        assert_eq!((f.left, f.right), ((STICK_MAX, STICK_CENTER), (STICK_CENTER, STICK_MIN)));
        // A dead zone of 0: 3000 is out.
        p.merge.setup.dead_zone = 0;
        let f = pass(&mut p, down, Some(small), 2);
        assert_eq!((f.left, f.right), ((STICK_CENTER + 3000, STICK_CENTER), (STICK_CENTER, STICK_CENTER + 3000)));
        p.merge.setup.dead_zone = DEFAULT_DEAD_ZONE;
        p.merge.setup.sticks = Sticks::Swap;
        let f = pass(&mut p, 0, Some(right_full), 3);
        assert_eq!((f.left, f.right), ((STICK_CENTER, STICK_MIN), (STICK_MAX, STICK_CENTER)));
        p.merge.setup.sticks = Sticks::Off;
        let f = pass(&mut p, down, Some(right_full), 4);
        assert_eq!((f.left, f.right), ((STICK_CENTER, STICK_MAX), (STICK_CENTER, STICK_CENTER)));
    }

    /// Property: a controller stick in the dead zone never changes the
    /// frame; out of it, the frame's stick is the controller's.
    #[test]
    fn the_dead_zone_property() {
        let mut rng = Lcg(0xD2);
        for _ in 0..20_000 {
            let dz = rng.range(0, 60) as u8;
            let stick = [rng.range(0, 65535) as u16 as i16, rng.range(0, 65535) as u16 as i16];
            let m = Merge {
                setup: Setup { dead_zone: dz, ..Setup::DEFAULT },
                input: Some(Added { left: stick, ..Added::default() }),
            };
            let mut f = Frame { left: (1, 2), ..Frame::default() };
            m.sticks(&mut f, false);
            let r = u64::from(dead_zone_radius(dz));
            let d2 = (i64::from(stick[0]).pow(2) + i64::from(stick[1]).pow(2)) as u64;
            let want = if d2 > r * r { position(stick) } else { (1, 2) };
            assert_eq!(f.left, want, "{stick:?} {dz}");
        }
    }

    /// The drop: no input (`None`) adds nothing; the pad's keys work. A
    /// neutral pass (a layer is open) stays neutral with input.
    #[test]
    fn no_input_and_a_neutral_pass_add_nothing() {
        let mut p = Pipeline::new(Settings::new(), 0);
        let full = Added { buttons: Buttons(0x3FFF), dpad: Dpad::ALL, left: [32767; 2], right: [-32767; 2] };
        assert_eq!(pass(&mut p, 1 << 5, None, 0), Frame { buttons: Buttons::SOUTH, ..Frame::default() });
        p.merge.set(Some(full));
        let mut f = Frame::default();
        let kp = KeyPass { game: PinSample(1 << 5), neutral: true, ..KeyPass::default() };
        p.map_keys(&kp, 1, &PINS, &PinMap::empty(), &mut f);
        p.merge.sticks(&mut f, kp.neutral);
        assert_eq!(f, Frame::default());
        // The input comes back after the layer: it joins again.
        let f = pass(&mut p, 0, Some(full), 2);
        assert_eq!(f.buttons, Buttons(0x3FFF));
    }

    // The expected values come from the rules of the module comment and
    // the frame's scale (frame.rs), worked by hand.

    #[test]
    fn the_axis_ends_are_the_scale_ends() {
        assert_eq!(axis(0), STICK_CENTER);
        assert_eq!(axis(32767), STICK_MAX);
        assert_eq!(axis(-32767), STICK_MIN);
        assert_eq!(axis(i16::MIN), STICK_MIN);
        // Half: 0x8000 + 16384; 0x8000 − 16384 × 32768 / 32767 = 16384 −
        // 0.5, cut: 0x8000 − 16384.
        assert_eq!(axis(16384), 0xC000);
        assert_eq!(axis(-16384), 0x4000);
    }

    #[test]
    fn up_on_the_controller_is_up_on_the_frame() {
        assert_eq!(position([0, 32767]), (STICK_CENTER, STICK_MIN));
        assert_eq!(position([0, -32767]), (STICK_CENTER, STICK_MAX));
        assert_eq!(position([32767, 0]), (STICK_MAX, STICK_CENTER));
        assert_eq!(position([0, i16::MIN]), (STICK_CENTER, STICK_MAX));
    }

    #[test]
    fn the_dead_zone_is_a_circle() {
        // 10 % of 32767 is 3276 (cut).
        let r = dead_zone_radius(10);
        assert_eq!(r, 3276);
        assert!(!out_of_dead_zone([3276, 0], r));
        assert!(out_of_dead_zone([3277, 0], r));
        assert!(!out_of_dead_zone([0, -3276], r));
        // 2316² × 2 = 10 727 712 < 3276² = 10 732 176: in. 2317: out.
        assert!(!out_of_dead_zone([2316, -2316], r));
        assert!(out_of_dead_zone([2317, -2317], r));
        // 0 %: only the exact centre is in it.
        assert!(!out_of_dead_zone([0, 0], dead_zone_radius(0)));
        assert!(out_of_dead_zone([1, 0], dead_zone_radius(0)));
        // More than 50 % counts as 50 %: 16383.
        assert_eq!(dead_zone_radius(200), dead_zone_radius(50));
        assert_eq!(dead_zone_radius(50), 16383);
        // The corners of the square fit the sum.
        assert!(out_of_dead_zone([i16::MIN, i16::MIN], dead_zone_radius(50)));
    }
}

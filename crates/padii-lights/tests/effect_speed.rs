//! `LedEffect::uses_speed` agrees with the composer: for each effect,
//! two speeds give different frames if and only if the effect uses its
//! speed. The same presses and times run at both speeds.

use padii_boards::haute42_cosmox::{S16, keys};
use padii_config::{DEFAULT_RUMBLE_SPEED, EffectSpeed, LedEffect, Rumble, factory_default};
use padii_lights::{Colours, Input, KeySet, Layout, Look, Motion, Rgb8, Theme, compose};

/// The frames of 4 s at `speed`, one each 10 ms. B1 is pressed from
/// 100 ms to 300 ms, B4 from 1500 ms to 1600 ms.
fn frames(effect: LedEffect, speed: u8) -> Vec<[Rgb8; 16]> {
    let layout = Layout::new(&S16);
    let pins = factory_default(&S16).to_runtime(&S16).0;
    let look = Look {
        effect: EffectSpeed { effect, speed },
        colours: Colours::Default,
        rumble: Rumble::DEFAULT,
        rumble_speed: DEFAULT_RUMBLE_SPEED,
    };
    let theme = Theme::new(&layout, look, &pins);
    let (b1, b4) = (layout.index(keys::B1).unwrap(), layout.index(keys::B4).unwrap());
    let mut motion = Motion::new();
    (0..400u32)
        .map(|i| {
            let now = i * 10;
            let mut pressed = KeySet::EMPTY;
            if (100..300).contains(&now) {
                pressed = pressed.with(b1);
            }
            if (1500..1600).contains(&now) {
                pressed = pressed.with(b4);
            }
            let input = Input::new(now, pressed, 100);
            motion.update(&layout, &theme, &input);
            compose(&layout, &theme, &motion, &input)
        })
        .collect()
}

#[test]
fn the_speed_changes_the_frames_of_the_effects_that_use_it() {
    for effect in LedEffect::ALL {
        for (a, b) in [(20, 80), (1, 100), (50, 51)] {
            let differ = frames(effect, a) != frames(effect, b);
            assert_eq!(differ, effect.uses_speed(), "{effect:?} at speeds {a} and {b}");
        }
    }
}

#[test]
fn the_frames_of_an_effect_move() {
    // A guard for the test above: an effect that uses its speed moves
    // at all, so its frames are not all the same.
    for effect in LedEffect::ALL.into_iter().filter(|e| e.uses_speed()) {
        let f = frames(effect, 50);
        assert!(f.iter().any(|x| *x != f[0]), "{effect:?} does not move");
    }
}

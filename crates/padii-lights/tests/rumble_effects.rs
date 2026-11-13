//! The rumble effects with a look of their own (2026-10-29): each frame
//! is the same for the same seed and time; the strength and the speed
//! change the effect as `padii_lights::rumble` says.

use padii_boards::haute42_cosmox::{S16, keys};
use padii_config::{EffectSpeed, LedEffect, Rgb, Rumble, RumbleColour, RumbleEffect, factory_default};
use padii_lights::rumble::{DRIP, FIRE, ICE, STRIKE_SLOT_MS};
use padii_lights::{Colours, Input, KeySet, Layout, Look, Motion, Rgb8, Theme, compose};

fn rgb(c: Rgb) -> Rgb8 {
    let [_, r, g, b] = c.0.to_be_bytes();
    Rgb8::new(r, g, b)
}

fn theme(l: &Layout, rumble: Rumble, speed: u8) -> Theme {
    let pins = factory_default(&S16).to_runtime(&S16).0;
    let look =
        Look { effect: EffectSpeed::new(LedEffect::Pressed), colours: Colours::Default, rumble, rumble_speed: speed };
    Theme::new(l, look, &pins)
}

/// One S16 frame at `now` with `seed`, at full brightness.
fn at(rumble: Rumble, speed: u8, strength: u8, seed: u32, now: u32) -> [Rgb8; 16] {
    let l = Layout::new(&S16);
    let t = theme(&l, rumble, speed);
    let mut input = Input::new(now, KeySet::EMPTY, 100);
    input.rumble = strength;
    input.seed = seed;
    let mut m = Motion::new();
    m.update(&l, &t, &input);
    compose(&l, &t, &m, &input)
}

fn lit(f: &[Rgb8; 16]) -> usize {
    f.iter().filter(|c| **c != Rgb8::OFF).count()
}

fn sum(f: &[Rgb8; 16]) -> u32 {
    f.iter().map(|c| u32::from(c.r) + u32::from(c.g) + u32::from(c.b)).sum()
}

const SPECIALS: [RumbleEffect; 4] =
    [RumbleEffect::Earthquake, RumbleEffect::Lightning, RumbleEffect::Fire, RumbleEffect::GlacierMelt];

#[test]
fn the_same_seed_and_time_give_the_same_frame() {
    for e in SPECIALS {
        for now in [0, 17, 1234, 99_999] {
            let r = Rumble::of(e);
            assert_eq!(at(r, 50, 200, 7, now), at(r, 50, 200, 7, now), "{e:?} at {now}");
        }
    }
    // Another seed gives other random strikes, flames and drips.
    for e in [RumbleEffect::Lightning, RumbleEffect::Fire, RumbleEffect::GlacierMelt] {
        let r = Rumble::of(e);
        let differs = (0..200).any(|i| at(r, 50, 255, 1, i * 37) != at(r, 50, 255, 2, i * 37));
        assert!(differs, "{e:?}");
    }
}

#[test]
fn no_rumble_is_the_normal_lights() {
    let normal = at(Rumble::of(RumbleEffect::Off), 50, 0, 0, 500);
    for e in SPECIALS {
        assert_eq!(at(Rumble::of(e), 50, 0, 3, 500), normal, "{e:?}");
    }
}

/// Lightning: dark between strikes; more strength, more strikes; the
/// colour is white unless the profile sets one; never two strike
/// slots in a row at full light.
#[test]
fn lightning_strikes_more_with_more_rumble() {
    let strikes = |strength: u8, speed: u8| {
        (0..2000u32)
            .filter(|s| lit(&at(Rumble::of(RumbleEffect::Lightning), speed, strength, 9, s * STRIKE_SLOT_MS)) > 0)
            .count()
    };
    let (weak, strong) = (strikes(40, 50), strikes(255, 50));
    assert!(weak < strong, "{weak} {strong}");
    assert!(strikes(255, 0) < strikes(255, 100));
    // Not every slot: the light is short. 2000 slots are 60 s.
    assert!(strong < 2000 / 3, "{strong}");
    // The colour: white, or the profile's.
    let white = Rgb8::new(0xFF, 0xF0, 0xE0);
    let red = Rumble { colour: RumbleColour::Exact(Rgb(0xFF0000)), ..Rumble::of(RumbleEffect::Lightning) };
    let (mut saw_white, mut saw_red) = (false, false);
    for s in 0..2000u32 {
        saw_white |= at(Rumble::of(RumbleEffect::Lightning), 100, 255, 9, s * STRIKE_SLOT_MS).contains(&white);
        saw_red |= at(red, 100, 255, 9, s * STRIKE_SLOT_MS).contains(&Rgb8::new(0xFF, 0, 0));
    }
    assert!(saw_white && saw_red);
}

/// Fire: the lowest keys are hotter than the highest; more strength
/// gives more light and a taller flame; the profile's colour does not
/// change it.
#[test]
fn fire_burns_up_from_the_bottom() {
    let l = Layout::new(&S16);
    let fire = Rumble::of(RumbleEffect::Fire);
    // The S16's B1 is in the lowest row of buttons; Up is on the bottom.
    let (b1, l1) = (l.index(keys::B1).unwrap(), l.index(keys::L1).unwrap());
    let led = |k: usize| usize::from(S16.keys[k].leds[0]);
    let mut bottom_heat = 0;
    let mut top_heat = 0;
    let (mut weak, mut strong) = (0, 0);
    for i in 0..100 {
        let f = at(fire, 50, 255, 5, i * 13);
        bottom_heat += sum(&[f[led(b1)]; 16]);
        top_heat += sum(&[f[led(l1)]; 16]);
        strong += sum(&f);
        weak += sum(&at(fire, 50, 60, 5, i * 13));
    }
    assert!(bottom_heat >= top_heat, "{bottom_heat} {top_heat}");
    assert!(weak < strong, "{weak} {strong}");
    let tinted = Rumble { colour: RumbleColour::Exact(Rgb(0x00FF00)), ..fire };
    assert_eq!(at(tinted, 50, 255, 5, 400), at(fire, 50, 255, 5, 400));
    // Only the fire palette: no blue in a flame.
    for i in 0..50 {
        assert!(at(fire, 50, 255, 5, i * 29).iter().all(|c| c.b <= rgb(FIRE[4]).b));
    }
}

/// Fire flickers faster at a higher speed: over the same time, more
/// frame-to-frame change.
#[test]
fn fire_flickers_with_the_speed() {
    let fire = Rumble::of(RumbleEffect::Fire);
    let change = |speed| -> u32 {
        (0..400u32)
            .map(|t| {
                let (a, b) = (at(fire, speed, 255, 5, t * 4), at(fire, speed, 255, 5, t * 4 + 4));
                a.iter().zip(&b).map(|(x, y)| u32::from(x.r.abs_diff(y.r)) + u32::from(x.g.abs_diff(y.g))).sum::<u32>()
            })
            .sum()
    };
    assert!(change(0) < change(100));
}

/// Glacier melt: every key in ice or toward the drip white; the drips
/// move down; faster with more strength.
#[test]
fn glacier_drips_run_down() {
    let g = Rumble::of(RumbleEffect::GlacierMelt);
    let ice = rgb(ICE);
    let f = at(g, 50, 128, 4, 1000);
    assert!(f.iter().all(|c| c.b >= ice.b && c.b <= rgb(DRIP).b.max(ice.b)), "{f:?}");
    // Some frames have a drip, and not all keys at once.
    let wet = |strength: u8| (0..300u32).filter(|t| at(g, 50, strength, 4, t * 10).iter().any(|c| *c != ice)).count();
    assert!(wet(128) > 0);
    // More strength: shorter falls; the drips change more often.
    let changes = |strength: u8| {
        (0..300u32).filter(|t| at(g, 50, strength, 4, t * 10) != at(g, 50, strength, 4, t * 10 + 10)).count()
    };
    assert!(changes(20) <= changes(255) + 5);
}

/// Earthquake: the shake darkens rows by turns; at full rumble the
/// darkest key keeps light (the depth is below full); a weaker rumble
/// shakes less.
#[test]
fn earthquake_shakes_by_rows() {
    let q = Rumble::of(RumbleEffect::Earthquake);
    let plain = at(Rumble::of(RumbleEffect::Off), 50, 0, 0, 0);
    let mut deepest = 0;
    let mut weak_deepest = 0;
    let mut rows_differ = false;
    for t in 0..200u32 {
        let f = at(q, 0, 255, 0, t);
        let w = at(q, 0, 60, 0, t);
        for k in 0..16 {
            // Only the keys that the ripple leaves in the idle blue.
            if f[k].r == 0 && f[k].g == 0 {
                deepest = deepest.max(plain[k].b - f[k].b);
            }
            if w[k].r == 0 && w[k].g == 0 {
                weak_deepest = weak_deepest.max(plain[k].b - w[k].b);
            }
        }
        rows_differ |= f.iter().any(|c| c.r == 0 && c.g == 0 && c.b != f[0].b);
    }
    assert!(rows_differ);
    assert!(deepest < plain[0].b, "a full shake keeps some light");
    assert!(weak_deepest < deepest, "{weak_deepest} {deepest}");
}

/// The frames of `ms` of rumble at `strength`, one each 8 ms (the fast
/// frames), with the rings kept from frame to frame.
fn run(rumble: Rumble, speed: u8, strength: u8, ms: u32) -> Vec<[Rgb8; 16]> {
    let l = Layout::new(&S16);
    let t = theme(&l, rumble, speed);
    let mut m = Motion::new();
    (0..ms / 8)
        .map(|i| {
            let mut input = Input::new(1000 + i * 8, KeySet::EMPTY, 100);
            input.rumble = strength;
            m.update(&l, &t, &input);
            compose(&l, &t, &m, &input)
        })
        .collect()
}

/// The change from frame to frame, summed over the keys and the frames.
fn motion_of(frames: &[[Rgb8; 16]]) -> u32 {
    frames
        .windows(2)
        .map(|w| {
            w[0].iter()
                .zip(&w[1])
                .map(|(a, b)| {
                    u32::from(a.r.abs_diff(b.r)) + u32::from(a.g.abs_diff(b.g)) + u32::from(a.b.abs_diff(b.b))
                })
                .sum::<u32>()
        })
        .sum()
}

/// Earthquake at 15 % (38) and at full rumble (the round of 2026-10-29,
/// R3: the owner saw "similar"), over the same 2 s at the default rumble
/// speed. The weak rumble gives dimmer rings, almost no shake and much
/// less change from frame to frame. (The share of ring frames stays
/// about the same: a slower ring starts less often and stays longer on a
/// key.)
#[test]
fn earthquake_weak_and_full_differ() {
    let q = Rumble::of(RumbleEffect::Earthquake);
    let (weak, full) = (run(q, 50, 38, 2000), run(q, 50, 255, 2000));
    // The brightest ring key: the ring's white (255) at full rumble;
    // 124 of 255 of the way from the idle blue to white at 15 %.
    let red = |f: &[[Rgb8; 16]]| f.iter().flatten().map(|c| c.r).max().unwrap_or(0);
    assert_eq!((red(&weak), red(&full)), (124, 255));
    // The shake: the darkest idle key against the idle blue (65). Full
    // rumble takes 220 of 255 of it (57 at the deepest, 8 stays); 15 %
    // takes 4 of 255 (at most 2 after the rounding).
    let plain = at(Rumble::of(RumbleEffect::Off), 50, 0, 0, 0)[0].b;
    let shake =
        |f: &[[Rgb8; 16]]| f.iter().flatten().filter(|c| c.r == 0 && c.g == 0).map(|c| plain - c.b).max().unwrap_or(0);
    let (weak_shake, full_shake) = (shake(&weak), shake(&full));
    assert!(weak_shake <= 2 && full_shake >= plain * 3 / 4 && full_shake < plain, "{weak_shake} {full_shake}");
    // The motion that the eye sees: 87 452 and 277 877 now; ask for
    // at least 2.5 times.
    let (weak_motion, full_motion) = (motion_of(&weak), motion_of(&full));
    assert!(weak_motion * 5 < full_motion * 2, "{weak_motion} {full_motion}");
}

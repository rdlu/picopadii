//! The rumble effects with a look of their own (owner, 2026-10-29):
//! the Earthquake's shake, Lightning, Fire and Glacier melt. Each frame
//! is a pure function of the layout, the time, the seed, the rumble
//! strength (the host's level, 1–255) and the rumble speed, so the same
//! inputs give the same frame. No state, integer math, small tables.
//!
//! The work: one `RumbleFrame` constructor once per frame (a few hashes),
//! then [`RumbleFrame::key`] per key (a few compares and one blend).
//!
//! - **Earthquake**: the fast ripple ([`crate::motion`]) and a shake: a
//!   triangle wave of darkness that runs across the rows, each row a
//!   quarter wave behind the one below. The strength changes three
//!   things, so a weak rumble is a light tremor and a full rumble a
//!   violent quake (the round of 2026-10-29, R3: at 15 % and at 100 %
//!   the owner saw "similar"):
//!   - the ripple's speed ([`quake_speed`]): about half the effect speed
//!     for a weak rumble, the full effect speed at 255;
//!   - the rings' light ([`quake_ring_light`]): 40 % of the way from the
//!     key's colour to the ring's colour for a weak rumble, all of it at
//!     255;
//!   - the shake's depth: strength² × [`SHAKE_DEPTH`] (220 of 255) /
//!     255², so a weak rumble almost does not shake (4 at 15 %), and full
//!     rumble keeps some light (never a full on and off).
//!
//!   The rumble speed sets the effect speed under the ripple's speed, and
//!   the shake wave's period ([`SHAKE_MS_AT_100`]).
//! - **Lightning**: the keys are dark. In each slot of [`STRIKE_SLOT_MS`]
//!   a strike comes or not, from a hash of the seed and the slot: random,
//!   not periodic. No strike comes in the slot after a strike. A strike
//!   lights a band of keys across the plate in the colour for one slot,
//!   then fades in two slots (at most about 90 ms of light). The strength
//!   and the speed give more strikes (about 1 a second for a weak rumble,
//!   6 at full rumble and full speed).
//! - **Fire**: a flame from the lowest keys up, in the fire palette
//!   ([`FIRE`]). Each key's flicker is noise that moves from slot to slot
//!   ([`FLICKER_MS_AT_100`], scaled by the speed), blended in between so it
//!   does not jump. The strength makes the flame taller and hotter.
//! - **Glacier melt**: the keys are pale ice blue ([`ICE`]); white drips
//!   ([`DRIP`]) run down from the top at random places across the plate.
//!   The strength and the speed make the drips faster and more frequent.

use crate::colour::{blend, fade, mix};
use crate::layout::{Layout, MAX_KEYS};
use padii_config::Rgb;
use padii_config::leds::rumble::fast_effect_speed;

/// The Earthquake's shake: one wave in this time at effect speed 100
/// (rumble speed 0); at the default speed (175) 91 ms.
pub const SHAKE_MS_AT_100: u32 = 160;
/// The deepest shake, of 255, at full rumble: about 14 % of the light
/// stays.
pub const SHAKE_DEPTH: u32 = 220;
/// The Earthquake ring's light for the weakest rumble, of 255: 40 %.
const RING_LIGHT_MIN: u32 = 102;
/// The Earthquake ripple's speed for the weakest rumble, of 255 of the
/// effect speed: about half.
const QUAKE_SPEED_MIN: u32 = 128;

/// The Earthquake ripple's speed at effect speed `speed` for `strength`
/// (1–255): from about half of `speed` up to `speed` at 255, in a
/// straight line. The ring growth and the time between rings both
/// follow it ([`crate::motion`]).
pub fn quake_speed(speed: u8, strength: u8) -> u8 {
    let r = u32::from(strength);
    // At most `speed` (the factor is at most 255 / 255).
    byte(u32::from(speed) * (QUAKE_SPEED_MIN + (255 - QUAKE_SPEED_MIN) * r / 255) / 255)
}

/// The Earthquake ring's light for `strength` (1–255), of 255: from
/// [`RING_LIGHT_MIN`] (40 %) to 255 at full rumble, in a straight line.
/// The composer blends the key's colour to the ring's colour by it, so a
/// ring is never darker than both of them.
pub fn quake_ring_light(strength: u8) -> u8 {
    byte(RING_LIGHT_MIN + (255 - RING_LIGHT_MIN) * u32::from(strength) / 255)
}

/// A Lightning slot: a strike lasts one slot, and fades in two more.
pub const STRIKE_SLOT_MS: u32 = 30;
/// Half the width of a strike's band, in `across` units (0–255).
const STRIKE_HALF_WIDTH: u32 = 40;
/// The chance of a strike in a slot, in 65 536ths, is strength × effect
/// speed × this / 256: 0.17 at full rumble and full speed.
const STRIKE_CHANCE: u32 = 45;

/// Fire's flicker: new noise each this many ms at effect speed 100; at
/// the default speed (175) 68 ms.
pub const FLICKER_MS_AT_100: u32 = 120;
/// The fire palette, from cold to hot, at full scale: dark, deep red,
/// red, orange, yellow. Each step is 64 of the heat (0–255).
pub const FIRE: [Rgb; 5] = [Rgb(0x00_0000), Rgb(0x60_0000), Rgb(0xFF_0800), Rgb(0xFF_3800), Rgb(0xFF_9010)];

/// Glacier melt's ice and its drips, at full scale.
pub const ICE: Rgb = Rgb(0x40_80E0);
pub const DRIP: Rgb = Rgb(0xE0_F0FF);
/// A drip falls from the top to the bottom in this time at effect speed
/// 100 and the weakest rumble; full rumble halves it.
pub const DRIP_FALL_MS_AT_100: u32 = 2400;
/// Half a drip's width across the plate and its length down, in the
/// layout's 0–255 units.
const DRIP_HALF_WIDTH: u32 = 36;
const DRIP_HALF_LENGTH: u32 = 56;
/// The most drips at once: a new one each fall time / this.
const DRIPS: u32 = 3;

/// A 32-bit integer hash (lowbias32): the noise and the random strikes.
pub(crate) const fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^= x >> 16;
    x
}

/// The noise of `seed`, `a` and `b`.
const fn noise(seed: u32, a: u32, b: u32) -> u32 {
    hash(seed ^ hash(a.wrapping_mul(0x9E37_79B1) ^ b.wrapping_mul(0x85EB_CA77)))
}

fn byte(v: u32) -> u8 {
    u8::try_from(v).unwrap_or(u8::MAX)
}

/// A colour of the fire palette at `heat` (0–255), blended.
pub(crate) fn fire_colour(heat: u8) -> Rgb {
    let h = u32::from(heat);
    let i = usize::try_from(h / 64).unwrap_or(0).min(FIRE.len() - 2);
    blend(FIRE[i], FIRE[i + 1], (h % 64) * 4)
}

/// What one frame of a rumble effect needs, worked out once.
#[derive(Clone, Copy, Debug)]
pub(crate) enum RumbleFrame {
    /// The rows' place in the shake wave (0–255) and the depth.
    Shake { phase: u32, depth: u32 },
    /// Up to three strikes: (band centre across, light 0–255), and the
    /// colour.
    Lightning { strikes: [(u32, u32); 3], colour: Rgb },
    /// The flicker slot, the blend into the next one (0–255), the
    /// flame's height and its heat scale (both 0–255 and more).
    Fire { slot: u32, frac: u32, height: u32, scale: u32, seed: u32 },
    /// Up to [`DRIPS`] + 1 drips: (across, how far down, 0–255 + length).
    Glacier { drips: [Option<(u32, u32)>; DRIPS as usize + 1] },
}

/// The effect speed (100–250) of a rumble speed, never 0.
fn effect_speed(rumble_speed: u8) -> u32 {
    u32::from(fast_effect_speed(rumble_speed)).max(1)
}

impl RumbleFrame {
    /// The Earthquake's shake at `now` for `strength` (1–255).
    pub(crate) fn shake(now: u32, strength: u8, rumble_speed: u8) -> Self {
        let period = (SHAKE_MS_AT_100 * 100 / effect_speed(rumble_speed)).max(1);
        // Strength squared: a weak rumble almost does not shake.
        let r = u32::from(strength);
        Self::Shake { phase: now % period * 256 / period, depth: r * r * SHAKE_DEPTH / (255 * 255) }
    }

    /// Lightning's strikes at `now`.
    pub(crate) fn lightning(now: u32, seed: u32, strength: u8, rumble_speed: u8, colour: Rgb) -> Self {
        let chance = u32::from(strength) * effect_speed(rumble_speed) * STRIKE_CHANCE / 256;
        let strikes_in = |slot: u32| noise(seed, slot, 1) & 0xFFFF < chance;
        // No strike in the slot after a strike: never two in a row.
        let strike = |slot: u32| strikes_in(slot) && !strikes_in(slot.wrapping_sub(1));
        let slot = now / STRIKE_SLOT_MS;
        let mut strikes = [(0, 0); 3];
        // This slot full, then a half and a quarter.
        for (age, s) in strikes.iter_mut().enumerate() {
            let at = slot.wrapping_sub(u32::try_from(age).unwrap_or(0));
            if strike(at) {
                *s = (noise(seed, at, 2) & 0xFF, 255 >> age);
            }
        }
        Self::Lightning { strikes, colour }
    }

    /// Fire at `now`.
    pub(crate) fn fire(now: u32, seed: u32, strength: u8, rumble_speed: u8) -> Self {
        let every = (FLICKER_MS_AT_100 * 100 / effect_speed(rumble_speed)).max(1);
        let s = u32::from(strength);
        Self::Fire {
            slot: now / every,
            frac: now % every * 256 / every,
            // A weak rumble: the lowest third; full rumble: the top.
            height: 96 + s * 200 / 255,
            // A weak rumble: dark reds; full rumble: up to yellow.
            scale: 120 + s * 135 / 255,
            seed,
        }
    }

    /// Glacier melt at `now`.
    pub(crate) fn glacier(now: u32, seed: u32, strength: u8, rumble_speed: u8) -> Self {
        // 2400 ms at speed 100 and a weak rumble; full rumble halves it.
        let fall = (DRIP_FALL_MS_AT_100 * 100 / effect_speed(rumble_speed) * 255 / (255 + u32::from(strength))).max(1);
        let every = (fall / DRIPS).max(1);
        let n = now / every;
        let mut drips = [None; DRIPS as usize + 1];
        for (j, d) in drips.iter_mut().enumerate() {
            let at = n.wrapping_sub(u32::try_from(j).unwrap_or(0));
            let age = now.wrapping_sub(at.wrapping_mul(every));
            if age < fall {
                let down = age * (255 + 2 * DRIP_HALF_LENGTH) / fall;
                *d = Some((noise(seed, at, 3) & 0xFF, down));
            }
        }
        Self::Glacier { drips }
    }

    /// Key `k`'s colour this frame, from `c` (the lights' colour).
    pub(crate) fn key(&self, layout: &Layout, k: usize, c: Rgb) -> Rgb {
        let k = k.min(MAX_KEYS - 1);
        let (across, up) = (u32::from(layout.across[k]), u32::from(layout.up[k]));
        match *self {
            Self::Shake { phase, depth } => {
                // Four rows of the plate, each a quarter wave behind.
                let p = (phase + 256 - up / 64 * 64) % 256;
                let tri = p.abs_diff(128) * 2;
                fade(c, byte(tri.min(255) * depth / 255))
            }
            Self::Lightning { strikes, colour } => {
                let light = strikes
                    .iter()
                    .filter(|(x, l)| *l > 0 && x.abs_diff(across) <= STRIKE_HALF_WIDTH)
                    .map(|(_, l)| *l)
                    .max()
                    .unwrap_or(0);
                fade(colour, byte(255 - light.min(255)))
            }
            Self::Fire { slot, frac, height, scale, seed } => {
                let k32 = u32::try_from(k).unwrap_or(0);
                let a = noise(seed, slot, k32) & 0xFF;
                let b = noise(seed, slot.wrapping_add(1), k32) & 0xFF;
                let flicker = (a * (256 - frac) + b * frac) / 256;
                // Hot at the base, cooler up to the flame's top; the
                // flicker moves the edge by about a quarter of the plate.
                let heat = (height + flicker / 2).saturating_sub(up + 64);
                fire_colour(byte((heat * 2).min(255) * scale / 255))
            }
            Self::Glacier { drips } => {
                let down = (255 - up) + DRIP_HALF_LENGTH;
                let wet = drips
                    .iter()
                    .flatten()
                    .filter(|(x, _)| x.abs_diff(across) <= DRIP_HALF_WIDTH)
                    .map(|(_, d)| DRIP_HALF_LENGTH.saturating_sub(d.abs_diff(down)) * 255 / DRIP_HALF_LENGTH)
                    .max()
                    .unwrap_or(0);
                mix(ICE, DRIP, byte(wet.min(255)))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hash_spreads() {
        assert_ne!(hash(0), hash(1));
        assert_eq!(hash(12345), hash(12345));
    }

    #[test]
    fn the_fire_palette() {
        assert_eq!(fire_colour(0), Rgb(0));
        assert_eq!(fire_colour(64), FIRE[1]);
        assert_eq!(fire_colour(128), FIRE[2]);
        // 255: at the last step, 252 of 256 toward yellow.
        assert_eq!(fire_colour(255), blend(FIRE[3], FIRE[4], 252));
    }

    fn depth(strength: u8) -> u32 {
        match RumbleFrame::shake(0, strength, 50) {
            RumbleFrame::Shake { depth, .. } => depth,
            RumbleFrame::Lightning { .. } | RumbleFrame::Fire { .. } | RumbleFrame::Glacier { .. } => 0,
        }
    }

    /// The Earthquake's numbers for a weak rumble (15 %: 38) and full
    /// rumble, from the formulas in the module doc.
    #[test]
    fn the_quake_by_strength() {
        // 38² × 220 / 255² = 4.9; 128² × 220 / 255² = 55.4.
        assert_eq!((depth(1), depth(38), depth(128), depth(255)), (0, 4, 55, 220));
        // 175 × (128 + 127 × 38 / 255) / 255 = 175 × 146 / 255 = 100.2.
        assert_eq!((quake_speed(175, 38), quake_speed(175, 255), quake_speed(250, 255)), (100, 175, 250));
        assert_eq!(quake_speed(175, 1), 87);
        // 102 + 153 × 38 / 255 = 124.8.
        assert_eq!((quake_ring_light(1), quake_ring_light(38), quake_ring_light(255)), (102, 124, 255));
    }
}

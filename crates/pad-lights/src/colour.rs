//! Colour arithmetic, per channel, in integers.

use pad_config::Rgb;

/// One LED's value after the brightness: what the WS2812 chain gets
/// (the firmware puts the channels in the chain's order).
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Rgb8 {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb8 {
    pub const OFF: Self = Self::new(0, 0, 0);

    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }
}

/// A channel value; `v` is always 255 or less where it is used.
fn byte(v: u32) -> u8 {
    u8::try_from(v).unwrap_or(u8::MAX)
}

fn map(c: Rgb, f: impl Fn(u32) -> u32) -> Rgb {
    Rgb::new(byte(f(c.r().into())), byte(f(c.g().into())), byte(f(c.b().into())))
}

/// The lighter tint of a pressed key: each channel halfway to 255.
pub(crate) fn tint(c: Rgb) -> Rgb {
    map(c, |v| v + (255 - v) / 2)
}

/// A quarter of the colour: the keys behind the chase's head.
pub(crate) fn quarter(c: Rgb) -> Rgb {
    map(c, |v| v / 4)
}

/// `a` to `b` by `f` / 256 (`f` below 256).
pub(crate) fn blend(a: Rgb, b: Rgb, f: u32) -> Rgb {
    let mix = |x: u8, y: u8| byte((u32::from(x) * (256 - f) + u32::from(y) * f) / 256);
    Rgb::new(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()))
}

/// The colour at `level` percent (100 or less): `v * level / 100`.
pub(crate) fn scale(c: Rgb, level: u8) -> Rgb8 {
    let s = |v: u8| byte(u32::from(v) * u32::from(level) / 100);
    Rgb8::new(s(c.r()), s(c.g()), s(c.b()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channel_rules() {
        assert_eq!(tint(Rgb(0xFF0000)), Rgb(0xFF7F7F));
        assert_eq!(tint(Rgb(0x000000)), Rgb(0x7F7F7F));
        assert_eq!(tint(Rgb(0xFFFFFF)), Rgb(0xFFFFFF));
        assert_eq!(quarter(Rgb(0x0000FF)), Rgb(0x00003F));
        assert_eq!(blend(Rgb(0xFF0000), Rgb(0x0000FF), 0), Rgb(0xFF0000));
        // 255 * 128 / 256 = 127.5.
        assert_eq!(blend(Rgb(0xFF0000), Rgb(0x0000FF), 128), Rgb(0x7F007F));
        assert_eq!(scale(Rgb(0xFFFFFF), 37), Rgb8::new(94, 94, 94));
        assert_eq!(scale(Rgb(0x000041), 37), Rgb8::new(0, 0, 24));
        assert_eq!(scale(Rgb(0xFFFFFF), 0), Rgb8::OFF);
        assert_eq!(scale(Rgb(0x123456), 100), Rgb8::new(0x12, 0x34, 0x56));
    }
}

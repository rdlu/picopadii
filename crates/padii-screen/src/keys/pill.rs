//! Pill-shaped keys (design §6.8.1): two half circles joined by straight
//! sides, at the length and the angle of the model's key.
//!
//! A pill is drawn into a small bitmap when the layout is made
//! ([`Pills::new`]), not taken from tables made at compile time: a model
//! can give any angle from 0 to 179 degrees and any length, and a model
//! with no pill pays only for the code. The bitmap keeps one span for
//! each column (a pill is convex). The draw makes the outline and the
//! ring from the spans, a column at a time, as the round keys do.
//!
//! The pixel rule is the one of the round shapes: a pixel is inside when
//! its centre is near the pill's long axis (a segment). The limits are
//! those of the round shapes, so a pill as long as it is wide is the
//! round shape of its size, and its ring is the round shape two pixels
//! smaller (a test checks both).

use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::prelude::*;
use padii_boards::Model;

use super::{KeyState, ShapeSet};
use crate::buffer::Canvas;
use crate::screen::MAX_KEYS;

/// The longest pill, in pixels (odd). A longer pill is drawn at this
/// length.
pub const PILL_MAX: usize = 23;
/// The most different pills (a width, a length and an angle) in one
/// layout. A key with a pill over the limit is drawn round.
pub const MAX_PILLS: usize = 4;

/// Fixed point: 12 fraction bits.
const ONE: i64 = 1 << 12;

/// The largest squared distance from the axis that is inside, in
/// quarters of a pixel squared, by radius (the width's half, 0 to 5).
/// From the round shapes `SHAPE_5` to `SHAPE_11` and their rings.
const LIMIT: [i64; 6] = [1, 4, 25, 49, 81, 132];

/// sin(0°) to sin(90°), in fixed point. Made at compile time: the
/// series to x¹⁷ is exact to far below a fixed-point step.
const SIN: [i16; 91] = sin_table();

const fn sin_table() -> [i16; 91] {
    let mut table = [0i16; 91];
    let mut deg = 0;
    while deg <= 90 {
        let x = deg as f64 * core::f64::consts::PI / 180.0;
        let (mut term, mut sum, mut n) = (x, x, 1);
        while n < 9 {
            term = -term * x * x / ((2 * n) as f64 * (2 * n + 1) as f64);
            sum += term;
            n += 1;
        }
        // At most 4096: it fits.
        table[deg] = (sum * ONE as f64 + 0.5) as i16;
        deg += 1;
    }
    table
}

/// The cosine and the sine of `angle` degrees (0 to 179), in fixed point.
fn cos_sin(angle: u16) -> (i64, i64) {
    let a = usize::from(angle % 180);
    if a <= 90 {
        (i64::from(SIN[90 - a]), i64::from(SIN[a]))
    } else {
        (-i64::from(SIN[a - 90]), i64::from(SIN[180 - a]))
    }
}

/// The rows of one column that are inside: `len` rows from `top`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Span {
    top: u8,
    len: u8,
}

impl Span {
    /// The span of `mask`: one run of set bits, or none.
    fn of(mask: u32) -> Span {
        if mask == 0 {
            return Span::default();
        }
        // At most 23 rows: they fit.
        Span { top: mask.trailing_zeros() as u8, len: (32 - mask.leading_zeros() - mask.trailing_zeros()) as u8 }
    }

    const fn mask(self) -> u32 {
        // `len` is at most PILL_MAX (23): no overflow.
        ((1u32 << self.len) - 1) << self.top
    }
}

/// The pill's length on the screen: the round shape's `width` (odd),
/// times the model's length over the key's diameter, to the nearest odd
/// number. Never shorter than `width`.
pub fn pill_length(width: i32, length: u16, diameter: u16) -> i32 {
    let (w, l, d) = (i64::from(width), i64::from(length), i64::from(diameter.max(1)));
    // The nearest odd number to x is 2 * floor(x / 2) + 1.
    let half = (w * l / (2 * d)).clamp(0, PILL_MAX as i64 / 2);
    (2 * half as i32 + 1).max(width)
}

/// One pill bitmap, centred on its key: a square box of `2 * half + 1`
/// pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pill {
    width: u8,
    length: u8,
    angle: u8,
    half: u8,
    /// The pill: one span for each column of the box.
    fill: [Span; PILL_MAX],
    /// The pill two pixels narrower: its outline is the turbo ring.
    inner: [Span; PILL_MAX],
    /// How far the pill reaches from its centre pixel, in x and in y.
    reach: (u8, u8),
}

impl Pill {
    const EMPTY: Pill = Pill {
        width: 0,
        length: 0,
        angle: 0,
        half: 0,
        fill: [Span { top: 0, len: 0 }; PILL_MAX],
        inner: [Span { top: 0, len: 0 }; PILL_MAX],
        reach: (0, 0),
    };

    /// A pill `width` pixels wide (odd, 5 to 11) and `length` pixels long
    /// (odd, from `width` to [`PILL_MAX`]), its long axis `angle` degrees
    /// clockwise from the x axis (y goes down). `None` for a width out of
    /// range.
    pub fn new(width: i32, length: i32, angle: u16) -> Option<Pill> {
        if !(5..=11).contains(&width) || width % 2 == 0 {
            return None;
        }
        let mut length = length.clamp(width, PILL_MAX as i32);
        if (length - width) % 2 != 0 {
            length -= 1;
        }
        let r = (width / 2) as usize;
        let half = length / 2;
        let (c, s) = cos_sin(angle);
        // Half the axis, in fixed point.
        let h = i64::from((length - width) / 2) * ONE;
        // The squared distance of (dx, dy) from the axis, in 24 fraction
        // bits, times 4, against the limit in quarters.
        let inside = |dx: i32, dy: i32, limit: i64| {
            let (dx, dy) = (i64::from(dx), i64::from(dy));
            let t = (dx * c + dy * s).clamp(-h, h);
            let (ex, ey) = (dx * ONE * ONE - t * c, dy * ONE * ONE - t * s);
            4 * (ex * ex + ey * ey) <= limit << 48
        };
        let mut pill = Pill {
            width: width as u8,
            length: length as u8,
            angle: (angle % 180) as u8,
            half: half as u8,
            ..Pill::EMPTY
        };
        let side = pill.side();
        let column = |x: usize, limit: i64| {
            let dx = x as i32 - half;
            (0..=2 * half).filter(|&y| inside(dx, y - half, limit)).fold(0u32, |m, y| m | 1 << y)
        };
        for (x, span) in pill.fill[..side].iter_mut().enumerate() {
            *span = Span::of(column(x, LIMIT[r]));
        }
        // The narrower pill, less every pixel next to the outline (the
        // 3 × 3 erosion of the interior): so the ring keeps its gap at
        // every angle. Each part is one run of rows, so the result is too.
        let interior = |x: i32| {
            let m = Self::mask(&pill.fill, side, x);
            m & m << 1 & m >> 1 & Self::mask(&pill.fill, side, x - 1) & Self::mask(&pill.fill, side, x + 1)
        };
        for (x, span) in pill.inner[..side].iter_mut().enumerate() {
            let xi = x as i32;
            let near = interior(xi - 1) & interior(xi) & interior(xi + 1);
            let clear = near & near << 1 & near >> 1;
            *span = Span::of(column(x, LIMIT[r - 2]) & clear);
        }
        let reach_x = (0..side).filter(|&x| pill.fill[x].len > 0).map(|x| (x as i32 - half).abs()).max();
        let reach_y = pill.fill[..side]
            .iter()
            .filter(|s| s.len > 0)
            .map(|s| (i32::from(s.top) - half).abs().max(i32::from(s.top) + i32::from(s.len) - 1 - half))
            .max();
        pill.reach = (reach_x.unwrap_or(0) as u8, reach_y.unwrap_or(0) as u8);
        Some(pill)
    }

    /// The box's side, in pixels.
    fn side(&self) -> usize {
        2 * usize::from(self.half) + 1
    }

    /// Half the box's side: the box spans `-half..=half` around the centre.
    pub fn half(&self) -> i32 {
        i32::from(self.half)
    }

    /// How far the pill's pixels reach from the centre pixel, in x and y.
    pub fn reach(&self) -> (i32, i32) {
        (i32::from(self.reach.0), i32::from(self.reach.1))
    }

    /// The width, the length (pixels) and the angle (degrees).
    pub fn size(&self) -> (i32, i32, u16) {
        (i32::from(self.width), i32::from(self.length), u16::from(self.angle))
    }

    fn mask(spans: &[Span; PILL_MAX], side: usize, x: i32) -> u32 {
        match usize::try_from(x) {
            Ok(x) if x < side => spans[x].mask(),
            _ => 0,
        }
    }

    /// The pixels of column `x` with a 4-neighbour outside: the outline.
    fn edge(spans: &[Span; PILL_MAX], side: usize, x: i32) -> u32 {
        let m = Self::mask(spans, side, x);
        let interior = m & m << 1 & m >> 1 & Self::mask(spans, side, x - 1) & Self::mask(spans, side, x + 1);
        m & !interior
    }

    /// Column `x` of the box in `state`, bit 0 the top row.
    fn column(&self, x: usize, state: KeyState) -> u32 {
        let side = self.side();
        let x = x as i32;
        let ring = if state.turbo { Self::edge(&self.inner, side, x) } else { 0 };
        if state.pressed { Self::mask(&self.fill, side, x) & !ring } else { Self::edge(&self.fill, side, x) | ring }
    }

    /// Whether the pixel (dx, dy) from the centre is inside the pill
    /// (outline included): what a pressed key covers.
    pub fn inside(&self, dx: i32, dy: i32) -> bool {
        let h = self.half();
        (-h..=h).contains(&dx) && (-h..=h).contains(&dy) && self.fill[(dx + h) as usize].mask() >> (dy + h) & 1 == 1
    }

    /// Whether the pixel (dx, dy) from the centre is lit in `state`.
    pub fn lit(&self, dx: i32, dy: i32, state: KeyState) -> bool {
        let h = self.half();
        (-h..=h).contains(&dx) && (-h..=h).contains(&dy) && self.column((dx + h) as usize, state) >> (dy + h) & 1 == 1
    }

    /// The pixels of the pill in `state`, centred on `centre`.
    pub fn pixels(&self, centre: Point, state: KeyState) -> impl Iterator<Item = Pixel<BinaryColor>> + '_ {
        let h = self.half();
        (-h..=h).flat_map(move |dy| {
            (-h..=h)
                .filter(move |&dx| self.lit(dx, dy, state))
                .map(move |dx| Pixel(centre + Point::new(dx, dy), BinaryColor::On))
        })
    }

    /// Draws the pill in `state`, centred on `centre`: the pixels of
    /// [`Pill::pixels`], a column at a time, in two bands of 16 rows at most.
    pub fn draw<D: Canvas>(&self, target: &mut D, centre: Point, state: KeyState) -> Result<(), D::Error> {
        let n = self.side();
        let (mut upper, mut lower) = ([0u16; PILL_MAX], [0u16; PILL_MAX]);
        for x in 0..n {
            let col = self.column(x, state);
            // Split into the two bands: each part fits 16 bits.
            upper[x] = (col & 0xFFFF) as u16;
            lower[x] = (col >> 16) as u16;
        }
        let (left, top) = (centre.x - self.half(), centre.y - self.half());
        let rows = n as i32;
        target.blit_columns(left, top, rows.min(16), &upper[..n], BinaryColor::On)?;
        if rows > 16 {
            target.blit_columns(left, top + 16, rows - 16, &lower[..n], BinaryColor::On)?;
        }
        Ok(())
    }
}

/// The pills of a layout: the different pill bitmaps, and which key
/// uses which.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pills {
    shapes: [Pill; MAX_PILLS],
    count: u8,
    /// How much shorter than the model's length, in steps of 2 px.
    trim: u8,
    /// By model key index: an index into `shapes`, or [`ROUND`].
    of: [u8; MAX_KEYS],
}

/// A key with no pill bitmap.
const ROUND: u8 = u8::MAX;

impl Pills {
    /// No pills: every key is round.
    pub const NONE: Pills = Pills { shapes: [Pill::EMPTY; MAX_PILLS], count: 0, trim: 0, of: [ROUND; MAX_KEYS] };

    /// The pills of the keys in `drawn` (a mask over the model's keys),
    /// with the widths of `set`, `2 * trim` pixels shorter than the
    /// model's length (never shorter than round). Keys with the same
    /// width, length and angle share one bitmap.
    pub fn new(model: &Model, set: &ShapeSet, drawn: u32, trim: u8) -> Pills {
        let mut pills = Pills { trim, ..Pills::NONE };
        for (i, k) in model.keys.iter().enumerate().take(MAX_KEYS) {
            let padii_boards::Shape::Pill { length, angle } = k.shape else { continue };
            if drawn >> i & 1 == 0 {
                continue;
            }
            let width = set.shape(k.size).size();
            let px = pill_length(width, length, model.diameter(k.size)) - 2 * i32::from(trim);
            let Some(pill) = Pill::new(width, px, angle) else { continue };
            let count = usize::from(pills.count);
            let found = pills.shapes[..count].iter().position(|p| p.size() == pill.size());
            let index = match found {
                Some(j) => j,
                None if count < MAX_PILLS => {
                    pills.shapes[count] = pill;
                    pills.count += 1;
                    count
                }
                // Over the limit: the key stays round.
                None => continue,
            };
            // At most MAX_PILLS (4): it fits.
            pills.of[i] = index as u8;
        }
        pills
    }

    /// The pill of model key `key`, or `None` for a round key.
    pub fn of(&self, key: usize) -> Option<&Pill> {
        self.shapes.get(usize::from(*self.of.get(key)?))
    }

    /// Whether a pill is longer than it is wide: a shorter one can still
    /// be tried.
    pub fn any_longer(&self) -> bool {
        self.shapes[..self.count()].iter().any(|p| p.length > p.width)
    }

    /// How much shorter the pills are than the model's length, in steps
    /// of 2 px (the layout's last resort).
    pub fn trim(&self) -> u8 {
        self.trim
    }

    /// The number of different pill bitmaps.
    pub fn count(&self) -> usize {
        usize::from(self.count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buffer::FrameBuffer;
    use crate::keys::{SHAPE_5, SHAPE_7, SHAPE_9, SHAPE_11, Shape};

    const STATES: [KeyState; 4] = [
        KeyState { pressed: false, turbo: false },
        KeyState { pressed: true, turbo: false },
        KeyState { pressed: false, turbo: true },
        KeyState { pressed: true, turbo: true },
    ];

    fn every_pill() -> impl Iterator<Item = Pill> {
        [5, 7, 9, 11].into_iter().flat_map(|w| {
            (w..=PILL_MAX as i32)
                .step_by(2)
                .flat_map(move |l| (0..180).map(move |a| Pill::new(w, l, a).expect("a valid width")))
        })
    }

    #[test]
    fn the_sine_table() {
        assert_eq!(SIN[0], 0);
        assert_eq!(SIN[30], 2048);
        assert_eq!(SIN[90], 4096);
        assert_eq!(cos_sin(0), (4096, 0));
        assert_eq!(cos_sin(90), (0, 4096));
        assert_eq!(cos_sin(120), (-2048, SIN[60].into()));
    }

    #[test]
    fn the_length_on_the_screen() {
        // The C16-S: 39 mm pills on 24 mm keys.
        assert_eq!(pill_length(9, 390, 240), 15);
        assert_eq!(pill_length(7, 390, 240), 11);
        // As long as wide: round.
        assert_eq!(pill_length(9, 240, 240), 9);
        assert_eq!(pill_length(9, 100, 240), 9);
        assert_eq!(pill_length(11, 2000, 240), PILL_MAX as i32);
    }

    /// A pill as long as it is wide draws the round shape of its size,
    /// at every angle, in every state.
    #[test]
    fn a_short_pill_is_the_round_shape() {
        let shapes: [(&Shape, i32); 4] = [(&SHAPE_5, 5), (&SHAPE_7, 7), (&SHAPE_9, 9), (&SHAPE_11, 11)];
        for (shape, w) in shapes {
            for angle in [0, 45, 60, 90, 120, 179] {
                let pill = Pill::new(w, w, angle).expect("a valid width");
                for state in STATES {
                    let (mut a, mut b) = (FrameBuffer::new(), FrameBuffer::new());
                    shape.draw(&mut a, Point::new(20, 20), state).expect("infallible");
                    pill.draw(&mut b, Point::new(20, 20), state).expect("infallible");
                    assert!(a == b, "width {w} angle {angle} {state:?}");
                }
            }
        }
    }

    #[test]
    fn pills_are_symmetric_and_in_their_box() {
        for p in every_pill() {
            let h = p.half();
            let (w, l, a) = p.size();
            for state in STATES {
                for dy in -h..=h {
                    for dx in -h..=h {
                        // A half turn maps the pill on itself.
                        assert_eq!(p.lit(dx, dy, state), p.lit(-dx, -dy, state), "{w} {l} {a} at {dx},{dy}");
                    }
                }
            }
            // At 0 and 90 degrees, mirror images too; and the length.
            if a == 0 {
                assert_eq!(p.reach(), ((l - 1) / 2, (w - 1) / 2), "{w} {l}");
            }
            if a == 90 {
                assert_eq!(p.reach(), ((w - 1) / 2, (l - 1) / 2), "{w} {l}");
            }
            // The box is large enough: the pill reaches no further.
            let (rx, ry) = p.reach();
            assert!(rx <= h && ry <= h);
        }
    }

    /// No ring pixel touches an outline pixel, diagonals included, and
    /// each state has pixels.
    #[test]
    fn ring_keeps_a_gap_from_the_outline() {
        let normal = STATES[0];
        for p in every_pill() {
            let h = p.half();
            let (w, l, a) = p.size();
            let ring = |dx, dy| p.lit(dx, dy, STATES[2]) && !p.lit(dx, dy, normal);
            let mut rings = 0;
            for dy in -h..=h {
                for dx in -h..=h {
                    if !ring(dx, dy) {
                        continue;
                    }
                    rings += 1;
                    for (ex, ey) in (-1..=1).flat_map(|ey| (-1..=1).map(move |ex| (ex, ey))) {
                        assert!(!p.lit(dx + ex, dy + ey, normal), "{w} {l} {a} at {dx},{dy}");
                    }
                }
            }
            assert!(rings > 0, "{w} {l} {a}: no ring");
        }
    }

    /// The columns draw the pixels of [`Pill::pixels`], across page
    /// edges and the screen's edges.
    #[test]
    fn drawn_columns_equal_the_pixels() {
        for p in [Pill::new(9, 15, 60), Pill::new(11, 23, 90), Pill::new(7, 11, 120), Pill::new(11, 19, 33)] {
            let p = p.expect("a valid width");
            for state in STATES {
                for centre in [Point::new(2, 2), Point::new(20, 11), Point::new(64, 36), Point::new(126, 62)] {
                    let (mut fast, mut slow) = (FrameBuffer::new(), FrameBuffer::new());
                    p.draw(&mut fast, centre, state).expect("infallible");
                    slow.draw_iter(p.pixels(centre, state)).expect("infallible");
                    assert!(fast == slow, "{:?} at {centre:?} {state:?}", p.size());
                }
            }
        }
    }

    /// The four states of a C16-S pill: turbo adds the ring, pressed fills,
    /// pressed with turbo darkens the ring.
    #[test]
    fn the_four_states() {
        let p = Pill::new(9, 15, 60).expect("a valid width");
        let count = |state| {
            let h = p.half();
            (-h..=h).flat_map(|y| (-h..=h).map(move |x| (x, y))).filter(|&(x, y)| p.lit(x, y, state)).count()
        };
        let (normal, pressed, turbo, both) = (count(STATES[0]), count(STATES[1]), count(STATES[2]), count(STATES[3]));
        assert!(turbo > normal && pressed > turbo && both < pressed);
        assert_eq!(turbo - normal, pressed - both);
        // A 9 × 15 pill covers about 9 × 6 + π 4.5² ≈ 118 pixels.
        assert!((105..=130).contains(&pressed), "{pressed}");
    }

    #[test]
    fn keys_share_a_bitmap() {
        use padii_boards::haute42_cosmox::S16;
        use padii_boards::haute42_cosmox_m_ultra::C16_S;
        assert_eq!(Pills::new(&S16, &crate::keys::ROOMY, u32::MAX, 0), Pills::NONE);
        let pills = Pills::new(&C16_S, &crate::keys::ROOMY, u32::MAX, 0);
        // Four pills, two angles.
        assert_eq!(pills.count(), 2);
        let with_pill = (0..C16_S.keys.len()).filter(|&i| pills.of(i).is_some()).count();
        assert_eq!(with_pill, 4);
        // Not drawn: no bitmap.
        assert_eq!(Pills::new(&C16_S, &crate::keys::ROOMY, 0, 0).count(), 0);
    }
}

//! The key shapes and the four key states (design §6.8.1).
//!
//! Key shapes are hand-made bitmaps with odd sizes, so each one is
//! symmetric around its centre pixel (embedded-graphics' `Circle` with an
//! even diameter is not). Each size leaves room for an outline, a one
//! pixel gap and an inner ring, for the turbo states. Pill keys are in
//! [`pill`]: drawn when the layout is made, at the model's angle.

use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::prelude::*;

use crate::buffer::Canvas;
use padii_boards::Size;

pub mod pill;
pub use pill::{MAX_PILLS, PILL_MAX, Pill, Pills};

/// A key's look. Turbo is drawn as an inner ring.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeyState {
    pub pressed: bool,
    pub turbo: bool,
}

/// The largest shape, in pixels.
const MAX: usize = 11;

/// One shape: the outline, the area inside it (outline included) and
/// the inner ring, one bit per pixel, bit 0 the left column.
#[derive(Debug)]
pub struct Shape {
    size: u8,
    outline: [u16; MAX],
    fill: [u16; MAX],
    ring: [u16; MAX],
    /// The columns of each state as [`Canvas::blit_columns`] takes them
    /// (bit 0 the top row), by [`state_index`]: made at compile time.
    drawn: [[u16; MAX]; 4],
}

/// The index of `state` in [`Shape`]'s drawn rows.
const fn state_index(state: KeyState) -> usize {
    (state.pressed as usize) << 1 | state.turbo as usize
}

/// Rows of `#` and `.` to bits.
const fn bits(rows: &[&str]) -> [u16; MAX] {
    let mut out = [0u16; MAX];
    let mut y = 0;
    while y < rows.len() {
        let r = rows[y].as_bytes();
        let mut x = 0;
        while x < r.len() {
            if r[x] == b'#' {
                out[y] |= 1 << x;
            }
            x += 1;
        }
        y += 1;
    }
    out
}

const fn shape(outline: &[&str], ring: &[&str]) -> Shape {
    assert!(outline.len() <= MAX && outline.len() == ring.len() && outline.len() % 2 == 1);
    let o = bits(outline);
    // Inside: from the first to the last outline pixel of each row.
    let mut fill = [0u16; MAX];
    let mut y = 0;
    while y < MAX {
        if o[y] != 0 {
            let first = o[y].trailing_zeros();
            let last = 15 - o[y].leading_zeros();
            fill[y] = ((1u32 << (last + 1)) - (1u32 << first)) as u16;
        }
        y += 1;
    }
    let ring = bits(ring);
    // The same rule as `Shape::lit`, a row at a time, then turned into
    // columns: bit y of column x is pixel (x, y).
    let mut drawn = [[0u16; MAX]; 4];
    let mut s = 0;
    while s < 4 {
        let (pressed, turbo) = (s & 2 != 0, s & 1 != 0);
        let mut y = 0;
        while y < MAX {
            let r = if turbo { ring[y] } else { 0 };
            let row = if pressed { fill[y] & !r } else { o[y] | r };
            let mut x = 0;
            while x < MAX {
                drawn[s][x] |= (row >> x & 1) << y;
                x += 1;
            }
            y += 1;
        }
        s += 1;
    }
    Shape { size: outline.len() as u8, outline: o, fill, ring, drawn }
}

pub const SHAPE_5: Shape =
    shape(&[".###.", "#...#", "#...#", "#...#", ".###."], &[".....", ".....", "..#..", ".....", "....."]);

pub const SHAPE_7: Shape = shape(
    &["..###..", ".#...#.", "#.....#", "#.....#", "#.....#", ".#...#.", "..###.."],
    &[".......", ".......", "...#...", "..#.#..", "...#...", ".......", "......."],
);

pub const SHAPE_9: Shape = shape(
    &[
        "..#####..",
        ".#.....#.",
        "#.......#",
        "#.......#",
        "#.......#",
        "#.......#",
        "#.......#",
        ".#.....#.",
        "..#####..",
    ],
    &[
        ".........",
        ".........",
        "...###...",
        "..#...#..",
        "..#...#..",
        "..#...#..",
        "...###...",
        ".........",
        ".........",
    ],
);

pub const SHAPE_11: Shape = shape(
    &[
        "...#####...",
        ".##.....##.",
        ".#.......#.",
        "#.........#",
        "#.........#",
        "#.........#",
        "#.........#",
        "#.........#",
        ".#.......#.",
        ".##.....##.",
        "...#####...",
    ],
    &[
        "...........",
        "...........",
        "....###....",
        "...#...#...",
        "..#.....#..",
        "..#.....#..",
        "..#.....#..",
        "...#...#...",
        "....###....",
        "...........",
        "...........",
    ],
);

impl Shape {
    /// The width and height in pixels (odd).
    pub const fn size(&self) -> i32 {
        self.size as i32
    }

    /// Whether the pixel (x, y) of the box is lit in `state`.
    pub fn lit(&self, x: usize, y: usize, state: KeyState) -> bool {
        let bit = |rows: &[u16; MAX]| rows[y] >> x & 1 == 1;
        let ring = state.turbo && bit(&self.ring);
        if state.pressed { bit(&self.fill) && !ring } else { bit(&self.outline) || ring }
    }

    /// Whether the pixel (x, y) of the box is inside the shape (outline
    /// included): what a pressed key covers.
    pub fn inside(&self, x: i32, y: i32) -> bool {
        let n = self.size();
        (0..n).contains(&x) && (0..n).contains(&y) && self.fill[y as usize] >> x & 1 == 1
    }

    /// The pixels of the key in `state`, centred on `centre`.
    pub fn pixels(&self, centre: Point, state: KeyState) -> impl Iterator<Item = Pixel<BinaryColor>> + '_ {
        let n = self.size as usize;
        let half = (n / 2) as i32;
        (0..n).flat_map(move |y| {
            (0..n)
                .filter(move |&x| self.lit(x, y, state))
                .map(move |x| Pixel(centre + Point::new(x as i32 - half, y as i32 - half), BinaryColor::On))
        })
    }

    /// Draws the key in `state`, centred on `centre`: the same pixels as
    /// [`Shape::pixels`], a column at a time.
    pub fn draw<D: Canvas>(&self, target: &mut D, centre: Point, state: KeyState) -> Result<(), D::Error> {
        let n = self.size as usize;
        let half = (n / 2) as i32;
        let cols = &self.drawn[state_index(state)][..n];
        target.blit_columns(centre.x - half, centre.y - half, n as i32, cols, BinaryColor::On)
    }
}

/// Which shape each key size of the model gets.
#[derive(Debug)]
pub struct ShapeSet {
    pub small: &'static Shape,
    pub large: &'static Shape,
    /// The next shape above large, or large itself when it cannot fit.
    pub jumbo: &'static Shape,
}

/// Jumbo keys 11 px, large keys 9 px, small keys 5 px.
pub const ROOMY: ShapeSet = ShapeSet { small: &SHAPE_5, large: &SHAPE_9, jumbo: &SHAPE_11 };
/// For a short key-map area: jumbo keys 9 px, large keys 7 px, small keys 5 px.
pub const COMPACT: ShapeSet = ShapeSet { small: &SHAPE_5, large: &SHAPE_7, jumbo: &SHAPE_9 };
/// The last resort: jumbo keys drawn as large ones, 7 px.
pub const COMPACT_NO_JUMBO: ShapeSet = ShapeSet { small: &SHAPE_5, large: &SHAPE_7, jumbo: &SHAPE_7 };

impl ShapeSet {
    pub fn shape(&self, size: Size) -> &'static Shape {
        match size {
            Size::Small => self.small,
            Size::Large => self.large,
            Size::Jumbo => self.jumbo,
        }
    }

    /// The larger of the small and large shapes: the room the key map
    /// leaves at its edges. A jumbo key that needs more moves in instead.
    pub fn max(&self) -> i32 {
        self.small.size().max(self.large.size())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [&Shape; 4] = [&SHAPE_5, &SHAPE_7, &SHAPE_9, &SHAPE_11];

    #[test]
    fn shapes_are_odd_square_and_symmetric() {
        for s in ALL {
            let n = s.size() as usize;
            assert_eq!(n % 2, 1);
            for grid in [&s.outline, &s.ring, &s.fill] {
                let at = |x: usize, y: usize| grid[y] >> x & 1 == 1;
                for (y, row) in grid.iter().enumerate() {
                    if y >= n {
                        assert_eq!(*row, 0);
                        continue;
                    }
                    assert_eq!(row >> n, 0);
                    for x in 0..n {
                        assert_eq!(at(x, y), at(n - 1 - x, y), "mirror x");
                        assert_eq!(at(x, y), at(x, n - 1 - y), "mirror y");
                        assert_eq!(at(x, y), at(y, x), "transpose");
                    }
                }
            }
        }
    }

    #[test]
    fn ring_keeps_a_gap_from_the_outline() {
        // No ring pixel touches an outline pixel, diagonals included.
        for s in ALL {
            let n = s.size();
            let at = |g: &[u16; MAX], x: i32, y: i32| {
                (0..n).contains(&x) && (0..n).contains(&y) && g[y as usize] >> x & 1 == 1
            };
            for y in 0..n {
                for x in 0..n {
                    if at(&s.ring, x, y) {
                        for (dx, dy) in (-1..=1).flat_map(|dy| (-1..=1).map(move |dx| (dx, dy))) {
                            assert!(!at(&s.outline, x + dx, y + dy), "size {n} at {x},{y}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn jumbo_is_the_next_shape_up() {
        for set in [&ROOMY, &COMPACT] {
            assert_eq!(set.shape(Size::Jumbo).size(), set.shape(Size::Large).size() + 2);
            assert_eq!(set.max(), set.large.size());
        }
        assert_eq!(COMPACT_NO_JUMBO.shape(Size::Jumbo).size(), COMPACT.shape(Size::Large).size());
    }

    #[test]
    fn the_four_states() {
        let s = &SHAPE_7;
        let count =
            |state| (0..7).flat_map(|y| (0..7).map(move |x| (x, y))).filter(|&(x, y)| s.lit(x, y, state)).count();
        let normal = count(KeyState { pressed: false, turbo: false });
        let pressed = count(KeyState { pressed: true, turbo: false });
        let turbo = count(KeyState { pressed: false, turbo: true });
        let both = count(KeyState { pressed: true, turbo: true });
        assert_eq!(normal, 16);
        assert_eq!(turbo, normal + 4);
        assert_eq!(pressed, 37);
        assert_eq!(both, pressed - 4);
        // The ring of a pressed turbo key is dark, its centre lit.
        assert!(!s.lit(3, 2, KeyState { pressed: true, turbo: true }));
        assert!(s.lit(3, 3, KeyState { pressed: true, turbo: true }));
    }

    /// The precomputed columns draw the pixels of [`Shape::pixels`].
    #[test]
    fn drawn_columns_equal_the_pixels() {
        use crate::buffer::FrameBuffer;
        use embedded_graphics::prelude::Point;
        for s in [&SHAPE_5, &SHAPE_7, &SHAPE_9, &SHAPE_11] {
            for state in [(false, false), (true, false), (false, true), (true, true)] {
                let state = KeyState { pressed: state.0, turbo: state.1 };
                for centre in [Point::new(2, 2), Point::new(20, 11), Point::new(64, 36), Point::new(126, 62)] {
                    let (mut fast, mut slow) = (FrameBuffer::new(), FrameBuffer::new());
                    s.draw(&mut fast, centre, state).unwrap();
                    slow.draw_iter(s.pixels(centre, state)).unwrap();
                    assert!(fast == slow, "{} at {centre:?} {state:?}", s.size());
                }
            }
        }
    }
}

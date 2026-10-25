//! The S16 key table and the key shapes.
//!
//! Key shapes are hand-made bitmaps with odd sizes, so each one is
//! symmetric around its centre pixel (embedded-graphics' `Circle` with an
//! even diameter is not). Each size leaves room for an outline, a one
//! pixel gap and an inner ring, for the turbo states.

use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeySize {
    /// The menu keys (A1, A2, S1, S2).
    Small,
    Normal,
    /// The big thumb key.
    Large,
}

pub struct Key {
    pub name: &'static str,
    #[expect(dead_code, reason = "documents the pin map; the model file will use it")]
    pub gpio: u8,
    /// Centre, in layout units (see [`S16`]).
    pub x: i32,
    pub y: i32,
    pub size: KeySize,
}

const fn key(name: &'static str, gpio: u8, x: i32, y: i32, size: KeySize) -> Key {
    Key { name, gpio, x, y, size }
}

use KeySize::{Large, Normal, Small};

/// The S16, UNVERIFIED: the centres and radii come from GP2040-CE's
/// COSMOX OLED layout "G16/S16" (`configs/Haute42COSMOX/BoardConfig.h`,
/// `DEFAULT_BOARD_LAYOUT_A_ALT2` and `_B_ALT2`), in that layout's pixel
/// units. Radius 4 is a normal key, 5 the large one, 2 a small one. The
/// model file will hold millimetres measured on a real pad; the drawing
/// fits whatever units it gets into the key-map area.
pub const S16: [Key; 20] = [
    key("Up2", 27, 47, 19, Normal),
    key("Left", 5, 32, 27, Normal),
    key("Down", 3, 42, 27, Normal),
    key("Right", 4, 50, 32, Normal),
    key("L3b", 26, 40, 45, Normal),
    key("L3", 18, 64, 17, Normal),
    key("Up", 2, 53, 49, Large),
    key("R3", 19, 66, 45, Normal),
    key("A2", 21, 77, 15, Small),
    key("A1", 20, 84, 15, Small),
    key("S1", 16, 91, 15, Small),
    key("S2", 17, 98, 15, Small),
    key("X", 10, 59, 27, Normal),
    key("Y", 11, 69, 25, Normal),
    key("RB", 12, 79, 25, Normal),
    key("LB", 13, 89, 27, Normal),
    key("A", 6, 59, 37, Normal),
    key("B", 7, 69, 35, Normal),
    key("RT", 8, 79, 35, Normal),
    key("LT", 9, 89, 37, Normal),
];

/// A key's look. Turbo is drawn as an inner ring.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyState {
    pub pressed: bool,
    pub turbo: bool,
}

/// One shape: the outline and the inner ring, as rows of `#`.
pub struct Shape {
    pub outline: &'static [&'static str],
    pub ring: &'static [&'static str],
}

pub const SHAPE_5: Shape = Shape {
    outline: &[".###.", "#...#", "#...#", "#...#", ".###."],
    ring: &[".....", ".....", "..#..", ".....", "....."],
};

pub const SHAPE_7: Shape = Shape {
    outline: &["..###..", ".#...#.", "#.....#", "#.....#", "#.....#", ".#...#.", "..###.."],
    ring: &[".......", ".......", "...#...", "..#.#..", "...#...", ".......", "......."],
};

pub const SHAPE_9: Shape = Shape {
    outline: &[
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
    ring: &[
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
};

pub const SHAPE_11: Shape = Shape {
    outline: &[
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
    ring: &[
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
};

/// Which shape each key size gets.
pub struct ShapeSet {
    pub small: &'static Shape,
    pub normal: &'static Shape,
    pub large: &'static Shape,
}

/// Normal keys 9 px, the large key 11 px.
pub const ROOMY: ShapeSet = ShapeSet { small: &SHAPE_5, normal: &SHAPE_9, large: &SHAPE_11 };
/// For a short key-map area: normal keys 7 px, the large key 9 px.
pub const COMPACT: ShapeSet = ShapeSet { small: &SHAPE_5, normal: &SHAPE_7, large: &SHAPE_9 };

impl ShapeSet {
    pub fn shape(&self, size: KeySize) -> &'static Shape {
        match size {
            Small => self.small,
            Normal => self.normal,
            Large => self.large,
        }
    }
}

impl Shape {
    pub fn size(&self) -> i32 {
        self.outline.len() as i32
    }

    /// Whether (x, y) is inside the outline (outline included).
    fn inside(&self, x: usize, y: usize) -> bool {
        let row = self.outline[y].as_bytes();
        let first = row.iter().position(|&c| c == b'#');
        let last = row.iter().rposition(|&c| c == b'#');
        matches!((first, last), (Some(a), Some(b)) if a <= x && x <= b)
    }

    /// The pixels of the key in `state`, centred on `centre`.
    pub fn pixels(&self, centre: Point, state: KeyState) -> impl Iterator<Item = Pixel<BinaryColor>> + '_ {
        let n = self.outline.len();
        let half = (n / 2) as i32;
        (0..n).flat_map(move |y| {
            (0..n).filter_map(move |x| {
                let outline = self.outline[y].as_bytes()[x] == b'#';
                let ring = state.turbo && self.ring[y].as_bytes()[x] == b'#';
                let on = if state.pressed { self.inside(x, y) && !ring } else { outline || ring };
                on.then(|| Pixel(centre + Point::new(x as i32 - half, y as i32 - half), BinaryColor::On))
            })
        })
    }

    pub fn draw<D: DrawTarget<Color = BinaryColor>>(
        &self,
        target: &mut D,
        centre: Point,
        state: KeyState,
    ) -> Result<(), D::Error> {
        target.draw_iter(self.pixels(centre, state))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> [&'static Shape; 4] {
        [&SHAPE_5, &SHAPE_7, &SHAPE_9, &SHAPE_11]
    }

    #[test]
    fn shapes_are_odd_square_and_symmetric() {
        for s in all() {
            let n = s.outline.len();
            assert_eq!(n % 2, 1);
            for grid in [s.outline, s.ring] {
                assert_eq!(grid.len(), n);
                for (y, row) in grid.iter().enumerate() {
                    assert_eq!(row.len(), n);
                    let r = row.as_bytes();
                    for x in 0..n {
                        let c = r[x];
                        assert_eq!(c, r[n - 1 - x], "mirror x");
                        assert_eq!(c, grid[n - 1 - y].as_bytes()[x], "mirror y");
                        assert_eq!(c, grid[x].as_bytes()[y], "transpose");
                    }
                }
            }
        }
    }

    #[test]
    fn ring_keeps_a_gap_from_the_outline() {
        // No ring pixel touches an outline pixel, diagonals included.
        for s in all() {
            let n = s.outline.len() as i32;
            let at = |g: &[&str], x: i32, y: i32| {
                (0..n).contains(&x) && (0..n).contains(&y) && g[y as usize].as_bytes()[x as usize] == b'#'
            };
            for y in 0..n {
                for x in 0..n {
                    if at(s.ring, x, y) {
                        for dy in -1..=1 {
                            for dx in -1..=1 {
                                assert!(!at(s.outline, x + dx, y + dy), "size {n} at {x},{y}");
                            }
                        }
                    }
                }
            }
        }
    }
}

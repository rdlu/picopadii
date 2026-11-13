//! The live view of the added controller (owner, 2026-11-08 and
//! 2026-11-09; design §6.8.9): the controller drawn as a controller. The
//! shoulders (ZL over L, R over ZR) at the top corners; four places under
//! them for the two sticks, the D-pad and the face buttons; the small
//! buttons (−, +, Capture, Home) and the gyro bar in the middle.
//!
//! The places: two at the top, at the outer sides; two lower, nearer the
//! middle, half a place down. [`PadShape`] says which part is in which
//! place. The face buttons are the Nintendo diamond: X at the top, A at
//! the right, B at the bottom, Y at the left.

use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{Circle, PrimitiveStyle, PrimitiveStyleBuilder, Rectangle, StrokeAlignment};

use crate::buffer::Canvas;

/// A button of the live view. Its bit in [`Live::buttons`] is its code
/// ([`PadButton::bit`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PadButton {
    Up,
    Down,
    Left,
    Right,
    A,
    B,
    X,
    Y,
    L,
    R,
    ZL,
    ZR,
    Minus,
    Plus,
    Home,
    Capture,
    /// The left stick's click.
    LStick,
    /// The right stick's click.
    RStick,
}

impl PadButton {
    pub const ALL: [PadButton; 18] = [
        PadButton::Up,
        PadButton::Down,
        PadButton::Left,
        PadButton::Right,
        PadButton::A,
        PadButton::B,
        PadButton::X,
        PadButton::Y,
        PadButton::L,
        PadButton::R,
        PadButton::ZL,
        PadButton::ZR,
        PadButton::Minus,
        PadButton::Plus,
        PadButton::Home,
        PadButton::Capture,
        PadButton::LStick,
        PadButton::RStick,
    ];

    /// The button's bit in [`Live::buttons`].
    pub const fn bit(self) -> u32 {
        1 << self as u32
    }
}

/// Where the controller's parts are (owner, 2026-11-09).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PadShape {
    /// The D-pad top left, the face buttons top right, both sticks lower
    /// in the middle: the 8BitDo Pro 3 (a PlayStation layout). The
    /// default: the pad cannot tell the controllers apart.
    Symmetric,
    /// The left stick top left, the face buttons top right, the D-pad
    /// lower left, the right stick lower right: the Nintendo Pro
    /// Controller.
    Offset,
}

impl PadShape {
    pub const ALL: [PadShape; 2] = [PadShape::Symmetric, PadShape::Offset];
}

/// The controller's input for the live view: plain values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Live {
    /// Left X, left Y, right X, right Y: -128 to 127, up and right
    /// positive.
    pub sticks: [i8; 4],
    /// The pressed buttons: [`PadButton::bit`] of each.
    pub buttons: u32,
    /// The gyro bar's fill: 0 (still) to 255 (full). The caller picks
    /// the scale.
    pub gyro: u8,
}

/// A part in one of the four places.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PadPart {
    LeftStick,
    RightStick,
    Dpad,
    Face,
}

impl PadShape {
    /// The parts in the places: top left, top right, lower left, lower
    /// right.
    pub const fn places(self) -> [PadPart; 4] {
        match self {
            PadShape::Symmetric => [PadPart::Dpad, PadPart::Face, PadPart::LeftStick, PadPart::RightStick],
            PadShape::Offset => [PadPart::LeftStick, PadPart::Face, PadPart::Dpad, PadPart::RightStick],
        }
    }
}

/// A shoulder button's height: a frame of 3 rows.
const SHOULDER_H: i32 = 3;
/// The shoulders' rows (two, one pixel apart) and the gap under them.
const SHOULDERS_H: i32 = 2 * SHOULDER_H + 1 + 1;
/// The gap between a top place and the lower place next to it.
const SIDE_GAP: i32 = 2;
/// The gap between the two lower places.
const MIDDLE_GAP: i32 = 3;
/// The gyro bar's height: the frame and two rows of fill.
const GYRO_H: i32 = 4;
/// The small buttons in the middle: a square of this side (owner,
/// 2026-11-09: was 3, with a pressed state of one pixel). Released, its
/// frame; pressed, filled: the 3 × 3 pixels in the frame change.
const SMALL: i32 = 5;
/// The gyro bar is at least this wide to read.
const MIN_GYRO_W: i32 = 12;
/// The places are at least this wide to read (a circle with its dot, a
/// cluster of 3 × 3 buttons).
pub const MIN_D: i32 = 11;

/// Where the parts of the live view go in an area.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LiveLayout {
    /// A place's side (odd: a circle has a centre pixel).
    pub d: i32,
    /// The places' top left corners: top left, top right, lower left,
    /// lower right.
    pub places: [Point; 4],
    /// The side of a button of the D-pad and of the face buttons.
    pub button: i32,
    /// ZL, L, R, ZR.
    pub shoulders: [Rectangle; 4],
    /// −, +, Capture, Home.
    pub small: [Rectangle; 4],
    /// The gyro bar.
    pub gyro: Rectangle,
    /// Every part is in the area and readable.
    pub fits: bool,
}

/// The live view's layout in `area`, with places of at most `max_d`.
pub fn layout_with(area: Rectangle, max_d: i32) -> LiveLayout {
    let (w, h) = (area.size.width as i32, area.size.height as i32);
    // The height: the shoulders, a top place, half a place more.
    let by_h = (h - SHOULDERS_H) * 2 / 3;
    // The width: four places, the side gaps and the middle gap.
    let by_w = (w - 2 * SIDE_GAP - MIDDLE_GAP) / 4;
    let mut d = by_h.min(by_w).min(max_d);
    if d % 2 == 0 {
        d -= 1;
    }
    let total_w = 4 * d + 2 * SIDE_GAP + MIDDLE_GAP;
    let total_h = SHOULDERS_H + d / 2 + d;
    let x0 = area.top_left.x + (w - total_w) / 2;
    let y0 = area.top_left.y + (h - total_h).max(0) / 2;
    let top = y0 + SHOULDERS_H;
    let low = top + d / 2;
    let places = [
        Point::new(x0, top),
        Point::new(x0 + total_w - d, top),
        Point::new(x0 + d + SIDE_GAP, low),
        Point::new(x0 + total_w - 2 * d - SIDE_GAP, low),
    ];
    let bar = |x: i32, row: i32| Rectangle::new(Point::new(x, y0 + row), Size::new(d.max(0) as u32, SHOULDER_H as u32));
    let shoulders =
        [bar(places[0].x, 0), bar(places[0].x, SHOULDER_H + 1), bar(places[1].x, SHOULDER_H + 1), bar(places[1].x, 0)];
    // The middle: between the two top places, above the lower ones.
    let mid_l = places[0].x + d + SIDE_GAP;
    let mid_r = places[1].x - SIDE_GAP;
    let centre = (mid_l + mid_r) / 2;
    let gyro_w = mid_r - mid_l;
    let gyro = Rectangle::new(Point::new(mid_l, y0), Size::new(gyro_w.max(0) as u32, GYRO_H as u32));
    // − and + under the bar; Capture and Home under them if they fit above
    // the lower places, else beside them in one row. One free row under
    // the bar (2026-11-09: two rows of the larger squares fit then).
    let row1 = y0 + GYRO_H + 1;
    let two_rows = row1 + 2 * SMALL + 1 < low;
    let sq = |x: i32, y: i32| Rectangle::new(Point::new(x, y), Size::new(SMALL as u32, SMALL as u32));
    let small = if two_rows {
        let (lx, rx) = (centre - 3 - SMALL, centre + 3);
        let row2 = row1 + SMALL + 1;
        [sq(lx, row1), sq(rx, row1), sq(lx, row2), sq(rx, row2)]
    } else {
        // −, Capture | Home, +.
        let step = SMALL + 2;
        [sq(centre - 2 * step, row1), sq(centre + step + 1, row1), sq(centre - step, row1), sq(centre + 1, row1)]
    };
    let small_fit =
        small.iter().all(|r| r.top_left.y + SMALL <= low && r.top_left.x >= mid_l && r.top_left.x + SMALL <= mid_r);
    let button = ((d - 2) / 3).clamp(2, 5);
    let fits = d >= MIN_D && total_h <= h && total_w <= w && gyro_w >= MIN_GYRO_W && small_fit;
    LiveLayout { d, places, button, shoulders, small, gyro, fits }
}

/// `(dx, dy)` moved in to the circle of radius `reach` (a stick in a
/// corner of its square: the dot stays in its ring).
fn in_circle(dx: i32, dy: i32, reach: i32) -> (i32, i32) {
    let (dx, dy) = (dx.clamp(-reach, reach), dy.clamp(-reach, reach));
    let len2 = dx * dx + dy * dy;
    if len2 <= reach * reach {
        return (dx, dy);
    }
    // The integer square root, rounded up, so the result is inside.
    let mut len = 0;
    while len * len < len2 {
        len += 1;
    }
    (dx * reach / len, dy * reach / len)
}

/// A button: filled while pressed, else its frame (or one pixel when it
/// is too small for a frame with a hole).
fn draw_button<D: Canvas>(target: &mut D, r: Rectangle, pressed: bool) -> Result<(), D::Error> {
    if pressed {
        return r.into_styled(PrimitiveStyle::with_fill(BinaryColor::On)).draw(target);
    }
    if r.size.width < 3 || r.size.height < 3 {
        return Pixel(r.top_left + Point::new(0, r.size.height as i32 - 1), BinaryColor::On).draw(target);
    }
    r.into_styled(PrimitiveStyle::with_stroke(BinaryColor::On, 1)).draw(target)
}

/// A stick in its place: the ring (two pixels thick while it is
/// pressed) and a dot at its position (`None`: no input, no dot).
fn draw_stick<D: Canvas>(
    target: &mut D,
    at: Point,
    d: i32,
    xy: Option<(i8, i8)>,
    pressed: bool,
) -> Result<(), D::Error> {
    let style = PrimitiveStyleBuilder::new()
        .stroke_color(BinaryColor::On)
        .stroke_width(if pressed { 2 } else { 1 })
        .stroke_alignment(StrokeAlignment::Inside)
        .build();
    Circle::new(at, d as u32).into_styled(style).draw(target)?;
    let Some((x, y)) = xy else { return Ok(()) };
    let r = d / 2;
    // The dot stays inside the ring: its centre at most r - 3 out.
    let reach = (r - 3).max(0);
    let (dx, dy) = in_circle(i32::from(x) * reach / 127, -i32::from(y) * reach / 127, reach);
    let c = at + Point::new(r + dx, r + dy);
    // A plus of five pixels.
    let dot = [c, c + Point::new(1, 0), c - Point::new(1, 0), c + Point::new(0, 1), c - Point::new(0, 1)];
    target.draw_iter(dot.into_iter().map(|p| Pixel(p, BinaryColor::On)))
}

/// Four buttons in a diamond, centred in the place at `at`: top, right,
/// bottom, left.
fn draw_diamond<D: Canvas>(target: &mut D, at: Point, d: i32, b: i32, pressed: [bool; 4]) -> Result<(), D::Error> {
    let step = b + 1;
    let side = 2 * step + b;
    let o = at + Point::new((d - side) / 2, (d - side) / 2);
    let size = Size::new(b as u32, b as u32);
    let spots = [Point::new(step, 0), Point::new(2 * step, step), Point::new(step, 2 * step), Point::new(0, step)];
    for (p, on) in spots.into_iter().zip(pressed) {
        draw_button(target, Rectangle::new(o + p, size), on)?;
    }
    Ok(())
}

/// Draws the live view of `live` (`None`: no input yet, the dots left
/// out and the buttons released) on the layout `l` of `shape`. Returns
/// `l.fits`.
pub fn draw_on<D: Canvas>(
    target: &mut D,
    l: &LiveLayout,
    shape: PadShape,
    live: Option<&Live>,
) -> Result<bool, D::Error> {
    let pressed = live.map_or(0, |v| v.buttons);
    let on = |b: PadButton| pressed & b.bit() != 0;
    for (part, at) in shape.places().into_iter().zip(l.places) {
        match part {
            PadPart::LeftStick => {
                let xy = live.map(|v| (v.sticks[0], v.sticks[1]));
                draw_stick(target, at, l.d, xy, on(PadButton::LStick))?;
            }
            PadPart::RightStick => {
                let xy = live.map(|v| (v.sticks[2], v.sticks[3]));
                draw_stick(target, at, l.d, xy, on(PadButton::RStick))?;
            }
            PadPart::Dpad => {
                let keys = [PadButton::Up, PadButton::Right, PadButton::Down, PadButton::Left];
                draw_diamond(target, at, l.d, l.button, keys.map(on))?;
            }
            PadPart::Face => {
                // The Nintendo diamond: X top, A right, B bottom, Y left.
                let keys = [PadButton::X, PadButton::A, PadButton::B, PadButton::Y];
                draw_diamond(target, at, l.d, l.button, keys.map(on))?;
            }
        }
    }
    let shoulders = [PadButton::ZL, PadButton::L, PadButton::R, PadButton::ZR];
    for (r, b) in l.shoulders.into_iter().zip(shoulders) {
        draw_button(target, r, on(b))?;
    }
    let small = [PadButton::Minus, PadButton::Plus, PadButton::Capture, PadButton::Home];
    for (r, b) in l.small.into_iter().zip(small) {
        draw_button(target, r, on(b))?;
    }
    l.gyro.into_styled(PrimitiveStyle::with_stroke(BinaryColor::On, 1)).draw(target)?;
    let inner = l.gyro.size.width as i32 - 2;
    let fill = live.map_or(0, |v| i32::from(v.gyro) * inner / 255);
    if fill > 0 {
        Rectangle::new(l.gyro.top_left + Point::new(1, 1), Size::new(fill as u32, (GYRO_H - 2) as u32))
            .into_styled(PrimitiveStyle::with_fill(BinaryColor::On))
            .draw(target)?;
    }
    Ok(l.fits)
}

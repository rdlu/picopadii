//! The §6.8.1 main screen, drawn on any embedded-graphics target.
//!
//! Only embedded-graphics is used here (and the BDF renderer, which is a
//! `TextRenderer`), so this can move to the firmware's `pad-screen`.

use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{Line, PrimitiveStyle, Rectangle};
use embedded_graphics::text::{Baseline, Text};

use crate::bdf::BdfFont;
use crate::keys::{COMPACT, Key, KeyState, ROOMY, S16, ShapeSet};

pub const WIDTH: i32 = 128;
pub const HEIGHT: i32 = 64;

/// The fonts of one style.
pub struct Fonts<'a> {
    /// The profile bar.
    pub bar: &'a BdfFont,
    /// The sidebar and the history.
    pub small: &'a BdfFont,
}

/// How the history marks an entry that is still held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
    /// Inverted, the box tight on the ink (the first mockups): the ink
    /// touches the box edge, so the text is hard to read.
    Tight,
    /// Inverted, with one lit pixel around the ink on every side.
    Padded,
    /// Normal text in a one pixel frame, one pixel away from the ink.
    Framed,
    /// Normal text with a line one pixel below the ink.
    Underlined,
}

impl Held {
    pub const ALL: [Held; 4] = [Held::Tight, Held::Padded, Held::Framed, Held::Underlined];

    pub fn name(self) -> &'static str {
        match self {
            Held::Tight => "tight",
            Held::Padded => "pad",
            Held::Framed => "frame",
            Held::Underlined => "line",
        }
    }

    /// The rows the mark needs above and below the ink.
    fn margins(self) -> (i32, i32) {
        match self {
            Held::Tight => (0, 1),
            Held::Padded => (1, 1),
            Held::Framed => (2, 2),
            Held::Underlined => (0, 2),
        }
    }
}

/// One history entry: its text, and whether it is still held.
pub struct Entry<'a> {
    pub text: &'a str,
    pub held: bool,
    /// A pause before this entry: draw a wider gap.
    pub after_pause: bool,
}

pub struct MainScreen<'a> {
    pub profile: &'a str,
    pub keys: &'a [Key],
    pub pressed: &'a [&'a str],
    pub turbo: &'a [&'a str],
    pub sidebar: &'a [&'a str],
    pub history: &'a [Entry<'a>],
    /// Draw the profile bar inverted (lit bar, dark text).
    pub inverted_bar: bool,
    pub held: Held,
}

/// The history of the mockup.
pub const HISTORY: [Entry<'static>; 5] = [
    Entry { text: "↓", held: false, after_pause: false },
    Entry { text: "↘", held: false, after_pause: false },
    Entry { text: "→", held: false, after_pause: false },
    Entry { text: "A", held: false, after_pause: false },
    Entry { text: "↓+LB", held: true, after_pause: true },
];

/// The mockup content of §6.8.1.
pub fn sample(inverted_bar: bool, held: Held) -> MainScreen<'static> {
    MainScreen {
        profile: "P1 Tekken *",
        keys: &S16,
        pressed: &["Down", "LB", "RT"],
        turbo: &[],
        sidebar: &["XInput", "SOCD N", "DPAD", "LED 60%"],
        history: &HISTORY,
        inverted_bar,
        held,
    }
}

/// Where things go, from the fonts' sizes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    /// The bar's height, its rule or gap included.
    pub bar_h: i32,
    pub bar_baseline: i32,
    /// The history band's top (its rule) and its baseline.
    pub hist_top: i32,
    pub hist_baseline: i32,
    pub sidebar_x: i32,
    pub sidebar_pitch: i32,
    /// The key-map area.
    pub map: Rectangle,
    pub shapes: ShapeKind,
    /// False when even the compact shapes touch: the area is too short.
    pub keys_fit: bool,
    /// Key centres, in screen pixels, in the order of the key table.
    pub centres: Vec<Point>,
    /// Sidebar lines that fit.
    pub sidebar_lines: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShapeKind {
    Roomy,
    Compact,
}

impl ShapeKind {
    pub fn set(self) -> &'static ShapeSet {
        match self {
            ShapeKind::Roomy => &ROOMY,
            ShapeKind::Compact => &COMPACT,
        }
    }
}

const ENTRY_GAP: i32 = 3;
const PAUSE_GAP: i32 = 7;

/// The history band that ends at row `bottom` (exclusive): its top (the
/// rule) and its baseline. A rule, 1 px, the held mark's top margin, the
/// ink, the mark's bottom margin.
fn history_band(font: &BdfFont, history: &[Entry], held: Held, bottom: i32) -> (i32, i32) {
    let text: String = history.iter().map(|e| e.text).collect();
    let (up, down) = font.ink(&text);
    let (above, below) = held.margins();
    let baseline = bottom - below - down;
    (baseline - up - above - 2, baseline)
}

/// Draw the history band that ends at row `bottom`, newest on the right.
fn draw_history<D: DrawTarget<Color = BinaryColor>>(
    target: &mut D,
    font: &BdfFont,
    history: &[Entry],
    held: Held,
    bottom: i32,
) -> Result<(), D::Error> {
    let on = PrimitiveStyle::with_fill(BinaryColor::On);
    let rule = PrimitiveStyle::with_stroke(BinaryColor::On, 1);
    let (top, baseline) = history_band(font, history, held, bottom);
    let text: String = history.iter().map(|e| e.text).collect();
    let (up, down) = font.ink(&text);
    let (ink_top, ink_bottom) = (baseline - up, baseline + down - 1);
    Line::new(Point::new(0, top), Point::new(WIDTH - 1, top)).into_styled(rule).draw(target)?;
    let mut x = 2;
    for e in history {
        if e.after_pause {
            x += PAUSE_GAP - ENTRY_GAP;
        }
        let w = font.width(e.text);
        let (l, r) = font.ink_x(e.text).map_or((x, x), |(a, b)| (x + a, x + b - 1));
        let around =
            |m: i32| Rectangle::with_corners(Point::new(l - m, ink_top - m), Point::new(r + m, ink_bottom + m));
        let color = match (e.held, held) {
            (false, _) => BinaryColor::On,
            (true, Held::Tight) => {
                let t = top + 2;
                Rectangle::new(Point::new(x - 1, t), Size::new((w + 1) as u32, (bottom - t) as u32))
                    .into_styled(on)
                    .draw(target)?;
                BinaryColor::Off
            }
            (true, Held::Padded) => {
                around(1).into_styled(on).draw(target)?;
                BinaryColor::Off
            }
            (true, Held::Framed) => {
                around(2).into_styled(rule).draw(target)?;
                BinaryColor::On
            }
            (true, Held::Underlined) => {
                let y = ink_bottom + 2;
                Line::new(Point::new(l, y), Point::new(r, y)).into_styled(rule).draw(target)?;
                BinaryColor::On
            }
        };
        Text::with_baseline(e.text, Point::new(x, baseline), font.style(color), Baseline::Alphabetic).draw(target)?;
        x += w + ENTRY_GAP;
    }
    Ok(())
}

/// The four ways to mark a held entry, one history band each, in the
/// theme's small font, with the name of each on the right.
pub fn draw_held_styles<D: DrawTarget<Color = BinaryColor>>(target: &mut D, font: &BdfFont) -> Result<(), D::Error> {
    use embedded_graphics::mono_font::{MonoTextStyle, ascii::FONT_4X6};
    let label = MonoTextStyle::new(&FONT_4X6, BinaryColor::On);
    for (i, held) in Held::ALL.into_iter().enumerate() {
        let bottom = (i as i32 + 1) * HEIGHT / 4;
        draw_history(target, font, &HISTORY, held, bottom)?;
        let (top, _) = history_band(font, &HISTORY, held, bottom);
        let x = WIDTH - 4 * held.name().len() as i32;
        Text::with_baseline(held.name(), Point::new(x, (top + 1 + bottom) / 2), label, Baseline::Middle)
            .draw(target)?;
    }
    Ok(())
}

pub fn layout(s: &MainScreen, f: &Fonts) -> Layout {
    // Bar: 1 px above the ink, 1 px below, then a rule (or a gap under
    // an inverted bar).
    let (up, down) = f.bar.ink(s.profile);
    let bar_baseline = 1 + up;
    let bar_h = bar_baseline + down + 2;

    let (hist_top, hist_baseline) = history_band(f.small, s.history, s.held, HEIGHT);

    // Sidebar: as wide as its longest line, at least 40 px.
    let side_w = s.sidebar.iter().map(|l| f.small.width(l)).max().unwrap_or(0).max(40) + 1;
    let sidebar_x = WIDTH - side_w + 1;
    let mid_top = bar_h;
    let mid_h = hist_top - mid_top;
    let sidebar_pitch = f.small.ascent + f.small.descent;
    let sidebar_lines = (((mid_h - 1) / sidebar_pitch.max(1)) as usize).min(s.sidebar.len());

    let map = Rectangle::new(Point::new(0, mid_top), Size::new((sidebar_x - 2) as u32, mid_h as u32));
    let (shapes, centres, keys_fit) = place_keys(s.keys, map);
    Layout {
        bar_h,
        bar_baseline,
        hist_top,
        hist_baseline,
        sidebar_x,
        sidebar_pitch,
        map,
        shapes,
        keys_fit,
        centres,
        sidebar_lines,
    }
}

/// Fit the key centres into `area`, keeping the aspect ratio. Use the
/// roomy shapes when no two keys touch (a one pixel gap at least),
/// otherwise the compact ones.
fn place_keys(keys: &[Key], area: Rectangle) -> (ShapeKind, Vec<Point>, bool) {
    let mut last = None;
    for kind in [ShapeKind::Roomy, ShapeKind::Compact] {
        let set = kind.set();
        let margin = set.large.size().max(set.normal.size());
        let (min_x, max_x) = (keys.iter().map(|k| k.x).min().unwrap(), keys.iter().map(|k| k.x).max().unwrap());
        let (min_y, max_y) = (keys.iter().map(|k| k.y).min().unwrap(), keys.iter().map(|k| k.y).max().unwrap());
        let avail_w = area.size.width as i32 - margin;
        let avail_h = area.size.height as i32 - margin;
        let span_x = (max_x - min_x).max(1);
        let span_y = (max_y - min_y).max(1);
        let scale = (avail_w as f32 / span_x as f32).min(avail_h as f32 / span_y as f32);
        let used_w = (span_x as f32 * scale).round() as i32;
        let used_h = (span_y as f32 * scale).round() as i32;
        let ox = area.top_left.x + (area.size.width as i32 - used_w) / 2;
        let oy = area.top_left.y + (area.size.height as i32 - used_h) / 2;
        let centres: Vec<Point> = keys
            .iter()
            .map(|k| {
                Point::new(
                    ox + ((k.x - min_x) as f32 * scale).round() as i32,
                    oy + ((k.y - min_y) as f32 * scale).round() as i32,
                )
            })
            .collect();
        let fits = keys_keep_a_gap(keys, set, &centres);
        if fits {
            return (kind, centres, true);
        }
        last = Some((kind, centres));
    }
    let (kind, centres) = last.unwrap();
    (kind, centres, false)
}

/// Whether every two keys have at least one dark pixel between them,
/// diagonals included, on the shapes' real pixels (not their boxes).
fn keys_keep_a_gap(keys: &[Key], set: &ShapeSet, centres: &[Point]) -> bool {
    use std::collections::HashMap;
    let filled = KeyState { pressed: true, turbo: false };
    let mut owner: HashMap<Point, usize> = HashMap::new();
    for (i, (k, c)) in keys.iter().zip(centres).enumerate() {
        for Pixel(p, _) in set.shape(k.size).pixels(*c, filled) {
            owner.insert(p, i);
        }
    }
    owner.iter().all(|(p, &i)| {
        (-1..=1).all(|dy| (-1..=1).all(|dx| owner.get(&(*p + Point::new(dx, dy))).is_none_or(|&j| j == i)))
    })
}

pub fn draw<D: DrawTarget<Color = BinaryColor>>(target: &mut D, s: &MainScreen, f: &Fonts) -> Result<Layout, D::Error> {
    let l = layout(s, f);
    let on = PrimitiveStyle::with_fill(BinaryColor::On);
    let rule = PrimitiveStyle::with_stroke(BinaryColor::On, 1);

    // Top: the profile.
    let bar_color = if s.inverted_bar {
        Rectangle::new(Point::zero(), Size::new(WIDTH as u32, (l.bar_h - 1) as u32)).into_styled(on).draw(target)?;
        BinaryColor::Off
    } else {
        Line::new(Point::new(0, l.bar_h - 1), Point::new(WIDTH - 1, l.bar_h - 1)).into_styled(rule).draw(target)?;
        BinaryColor::On
    };
    Text::with_baseline(s.profile, Point::new(2, l.bar_baseline), f.bar.style(bar_color), Baseline::Alphabetic)
        .draw(target)?;

    // Middle left: the keys.
    let set = l.shapes.set();
    for (k, c) in s.keys.iter().zip(&l.centres) {
        let state = KeyState { pressed: s.pressed.contains(&k.name), turbo: s.turbo.contains(&k.name) };
        set.shape(k.size).draw(target, *c, state)?;
    }

    // Middle right: the sidebar.
    for (i, line) in s.sidebar.iter().take(l.sidebar_lines).enumerate() {
        let y = l.bar_h + 1 + f.small.ascent + i as i32 * l.sidebar_pitch;
        Text::with_baseline(line, Point::new(l.sidebar_x, y), f.small.style(BinaryColor::On), Baseline::Alphabetic)
            .draw(target)?;
    }

    // Bottom: the history.
    draw_history(target, f.small, s.history, s.held, HEIGHT)?;
    Ok(l)
}

/// A demo of the four key states, for each shape size: normal, pressed,
/// turbo, turbo and pressed. Columns are states, rows are sizes.
pub fn draw_key_states<D: DrawTarget<Color = BinaryColor>>(target: &mut D) -> Result<(), D::Error> {
    use crate::keys::{SHAPE_5, SHAPE_7, SHAPE_9, SHAPE_11};
    use embedded_graphics::mono_font::{MonoTextStyle, ascii::FONT_4X6};
    let label = MonoTextStyle::new(&FONT_4X6, BinaryColor::On);
    let states = [
        ("key", KeyState { pressed: false, turbo: false }),
        ("press", KeyState { pressed: true, turbo: false }),
        ("turbo", KeyState { pressed: false, turbo: true }),
        ("t+prs", KeyState { pressed: true, turbo: true }),
    ];
    for (col, (name, _)) in states.iter().enumerate() {
        Text::with_baseline(name, Point::new(24 + col as i32 * 26, 0), label, Baseline::Top).draw(target)?;
    }
    let rows = [("11", &SHAPE_11, 14), ("9", &SHAPE_9, 28), ("7", &SHAPE_7, 40), ("5", &SHAPE_5, 51)];
    for (name, shape, y) in rows {
        Text::with_baseline(name, Point::new(2, y), label, Baseline::Middle).draw(target)?;
        for (col, (_, state)) in states.iter().enumerate() {
            shape.draw(target, Point::new(34 + col as i32 * 26, y), *state)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const MONO: &str = "STARTFONT 2.1
FONTBOUNDINGBOX 6 9 0 -2
STARTPROPERTIES 2
FONT_ASCENT 7
FONT_DESCENT 2
ENDPROPERTIES
";

    /// A font where every printable ASCII glyph is a 5×7 block, 6 wide.
    fn block_font(width: i32) -> BdfFont {
        let mut s = MONO.to_string();
        for c in 0x20..0x7F {
            let row = format!("{:02X}", ((1u32 << 5) - 1) << 3);
            s += &format!("STARTCHAR c{c}\nENCODING {c}\nDWIDTH {width} 0\nBBX 5 7 0 0\nBITMAP\n");
            for _ in 0..7 {
                s += &row;
                s += "\n";
            }
            s += "ENDCHAR\n";
        }
        BdfFont::parse("block", &s).unwrap()
    }

    #[test]
    fn layout_stays_on_the_screen() {
        for w in [6, 8] {
            let f = block_font(w);
            let fonts = Fonts { bar: &f, small: &f };
            for (inv, held) in [false, true].into_iter().flat_map(|i| Held::ALL.map(|h| (i, h))) {
                let s = sample(inv, held);
                let l = layout(&s, &fonts);
                assert!(l.bar_h < l.hist_top);
                assert!(l.sidebar_lines >= 3, "{l:?}");
                assert!(l.keys_fit, "{l:?}");
                let set = l.shapes.set();
                for (k, c) in s.keys.iter().zip(&l.centres) {
                    let half = set.shape(k.size).size() / 2;
                    assert!(c.x - half >= 0 && c.x + half < l.sidebar_x - 1, "{} {c:?}", k.name);
                    assert!(c.y - half >= l.bar_h && c.y + half < l.hist_top, "{} {c:?} {l:?}", k.name);
                }
            }
        }
    }

    #[test]
    fn held_mark_keeps_clear_of_the_rule() {
        let f = block_font(6);
        for held in Held::ALL {
            let mut m = crate::image::Mono::new(WIDTH as u32, HEIGHT as u32);
            draw_history(&mut m, &f, &HISTORY, held, HEIGHT).unwrap();
            let (top, _) = history_band(&f, &HISTORY, held, HEIGHT);
            let row = |y: i32| (0..WIDTH as u32).filter(|&x| m.get(x, y as u32)).count();
            assert_eq!(row(top), WIDTH as usize, "{held:?}: the rule");
            assert_eq!(row(top + 1), 0, "{held:?}: the gap under the rule");
            assert!(row(top + 2) > 0, "{held:?}: the band starts right after the gap");
        }
    }
}

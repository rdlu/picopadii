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
}

/// The mockup content of §6.8.1.
pub fn sample(inverted_bar: bool) -> MainScreen<'static> {
    const HISTORY: [Entry<'static>; 5] = [
        Entry { text: "↓", held: false, after_pause: false },
        Entry { text: "↘", held: false, after_pause: false },
        Entry { text: "→", held: false, after_pause: false },
        Entry { text: "A", held: false, after_pause: false },
        Entry { text: "↓+LB", held: true, after_pause: true },
    ];
    MainScreen {
        profile: "P1 Tekken *",
        keys: &S16,
        pressed: &["Down", "LB", "RT"],
        turbo: &[],
        sidebar: &["XInput", "SOCD N", "DPAD", "LED 60%"],
        history: &HISTORY,
        inverted_bar,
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

pub fn layout(s: &MainScreen, f: &Fonts) -> Layout {
    // Bar: 1 px above the ink, 1 px below, then a rule (or a gap under
    // an inverted bar).
    let (up, down) = f.bar.ink(s.profile);
    let bar_baseline = 1 + up;
    let bar_h = bar_baseline + down + 2;

    // History: a rule, 1 px, the ink, 1 px at the bottom edge.
    let hist_text: String = s.history.iter().map(|e| e.text).collect();
    let (hup, hdown) = f.small.ink(&hist_text);
    let hist_baseline = HEIGHT - 1 - hdown;
    let hist_top = hist_baseline - hup - 2;

    // Sidebar: as wide as its longest line, at least 40 px.
    let side_w = s.sidebar.iter().map(|l| f.small.width(l)).max().unwrap_or(0).max(40) + 1;
    let sidebar_x = WIDTH - side_w + 1;
    let mid_top = bar_h;
    let mid_h = hist_top - mid_top;
    let sidebar_pitch = f.small.ascent + f.small.descent;
    let sidebar_lines = (((mid_h - 1) / sidebar_pitch.max(1)) as usize).min(s.sidebar.len());

    let map = Rectangle::new(Point::new(0, mid_top), Size::new((sidebar_x - 2) as u32, mid_h as u32));
    let (shapes, centres) = place_keys(s.keys, map);
    Layout {
        bar_h,
        bar_baseline,
        hist_top,
        hist_baseline,
        sidebar_x,
        sidebar_pitch,
        map,
        shapes,
        centres,
        sidebar_lines,
    }
}

/// Fit the key centres into `area`, keeping the aspect ratio. Use the
/// roomy shapes when no two keys touch (a one pixel gap at least),
/// otherwise the compact ones.
fn place_keys(keys: &[Key], area: Rectangle) -> (ShapeKind, Vec<Point>) {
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
        let fits = keys.iter().enumerate().all(|(i, a)| {
            keys.iter().enumerate().skip(i + 1).all(|(j, b)| {
                let need = (set.shape(a.size).size() + set.shape(b.size).size()) / 2 + 1;
                let d = centres[i] - centres[j];
                d.x.abs() >= need || d.y.abs() >= need
            })
        });
        if fits {
            return (kind, centres);
        }
        last = Some((kind, centres));
    }
    last.unwrap()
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

    // Bottom: the history, newest on the right.
    Line::new(Point::new(0, l.hist_top), Point::new(WIDTH - 1, l.hist_top)).into_styled(rule).draw(target)?;
    let mut x = 2;
    for e in s.history {
        if e.after_pause {
            x += PAUSE_GAP - ENTRY_GAP;
        }
        let w = f.small.width(e.text);
        let color = if e.held {
            let top = l.hist_top + 2;
            Rectangle::new(Point::new(x - 1, top), Size::new((w + 1) as u32, (HEIGHT - top) as u32))
                .into_styled(on)
                .draw(target)?;
            BinaryColor::Off
        } else {
            BinaryColor::On
        };
        Text::with_baseline(e.text, Point::new(x, l.hist_baseline), f.small.style(color), Baseline::Alphabetic)
            .draw(target)?;
        x += w + ENTRY_GAP;
    }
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
            for inv in [false, true] {
                let s = sample(inv);
                let l = layout(&s, &fonts);
                assert!(l.bar_h < l.hist_top);
                assert!(l.sidebar_lines >= 3, "{l:?}");
                let set = l.shapes.set();
                for (k, c) in s.keys.iter().zip(&l.centres) {
                    let half = set.shape(k.size).size() / 2;
                    assert!(c.x - half >= 0 && c.x + half < l.sidebar_x - 1, "{} {c:?}", k.name);
                    assert!(c.y - half >= l.bar_h && c.y + half < l.hist_top, "{} {c:?} {l:?}", k.name);
                }
            }
        }
    }
}

//! The small menu of the system layer (M2 part G, design §6.8.3): the
//! list of entries, and the picker line.
//!
//! - **The list** ([`draw_menu_list`]): the bar (the title and the
//!   unsaved icon, as on the main screen), then one line per entry: its
//!   icon and its label, and its value at the right when every value
//!   fits. The selected entry is framed (1 px, 1 px away from the ink: the
//!   history's held mark; inverted text did not read well in the 3 × 5
//!   font).
//! - **The picker line** ([`draw_picker_line`]): inside an entry the
//!   bottom line of the screen says what Left/Right pick and what A1
//!   does, `◀ Tiny8 2/8 ▶ A1 keep`; the screen above it is the live
//!   preview ([`crate::MainScreen::draw_picker`]: the main screen) or a
//!   page of text ([`draw_picker_page`]).
//!
//! Text in the theme's small font, else in the narrow Tiny8 font (as the
//! which-key view). The fonts are ASCII: the arrows and the dot are
//! drawn ([`Part::Mark`], [`Part::Dot`]).

use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};

use crate::font::Font;
use crate::icons::{self, ICON_GAP, ICON_W, Icon, Mark, mark};
use crate::screen::{bar_metrics, draw_bar};
use crate::system::{LABEL_INK, font_for, fonts};
use crate::themes::Theme;
use crate::{HEIGHT, WIDTH};

/// ◀ and ▶, 3 × 5.
pub const LEFT: Mark = mark(3, &["..#", ".##", "###", ".##", "..#"]);
pub const RIGHT: Mark = mark(3, &["#..", "##.", "###", "##.", "#.."]);
/// ▲ over ▼, 3 × 5: the second axis (the LED brightness).
pub const UP_DOWN: Mark = mark(3, &[".#.", "###", "...", "###", ".#."]);

/// A piece of the picker line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part<'a> {
    Text(&'a str),
    /// A drawing, centred on the capitals, then a 1 px gap.
    Mark(&'static Mark),
    /// A middle dot, between two choices of a line (`A1 hold · S1 back`).
    Dot,
}

/// The margin at each end of the picker line.
const MARGIN: i32 = 2;
/// The text of a list line starts after the frame, a gap, the icon and
/// its gap.
const ICON_X: i32 = 3;
const TEXT_X: i32 = ICON_X + ICON_W + ICON_GAP;
/// The space between a label and its value.
const VALUE_GAP: i32 = 4;
/// The hold bar of a confirmation (BOOTSEL).
const PROGRESS_W: i32 = 64;
const PROGRESS_H: i32 = 4;

fn part_width(font: &Font, p: &Part) -> i32 {
    match p {
        Part::Text(t) => font.width(t),
        Part::Mark(m) => m.w + 1,
        Part::Dot => 2,
    }
}

/// The pen advance of a line.
pub fn line_width(font: &Font, parts: &[Part]) -> i32 {
    parts.iter().map(|p| part_width(font, p)).sum()
}

/// The ink of a line: every label character, the line's own text, and
/// the marks (on the capitals).
fn line_ink(font: &Font, parts: &[Part]) -> (i32, i32) {
    let (mut up, mut down) = font.ink(LABEL_INK);
    for p in parts {
        let (u, d) = match p {
            Part::Text(t) => font.ink(t),
            Part::Mark(m) => (m.h.max(cap(font)), 0),
            Part::Dot => (0, 0),
        };
        up = up.max(u);
        down = down.max(d);
    }
    (up, down)
}

/// The capitals' height.
fn cap(font: &Font) -> i32 {
    font.ink("A").0
}

/// The font of a picker line: the theme's small one, else the narrow
/// one, else (nothing fits) the last one tried.
pub fn picker_font(theme: &Theme, parts: &[Part]) -> &'static Font {
    let mut last = theme.small;
    for f in fonts(theme) {
        last = f;
        if MARGIN + line_width(f, parts) <= WIDTH - MARGIN {
            return f;
        }
    }
    last
}

/// The rows a picker line needs at the bottom of a text page: the rule,
/// a gap, the ink and a gap.
pub fn picker_height(theme: &Theme, parts: &[Part]) -> i32 {
    let (up, down) = line_ink(picker_font(theme, parts), parts);
    up + down + 3
}

/// Draws the picker line from row `top` (its rule) to the bottom of the
/// screen, over what was there. Returns false if it does not fit.
pub fn draw_picker_line<D: DrawTarget<Color = BinaryColor>>(
    target: &mut D,
    theme: &Theme,
    parts: &[Part],
    top: i32,
) -> Result<bool, D::Error> {
    let font = picker_font(theme, parts);
    Rectangle::new(Point::new(0, top), Size::new(WIDTH as u32, (HEIGHT - top).max(0) as u32))
        .into_styled(PrimitiveStyle::with_fill(BinaryColor::Off))
        .draw(target)?;
    Rectangle::new(Point::new(0, top), Size::new(WIDTH as u32, 1))
        .into_styled(PrimitiveStyle::with_fill(BinaryColor::On))
        .draw(target)?;
    let (up, down) = line_ink(font, parts);
    // The rows under the rule's gap, the ink centred in them.
    let rows = HEIGHT - top - 2;
    let baseline = top + 2 + (rows - up - down).max(0) / 2 + up;
    let cap = cap(font);
    let mut x = MARGIN;
    for p in parts {
        match p {
            Part::Text(t) => {
                font.draw(target, t, Point::new(x, baseline), BinaryColor::On)?;
            }
            Part::Mark(m) => {
                let bottom = baseline - 1 - (cap - m.h).max(0) / 2;
                icons::draw_mark(target, m, Point::new(x, bottom), BinaryColor::On)?;
            }
            Part::Dot => {
                Pixel(Point::new(x, baseline - (cap + 1) / 2), BinaryColor::On).draw(target)?;
            }
        }
        x += part_width(font, p);
    }
    Ok(x <= WIDTH - MARGIN && up + down <= rows)
}

/// A page of text over a picker line: the screen cleared, the lines
/// centred above the line, and a hold bar under them (`progress` in
/// percent, for a confirmation that is held). Returns false if it does
/// not fit.
pub fn draw_picker_page<D: DrawTarget<Color = BinaryColor>>(
    target: &mut D,
    theme: &Theme,
    lines: &[&str],
    parts: &[Part],
    progress: Option<u8>,
) -> Result<bool, D::Error> {
    target.clear(BinaryColor::Off)?;
    let top = HEIGHT - picker_height(theme, parts);
    let mut fits = draw_picker_line(target, theme, parts, top)?;
    let font = font_for(theme, lines, WIDTH - 2);
    let (up, down) = font.ink(LABEL_INK);
    let pitch = up + down + 3;
    let text_h = pitch * lines.len() as i32 - 3;
    let total = text_h + if progress.is_some() { 3 + PROGRESS_H } else { 0 };
    fits &= total < top;
    let first = (top - total) / 2;
    let mut y = first + up;
    for l in lines {
        let w = font.width(l);
        fits &= w <= WIDTH - 2;
        font.draw(target, l, Point::new((WIDTH - w) / 2, y), BinaryColor::On)?;
        y += pitch;
    }
    if let Some(p) = progress {
        let r = Rectangle::new(
            Point::new((WIDTH - PROGRESS_W) / 2, first + text_h + 3),
            Size::new(PROGRESS_W as u32, PROGRESS_H as u32),
        );
        r.into_styled(PrimitiveStyle::with_stroke(BinaryColor::On, 1)).draw(target)?;
        let filled = (PROGRESS_W - 2) * i32::from(p.min(100)) / 100;
        Rectangle::new(r.top_left + Point::new(1, 1), Size::new(filled as u32, (PROGRESS_H - 2) as u32))
            .into_styled(PrimitiveStyle::with_fill(BinaryColor::On))
            .draw(target)?;
    }
    Ok(fits)
}

/// One line of the menu list.
#[derive(Clone, Copy, Debug)]
pub struct Item<'a> {
    pub icon: &'static Icon,
    pub label: &'a str,
    /// The entry's current value (`Tiny8`, `XInput`, `60%`); "" for none.
    pub value: &'a str,
}

/// Where the list's lines go.
#[derive(Clone, Copy, Debug)]
pub struct ListLayout {
    pub font: &'static Font,
    /// The first line's content top (its icon), and the line pitch.
    pub first: i32,
    pub pitch: i32,
    /// The content height of a line: the icon, or the text if taller.
    pub content: i32,
    /// The values fit next to every label.
    pub values: bool,
    pub fits: bool,
}

/// The list's layout below the bar of `theme`.
pub fn list_layout(theme: &Theme, items: &[Item]) -> ListLayout {
    let label_fits = |f: &Font| items.iter().all(|i| TEXT_X + f.width(i.label) <= WIDTH - ICON_X);
    let font = fonts(theme).find(|f| label_fits(f)).unwrap_or(theme.small);
    let (up, down) = font.ink(LABEL_INK);
    let content = (up + down).max(ICON_W);
    let (bar_h, _) = bar_metrics(theme.bar);
    let area = HEIGHT - bar_h;
    let n = items.len().max(1) as i32;
    // The frame of the selected line takes 2 rows above and below its
    // content; a row of gap to the next line's content if there is room.
    let need = |pitch: i32| (n - 1) * pitch + content + 4;
    let pitch = [content + 3, content + 2].into_iter().find(|&p| need(p) <= area).unwrap_or(content + 2);
    let first = bar_h + (area - need(pitch)).max(0) / 2 + 2;
    let values = items.iter().all(|i| {
        i.value.is_empty() || TEXT_X + font.width(i.label) + VALUE_GAP + font.width(i.value) <= WIDTH - ICON_X
    });
    ListLayout { font, first, pitch, content, values, fits: label_fits(font) && need(pitch) <= area }
}

/// The menu list: the bar with `title` (and the unsaved icon), the
/// entries, the one at `cursor` framed. Returns false if it does not fit.
pub fn draw_menu_list<D: DrawTarget<Color = BinaryColor>>(
    target: &mut D,
    theme: &Theme,
    title: &str,
    unsaved: bool,
    items: &[Item],
    cursor: usize,
) -> Result<bool, D::Error> {
    target.clear(BinaryColor::Off)?;
    draw_bar(target, theme, bar_metrics(theme.bar), title, unsaved)?;
    let l = list_layout(theme, items);
    let (up, down) = l.font.ink(LABEL_INK);
    for (i, item) in items.iter().enumerate() {
        let top = l.first + i as i32 * l.pitch;
        icons::draw_icon(target, item.icon, Point::new(ICON_X, top + (l.content - ICON_W) / 2))?;
        let baseline = top + (l.content - up - down) / 2 + up;
        l.font.draw(target, item.label, Point::new(TEXT_X, baseline), BinaryColor::On)?;
        if l.values && !item.value.is_empty() {
            let x = WIDTH - ICON_X - l.font.width(item.value);
            l.font.draw(target, item.value, Point::new(x, baseline), BinaryColor::On)?;
        }
        if i == cursor {
            Rectangle::new(Point::new(0, top - 2), Size::new(WIDTH as u32, (l.content + 4) as u32))
                .into_styled(PrimitiveStyle::with_stroke(BinaryColor::On, 1))
                .draw(target)?;
        }
    }
    Ok(l.fits)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buffer::FrameBuffer;
    use crate::icons::{CHIP, DISPLAY, PAD, SUN};
    use crate::themes::{SidebarStyle, THEMES};
    use crate::{History, MainScreen, Names, View};
    use pad_boards::Platform;
    use pad_boards::haute42_cosmox::{BOARD, S13, S16};
    use pad_core::{DpadMode, SocdMode};

    /// The menu's pages with their longest texts (pad-rp's `menu.rs`).
    pub(crate) fn items(values: [&'static str; 4]) -> [Item<'static>; 4] {
        [
            Item { icon: &DISPLAY, label: "Theme", value: values[0] },
            Item { icon: &PAD, label: "Default mode", value: values[1] },
            Item { icon: &SUN, label: "LEDs", value: values[2] },
            Item { icon: &CHIP, label: "BOOTSEL", value: values[3] },
        ]
    }

    fn picker_lines() -> std::vec::Vec<std::vec::Vec<Part<'static>>> {
        let pick = |value: &'static str, rest: &'static [Part<'static>]| {
            let mut v = std::vec![Part::Mark(&LEFT), Part::Text(value), Part::Mark(&RIGHT)];
            v.extend_from_slice(rest);
            v
        };
        std::vec![
            pick(" Commodore 6/8 ", &[Part::Text(" A1 keep")]),
            pick(" Modern B 5/8 ", &[Part::Text(" A1 keep")]),
            pick(" Switch ", &[Part::Text(" A1 next plug-in")]),
            pick(" From profile ", &[Part::Text(" "), Part::Mark(&UP_DOWN), Part::Text(" 100% A1 keep")]),
            pick(" Preset 16 M3 ", &[Part::Text(" "), Part::Mark(&UP_DOWN), Part::Text(" off A1 keep")]),
            std::vec![Part::Text("A1 hold 2 s: BOOTSEL "), Part::Dot, Part::Text(" S1 back")],
        ]
    }

    /// Every lit pixel is inside the screen, and below `top`'s rule only
    /// the line's own.
    fn assert_line(fb: &FrameBuffer, top: i32, who: &str) {
        assert!((0..WIDTH).all(|x| fb.get(x, top)), "{who}: the rule");
        assert!((0..WIDTH).all(|x| !fb.get(x, top + 1)), "{who}: the gap under the rule");
        let lit = (top + 2..HEIGHT).flat_map(|y| (0..WIDTH).map(move |x| (x, y))).filter(|&(x, y)| fb.get(x, y));
        assert!(lit.count() > 20, "{who}: the line is drawn");
        assert!((top + 1..HEIGHT).all(|y| !fb.get(0, y) && !fb.get(WIDTH - 1, y)), "{who}: the margins");
    }

    #[test]
    fn every_picker_line_fits_in_every_theme_over_the_main_screen() {
        let h = History::default();
        for t in THEMES {
            for model in [&S16, &S13] {
                for (inverted_bar, sidebar) in [(false, SidebarStyle::Text), (true, SidebarStyle::Icons)] {
                    let theme = Theme { inverted_bar, sidebar, ..**t };
                    let s = MainScreen::new(&BOARD, model, theme, Names::Platform(Platform::Xbox));
                    for line in picker_lines() {
                        let view = View {
                            profile: 1,
                            profile_name: "Tekken",
                            unsaved: true,
                            mode: "XInput",
                            pending: false,
                            socd: SocdMode::LastWins,
                            dpad_mode: DpadMode::Digital,
                            led: crate::Led::Level(60),
                            pressed: 0b101,
                            turbo: 0,
                            history: &h,
                        };
                        let mut fb = FrameBuffer::new();
                        let who = std::format!("{} {} {line:?}", t.id, model.id);
                        assert!(s.draw_picker(&mut fb, &view, &line).unwrap(), "{who}");
                        assert_line(&fb, s.layout.hist_top, &who);
                    }
                }
            }
        }
    }

    #[test]
    fn every_picker_page_fits_in_every_theme() {
        for t in THEMES {
            for line in picker_lines() {
                for progress in [None, Some(0), Some(50), Some(100)] {
                    let lines = ["BOOTSEL", "the USB drive for", "a new firmware"];
                    let mut fb = FrameBuffer::new();
                    let who = std::format!("{} {line:?}", t.id);
                    assert!(draw_picker_page(&mut fb, t, &lines, &line, progress).unwrap(), "{who}");
                    assert_line(&fb, HEIGHT - picker_height(t, &line), &who);
                }
            }
            let lines = ["Default mode", "from the next plug-in", "running: XInput"];
            let line = [Part::Mark(&LEFT), Part::Text(" Switch "), Part::Mark(&RIGHT), Part::Text(" A1 next plug-in")];
            let mut fb = FrameBuffer::new();
            assert!(draw_picker_page(&mut fb, t, &lines, &line, None).unwrap(), "{}", t.id);
        }
    }

    #[test]
    fn the_list_fits_in_every_theme() {
        for t in THEMES {
            for inverted_bar in [false, true] {
                let theme = Theme { inverted_bar, ..**t };
                for values in [["Commodore", "Switch", "100%", ""], ["", "", "", ""]] {
                    let items = items(values);
                    for cursor in 0..items.len() {
                        let mut fb = FrameBuffer::new();
                        assert!(draw_menu_list(&mut fb, &theme, "Menu", true, &items, cursor).unwrap(), "{}", t.id);
                        let l = list_layout(&theme, &items);
                        let (bar_h, _) = bar_metrics(theme.bar);
                        // The frame of the selected line, inside the screen
                        // and below the bar.
                        let top = l.first + cursor as i32 * l.pitch - 2;
                        let bottom = top + l.content + 3;
                        assert!(top >= bar_h && bottom < HEIGHT, "{}: {l:?}", t.id);
                        assert!((0..WIDTH).all(|x| fb.get(x, top) && fb.get(x, bottom)), "{} {cursor}", t.id);
                        // No other line's ink on the frame's rows.
                        for (i, _) in items.iter().enumerate().filter(|(i, _)| *i != cursor) {
                            let c = l.first + i as i32 * l.pitch;
                            assert!(c > bottom || c + l.content - 1 < top, "{} {cursor} {i}: {l:?}", t.id);
                        }
                    }
                }
            }
        }
    }

    /// The values show in the themes with the narrower small fonts, and
    /// all or none of them.
    #[test]
    fn values_show_where_they_fit() {
        let modern_b = crate::themes::by_id("modern-b").unwrap();
        assert!(list_layout(modern_b, &items(["Commodore", "Switch", "100%", ""])).values);
        for t in THEMES {
            let l = list_layout(t, &items(["Modern B", "XInput", "60%", ""]));
            if !l.values {
                let w = l.font.width("Default mode") + VALUE_GAP + l.font.width("XInput");
                assert!(TEXT_X + w > WIDTH - ICON_X, "{}", t.id);
            }
        }
    }

    #[test]
    fn marks_are_symmetric() {
        for y in 0..5 {
            assert_eq!(LEFT.rows[y] >> 13, (RIGHT.rows[y] >> 13).reverse_bits() >> 13);
            assert_eq!(UP_DOWN.rows[y], UP_DOWN.rows[4 - y]);
        }
    }
}

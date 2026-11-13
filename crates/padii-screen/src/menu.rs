//! The small menu of the Fn key (M2 part G, design §6.8.3): the list of
//! entries, and each entry's page, all in the same visual language
//! (owner, round 8: classic full-screen lists).
//!
//! - **The list** ([`draw_menu_list`]): the bar (the title and the
//!   unsaved icon, as on the main screen), then one line per entry: its
//!   icon and its label, and its value at the right when every value
//!   fits. The selected entry is framed (1 px, 1 px away from the ink: the
//!   history's held mark; inverted text did not read well in the 3 × 5
//!   font).
//! - **A submenu** ([`draw_titled_menu_list`], owner, 2026-11-05): the
//!   list's lines under the submenu's own icon and title: the
//!   Maintenance entry's Stats, Credits, BOOTSEL and Factory reset.
//! - **The Stats and Credits pages** ([`about`], owner, 2026-11-10):
//!   read-only rows under headings, which scroll.
//! - **A list page** ([`draw_list_page`]): the default mode list, the
//!   profiles, the input mode, SOCD and D-pad lists. The same bar and frame; a check before the
//!   current choice, a tag at the right (`now`), an optional line of
//!   text at the bottom ([`Part`]s: a hint or a note). Past [`VISIBLE`]
//!   lines a list scrolls, with a scroll mark at the right. A row's
//!   value list (owner, 2026-10-28: the effects, the colours, the
//!   themes) is a list page too, titled with the row's name.
//! - **The LEDs page** ([`draw_level_page`]): three framed rows, the
//!   effect (`Effect ◀ Pressed ▶`), the colours (`Colours ◀ Lavender ▶`,
//!   round 18) and the brightness (`Brightness 60%` over ten cells; the
//!   dim warning before a level below 20 %, owner 2026-10-29).
//! - **The Rumble page** (owner, 2026-10-29): the same function, the
//!   style (`Style ◀ Blink off ▶`), the blink (`Blink by ◀ Both ▶`) and
//!   the speed (`Speed 50` over ten cells).
//! - **The Theme page** ([`draw_theme_page`], round 11): three framed
//!   rows in the LEDs page's style, `Theme ◀ Modern B ▶`, `Bar ◀ Normal
//!   ▶`, `Sidebar ◀ Icons ▶`, the whole page in the theme, bar and
//!   sidebar style it shows.
//! - **A value page** ([`draw_value_page`], round 13): framed rows of
//!   `label ◀ value ▶`; the Turbo entry, `Rate ◀ 10/s ▶` and (round 15)
//!   `Hold ◀ 3.0 s ▶`.
//! - Every page's bar takes a [`Title`]: the page's icon left of the
//!   title (round 13), the text, the unsaved floppy.
//! - **A hold page** ([`draw_hold_page`]): BOOTSEL: a line in the bar
//!   font and a bar that fills while the key is held.
//! - **A warning hold page** ([`draw_warning_hold_page`], owner,
//!   2026-11-05): the factory reset: lines that say what the hold
//!   erases ([`RESET_LINES`]), then the same bar.
//!
//! Text in the theme's small font, else in the narrow Tiny8 font (as the
//! which-key view). The fonts are ASCII: the arrows, the check and the
//! dot are drawn ([`Part::Mark`], [`Part::Dot`]).

use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};

use crate::buffer::Canvas;
use crate::font::Font;
use crate::icons::{self, ICON_GAP, ICON_W, Icon, Mark, PAD_SMALL, mark};
use crate::screen::{Title, draw_title_bar, title_bar_h};
use crate::system::{LABEL_INK, font_for, fonts};
use crate::themes::{SidebarStyle, Theme};
use crate::{HEIGHT, WIDTH};

// The level pages (the LEDs page, the Rumble page) and the dim warning.
mod level;
pub use level::*;
// The Stats and Credits pages of the Maintenance submenu (owner,
// 2026-11-03; split 2026-11-10).
pub mod about;
// The factory reset's page (owner, 2026-11-05).
mod warning;
pub use warning::*;
// The Controller pages (owner, 2026-11-08).
pub mod controller;
// The Variant page and the variant layer's labels (2026-11-11).
mod variants;
pub use variants::*;

/// ◀ and ▶, 3 × 5.
pub const LEFT: Mark = mark(3, &["..#", ".##", "###", ".##", "..#"]);
pub const RIGHT: Mark = mark(3, &["#..", "##.", "###", "##.", "#.."]);
/// A check, 5 × 4: the current choice of a list page.
pub const CHECK: Mark = mark(5, &["....#", "...#.", "#.#..", ".#..."]);

/// The lines of a list that show at once; a longer list scrolls. Five
/// since round 14 (the title bar in the small font left room for one
/// more in every theme; the firmware's menu scrolls by the same number).
pub const VISIBLE: usize = 5;

/// The lines that show at once in a list whose lines have their own
/// fonts: the theme list, each theme's name in its bar font (owner,
/// 2026-10-28: a font picker). The tallest bar font (Tiny8 x2, 10 px)
/// leaves room for four. The firmware's theme list scrolls by the same number.
pub const PREVIEW_VISIBLE: usize = 4;

/// A piece of a line of text with drawings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part<'a> {
    Text(&'a str),
    /// A drawing, centred on the capitals, then a 1 px gap.
    Mark(&'static Mark),
    /// A middle dot, between two hints (`Start keep · Back`).
    Dot,
}

/// The margin at each end of the bottom line.
const MARGIN: i32 = 2;
/// The text of a list line starts after the frame, a gap, the icon and
/// its gap.
const ICON_X: i32 = 3;
const TEXT_X: i32 = ICON_X + ICON_W + ICON_GAP;
/// On a list page: the check, then the text.
const ROW_TEXT_X: i32 = ICON_X + 5 + 3;
/// The space between a label and its value.
const VALUE_GAP: i32 = 4;
/// The scroll mark's columns at the right: the frame ends before them.
const SCROLL_W: i32 = 4;
/// The hold bar (BOOTSEL).
const PROGRESS_W: i32 = 100;
const PROGRESS_H: i32 = 6;
/// The LED brightness cells: ten, each this wide and tall, 1 px apart.
const CELLS: i32 = 10;
const CELL_W: i32 = 11;
const CELL_H: i32 = 5;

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

/// The capitals' height.
fn cap(font: &Font) -> i32 {
    font.ink("A").0
}

/// Draws `parts` from `x` on `baseline`; returns the pen x after them.
fn draw_parts<D: Canvas>(target: &mut D, font: &Font, parts: &[Part], x: i32, baseline: i32) -> Result<i32, D::Error> {
    let cap = cap(font);
    let mut x = x;
    for p in parts {
        match p {
            Part::Text(t) => {
                font.draw(target, t, Point::new(x, baseline), BinaryColor::On)?;
            }
            Part::Mark(m) => draw_on_caps(target, m, font, x, baseline)?,
            Part::Dot => {
                Pixel(Point::new(x, baseline - (cap + 1) / 2), BinaryColor::On).draw(target)?;
            }
        }
        x += part_width(font, p);
    }
    Ok(x)
}

/// Draws `m` at `x`, centred on the capitals of `font` on `baseline`.
fn draw_on_caps<D: Canvas>(target: &mut D, m: &Mark, font: &Font, x: i32, baseline: i32) -> Result<(), D::Error> {
    let bottom = baseline - 1 - (cap(font) - m.h).max(0) / 2;
    icons::draw_mark(target, m, Point::new(x, bottom), BinaryColor::On)
}

/// The font of a bottom line: the theme's small one, else the narrow
/// one, else (nothing fits) the last one tried.
fn footer_font(theme: &Theme, parts: &[Part]) -> &'static Font {
    let mut last = theme.small;
    for f in fonts(theme) {
        last = f;
        if MARGIN + line_width(f, parts) <= WIDTH - MARGIN {
            return f;
        }
    }
    last
}

/// The rows a bottom line takes: a gap, the ink, a gap; none for none.
pub fn footer_height(theme: &Theme, parts: &[Part]) -> i32 {
    footer_height_in(footer_font(theme, parts), parts)
}

fn footer_height_in(font: &Font, parts: &[Part]) -> i32 {
    if parts.is_empty() {
        return 0;
    }
    let (up, down) = font.ink(LABEL_INK);
    up + down + 2
}

/// Draws the bottom line in `font`, centred. Returns false if it does
/// not fit.
fn draw_footer<D: Canvas>(target: &mut D, font: &Font, parts: &[Part]) -> Result<bool, D::Error> {
    if parts.is_empty() {
        return Ok(true);
    }
    let (_, down) = font.ink(LABEL_INK);
    let w = line_width(font, parts);
    draw_parts(target, font, parts, (WIDTH - w) / 2, HEIGHT - 1 - down)?;
    Ok(MARGIN + w <= WIDTH - MARGIN)
}

/// Where the lines of a list go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Rows {
    /// The first line's content top, and the line pitch.
    first: i32,
    pitch: i32,
    fits: bool,
}

/// `n` lines of `content` rows, each framed when selected (2 rows above
/// and below the content), between rows `top` and `bottom` (exclusive):
/// a row of gap between a frame and the next line if there is room for
/// it and for a blank row under the bar (round 14: with the five lines
/// under the small bar, a frame right under the bar's rule read as one
/// thick line); the spare rows split evenly, the odd one above.
fn rows(top: i32, bottom: i32, n: usize, content: i32) -> Rows {
    let area = bottom - top;
    let n = n.max(1) as i32;
    let need = |pitch: i32| (n - 1) * pitch + content + 4;
    let pitch = if need(content + 3) < area { content + 3 } else { content + 2 };
    Rows { first: top + (area - need(pitch) + 1).max(0) / 2 + 2, pitch, fits: need(pitch) <= area }
}

/// The frame of a selected line whose content starts at `top`.
fn draw_frame<D: Canvas>(target: &mut D, top: i32, content: i32, w: i32) -> Result<(), D::Error> {
    Rectangle::new(Point::new(0, top - 2), Size::new(w as u32, (content + 4) as u32))
        .into_styled(PrimitiveStyle::with_stroke(BinaryColor::On, 1))
        .draw(target)
}

/// The scroll mark: a dotted track at the right of the lines shown and
/// a 2 px thumb, as long and as far down as the window is in the list.
fn draw_scroll<D: Canvas>(
    target: &mut D,
    r: &Rows,
    content: i32,
    (total, visible): (usize, usize),
    top: usize,
) -> Result<(), D::Error> {
    // Both at most a list's length, which is small.
    let (visible, total) = (visible as i32, total as i32);
    let y0 = r.first - 2;
    let y1 = r.first + (visible - 1) * r.pitch + content + 1;
    let span = y1 - y0 + 1;
    let x = WIDTH - 2;
    let dots = (y0..=y1).step_by(2).map(|y| Pixel(Point::new(x, y), BinaryColor::On));
    target.draw_iter(dots)?;
    let len = (span * visible / total).max(3);
    let start = y0 + (span - len) * (top as i32).min(total - visible) / (total - visible).max(1);
    Rectangle::new(Point::new(x - 1, start), Size::new(2, len as u32))
        .into_styled(PrimitiveStyle::with_fill(BinaryColor::On))
        .draw(target)
}

/// The window of `visible` lines from `top` that shows `cursor`, as
/// the firmware's menu keeps it: `top` itself when the cursor is in it.
fn window(len: usize, visible: usize, cursor: usize, top: usize) -> (usize, bool) {
    let top = top.min(len.saturating_sub(visible));
    (top, cursor >= top && cursor < top + visible)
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
    /// The first line's content top, and the line pitch.
    pub first: i32,
    pub pitch: i32,
    /// The content height of a line: the icon, or the text if taller.
    pub content: i32,
    /// The values fit next to every label.
    pub values: bool,
    pub fits: bool,
}

/// The right edge of a list's text: before the scroll mark when it
/// scrolls (more than `visible` lines).
fn right_edge(len: usize, visible: usize) -> i32 {
    WIDTH - ICON_X - if len > visible { SCROLL_W } else { 0 }
}

/// The list's layout below the bar of `theme`.
pub fn list_layout(theme: &Theme, items: &[Item]) -> ListLayout {
    let right = right_edge(items.len(), VISIBLE);
    let label_fits = |f: &Font| items.iter().all(|i| TEXT_X + f.width(i.label) <= right);
    let font = fonts(theme).find(|f| label_fits(f)).unwrap_or(theme.small);
    let (up, down) = font.ink(LABEL_INK);
    let content = (up + down).max(ICON_W);
    let bar_h = title_bar_h(theme);
    let r = rows(bar_h, HEIGHT, items.len().min(VISIBLE), content);
    let values = items
        .iter()
        .all(|i| i.value.is_empty() || TEXT_X + font.width(i.label) + VALUE_GAP + font.width(i.value) <= right);
    ListLayout { font, first: r.first, pitch: r.pitch, content, values, fits: label_fits(font) && r.fits }
}

/// The menu list: the bar with `title` (and the unsaved icon), the
/// entries from `top` ([`VISIBLE`] of them; a scroll mark past that),
/// the one at `cursor` framed. Returns false if it does not fit.
pub fn draw_menu_list<D: Canvas>(
    target: &mut D,
    theme: &Theme,
    title: &str,
    unsaved: bool,
    items: &[Item],
    cursor: usize,
    top: usize,
) -> Result<bool, D::Error> {
    // ≡ before the title (owner, 2026-10-26), as tall as the letters allow.
    let title = Title::new(Some(&icons::MENU_BAR), title, unsaved);
    draw_titled_menu_list(target, theme, title, items, cursor, top)
}

/// [`draw_menu_list`] with its own [`Title`]: a submenu (owner,
/// 2026-11-05: the Maintenance entry's list, its icon left of its
/// title). Returns false if it does not fit.
pub fn draw_titled_menu_list<D: Canvas>(
    target: &mut D,
    theme: &Theme,
    title: Title,
    items: &[Item],
    cursor: usize,
    top: usize,
) -> Result<bool, D::Error> {
    target.clear(BinaryColor::Off)?;
    draw_title_bar(target, theme, title)?;
    let l = list_layout(theme, items);
    let (top, shown) = window(items.len(), VISIBLE, cursor, top);
    let (up, down) = l.font.ink(LABEL_INK);
    let right = right_edge(items.len(), VISIBLE);
    for (k, (i, item)) in items.iter().enumerate().skip(top).take(VISIBLE).enumerate() {
        let y = l.first + k as i32 * l.pitch;
        icons::draw_icon(target, item.icon, Point::new(ICON_X, y + (l.content - ICON_W) / 2))?;
        let baseline = y + (l.content - up - down) / 2 + up;
        l.font.draw(target, item.label, Point::new(TEXT_X, baseline), BinaryColor::On)?;
        if l.values && !item.value.is_empty() {
            let x = right - l.font.width(item.value);
            l.font.draw(target, item.value, Point::new(x, baseline), BinaryColor::On)?;
        }
        if i == cursor {
            draw_frame(target, y, l.content, right + ICON_X)?;
        }
    }
    if items.len() > VISIBLE {
        let r = Rows { first: l.first, pitch: l.pitch, fits: l.fits };
        draw_scroll(target, &r, l.content, (items.len(), VISIBLE), top)?;
    }
    Ok(l.fits && shown)
}

/// One line of a list page.
#[derive(Clone, Copy, Debug)]
pub struct Row<'a> {
    pub text: &'a str,
    /// The line's own font (the theme list, each theme's name in its bar
    /// font: owner, 2026-10-28); `None`: the page's. A list with one
    /// shows [`PREVIEW_VISIBLE`] lines.
    pub font: Option<&'static Font>,
    /// At the right, in the page's font (`now`); "" for none.
    pub tag: &'a str,
    /// The check before the text: the current choice.
    pub checked: bool,
}

/// Where the lines of a list page go.
#[derive(Clone, Copy, Debug)]
pub struct RowsLayout {
    /// The page's font (the tags, and the lines with no own font).
    pub font: &'static Font,
    /// The bottom line's font.
    pub footer: &'static Font,
    pub first: i32,
    pub pitch: i32,
    /// The content height of every line: the tallest line's ink, so
    /// the lines do not move when the cursor moves.
    pub content: i32,
    /// The lines that show at once: [`VISIBLE`], or [`PREVIEW_VISIBLE`]
    /// when a line has its own font.
    pub visible: usize,
    pub fits: bool,
}

/// A line's ink: its own font's on its text, else the page font's on
/// every label character (so the lines of one font share a baseline).
fn row_ink(font: &Font, r: &Row) -> (i32, i32) {
    match r.font {
        Some(own) => own.ink(r.text),
        None => font.ink(LABEL_INK),
    }
}

/// The layout of a list page in `theme` with `footer` at the bottom: the
/// lines in the theme's small font if they fit with some font of the
/// bottom line (the small one first), else in the narrow one.
pub fn rows_layout(theme: &Theme, list: &[Row], footer: &[Part]) -> RowsLayout {
    let bar_h = title_bar_h(theme);
    let visible = if list.iter().any(|r| r.font.is_some()) { PREVIEW_VISIBLE } else { VISIBLE };
    let right = right_edge(list.len(), visible);
    let try_font = |font: &'static Font, foot: &'static Font| {
        let bottom = HEIGHT - footer_height_in(foot, footer);
        let foot_fits = MARGIN + line_width(foot, footer) <= WIDTH - MARGIN;
        let wide = list.iter().all(|r| {
            let tag = if r.tag.is_empty() { 0 } else { VALUE_GAP + font.width(r.tag) };
            ROW_TEXT_X + r.font.unwrap_or(font).width(r.text) + tag <= right
        });
        let content = list.iter().map(|r| row_ink(font, r)).map(|(u, d)| u + d).max().unwrap_or(0).max(CHECK.h);
        let r = rows(bar_h, bottom, list.len().min(visible), content);
        let fits = wide && foot_fits && r.fits;
        RowsLayout { font, footer: foot, first: r.first, pitch: r.pitch, content, visible, fits }
    };
    let mut last = try_font(theme.small, theme.small);
    for f in fonts(theme) {
        for foot in fonts(theme) {
            last = try_font(f, foot);
            if last.fits {
                return last;
            }
        }
    }
    last
}

/// A list page: the bar with `title` (and the unsaved icon), the lines
/// from `top` ([`RowsLayout::visible`] of them; a scroll mark past that), the one at
/// `cursor` framed, and `footer` at the bottom. Returns false if it does
/// not fit.
#[allow(clippy::too_many_arguments, reason = "each argument is one part of the page")]
pub fn draw_list_page<D: Canvas>(
    target: &mut D,
    theme: &Theme,
    title: Title,
    list: &[Row],
    cursor: usize,
    top: usize,
    footer: &[Part],
) -> Result<bool, D::Error> {
    target.clear(BinaryColor::Off)?;
    draw_title_bar(target, theme, title)?;
    let l = rows_layout(theme, list, footer);
    let (top, shown) = window(list.len(), l.visible, cursor, top);
    let right = right_edge(list.len(), l.visible);
    for (k, (i, r)) in list.iter().enumerate().skip(top).take(l.visible).enumerate() {
        let y = l.first + k as i32 * l.pitch;
        let font = r.font.unwrap_or(l.font);
        let (up, down) = row_ink(l.font, r);
        let baseline = y + (l.content - up - down) / 2 + up;
        if r.checked {
            draw_on_caps(target, &CHECK, font, ICON_X, baseline)?;
        }
        font.draw(target, r.text, Point::new(ROW_TEXT_X, baseline), BinaryColor::On)?;
        if !r.tag.is_empty() {
            l.font.draw(target, r.tag, Point::new(right - l.font.width(r.tag), baseline), BinaryColor::On)?;
        }
        if i == cursor {
            draw_frame(target, y, l.content, right + ICON_X)?;
        }
    }
    if list.len() > l.visible {
        let r = Rows { first: l.first, pitch: l.pitch, fits: l.fits };
        draw_scroll(target, &r, l.content, (list.len(), l.visible), top)?;
    }
    let footer_fits = draw_footer(target, l.footer, footer)?;
    Ok(l.fits && shown && footer_fits)
}

/// The LEDs page's labels.
pub const EFFECT: &str = "Effect";
pub const COLOURS: &str = "Colours";
pub const BRIGHTNESS: &str = "Brightness";

/// The Theme page's labels (round 11).
pub const THEME: &str = "Theme";
pub const BAR: &str = "Bar";
pub const SIDEBAR: &str = "Sidebar";
/// The Bar row's values, in the order the firmware's menu cycles them:
/// "Auto" is the setting not set (the theme's own choice).
pub const BAR_VALUES: [&str; 3] = ["Auto", "Normal", "Inverted"];
/// The Sidebar row's values, the same way.
pub const SIDEBAR_VALUES: [&str; 3] = ["Auto", "Text", "Icons"];

/// The Theme page's rows, values and font: the font fits every value of
/// the Bar and Sidebar rows, so Left/Right there do not change it (N15).
#[derive(Clone, Copy, Debug)]
pub struct ThemeLayout {
    /// The labels and the Bar and Sidebar values.
    pub font: &'static Font,
    /// The theme's name in its own small font (else in `font`).
    pub own: bool,
    /// The bottom line shows (it is left out where it does not fit).
    pub footer: bool,
    /// The first row's content top, the pitch, the rows' ink above and
    /// below the baseline.
    pub first: i32,
    pub pitch: i32,
    pub up: i32,
    pub down: i32,
    pub fits: bool,
}

/// The width of a value `◀ [mark ]text ▶`: the arrows and spaces in
/// `font`, the text in `text_font`.
fn value_width(font: &Font, text_font: &Font, mark: Option<&Mark>, text: &str) -> i32 {
    LEFT.w + 1 + 2 * font.width(" ") + mark.map_or(0, |m| m.w + 2) + text_font.width(text) + RIGHT.w + 1
}

/// The layout of the Theme page in `theme` (the theme shown, with the bar
/// and sidebar shown): the theme's small font if the rows fit in it,
/// with the bottom line if it fits too, else the narrow font.
pub fn theme_layout(theme: &Theme, footer: &[Part]) -> ThemeLayout {
    let bar_h = title_bar_h(theme);
    let right = WIDTH - ICON_X;
    let try_font = |font: &'static Font, with_footer: bool| {
        let row = |label: &str, w: i32| ICON_X + font.width(label) + VALUE_GAP + w <= right;
        let own = row(THEME, value_width(font, theme.small, None, theme.short));
        let name_font = if own { theme.small } else { font };
        let wide = row(THEME, value_width(font, name_font, None, theme.short))
            && BAR_VALUES.iter().all(|v| row(BAR, value_width(font, font, None, v)))
            && SIDEBAR_VALUES.iter().all(|v| row(SIDEBAR, value_width(font, font, Some(&PAD_SMALL), v)));
        let (mut up, mut down) = font.ink(LABEL_INK);
        let (nu, nd) = name_font.ink(theme.short);
        (up, down) = (up.max(nu).max(PAD_SMALL.h), down.max(nd));
        let foot = footer_font(theme, footer);
        let foot_fits = MARGIN + line_width(foot, footer) <= WIDTH - MARGIN;
        let bottom = HEIGHT - if with_footer { footer_height_in(foot, footer) } else { 0 };
        let r = rows(bar_h, bottom, 3, up + down);
        let fits = wide && r.fits && (!with_footer || foot_fits);
        ThemeLayout { font, own, footer: with_footer, first: r.first, pitch: r.pitch, up, down, fits }
    };
    // The theme's own font before the hint: the page previews the theme.
    let mut last = try_font(theme.small, false);
    for (font, with_footer) in fonts(theme).flat_map(|f| [(f, true), (f, false)]) {
        last = try_font(font, with_footer);
        if last.fits {
            return last;
        }
    }
    last
}

/// Draws `◀ [mark ]text ▶` ending at `right` on `baseline`.
#[allow(clippy::too_many_arguments, reason = "the fonts, the mark, the text and the position of one value")]
fn draw_value<D: Canvas>(
    target: &mut D,
    font: &Font,
    text_font: &Font,
    mark: Option<&Mark>,
    text: &str,
    right: i32,
    baseline: i32,
) -> Result<(), D::Error> {
    let mut x = right - value_width(font, text_font, mark, text);
    draw_on_caps(target, &LEFT, font, x, baseline)?;
    x += LEFT.w + 1 + font.width(" ");
    if let Some(m) = mark {
        draw_on_caps(target, m, font, x, baseline)?;
        x += m.w + 2;
    }
    x = text_font.draw(target, text, Point::new(x, baseline), BinaryColor::On)?;
    x += font.width(" ");
    draw_on_caps(target, &RIGHT, font, x, baseline)
}

/// The Theme page (round 11, owner: in the style of the LEDs page):
/// three rows, the one at `selected` framed: `Theme ◀ Modern B ▶` (the
/// name in the theme's own small font where it fits), `Bar ◀ Normal ▶`
/// and `Sidebar ◀ Icons ▶` ([`BAR_VALUES`], [`SIDEBAR_VALUES`] by
/// `bar` and `sidebar`). `theme` is the theme shown, with the bar and
/// the sidebar style shown: the whole page is drawn in it. The sidebar
/// is not on this page; where the shown style is the icon sidebar, the
/// sidebar value has the icon sidebar's gamepad before it. `footer` at
/// the bottom where it fits. Returns false if the page does not fit.
#[allow(clippy::too_many_arguments, reason = "each argument is one part of the page")]
pub fn draw_theme_page<D: Canvas>(
    target: &mut D,
    theme: &Theme,
    title: Title,
    selected: usize,
    bar: usize,
    sidebar: usize,
    footer: &[Part],
) -> Result<bool, D::Error> {
    target.clear(BinaryColor::Off)?;
    draw_title_bar(target, theme, title)?;
    let l = theme_layout(theme, footer);
    let right = WIDTH - ICON_X;
    let icons = theme.sidebar == SidebarStyle::Icons;
    let name_font = if l.own { theme.small } else { l.font };
    let rows: [(&str, &Font, Option<&Mark>, &str); 3] = [
        (THEME, name_font, None, theme.short),
        (BAR, l.font, None, BAR_VALUES.get(bar).copied().unwrap_or("")),
        (SIDEBAR, l.font, icons.then_some(&PAD_SMALL), SIDEBAR_VALUES.get(sidebar).copied().unwrap_or("")),
    ];
    for (i, (label, text_font, mark, value)) in rows.into_iter().enumerate() {
        let y = l.first + i as i32 * l.pitch;
        let baseline = y + l.up;
        l.font.draw(target, label, Point::new(ICON_X, baseline), BinaryColor::On)?;
        draw_value(target, l.font, text_font, mark, value, right, baseline)?;
        if i == selected {
            draw_frame(target, y, l.up + l.down, WIDTH)?;
        }
    }
    let footer_fits = if l.footer { draw_footer(target, footer_font(theme, footer), footer)? } else { true };
    Ok(l.fits && footer_fits && selected < 3)
}

/// A row of a value page: `label ◀ value ▶`; `choices`: every value
/// the row can show (the page's font fits them all, so it does not
/// change with Left/Right, N15).
#[derive(Clone, Copy, Debug)]
pub struct ValueRow<'a> {
    pub label: &'a str,
    pub value: &'a str,
    pub choices: &'a [&'a str],
}

/// The font of a value page with `rows` in `theme`: the first in which
/// every row fits with every one of its choices (the shown values do not
/// count, so it is the same for every value).
pub fn value_page_font(theme: &Theme, rows: &[ValueRow]) -> &'static Font {
    let wide = |f: &Font| rows.iter().all(|r| r.choices.iter().all(|v| value_row_fits(f, r.label, v)));
    fonts(theme).find(|f| wide(f)).unwrap_or(theme.small)
}

fn value_row_fits(f: &Font, label: &str, value: &str) -> bool {
    ICON_X + f.width(label) + VALUE_GAP + value_width(f, f, None, value) <= WIDTH - ICON_X
}

/// A value page (round 13, the Turbo entry; round 15: two rows, the
/// rate and the menu hold): the bar, then `rows` in the LEDs page's
/// style, `label ◀ value ▶` (`Rate ◀ 10/s ▶`), the one at `selected`
/// framed, and `footer` at the bottom. The font is
/// [`value_page_font`]. Returns false if it does not fit.
pub fn draw_value_page<D: Canvas>(
    target: &mut D,
    theme: &Theme,
    title: Title,
    list: &[ValueRow],
    selected: usize,
    footer: &[Part],
) -> Result<bool, D::Error> {
    target.clear(BinaryColor::Off)?;
    let bar_h = title_bar_h(theme);
    draw_title_bar(target, theme, title)?;
    let right = WIDTH - ICON_X;
    let font = value_page_font(theme, list);
    let wide = list
        .iter()
        .all(|r| value_row_fits(font, r.label, r.value) && r.choices.iter().all(|v| value_row_fits(font, r.label, v)));
    let (up, down) = font.ink(LABEL_INK);
    let bottom = HEIGHT - footer_height(theme, footer);
    let r = rows(bar_h, bottom, list.len(), up + down);
    for (i, row) in list.iter().enumerate() {
        let y = r.first + i as i32 * r.pitch;
        let baseline = y + up;
        font.draw(target, row.label, Point::new(ICON_X, baseline), BinaryColor::On)?;
        draw_value(target, font, font, None, row.value, right, baseline)?;
        if i == selected {
            draw_frame(target, y, up + down, WIDTH)?;
        }
    }
    let footer_fits = draw_footer(target, footer_font(theme, footer), footer)?;
    Ok(wide && r.fits && footer_fits && selected < list.len())
}

/// The Turbo page's labels. `Menu hold` (round 15; the owner preferred it
/// to `Hold`, 2026-10-27): how long the Fn key held alone opens this
/// menu. With the widest value (`10.0 s`) it does not fit the 8 px small
/// fonts of DOS and Commodore, so their Turbo page uses the narrow font.
pub const RATE: &str = "Rate";
pub const HOLD: &str = "Menu hold";

/// The Zen page's labels and values (round 15): the state now, and
/// whether a Fn tap cycles zen. `Turbo tap` (the owner preferred it to
/// `Tap`, 2026-10-27; the S16's Fn key is its Turbo key): with `◀ Off ▶`
/// it does not fit the 8 px small fonts of DOS and Commodore, so their
/// Zen page uses the narrow font.
pub const NOW: &str = "Now";
pub const TAP: &str = "Turbo tap";
pub const ZEN_VALUES: [&str; 3] = ["Normal", "Zen", "Off"];
pub const TAP_VALUES: [&str; 2] = ["On", "Off"];

/// A hold page: the bar with `title`, `line` in the bar font when it fits
/// (else the small font), a bar under it, filled to `progress` percent
/// (`None`: empty), and `footer` at the bottom. Returns false if it does
/// not fit.
pub fn draw_hold_page<D: Canvas>(
    target: &mut D,
    theme: &Theme,
    title: Title,
    line: &str,
    progress: Option<u8>,
    footer: &[Part],
) -> Result<bool, D::Error> {
    target.clear(BinaryColor::Off)?;
    let bar_h = title_bar_h(theme);
    draw_title_bar(target, theme, title)?;
    let max = WIDTH - 2 * MARGIN;
    let font = if theme.bar.width(line) <= max { theme.bar } else { font_for(theme, &[line], max) };
    let (up, down) = font.ink(line);
    let bottom = HEIGHT - footer_height(theme, footer);
    let total = up + down + 4 + PROGRESS_H;
    let y = bar_h + (bottom - bar_h - total).max(0) / 2;
    let w = font.width(line);
    font.draw(target, line, Point::new((WIDTH - w) / 2, y + up), BinaryColor::On)?;
    draw_progress(target, y + up + down + 4, progress)?;
    let footer_fits = draw_footer(target, footer_font(theme, footer), footer)?;
    Ok(w <= max && bar_h + total < bottom && footer_fits)
}

/// The hold bar with its top at `y`, centred, filled to `progress`
/// percent (`None`: empty).
fn draw_progress<D: Canvas>(target: &mut D, y: i32, progress: Option<u8>) -> Result<(), D::Error> {
    let r = Rectangle::new(Point::new((WIDTH - PROGRESS_W) / 2, y), Size::new(PROGRESS_W as u32, PROGRESS_H as u32));
    r.into_styled(PrimitiveStyle::with_stroke(BinaryColor::On, 1)).draw(target)?;
    let filled = (PROGRESS_W - 2) * i32::from(progress.unwrap_or(0).min(100)) / 100;
    if filled > 0 {
        Rectangle::new(r.top_left + Point::new(1, 1), Size::new(filled as u32, (PROGRESS_H - 2) as u32))
            .into_styled(PrimitiveStyle::with_fill(BinaryColor::On))
            .draw(target)?;
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::buffer::FrameBuffer;
    use crate::icons::{CHIP, DISPLAY, PAD, PROFILES, QUICK, SUN, USER};
    use crate::themes::THEMES;

    /// A title with no icon.
    pub(crate) fn t(text: &'static str, unsaved: bool) -> Title<'static> {
        Title::new(None, text, unsaved)
    }

    /// The menu's pages with their longest texts (the firmware's `menu.rs`).
    pub(crate) fn items(values: [&'static str; 4]) -> [Item<'static>; 4] {
        [
            Item { icon: &DISPLAY, label: "Theme", value: values[0] },
            Item { icon: &PAD, label: "Default mode", value: values[1] },
            Item { icon: &SUN, label: "LEDs", value: values[2] },
            Item { icon: &CHIP, label: "BOOTSEL", value: values[3] },
        ]
    }

    /// The list of a model with no Fn key: the layers first.
    fn items_with_layers(values: [&'static str; 4]) -> std::vec::Vec<Item<'static>> {
        let mut v = std::vec![
            Item { icon: &QUICK, label: "Quick settings", value: "" },
            Item { icon: &USER, label: "User layer", value: "" },
            Item { icon: &PROFILES, label: "Profiles", value: "" },
        ];
        v.extend(items(values));
        v
    }

    /// The bar and the themes with the user's bar setting either way.
    pub(crate) fn each_theme() -> impl Iterator<Item = Theme> {
        THEMES.iter().flat_map(|t| [false, true].map(|inverted_bar| Theme { inverted_bar, ..**t }))
    }

    /// Lit pixels in the column `x` between rows `a` and `b` (inclusive).
    fn lit_rows(fb: &FrameBuffer, x: i32, a: i32, b: i32) -> usize {
        (a..=b).filter(|&y| fb.get(x, y)).count()
    }

    /// The frame of the line at content row `y` (`content` high, `w`
    /// wide): its top and bottom rows lit across, inside the screen and
    /// below the bar.
    fn assert_frame(fb: &FrameBuffer, theme: &Theme, y: i32, content: i32, w: i32, who: &str) {
        let (top, bottom) = (y - 2, y + content + 1);
        let bar_h = title_bar_h(theme);
        assert!(top >= bar_h && bottom < HEIGHT, "{who}: {top}..{bottom}");
        assert!((0..w).all(|x| fb.get(x, top) && fb.get(x, bottom)), "{who}: the frame");
    }

    #[test]
    fn the_list_fits_in_every_theme() {
        for theme in each_theme() {
            for values in [["Commodore", "Switch", "100%", ""], ["", "", "", ""]] {
                let items = items(values);
                for cursor in 0..items.len() {
                    let mut fb = FrameBuffer::new();
                    let who = std::format!("{} {cursor}", theme.id);
                    assert!(draw_menu_list(&mut fb, &theme, "Menu", true, &items, cursor, 0).unwrap(), "{who}");
                    let l = list_layout(&theme, &items);
                    let y = l.first + cursor as i32 * l.pitch;
                    assert_frame(&fb, &theme, y, l.content, WIDTH, &who);
                    // No other line's ink on the frame's rows.
                    for i in (0..items.len()).filter(|i| *i != cursor) {
                        let c = l.first + i as i32 * l.pitch;
                        assert!(c > y + l.content + 1 || c + l.content - 1 < y - 2, "{who} {i}: {l:?}");
                    }
                }
            }
        }
    }

    /// With the layers (a model with no Fn key) the list scrolls: five
    /// lines (round 14), the frame narrower, the scroll mark at the right.
    #[test]
    fn the_long_list_scrolls_in_every_theme() {
        for theme in each_theme() {
            let items = items_with_layers(["Commodore", "Switch", "100%", ""]);
            for (cursor, top) in [(0, 0), (4, 0), (5, 1), (6, 2)] {
                let mut fb = FrameBuffer::new();
                let who = std::format!("{} {cursor} {top}", theme.id);
                assert!(draw_menu_list(&mut fb, &theme, "Menu", false, &items, cursor, top).unwrap(), "{who}");
                let l = list_layout(&theme, &items);
                assert_frame(&fb, &theme, l.first + (cursor - top) as i32 * l.pitch, l.content, WIDTH - SCROLL_W, &who);
                let last = l.first + (VISIBLE as i32 - 1) * l.pitch + l.content + 1;
                assert!(lit_rows(&fb, WIDTH - 3, l.first - 2, last) >= 3, "{who}: the thumb");
                assert!(!fb.get(WIDTH - SCROLL_W, l.first - 2), "{who}: the gap before the mark");
            }
            // A cursor outside the window does not fit.
            let mut fb = FrameBuffer::new();
            assert!(!draw_menu_list(&mut fb, &theme, "Menu", false, &items, 6, 0).unwrap());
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

    /// The theme list as the firmware's screen draws it (owner, 2026-10-28):
    /// each theme's name in its bar font, the theme from before checked.
    fn own_font_rows(current: usize) -> std::vec::Vec<Row<'static>> {
        THEMES
            .iter()
            .enumerate()
            .map(|(i, t)| Row { text: t.short, font: Some(t.bar), tag: "", checked: i == current })
            .collect()
    }

    /// The default mode list, with the note.
    fn mode_rows() -> [Row<'static>; 4] {
        let row = |text, tag, checked| Row { text, font: None, tag, checked };
        [row("XInput", "now", false), row("HID", "", true), row("Keyboard", "", false), row("Switch", "", false)]
    }

    const NOTE: [Part<'static>; 1] = [Part::Text("applies at next plug-in")];
    pub(crate) const KEEP: [Part<'static>; 3] = [Part::Text("Start keep "), Part::Dot, Part::Text(" Back")];

    /// The pixels of the bottom line: below the last line's frame.
    pub(crate) fn assert_footer(fb: &FrameBuffer, h: i32, who: &str) {
        let lit = (HEIGHT - h..HEIGHT).flat_map(|y| (0..WIDTH).map(move |x| (x, y))).filter(|&(x, y)| fb.get(x, y));
        assert!(lit.count() > 10, "{who}: the bottom line");
        assert!((HEIGHT - h..HEIGHT).all(|y| !fb.get(0, y) && !fb.get(WIDTH - 1, y)), "{who}: the margins");
    }

    /// The theme list, each name in its theme's bar font (owner,
    /// 2026-10-28), with every theme around it (the theme from before):
    /// [`PREVIEW_VISIBLE`] lines of one height (the tallest name's ink),
    /// so no line moves while the cursor moves; the frame and the thumb
    /// at every cursor; each name's ink inside its line.
    #[test]
    fn a_list_with_own_fonts_scrolls_in_every_theme() {
        let n = THEMES.len();
        assert!(n > PREVIEW_VISIBLE, "the list scrolls");
        let tallest = THEMES.iter().map(|t| t.bar.ink(t.short)).map(|(u, d)| u + d).max().unwrap();
        for theme in each_theme() {
            for current in 0..n {
                let rows = own_font_rows(current);
                let l = rows_layout(&theme, &rows, &[]);
                assert_eq!((l.visible, l.content.max(tallest)), (PREVIEW_VISIBLE, l.content), "{}", theme.id);
                for cursor in 0..n {
                    let top = cursor.saturating_sub(PREVIEW_VISIBLE - 1);
                    let mut fb = FrameBuffer::new();
                    let who = std::format!("{} {current} {cursor} {top}", theme.id);
                    let fits = draw_list_page(&mut fb, &theme, t("Theme", true), &rows, cursor, top, &[]).unwrap();
                    assert!(fits, "{who}");
                    let y = l.first + (cursor - top) as i32 * l.pitch;
                    assert_frame(&fb, &theme, y, l.content, WIDTH - SCROLL_W, &who);
                    let last = l.first + (PREVIEW_VISIBLE as i32 - 1) * l.pitch + l.content + 1;
                    assert!(last < HEIGHT, "{who}");
                    assert!(lit_rows(&fb, WIDTH - 3, l.first - 2, last) >= 3, "{who}: the thumb");
                    // Each name's ink between its line's frame rows.
                    for (k, th) in THEMES.iter().skip(top).take(PREVIEW_VISIBLE).enumerate() {
                        let y = l.first + k as i32 * l.pitch;
                        let x1 = ROW_TEXT_X + th.bar.width(th.short);
                        let lit = |r: i32| (ROW_TEXT_X..x1).any(|x| fb.get(x, r));
                        assert!((y..y + l.content).any(lit), "{who}: {}", th.id);
                        // The rows between the ink and the frame stay dark.
                        assert!(!lit(y - 1) && !lit(y + l.content), "{who}: {} outside its line", th.id);
                    }
                }
            }
        }
    }

    /// Every theme with the bar either way and either sidebar style: the
    /// Theme page as the firmware's screen draws it.
    pub(crate) fn theme_variants() -> impl Iterator<Item = Theme> {
        each_theme().flat_map(|t| [SidebarStyle::Text, SidebarStyle::Icons].map(|sidebar| Theme { sidebar, ..t }))
    }

    /// The Theme page (round 11) fits in every theme, bar and sidebar
    /// style, with every row selected and every value: the frame on the
    /// selected row, inside the screen, below the bar.
    #[test]
    fn the_theme_page_fits_in_every_theme() {
        for theme in theme_variants() {
            let l = theme_layout(&theme, &KEEP);
            for selected in 0..3 {
                for bar in 0..BAR_VALUES.len() {
                    for sidebar in 0..SIDEBAR_VALUES.len() {
                        let mut fb = FrameBuffer::new();
                        let who = std::format!("{} {:?} {selected} {bar} {sidebar}", theme.id, theme.sidebar);
                        let ok = draw_theme_page(&mut fb, &theme, t("Theme", true), selected, bar, sidebar, &KEEP);
                        assert!(ok.unwrap(), "{who}: {l:?}");
                        let y = l.first + selected as i32 * l.pitch;
                        assert_frame(&fb, &theme, y, l.up + l.down, WIDTH, &who);
                        let bar_h = title_bar_h(&theme);
                        let frame_rows = (bar_h..HEIGHT).filter(|&y| (0..WIDTH).all(|x| fb.get(x, y))).count();
                        assert_eq!(frame_rows, 2, "{who}");
                        if l.footer {
                            assert_footer(&fb, footer_height(&theme, &KEEP), &who);
                        }
                    }
                }
            }
        }
    }

    /// N15 for the Theme page: Left/Right on the Bar and Sidebar rows (and
    /// the sidebar style they give) do not change the page's font; the
    /// labels' pixels below the bar stay the same.
    #[test]
    fn the_theme_page_keeps_its_font_for_every_value() {
        for theme in each_theme() {
            let bar_h = title_bar_h(&theme);
            let mut first: Option<std::vec::Vec<bool>> = None;
            for sidebar_style in [SidebarStyle::Text, SidebarStyle::Icons] {
                let theme = Theme { sidebar: sidebar_style, ..theme };
                for bar in 0..BAR_VALUES.len() {
                    for sidebar in 0..SIDEBAR_VALUES.len() {
                        let mut fb = FrameBuffer::new();
                        draw_theme_page(&mut fb, &theme, t("Theme", false), 1, bar, sidebar, &KEEP).unwrap();
                        let px: std::vec::Vec<bool> = (bar_h..HEIGHT)
                            .flat_map(|y| (0..40).map(move |x| (x, y)))
                            .map(|(x, y)| fb.get(x, y))
                            .collect();
                        match &first {
                            None => first = Some(px),
                            Some(f) => assert_eq!(f, &px, "{} {bar} {sidebar}", theme.id),
                        }
                    }
                }
            }
        }
    }

    /// Each theme's name in its own small font where the row fits it:
    /// always where the page is in the theme's small font.
    #[test]
    fn the_theme_page_names_each_theme_in_its_font() {
        for theme in theme_variants() {
            let l = theme_layout(&theme, &KEEP);
            if core::ptr::eq(l.font, theme.small) {
                assert!(l.own, "{}", theme.id);
            }
            // Today every shipping theme fits its name and the hint.
            assert!(l.own && l.footer, "{}: {l:?}", theme.id);
        }
    }

    #[test]
    fn the_mode_list_fits_with_its_note_in_every_theme() {
        for theme in each_theme() {
            for cursor in 0..4 {
                let mut fb = FrameBuffer::new();
                let who = std::format!("{} {cursor}", theme.id);
                let rows = mode_rows();
                assert!(
                    draw_list_page(&mut fb, &theme, t("Default mode", true), &rows, cursor, 0, &NOTE).unwrap(),
                    "{who}"
                );
                let l = rows_layout(&theme, &rows, &NOTE);
                let y = l.first + cursor as i32 * l.pitch;
                assert_frame(&fb, &theme, y, l.content, WIDTH, &who);
                assert!(l.first + 3 * l.pitch + l.content + 1 < HEIGHT - footer_height_in(l.footer, &NOTE), "{who}");
                assert_footer(&fb, footer_height_in(l.footer, &NOTE), &who);
            }
        }
    }

    /// The LEDs page's choices (the firmware's menu: "From profile", a preset
    /// kept as it is, the effects; the colours: the default ones and
    /// padii-config's colour set names).
    const EFFECTS: [&str; 7] = ["From profile", "Preset 16", "Pressed", "Static", "Rainbow", "Chase", "Ripple"];
    pub(crate) const COLOUR_NAMES: [&str; 20] = [
        "From profile",
        "Preset 16",
        "Default",
        "Four Colours",
        "Symbols",
        "Lavender",
        "Grape",
        "Clear Purple",
        "Glacier",
        "Clear Pink",
        "Dot Matrix",
        "Brick",
        "Primary",
        "Big Green",
        "Indigo",
        "Jewels",
        "Arcade Four",
        "Red Trio",
        "Violet Six",
        "Pastels",
    ];

    fn led_rows<'a>(effect: &'a str, colours: &'a str) -> [ValueRow<'a>; 2] {
        [
            ValueRow { label: EFFECT, value: effect, choices: &EFFECTS },
            ValueRow { label: COLOURS, value: colours, choices: &COLOUR_NAMES },
        ]
    }

    #[test]
    fn the_leds_page_fits_in_every_theme() {
        for theme in each_theme() {
            for (effect, colours) in [
                ("From profile", "Clear Purple"),
                ("Preset 16", "Four Colours"),
                ("Pressed", "Default"),
                ("Ripple", "Arcade Four"),
            ] {
                for (level, cells, warn) in
                    [("off", 0, false), ("15%", 2, true), ("60%", 6, false), ("100%", 10, false)]
                {
                    for selected in 0..3 {
                        let mut fb = FrameBuffer::new();
                        let who = std::format!("{} {effect} {colours} {level} {selected}", theme.id);
                        let rows = led_rows(effect, colours);
                        let level = Level::brightness(level, cells, warn);
                        let ok = draw_level_page(&mut fb, &theme, t("LEDs", false), selected, &rows, &level, &KEEP);
                        assert!(ok.unwrap(), "{who}");
                        assert_footer(&fb, footer_height(&theme, &KEEP), &who);
                        // The frame's top row is lit across the screen.
                        let bar_h = title_bar_h(&theme);
                        let frame_rows = (bar_h..HEIGHT).filter(|&y| (0..WIDTH).all(|x| fb.get(x, y))).count();
                        assert_eq!(frame_rows, 2, "{who}");
                    }
                }
            }
        }
    }

    /// N15 (round 9): Left/Right on the effect row changed the page's
    /// font with the effect's name. The labels' pixels stay the same for
    /// every choice and level.
    #[test]
    fn the_leds_page_keeps_its_font_for_every_choice() {
        for theme in each_theme() {
            let mut first: Option<std::vec::Vec<bool>> = None;
            for effect in EFFECTS {
                for colours in COLOUR_NAMES {
                    for (level, warn) in [("off", false), ("1%", true), ("19%", true), ("60%", false), ("100%", false)]
                    {
                        let mut fb = FrameBuffer::new();
                        let rows = led_rows(effect, colours);
                        let level = Level::brightness(level, 6, warn);
                        draw_level_page(&mut fb, &theme, t("LEDs", false), 0, &rows, &level, &KEEP).unwrap();
                        // The left part of the rows: "Effect", "Colours" and
                        // "Brightness".
                        let px: std::vec::Vec<bool> =
                            (0..HEIGHT).flat_map(|y| (0..30).map(move |x| (x, y))).map(|(x, y)| fb.get(x, y)).collect();
                        match &first {
                            None => first = Some(px),
                            Some(f) => assert_eq!(f, &px, "{} {effect} {colours} {}", theme.id, level.text),
                        }
                    }
                }
            }
        }
    }

    /// The round 9 list (the firmware's `menu::entries`): everything the quick
    /// settings layer has too, ten entries (Turbo since round 13), and twelve with the layers
    /// of a model with no Fn key; it scrolls, and fits at every cursor.
    pub(crate) fn full_items(layers: bool) -> std::vec::Vec<Item<'static>> {
        use crate::icons::{DPAD, SAVE, SOCD};
        let mut v = std::vec::Vec::new();
        if layers {
            v.push(Item { icon: &QUICK, label: "Quick settings", value: "" });
            v.push(Item { icon: &USER, label: "User layer", value: "" });
        }
        v.extend([
            Item { icon: &PROFILES, label: "Profiles", value: "P16" },
            Item { icon: &PAD, label: "Input mode", value: "Switch" },
            Item { icon: &SOCD, label: "SOCD", value: "Up priority" },
            Item { icon: &DPAD, label: "D-pad", value: "Right stick" },
            Item { icon: &crate::icons::BOLT, label: "Turbo", value: "30/s" },
            Item { icon: &SUN, label: "LEDs", value: "100%" },
            Item { icon: &crate::icons::RUMBLE, label: "Rumble", value: "Blink colour" },
            Item { icon: &crate::icons::PAD_LINK, label: "Controller", value: "Relay" },
            Item { icon: &DISPLAY, label: "Theme", value: "Commodore" },
            Item { icon: &PAD, label: "Default mode", value: "Keyboard" },
            Item { icon: &SAVE, label: "Save", value: "" },
            Item { icon: &crate::icons::WRENCH, label: "Maintenance", value: "" },
        ]);
        v
    }

    #[test]
    fn the_full_list_scrolls_in_every_theme() {
        for theme in each_theme() {
            for layers in [false, true] {
                let items = full_items(layers);
                let n = items.len();
                let (mut top, mut tops) = (0usize, 0);
                for cursor in 0..n {
                    // The window as the firmware moves it.
                    if cursor >= top + VISIBLE {
                        top = cursor + 1 - VISIBLE;
                        tops += 1;
                    }
                    let mut fb = FrameBuffer::new();
                    let who = std::format!("{} {cursor} {top}", theme.id);
                    assert!(draw_menu_list(&mut fb, &theme, "Menu", true, &items, cursor, top).unwrap(), "{who}");
                    let l = list_layout(&theme, &items);
                    assert_frame(
                        &fb,
                        &theme,
                        l.first + (cursor - top) as i32 * l.pitch,
                        l.content,
                        WIDTH - SCROLL_W,
                        &who,
                    );
                }
                assert_eq!(tops, n - VISIBLE);
            }
        }
    }

    /// The Profiles page: sixteen lines (`P3 Tekken`, an empty slot
    /// `P5` tagged `empty`), the longest names, scrolled to the end.
    #[test]
    fn the_profiles_page_fits_in_every_theme() {
        let texts: std::vec::Vec<std::string::String> = (1..=16)
            .map(|n| if n % 3 == 0 { std::format!("P{n}") } else { std::format!("P{n} Street Fighter 6") })
            .collect();
        let rows: std::vec::Vec<Row> = texts
            .iter()
            .enumerate()
            .map(|(i, t)| Row {
                text: t,
                font: None,
                tag: if (i + 1) % 3 == 0 { "empty" } else { "" },
                checked: i == 0,
            })
            .collect();
        for theme in each_theme() {
            for (cursor, top) in [(0, 0), (5, 2), (15, 12)] {
                let mut fb = FrameBuffer::new();
                let who = std::format!("{} {cursor}", theme.id);
                assert!(
                    draw_list_page(&mut fb, &theme, t("Profiles", true), &rows, cursor, top, &[]).unwrap(),
                    "{who}"
                );
            }
        }
    }

    /// The value lists (owner, 2026-10-28): the LEDs' effects and
    /// colours and the themes, as the firmware's screen draws them (a list page
    /// with a check on the value from before), fit in every theme at
    /// every cursor. The font comes from every line, so it is the same at
    /// every cursor; a long list shows the scroll mark. The theme list
    /// has each name in its own bar font (owner, 2026-10-28).
    #[test]
    fn the_value_lists_fit_in_every_theme() {
        let plain = |list: &[&'static str]| -> std::vec::Vec<Row<'static>> {
            list.iter().enumerate().map(|(i, text)| Row { text, font: None, tag: "", checked: i == 1 }).collect()
        };
        for (title, rows) in
            [("Effect", plain(&EFFECTS)), ("Colours", plain(&COLOUR_NAMES)), ("Theme", own_font_rows(1))]
        {
            for theme in each_theme() {
                let l = rows_layout(&theme, &rows, &[]);
                let (font, visible) = (l.font, l.visible);
                for cursor in 0..rows.len() {
                    let top = cursor.saturating_sub(visible - 1);
                    let mut fb = FrameBuffer::new();
                    let who = std::format!("{} {title} {cursor}", theme.id);
                    assert!(draw_list_page(&mut fb, &theme, t(title, true), &rows, cursor, top, &[]).unwrap(), "{who}");
                    assert!(core::ptr::eq(rows_layout(&theme, &rows, &[]).font, font), "{who}");
                    if rows.len() > visible {
                        let right = WIDTH - 2;
                        assert!(lit_rows(&fb, right, title_bar_h(&theme), HEIGHT - 1) > 3, "{who}: the scroll mark");
                    }
                }
            }
        }
    }

    /// The Turbo page's values: every rate, every menu hold (the firmware's
    /// `TURBO_RATES`, `HOLD_STEPS_MS`).
    fn turbo_choices() -> (std::vec::Vec<std::string::String>, std::vec::Vec<std::string::String>) {
        let rates = (2..=30).map(|r| std::format!("{r}/s")).collect();
        let holds = (1..=20).map(|n| std::format!("{}.{} s", n / 2, n % 2 * 5)).collect();
        (rates, holds)
    }

    fn turbo_rows<'a>(rate: &'a str, hold: &'a str, rates: &'a [&'a str], holds: &'a [&'a str]) -> [ValueRow<'a>; 2] {
        [ValueRow { label: RATE, value: rate, choices: rates }, ValueRow { label: HOLD, value: hold, choices: holds }]
    }

    /// The Turbo page (round 13; round 15: two rows): `Rate ◀ 10/s ▶`
    /// and `Menu hold ◀ 3.0 s ▶`, the selected one framed, in every
    /// theme, both bars and both sidebar styles, at every rate and every
    /// hold; the font the same for every value (N15), and the theme's own
    /// small font in every shipping theme but DOS and Commodore.
    #[test]
    fn the_turbo_page_fits_in_every_theme() {
        let (rates, holds) = turbo_choices();
        let rates: std::vec::Vec<&str> = rates.iter().map(std::string::String::as_str).collect();
        let holds: std::vec::Vec<&str> = holds.iter().map(std::string::String::as_str).collect();
        assert_eq!((holds[0], holds[5], holds[19]), ("0.5 s", "3.0 s", "10.0 s"));
        let title = Title::new(Some(&crate::icons::BOLT_BAR), "Turbo", true);
        for theme in theme_variants() {
            let bar_h = title_bar_h(&theme);
            let font = value_page_font(&theme, &turbo_rows("", "", &rates, &holds));
            // DOS and Commodore (8 px small fonts) take the narrow font
            // for `Menu hold`; the others keep their own.
            if !matches!(theme.id, "dos" | "commodore") {
                assert!(core::ptr::eq(font, theme.small), "{}: the theme's own font", theme.id);
            }
            for selected in 0..2 {
                let mut first: Option<std::vec::Vec<bool>> = None;
                let values = rates.iter().map(|r| (*r, "3.0 s")).chain(holds.iter().map(|h| ("10/s", *h)));
                for (rate, hold) in values {
                    let mut fb = FrameBuffer::new();
                    let who = std::format!(
                        "{} {} {:?} {selected} {rate} {hold}",
                        theme.id,
                        theme.inverted_bar,
                        theme.sidebar
                    );
                    let rows = turbo_rows(rate, hold, &rates, &holds);
                    assert!(core::ptr::eq(value_page_font(&theme, &rows), font), "{who}");
                    assert!(draw_value_page(&mut fb, &theme, title, &rows, selected, &KEEP).unwrap(), "{who}");
                    assert_footer(&fb, footer_height(&theme, &KEEP), &who);
                    let frame_rows = (bar_h..HEIGHT).filter(|&y| (0..WIDTH).all(|x| fb.get(x, y))).count();
                    assert_eq!(frame_rows, 2, "{who}");
                    // The labels' pixels: the same font at every value.
                    let px: std::vec::Vec<bool> =
                        (bar_h..HEIGHT).flat_map(|y| (0..30).map(move |x| (x, y))).map(|(x, y)| fb.get(x, y)).collect();
                    match &first {
                        None => first = Some(px),
                        Some(f) => assert_eq!(f, &px, "{who}"),
                    }
                }
            }
        }
    }

    fn zen_rows<'a>(now: &'a str, tap: &'a str) -> [ValueRow<'a>; 2] {
        [
            ValueRow { label: NOW, value: now, choices: &ZEN_VALUES },
            ValueRow { label: TAP, value: tap, choices: &TAP_VALUES },
        ]
    }

    /// The Zen page (round 15): `Now ◀ Normal ▶` and `Turbo tap ◀ On ▶`,
    /// the selected one framed, in every theme, both bars and both sidebar
    /// styles, at every value; the theme's own font but in DOS and
    /// Commodore, the same for every value (N15).
    #[test]
    fn the_zen_page_fits_in_every_theme() {
        let title = Title::new(Some(&crate::icons::MOON_BAR), "Zen", true);
        for theme in theme_variants() {
            let bar_h = title_bar_h(&theme);
            if !matches!(theme.id, "dos" | "commodore") {
                assert!(core::ptr::eq(value_page_font(&theme, &zen_rows("", "")), theme.small), "{}", theme.id);
            }
            for selected in 0..2 {
                let mut first: Option<std::vec::Vec<bool>> = None;
                for now in ZEN_VALUES {
                    for tap in TAP_VALUES {
                        let mut fb = FrameBuffer::new();
                        let who = std::format!(
                            "{} {} {:?} {selected} {now} {tap}",
                            theme.id,
                            theme.inverted_bar,
                            theme.sidebar
                        );
                        let rows = zen_rows(now, tap);
                        assert!(draw_value_page(&mut fb, &theme, title, &rows, selected, &KEEP).unwrap(), "{who}");
                        assert_footer(&fb, footer_height(&theme, &KEEP), &who);
                        let frame_rows = (bar_h..HEIGHT).filter(|&y| (0..WIDTH).all(|x| fb.get(x, y))).count();
                        assert_eq!(frame_rows, 2, "{who}");
                        let px: std::vec::Vec<bool> = (bar_h..HEIGHT)
                            .flat_map(|y| (0..20).map(move |x| (x, y)))
                            .map(|(x, y)| fb.get(x, y))
                            .collect();
                        match &first {
                            None => first = Some(px),
                            Some(f) => assert_eq!(f, &px, "{who}"),
                        }
                    }
                }
            }
        }
    }

    /// The Maintenance submenu's lines (the firmware's
    /// `menu::MAINTENANCE`, owner, 2026-11-05; Stats and Credits first,
    /// owner, 2026-11-10; Capture with its longest value, 2026-11-11).
    fn maintenance_items() -> [Item<'static>; 5] {
        [
            Item { icon: &crate::icons::INFO, label: "Stats", value: "" },
            Item { icon: &crate::icons::INFO, label: "Credits", value: "" },
            Item { icon: &PAD, label: "Capture", value: "Armed" },
            Item { icon: &CHIP, label: "BOOTSEL", value: "" },
            Item { icon: &crate::icons::WARN, label: "Factory reset", value: "" },
        ]
    }

    /// The Maintenance submenu (owner, 2026-11-05) fits in every theme,
    /// either bar, at each cursor, its frame on the selected line, under
    /// its own title with the wrench and the unsaved floppy.
    #[test]
    fn the_maintenance_list_fits_in_every_theme() {
        let items = maintenance_items();
        for theme in each_theme() {
            for cursor in 0..items.len() {
                let mut fb = FrameBuffer::new();
                let who = std::format!("{} {} {cursor}", theme.id, theme.inverted_bar);
                let title = Title::new(Some(&crate::icons::WRENCH_BAR), "Maintenance", true);
                assert!(draw_titled_menu_list(&mut fb, &theme, title, &items, cursor, 0).unwrap(), "{who}");
                let l = list_layout(&theme, &items);
                assert_frame(&fb, &theme, l.first + cursor as i32 * l.pitch, l.content, WIDTH, &who);
            }
        }
    }

    /// The firmware's Capture page (2026-11-11, `screen.rs`): a hold
    /// page with no hold, both states, in every theme.
    #[test]
    fn the_capture_page_fits_in_every_theme() {
        let footer = [Part::Text("For the next plug-in")];
        for theme in each_theme() {
            for (line, progress) in [("Start: arm", None), ("Armed", Some(100))] {
                let mut fb = FrameBuffer::new();
                let who = std::format!("{} {} {line}", theme.id, theme.inverted_bar);
                let t = Title::new(Some(&crate::icons::PAD_BAR), "Capture", false);
                assert!(draw_hold_page(&mut fb, &theme, t, line, progress, &footer).unwrap(), "{who}");
                assert_footer(&fb, footer_height(&theme, &footer), &who);
            }
        }
    }

    #[test]
    fn the_hold_page_fits_in_every_theme() {
        let back = [Part::Text("Back to leave")];
        for theme in each_theme() {
            for progress in [None, Some(0), Some(50), Some(100)] {
                let mut fb = FrameBuffer::new();
                let who = std::format!("{} {progress:?}", theme.id);
                let ok = draw_hold_page(&mut fb, &theme, t("BOOTSEL", false), "Hold Start 2 s", progress, &back);
                assert!(ok.unwrap(), "{who}");
                assert_footer(&fb, footer_height(&theme, &back), &who);
            }
        }
    }

    #[test]
    fn marks_are_symmetric() {
        for y in 0..5 {
            assert_eq!(LEFT.rows[y] >> 13, (RIGHT.rows[y] >> 13).reverse_bits() >> 13);
        }
        assert_eq!((CHECK.w, CHECK.h), (5, 4));
    }

    /// Asserts that the bar on `fb` ends at `bar_h`: normal, its rule on
    /// row `bar_h - 1` across the screen and nothing in column 0 above;
    /// inverted, column 0 lit above that row and dark on it.
    pub(crate) fn assert_bar_ends_at(fb: &FrameBuffer, inverted: bool, bar_h: i32, who: &str) {
        if inverted {
            assert!((0..bar_h - 1).all(|y| fb.get(0, y)), "{who}: the inverted bar");
            assert!(!fb.get(0, bar_h - 1), "{who}: the gap under the inverted bar");
        } else {
            assert!((0..WIDTH).all(|x| fb.get(x, bar_h - 1)), "{who}: the rule at {}", bar_h - 1);
            assert!((0..bar_h - 1).all(|y| !fb.get(0, y)), "{who}: above the rule");
        }
    }

    /// Round 14 (owner: the menu's title was big, the layers' small): the
    /// list and every kind of entry page draw their bar in the title
    /// font, its height [`title_bar_h`], lower than the main screen's
    /// profile bar, in every theme, both bars and both sidebar styles.
    #[test]
    fn every_menu_page_has_the_small_title_bar() {
        let rows = mode_rows();
        let icon = |i: &'static crate::icons::BarIcon, text: &'static str| Title::new(Some(i), text, true);
        for theme in theme_variants() {
            let bar_h = title_bar_h(&theme);
            assert!(bar_h < crate::screen::bar_metrics(theme.bar).0, "{}", theme.id);
            type Draw<'a> = &'a dyn Fn(&mut FrameBuffer);
            let pages: [(&str, Draw); 8] = [
                ("list", &|fb| {
                    draw_menu_list(fb, &theme, "Menu", true, &full_items(true), 0, 0).unwrap();
                }),
                ("list page", &|fb| {
                    draw_list_page(fb, &theme, icon(&crate::icons::PAD_BAR, "Default mode"), &rows, 0, 0, &NOTE)
                        .unwrap();
                }),
                ("leds", &|fb| {
                    let t = icon(&crate::icons::SUN_BAR, "LEDs");
                    let level = Level::brightness("60%", 6, false);
                    draw_level_page(fb, &theme, t, 0, &led_rows("Pressed", "Default"), &level, &KEEP).unwrap();
                }),
                ("theme", &|fb| {
                    draw_theme_page(fb, &theme, icon(&crate::icons::DISPLAY_BAR, "Theme"), 0, 0, 0, &KEEP).unwrap();
                }),
                ("turbo", &|fb| {
                    let t = icon(&crate::icons::BOLT_BAR, "Turbo");
                    let rows = turbo_rows("10/s", "3.0 s", &["30/s"], &["10.0 s"]);
                    draw_value_page(fb, &theme, t, &rows, 1, &KEEP).unwrap();
                }),
                ("zen", &|fb| {
                    let t = icon(&crate::icons::MOON_BAR, "Zen");
                    draw_value_page(fb, &theme, t, &zen_rows("Normal", "On"), 0, &KEEP).unwrap();
                }),
                ("bootsel", &|fb| {
                    let t = icon(&crate::icons::CHIP_BAR, "BOOTSEL");
                    draw_hold_page(fb, &theme, t, "Hold Start 2 s", None, &[Part::Text("Back to leave")]).unwrap();
                }),
                ("maintenance", &|fb| {
                    let t = icon(&crate::icons::WRENCH_BAR, "Maintenance");
                    draw_titled_menu_list(fb, &theme, t, &maintenance_items(), 1, 0).unwrap();
                }),
            ];
            for (name, draw) in pages {
                let mut fb = FrameBuffer::new();
                draw(&mut fb);
                let who = std::format!("{} {} {:?} {name}", theme.id, theme.inverted_bar, theme.sidebar);
                assert_bar_ends_at(&fb, theme.inverted_bar, bar_h, &who);
            }
        }
    }
}

#[cfg(test)]
mod rumble_tests;

//! The two read-only pages of the menu's Maintenance submenu (owner,
//! 2026-11-03; owner, 2026-11-10: "can we move this about to the
//! maintenance submenu and split into the stats and the credits?";
//! design §6.8.3): the Stats page and the Credits page. Each is a list of
//! short rows that scrolls ([`AboutPage`]).
//!
//! The groups, each under a heading with a rule after it:
//!
//! - The Stats page ([`Stats`]):
//!   - **Firmware**: the firmware's name and version, the build ID.
//!   - **Device**: the pad's name, the model, the chip, the board's
//!     unique ID (`UID`).
//!   - **Memory** (2026-11-13): the flash areas in address order (the
//!     program [`PROGRAM`], [`VARIANTS`], [`CAPTURE`], [`IMAGES`], the
//!     settings [`STORAGE`], 2026-11-10), then the RAM: the static use
//!     ([`RAM`]) and each core's stack high-water mark ([`STACK_0`],
//!     [`STACK_1`]).
//!   - **Now**: the input mode, the USB state, the control channel's
//!     version, the uptime, and the wake rows since power-on ([`SLEEP`],
//!     [`WAKEUP`], [`HOME`], [`SIGNAL`], [`RESET`], [`CONFIG`],
//!     [`INIT`]).
//! - The Credits page ([`Credits`]):
//!   - **Fonts**: each font of this build ([`crate::fonts::shipped`]):
//!     its credit, then its licence (an SPDX ID).
//!   - **Code**: the main libraries that the firmware gives
//!     ([`Credits::code`]): the name and version, the licence, a note.
//!   - **Thanks**: lines that the firmware gives ([`Credits::thanks`]).
//!
//! A row is `label … value` (the value at the right) where both fit on
//! one row. Else the label has its own row and the value wraps on the
//! rows under it, indented. Free text (a credit, a licence) wraps at a
//! space, else after `-`, `/` or `,`, else at the last character that
//! fits. No text is cut.
//!
//! **The font** (N15) is the theme's small font, else Tiny8. It is the
//! first in which every heading of the page fits, and every value of the
//! page that changes while the page shows fits on its label's row at its
//! widest. Only the Stats page has such values: the mode (each of
//! [`Stats::modes`]), the USB state, the uptime up to [`UPTIME_MAX`],
//! the wake rows with each count up to [`COUNT_MAX`], and the storage's
//! use ([`STORAGE_FIT`]). The other values (the build ID, the name, the
//! UID) and the credits do not change while the page shows: they wrap
//! where they do not fit, so they never change the font.
//!
//! **The memory rows** (2026-11-13) but `Storage` never change the font
//! either. Each has its widest values ([`PROGRAM_FIT`], [`KB_FIT`],
//! [`SMALL_FIT`], [`CAPTURE_FIT`]). Where all of them fit on the label's
//! row, the value is there; else the value is always on the row under
//! the label, whatever it is now. So the row count does not change with
//! the value. In Mac's 7 px font `Firmware` and `Variants` take two rows.
//!
//! The 8 px small fonts of DOS and Commodore do not fit `Mode` with
//! `Switch 2 Pro` (nor `Uptime` with the longest uptime), so those
//! themes use Tiny8 on the Stats page. The Credits page has only its
//! headings to fit: every theme uses its own small font there.

use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::prelude::*;

use super::{ICON_X, Rows, SCROLL_W, VALUE_GAP, draw_scroll};
use crate::buffer::{Canvas, hline};
use crate::font::Font;
use crate::screen::{Title, draw_title_bar, title_bar_h};
use crate::system::{LABEL_INK, fonts};
use crate::themes::Theme;
use crate::{HEIGHT, WIDTH};

/// The headings.
pub const FIRMWARE: &str = "Firmware";
pub const DEVICE: &str = "Device";
pub const MEMORY: &str = "Memory";
pub const NOW: &str = "Now";
pub const FONTS: &str = "Fonts";
pub const CODE: &str = "Code";
pub const THANKS: &str = "Thanks";

/// The labels.
pub const BUILD: &str = "Build";
pub const NAME: &str = "Name";
pub const MODEL: &str = "Model";
pub const CHIP: &str = "Chip";
/// The board's unique ID, 16 hex digits, as `padctl hello` prints `uid`.
pub const UID: &str = "UID";
/// The settings storage's use (2026-11-10): the KB of the live records
/// and what the map holds, `31.2/56 KB`; [`STORAGE_UNKNOWN`] when the
/// pad does not know it.
pub const STORAGE: &str = "Storage";
pub const STORAGE_UNKNOWN: &str = "?";
/// The storage's value at its widest: a save changes it while the page
/// shows.
pub const STORAGE_FIT: [&str; 2] = ["99.9/99 KB", STORAGE_UNKNOWN];

/// The memory rows (2026-11-13). Each value is `used/size KB`: the used
/// KB with one decimal below 100 KB, else whole (`31.2/56 KB`,
/// `608/1760 KB`), or [`STORAGE_UNKNOWN`] while the pad does not know
/// it.
///
/// The program in the flash against the flash before the variants
/// area.
pub const PROGRAM: &str = "Firmware";
/// The variants area's use: the live records against what its map
/// holds.
pub const VARIANTS: &str = "Variants";
/// The capture log: the saved log against the area, or one of
/// [`CAPTURE_WORDS`].
pub const CAPTURE: &str = "Capture";
/// The game screen images: the bytes of the good slots against the
/// area.
pub const IMAGES: &str = "Images";
/// The static RAM (the code in RAM, `.data`, `.bss`, `.uninit`, core 1's
/// stack too) against the RAM.
pub const RAM: &str = "RAM";
/// The most of each core's stack used since the boot (its high-water
/// mark) against the stack.
pub const STACK_0: &str = "Stack 0";
pub const STACK_1: &str = "Stack 1";

/// The capture row's words: no log on the flash, the next plug-in
/// records, a capture of this boot that is not on the flash yet.
pub const CAPTURE_EMPTY: &str = "empty";
pub const CAPTURE_ARMED: &str = "armed";
pub const CAPTURE_RECORDING: &str = "recording";
pub const CAPTURE_WORDS: [&str; 3] = [CAPTURE_EMPTY, CAPTURE_ARMED, CAPTURE_RECORDING];

/// The memory rows' values at their widest. The stack rows change while
/// the page shows; a save changes the variants, the images and the
/// storage; the capture's save changes the capture. The program is at
/// least 100 KB in an area of four digits (the RP2350's flash is 4 MB).
pub const PROGRAM_FIT: [&str; 2] = ["9999/9999 KB", STORAGE_UNKNOWN];
/// An area below 1000 KB: the variants (128 KB), the RAM (512 KB at
/// most), core 0's stack (the RAM's rest).
pub const KB_FIT: [&str; 3] = ["99.9/999 KB", "999/999 KB", STORAGE_UNKNOWN];
/// An area below 100 KB: the images (64 KB), core 1's stack (32 KB).
pub const SMALL_FIT: [&str; 2] = ["99.9/99 KB", STORAGE_UNKNOWN];
/// The capture row's values at their widest: the log is at most 32 KB.
pub const CAPTURE_FIT: [&str; 4] = ["99.9/99 KB", CAPTURE_EMPTY, CAPTURE_ARMED, CAPTURE_RECORDING];
pub const MODE: &str = "Mode";
/// The USB state's label: `Host  USB` or `Host  no USB`.
pub const HOST: &str = "Host";
pub const CHANNEL: &str = "Channel";
pub const UPTIME: &str = "Uptime";

/// The USB state, as the main screen shows it.
pub const USB_VALUES: [&str; 2] = ["USB", "no USB"];

/// The longest uptime that the page's font fits (`h:mm:ss`, 416 days).
/// A longer uptime shows as this.
pub const UPTIME_MAX: &str = "9999:59:59";

/// The patterns of the uptime that the font must fit: `9` is the widest
/// digit.
const UPTIME_FIT: [&str; 1] = ["9999:99:99"];

/// The wake rows' labels (design §5, "Remote wakeup"): the host's
/// suspends and its own resumes (`Sleep  3/2`); the host's remote wakeup
/// enable now and its enable requests (`Wakeup  On 2`); the Home presses
/// in a suspend that asked for a wake, and the ones that could not
/// (`Home  2/1`); the resume signals sent and refused
/// (`Signal  2/0`); the bus resets (`Reset  4`); the host's
/// SET_CONFIGURATION requests, a configuration and configuration 0
/// (`Config  4/0`); the console's init starts in the Switch 2 Pro mode
/// (`Init  4`).
pub const SLEEP: &str = "Sleep";
pub const WAKEUP: &str = "Wakeup";
pub const HOME: &str = "Home";
pub const SIGNAL: &str = "Signal";
pub const RESET: &str = "Reset";
pub const CONFIG: &str = "Config";
pub const INIT: &str = "Init";

/// The enable's words in the `Wakeup` value.
pub const WAKEUP_ON: &str = "On";
pub const WAKEUP_OFF: &str = "Off";

/// The largest count that shows; a larger count shows as
/// [`COUNT_MAX`].
pub const COUNT_SHOWN: u32 = 999;
/// A count above [`COUNT_SHOWN`].
pub const COUNT_MAX: &str = "999+";

/// The patterns of the wake rows' values at their widest.
const PAIR_FIT: [&str; 1] = ["999+/999+"];
const WAKEUP_FIT: [&str; 2] = ["On 999+", "Off 999+"];
const COUNT_FIT: [&str; 1] = [COUNT_MAX];

/// The indent of a value under its label, and of a licence or a note.
const INDENT: i32 = ICON_X + 6;
/// The text's right edge: before the scroll mark (the page always
/// scrolls).
const RIGHT: i32 = WIDTH - ICON_X - SCROLL_W;
/// The rule after a heading starts this far after the text.
const RULE_GAP: i32 = 3;
/// The shortest rule after a heading.
const RULE_MIN: i32 = 4;

/// A library that the firmware credits: `embassy-rp 0.10.0`, its licence
/// as an SPDX expression, and a note (`patched`, or "").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Credit<'a> {
    pub name: &'a str,
    pub version: &'a str,
    pub licence: &'a str,
    pub note: &'a str,
}

/// What the Stats page shows. The firmware gathers the values.
#[derive(Clone, Copy, Debug)]
pub struct Stats<'a> {
    /// The firmware's name and version (`2026.44.0`).
    pub firmware: &'a str,
    pub version: &'a str,
    /// The build ID: 12 hex digits, `+` when the tree had changes.
    pub build: &'a str,
    /// The pad's effective name (at most 40 bytes).
    pub name: &'a str,
    pub model: &'a str,
    /// `RP2040` or `RP2350`.
    pub chip: &'a str,
    /// The board's unique ID, 16 lower-case hex digits.
    pub uid: &'a str,
    /// The memory rows (see [`PROGRAM`]): `608/1760 KB`, at most
    /// [`KB_FIT`] wide; the capture at most [`CAPTURE_FIT`] wide.
    pub program: &'a str,
    pub variants: &'a str,
    pub capture: &'a str,
    pub images: &'a str,
    /// The settings storage's use, `31.2/56 KB` (at most
    /// [`STORAGE_FIT`] wide), or [`STORAGE_UNKNOWN`].
    pub storage: &'a str,
    pub ram: &'a str,
    pub stack0: &'a str,
    pub stack1: &'a str,
    /// The input mode now, and every mode name the page can show.
    pub mode: &'a str,
    pub modes: &'a [&'a str],
    /// The host has the pad (the main screen's `USB`).
    pub usb: bool,
    /// The control channel's version (`2.0`).
    pub channel: &'a str,
    /// The uptime, `h:mm:ss` ([`UPTIME_MAX`] at most).
    pub uptime: &'a str,
    /// The wake rows' values (see [`SLEEP`]): `3/2`, `On 2`, `2/1`, `2/0`,
    /// `4`, `4/0`, `4`. Each count is at most [`COUNT_MAX`] wide.
    pub sleep: &'a str,
    pub wakeup: &'a str,
    pub home: &'a str,
    pub signal: &'a str,
    pub reset: &'a str,
    pub config: &'a str,
    pub init: &'a str,
}

/// What the Credits page shows. The firmware gives the libraries and the
/// thanks; the page adds the font credits of this build.
#[derive(Clone, Copy, Debug)]
pub struct Credits<'a> {
    /// The main libraries of the firmware.
    pub code: &'a [Credit<'a>],
    /// The thanks, one line each.
    pub thanks: &'a [&'a str],
}

/// One of the two pages, with its values.
#[derive(Clone, Copy, Debug)]
pub enum AboutPage<'a> {
    Stats(&'a Stats<'a>),
    Credits(&'a Credits<'a>),
}

/// How the font must fit a pair's value on the label's row.
#[derive(Clone, Copy, Debug)]
enum Fit<'a> {
    /// No need: the value wraps under the label when it does not fit.
    Wrap,
    /// Each of these.
    Texts(&'a [&'a str]),
    /// Each of these patterns (`9`: any digit).
    Patterns(&'a [&'a str]),
    /// On the label's row when each of these patterns fits there in the
    /// font, else always on the row under it: the row count does not
    /// change with the value, and the row never changes the font
    /// (2026-11-13, the memory rows).
    Stable(&'a [&'a str]),
}

/// One line of the page, before the wrap.
#[derive(Clone, Copy, Debug)]
enum Line<'a> {
    Heading(&'a str),
    Pair(&'a str, &'a str, Fit<'a>),
    /// Text from the left edge.
    Text(&'a str),
    /// Text at the indent.
    Indented(&'a str),
}

/// Calls `f` with each line of the page, in order.
fn for_each_line<'a>(page: &AboutPage<'a>, f: impl FnMut(Line<'a>)) {
    match page {
        AboutPage::Stats(s) => stats_lines(s, f),
        AboutPage::Credits(c) => credits_lines(c, f),
    }
}

/// The lines of the Stats page.
fn stats_lines<'a>(s: &Stats<'a>, mut f: impl FnMut(Line<'a>)) {
    use Line::{Heading, Pair};
    f(Heading(FIRMWARE));
    f(Pair(s.firmware, s.version, Fit::Wrap));
    f(Pair(BUILD, s.build, Fit::Wrap));
    f(Heading(DEVICE));
    f(Pair(NAME, s.name, Fit::Wrap));
    f(Pair(MODEL, s.model, Fit::Wrap));
    f(Pair(CHIP, s.chip, Fit::Wrap));
    f(Pair(UID, s.uid, Fit::Wrap));
    f(Heading(MEMORY));
    f(Pair(PROGRAM, s.program, Fit::Stable(&PROGRAM_FIT)));
    f(Pair(VARIANTS, s.variants, Fit::Stable(&KB_FIT)));
    f(Pair(CAPTURE, s.capture, Fit::Stable(&CAPTURE_FIT)));
    f(Pair(IMAGES, s.images, Fit::Stable(&SMALL_FIT)));
    f(Pair(STORAGE, s.storage, Fit::Patterns(&STORAGE_FIT)));
    f(Pair(RAM, s.ram, Fit::Stable(&KB_FIT)));
    f(Pair(STACK_0, s.stack0, Fit::Stable(&KB_FIT)));
    f(Pair(STACK_1, s.stack1, Fit::Stable(&SMALL_FIT)));
    f(Heading(NOW));
    f(Pair(MODE, s.mode, Fit::Texts(s.modes)));
    f(Pair(HOST, USB_VALUES[usize::from(!s.usb)], Fit::Texts(&USB_VALUES)));
    f(Pair(CHANNEL, s.channel, Fit::Wrap));
    f(Pair(UPTIME, s.uptime, Fit::Patterns(&UPTIME_FIT)));
    f(Pair(SLEEP, s.sleep, Fit::Patterns(&PAIR_FIT)));
    f(Pair(WAKEUP, s.wakeup, Fit::Patterns(&WAKEUP_FIT)));
    f(Pair(HOME, s.home, Fit::Patterns(&PAIR_FIT)));
    f(Pair(SIGNAL, s.signal, Fit::Patterns(&PAIR_FIT)));
    f(Pair(RESET, s.reset, Fit::Patterns(&COUNT_FIT)));
    f(Pair(CONFIG, s.config, Fit::Patterns(&PAIR_FIT)));
    f(Pair(INIT, s.init, Fit::Patterns(&COUNT_FIT)));
}

/// The lines of the Credits page.
fn credits_lines<'a>(c: &Credits<'a>, mut f: impl FnMut(Line<'a>)) {
    use Line::{Heading, Indented, Pair, Text};
    f(Heading(FONTS));
    for font in crate::fonts::shipped() {
        f(Text(font.credit));
        f(Indented(font.licence));
    }
    f(Heading(CODE));
    for lib in c.code {
        f(Pair(lib.name, lib.version, Fit::Wrap));
        f(Indented(lib.licence));
        if !lib.note.is_empty() {
            f(Indented(lib.note));
        }
    }
    if !c.thanks.is_empty() {
        f(Heading(THANKS));
        for t in c.thanks {
            f(Text(t));
        }
    }
}

/// The width of a pattern of [`Fit::Patterns`] or [`Fit::Stable`].
fn pattern_width(font: &Font, pattern: &str) -> i32 {
    let advance = |c: char| i32::from(font.glyph(c).glyph.advance);
    let digit = ('0'..='9').map(advance).max().unwrap_or(0);
    pattern.chars().map(|c| if c == '9' { digit } else { advance(c) }).sum()
}

/// Whether `label` and a value `w` wide fit on one row.
fn pair_fits(font: &Font, label: &str, w: i32) -> bool {
    ICON_X + font.width(label) + VALUE_GAP + w <= RIGHT
}

/// Whether `label` and every pattern of `all` fit on one row.
fn patterns_fit(font: &Font, label: &str, all: &[&str]) -> bool {
    all.iter().all(|p| pair_fits(font, label, pattern_width(font, p)))
}

/// Whether a line fits `font` without a wrap where it must.
fn line_fits(font: &Font, line: Line) -> bool {
    match line {
        Line::Heading(h) => ICON_X + font.width(h) + RULE_GAP + RULE_MIN <= RIGHT,
        Line::Pair(label, value, fit) => match fit {
            Fit::Wrap | Fit::Stable(_) => true,
            Fit::Texts(all) => {
                pair_fits(font, label, font.width(value)) && all.iter().all(|v| pair_fits(font, label, font.width(v)))
            }
            Fit::Patterns(all) => pair_fits(font, label, font.width(value)) && patterns_fit(font, label, all),
        },
        Line::Text(_) | Line::Indented(_) => true,
    }
}

/// Where the rows of a page go.
#[derive(Clone, Copy, Debug)]
pub struct AboutLayout {
    pub font: &'static Font,
    /// The first row's content top, and the row pitch.
    pub first: i32,
    pub pitch: i32,
    /// The ink of every row above and below the baseline.
    pub up: i32,
    pub down: i32,
    /// The rows that show at once.
    pub visible: usize,
    /// Every line that must fit on one row does.
    pub fits: bool,
}

/// The layout of `page` in `theme`: the first font of the theme (its
/// small one, then Tiny8) in which every heading and every value that
/// changes fits on its row (see the module's text). It does not depend
/// on the values shown, only on the page and [`Stats::modes`].
pub fn about_layout(theme: &Theme, page: &AboutPage) -> AboutLayout {
    let fits = |font: &Font| {
        let mut ok = true;
        for_each_line(page, |l| ok &= line_fits(font, l));
        ok
    };
    let mut font = theme.small;
    let mut ok = false;
    for f in fonts(theme) {
        font = f;
        ok = fits(f);
        if ok {
            break;
        }
    }
    let (up, down) = font.ink(LABEL_INK);
    let content = up + down;
    // Two blank rows between short rows (Tiny8), else one.
    let pitch = content + if content < 7 { 2 } else { 1 };
    let first = title_bar_h(theme) + 2;
    let visible = usize::try_from((HEIGHT - first + pitch - content) / pitch).unwrap_or(0);
    AboutLayout { font, first, pitch, up, down, visible, fits: ok && visible > 0 }
}

/// The part of `text` that fits in `width` in `font`, and the rest:
/// the break at the last space, else after the last `-`, `/` or `,`,
/// else at the last character that fits (at least one character).
fn split<'a>(font: &Font, text: &'a str, width: i32) -> (&'a str, &'a str) {
    let text = text.trim_start_matches(' ');
    let mut w = 0;
    let mut cut: Option<usize> = None;
    for (i, c) in text.char_indices() {
        let cw = i32::from(font.glyph(c).glyph.advance);
        if w + cw > width {
            let at = match cut {
                Some(at) => at,
                None if i == 0 => c.len_utf8(),
                None => i,
            };
            let (a, b) = text.split_at(at);
            return (a.trim_end_matches(' '), b.trim_start_matches(' '));
        }
        w += cw;
        match c {
            ' ' => cut = Some(i),
            '-' | '/' | ',' => cut = Some(i + c.len_utf8()),
            _ => {}
        }
    }
    (text, "")
}

/// Calls `f` with each row of `text` wrapped to `width`.
fn wrap<'a>(font: &Font, text: &'a str, width: i32, f: &mut impl FnMut(AboutRow<'a>), x: i32) {
    let mut rest = text;
    while !rest.trim_start_matches(' ').is_empty() {
        let (row, next) = split(font, rest, width);
        f(AboutRow { x, text: row, value: "", heading: false });
        rest = next;
    }
}

/// One row on the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AboutRow<'a> {
    /// The text's pen x.
    pub x: i32,
    pub text: &'a str,
    /// At the right edge; "" for none.
    pub value: &'a str,
    /// A heading: a rule after the text.
    pub heading: bool,
}

/// Calls `f` with each row of the page in `font`, in order.
pub fn for_each_row<'a>(font: &Font, page: &AboutPage<'a>, mut f: impl FnMut(AboutRow<'a>)) {
    for_each_line(page, |line| match line {
        Line::Heading(h) => f(AboutRow { x: ICON_X, text: h, value: "", heading: true }),
        Line::Pair(label, value, fit) => {
            let one_row = match fit {
                Fit::Stable(all) => patterns_fit(font, label, all) && pair_fits(font, label, font.width(value)),
                Fit::Wrap | Fit::Texts(_) | Fit::Patterns(_) => pair_fits(font, label, font.width(value)),
            };
            if one_row {
                f(AboutRow { x: ICON_X, text: label, value, heading: false });
            } else {
                // A long label (a library's name in an 8 px font) wraps too.
                wrap(font, label, RIGHT - ICON_X, &mut f, ICON_X);
                wrap(font, value, RIGHT - INDENT, &mut f, INDENT);
            }
        }
        Line::Text(t) => wrap(font, t, RIGHT - ICON_X, &mut f, ICON_X),
        Line::Indented(t) => wrap(font, t, RIGHT - INDENT, &mut f, INDENT),
    });
}

/// What [`draw_about_page`] drew.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AboutShown {
    /// Every row fits (see [`AboutLayout::fits`]).
    pub fits: bool,
    /// All the rows of the page, and the first row shown.
    pub rows: usize,
    pub top: usize,
    /// The last first row: the window shows the last row from there.
    pub last_top: usize,
}

/// The Stats page or the Credits page: the bar with `title`, the rows
/// from `top` (no further than the last full window), the scroll mark at
/// the right. One pass over the rows: the ones outside the window are
/// only measured.
pub fn draw_about_page<D: Canvas>(
    target: &mut D,
    theme: &Theme,
    title: Title,
    page: &AboutPage,
    top: usize,
) -> Result<AboutShown, D::Error> {
    target.clear(BinaryColor::Off)?;
    draw_title_bar(target, theme, title)?;
    let l = about_layout(theme, page);
    // The window before the row count is known: clamped after the pass,
    // and drawn again only when `top` was past the end.
    let rows = draw_window(target, &l, page, top)?;
    let last_top = rows.saturating_sub(l.visible);
    let shown = top.min(last_top);
    if shown != top {
        target.clear(BinaryColor::Off)?;
        draw_title_bar(target, theme, title)?;
        draw_window(target, &l, page, shown)?;
    }
    let r = Rows { first: l.first, pitch: l.pitch, fits: l.fits };
    if rows > l.visible {
        draw_scroll(target, &r, l.up + l.down, (rows, l.visible), shown)?;
    }
    Ok(AboutShown { fits: l.fits, rows, top: shown, last_top })
}

/// Draws the rows from `from` that the window shows; returns the count of
/// all the rows.
fn draw_window<D: Canvas>(target: &mut D, l: &AboutLayout, page: &AboutPage, from: usize) -> Result<usize, D::Error> {
    let mut rows = 0;
    let mut drawn: Result<(), D::Error> = Ok(());
    for_each_row(l.font, page, |r| {
        let k = rows;
        rows += 1;
        if k < from || k >= from + l.visible || drawn.is_err() {
            return;
        }
        // `visible` is a few rows: the cast cannot overflow.
        let y = l.first + (k - from) as i32 * l.pitch;
        drawn = draw_row(target, l.font, &r, y + l.up);
    });
    drawn.map(|()| rows)
}

/// One row on `baseline`.
fn draw_row<D: Canvas>(target: &mut D, font: &Font, r: &AboutRow, baseline: i32) -> Result<(), D::Error> {
    let end = font.draw(target, r.text, Point::new(r.x, baseline), BinaryColor::On)?;
    if r.heading {
        let y = baseline - (font.cap_height() + 1) / 2;
        hline(target, end + RULE_GAP, RIGHT - 1, y, BinaryColor::On)?;
    }
    if !r.value.is_empty() {
        font.draw(target, r.value, Point::new(RIGHT - font.width(r.value), baseline), BinaryColor::On)?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "about_tests.rs"]
mod tests;

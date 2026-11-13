//! The crash page (design §6.8.7): the last crash record, shown at boot
//! so that it can be read at a console, with no host.
//!
//! **The rows.** First the head: `Crash 2: panic` (the crashes since the
//! last read, and the kind), `Uptime 12.345 s` (the time from boot to
//! the crash), and for a hard fault `PC 10001234 LR FFFFFFF9`. Then the
//! message, wrapped at the last character that fits a row, so that every
//! byte of it shows. A byte that is not printable ASCII shows as `?`.
//!
//! **The font** comes from the largest record the page can show, never
//! from the record itself: the theme's small font, else the narrow
//! Tiny8 font, the first in which a hard fault's head and a message of
//! [`MESSAGE_LEN`] of the font's widest characters fit the screen. So the
//! font is the same for every crash.
//!
//! The message is text only: the page does not know where it comes from.

use core::fmt::Write as _;

use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::prelude::*;
use padii_core::crash::{Kind, MESSAGE_LEN, Record};

use crate::buffer::{Canvas, StrBuf};
use crate::font::{FIRST, Font, LAST};
use crate::system::fonts;
use crate::themes::Theme;
use crate::{HEIGHT, WIDTH};

/// The head of the largest record: the widest count, kind, uptime, PC
/// and LR. The font must fit each of these in a row.
const LARGEST_HEAD: [&str; 3] = ["Crash 255: hard fault", "Uptime 4294967.295 s", "PC FFFFFFFF LR FFFFFFFF"];
/// The digits of the head's values (the hexadecimal ones too).
const DIGITS: &str = "0123456789ABCDEF";

/// The font and the rows of the crash page in a theme.
#[derive(Clone, Copy, Debug)]
pub struct CrashLayout {
    pub font: &'static Font,
    /// From one baseline to the next.
    pub pitch: i32,
    /// The baseline of the first row.
    pub first: i32,
    /// The largest record fits the screen in this font (false only in a
    /// build without the narrow font).
    pub fits: bool,
}

/// The character that shows for a byte of the message.
pub fn shown(b: u8) -> char {
    let c = char::from(b);
    if (FIRST..=LAST).contains(&c) { c } else { '?' }
}

fn advance(font: &Font, c: char) -> i32 {
    i32::from(font.glyph(c).glyph.advance)
}

/// The widest pen advance of the font's ASCII glyphs.
fn widest(font: &Font) -> i32 {
    (FIRST..=LAST).map(|c| advance(font, c)).max().unwrap_or(0)
}

/// The widest text of the head in `font`: the fixed letters as they are,
/// each digit as the widest one.
fn head_width(font: &Font) -> i32 {
    let digit = DIGITS.chars().map(|c| advance(font, c)).max().unwrap_or(0);
    LARGEST_HEAD
        .iter()
        .map(|s| s.chars().map(|c| if DIGITS.contains(c) { digit } else { advance(font, c) }).sum::<i32>())
        .max()
        .unwrap_or(0)
}

/// The head's rows of a record.
fn head_rows(r: &Record) -> usize {
    if r.kind == Kind::HardFault as u8 { 3 } else { 2 }
}

/// Calls `place(row, x, c)` for each character of the message, wrapped
/// in rows of [`WIDTH`]: a character goes to the next row when it does
/// not fit. Returns the rows used (0 for an empty message).
pub fn wrap(font: &Font, message: &[u8], mut place: impl FnMut(usize, i32, char)) -> usize {
    let (mut row, mut x) = (0, 0);
    for &b in message {
        let c = shown(b);
        let w = advance(font, c);
        if x > 0 && x + w > WIDTH {
            row += 1;
            x = 0;
        }
        place(row, x, c);
        x += w;
    }
    if message.is_empty() { 0 } else { row + 1 }
}

/// The font and the rows for `theme` (see the module's text).
pub fn crash_layout(theme: &Theme) -> CrashLayout {
    let mut last = None;
    for font in fonts(theme) {
        let per_row = (WIDTH / widest(font).max(1)).max(1);
        let message_rows = MESSAGE_LEN.div_ceil(usize::try_from(per_row).unwrap_or(1));
        let rows = i32::try_from(3 + message_rows).unwrap_or(i32::MAX);
        let line = i32::from(font.ascent) + i32::from(font.descent);
        // A blank row of pixels between the rows when there is room.
        let pitch = if rows * (line + 1) - 1 <= HEIGHT { line + 1 } else { line };
        let fits = head_width(font) <= WIDTH && rows * pitch - (pitch - line) <= HEIGHT;
        let layout = CrashLayout { font, pitch, first: i32::from(font.ascent), fits };
        if fits {
            return layout;
        }
        last = Some(layout);
    }
    // `fonts` gives the theme's small font at least.
    last.unwrap_or(CrashLayout { font: theme.small, pitch: 8, first: 7, fits: false })
}

/// Draws the crash page of `record` in `theme`. Returns the layout used.
pub fn draw_crash_page<D: Canvas>(target: &mut D, theme: &Theme, record: &Record) -> Result<CrashLayout, D::Error> {
    target.clear(BinaryColor::Off)?;
    let l = crash_layout(theme);
    let font = l.font;
    let baseline = |row: usize| l.first + l.pitch * i32::try_from(row).unwrap_or(i32::MAX / 2);
    let kind = match record.kind {
        k if k == Kind::Panic as u8 => "panic",
        k if k == Kind::HardFault as u8 => "hard fault",
        _ => "?",
    };
    let mut line = StrBuf::<32>::new();
    let _ = write!(line, "Crash {}: {kind}", record.count);
    font.draw(target, line.as_str(), Point::new(0, baseline(0)), BinaryColor::On)?;
    let mut line = StrBuf::<32>::new();
    let _ = write!(line, "Uptime {}.{:03} s", record.uptime_ms / 1000, record.uptime_ms % 1000);
    font.draw(target, line.as_str(), Point::new(0, baseline(1)), BinaryColor::On)?;
    let head = head_rows(record);
    if head == 3 {
        let mut line = StrBuf::<32>::new();
        let _ = write!(line, "PC {:08X} LR {:08X}", record.pc, record.lr);
        font.draw(target, line.as_str(), Point::new(0, baseline(2)), BinaryColor::On)?;
    }
    let mut result = Ok(());
    wrap(font, record.message(), |row, x, c| {
        if result.is_ok() {
            let mut s = [0u8; 4];
            result = font
                .draw(target, c.encode_utf8(&mut s), Point::new(x, baseline(head + row)), BinaryColor::On)
                .map(|_| ());
        }
    });
    result.map(|_| l)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buffer::FrameBuffer;
    use crate::menu::tests::each_theme;
    use crate::system::narrow_font;
    use crate::themes::THEMES;
    use std::string::String;
    use std::vec::Vec;

    /// A record of `kind` with `message`.
    fn record(kind: Kind, count: u8, message: &str) -> Record {
        let mut r = Record::new(kind, count, 0x1000_ABCD, 0xFFFF_FFF9, 4_294_967_295);
        r.write_str(message).unwrap();
        r
    }

    /// Messages of [`MESSAGE_LEN`] bytes: the widest glyph only, a real
    /// stall message cut at the end, and every printable byte.
    fn longest_messages(font: &Font) -> Vec<String> {
        let w = (FIRST..=LAST).max_by_key(|&c| advance(font, c)).unwrap();
        let stall = "src/watch.rs:139: stall: core 1 at oled 7/3 hb 123456 usb 0x0000_0000 ep0 5/2 suspend 1 wake 0/0/0 cfg 3 abc";
        let every: String = (FIRST..=LAST).cycle().take(MESSAGE_LEN).collect();
        [core::iter::repeat_n(w, MESSAGE_LEN).collect(), stall[..MESSAGE_LEN].into(), every].into()
    }

    /// Every byte of a message of the largest length is on the page, in
    /// order and in the screen, in every theme; with a hard fault's head
    /// too; and the rows do not pass the bottom.
    #[test]
    fn every_byte_shows_in_every_theme() {
        for theme in each_theme() {
            let l = crash_layout(&theme);
            assert!(l.fits, "{}", theme.id);
            for message in longest_messages(l.font) {
                assert_eq!(message.len(), MESSAGE_LEN);
                for kind in [Kind::Panic, Kind::HardFault] {
                    let r = record(kind, 255, &message);
                    assert_eq!(r.message().len(), MESSAGE_LEN, "the record keeps every byte");
                    let mut placed = String::new();
                    let rows = wrap(l.font, r.message(), |row, x, c| {
                        assert!(x >= 0 && x + advance(l.font, c) <= WIDTH, "{}: {c:?} at {x}", theme.id);
                        let baseline = l.first + l.pitch * (head_rows(&r) + row) as i32;
                        assert!(baseline + i32::from(l.font.descent) <= HEIGHT, "{}: row {row}", theme.id);
                        placed.push(c);
                    });
                    assert_eq!(placed, message, "{}", theme.id);
                    assert!(rows >= 1);
                    let mut fb = FrameBuffer::new();
                    draw_crash_page(&mut fb, &theme, &r).unwrap();
                }
            }
        }
    }

    /// The head's widest values fit a row in the page's font.
    #[test]
    fn the_head_fits_in_every_theme() {
        for theme in each_theme() {
            let font = crash_layout(&theme).font;
            for s in LARGEST_HEAD {
                assert!(font.width(s) <= WIDTH, "{}: {s}", theme.id);
            }
        }
    }

    /// The font does not change with the record: it comes from the theme
    /// only. The 8 px fonts that do not fit use Tiny8.
    #[test]
    fn the_font_comes_from_the_theme_only() {
        let narrow = narrow_font().unwrap();
        for t in THEMES {
            let font = crash_layout(t).font;
            assert!(core::ptr::eq(font, t.small) || core::ptr::eq(font, narrow), "{}", t.id);
        }
    }

    /// A byte that is not printable ASCII shows as `?`; the wrap keeps
    /// every character, and an empty message has no rows.
    #[test]
    fn other_bytes_show_as_a_question_mark() {
        let font = THEMES[0].small;
        let mut out = String::new();
        wrap(font, "aé\n".as_bytes(), |_, _, c| out.push(c));
        assert_eq!(out, "a???");
        assert_eq!(wrap(font, b"", |_, _, _| ()), 0);
    }
}

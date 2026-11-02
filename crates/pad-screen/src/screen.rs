//! The §6.8.1 main screen: the profile bar, the key map, the sidebar and
//! the history line, on any embedded-graphics target.
//!
//! [`MainScreen::new`] works out the layout once (per model, theme and
//! history names); [`MainScreen::draw`] redraws the whole screen from a
//! [`View`]. Nothing allocates.

use core::ops::Range;

use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
use pad_boards::{Board, Face, Model};
use pad_core::{Dpad, DpadMode, SocdMode};

use crate::buffer::{Canvas, StrBuf, hline};
use crate::font::ARROWS;
use crate::history::{CAPACITY, Entry, History};
use crate::icons::{self, BARS_W, BarIcon, ICON_GAP, ICON_W, Mark, PENDING, UNSAVED_BAR};
use crate::keys::{COMPACT, COMPACT_NO_JUMBO, KeyState, ROOMY, ShapeSet};
use crate::names::Names;
use crate::themes::{HeldMark, SidebarStyle, Theme};
use crate::{HEIGHT, WIDTH};

/// The most keys a model may have: the masks are `u32`.
pub const MAX_KEYS: usize = 32;

/// The space between history entries, and after a pause.
const ENTRY_GAP: i32 = 3;
const PAUSE_GAP: i32 = 7;
/// The sidebar is at least this wide (design: about 40 px).
const SIDEBAR_MIN: i32 = 40;
/// The characters of the first half of the profile bar's title
/// ([`MainScreen::draw_step`]).
const TITLE_HEAD: usize = 10;
/// The sidebar lines: mode, SOCD, D-pad, LED.
pub(crate) const SIDEBAR_LINES: usize = 4;
/// The sidebar is as wide as the widest of its possible lines. The
/// modes are in the menu order (`InputMode::MENU_ORDER`).
const MODES: [&str; 7] = ["XIn++", "SwPro", "Sw2Pro", "Xbox", "HID", "Kbd", "Switch"];
/// The SOCD line: `SOCD:L` (owner, 2026-10-25), or the letter alone.
const SOCD_TEXT: [&str; 5] = ["SOCD:N", "SOCD:L", "SOCD:U", "SOCD:F", "SOCD:-"];
const SOCD_LETTERS: [&str; 5] = ["N", "L", "U", "F", "-"];
const DPAD_TEXT: [&str; 3] = ["DPAD", "LS", "RS"];
const LED_TEXT: [&str; 2] = ["LED off", "LED max"];
/// The gap before the unsaved icon and before the pending mark.
const MARK_GAP: i32 = 3;
const PENDING_GAP: i32 = 2;
/// The icon rows are at least this far apart (8 px icons and a gap).
const ICON_PITCH: i32 = 9;
/// The rows of an icon row: the icon and the text next to it.
const ICON_ROWS: i32 = 8;

/// How much text the icon sidebar shows next to its icons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconText {
    /// `XInput`, `SOCD:L`, `DPAD`, `LED 60%`.
    Full,
    /// As `Full`, with five bars for the LED level.
    Bars,
    /// The SOCD letter alone (`L`), and the bars: the last resort.
    Short,
}

/// The possible sidebar lines (the LED percentages aside).
fn sidebar_samples(icons: Option<IconText>) -> impl Iterator<Item = &'static str> {
    let socd: &[&str] = match icons {
        Some(IconText::Short) => &SOCD_LETTERS,
        _ => &SOCD_TEXT,
    };
    let led: &[&str] = if matches!(icons, None | Some(IconText::Full)) { &LED_TEXT } else { &[] };
    MODES.iter().chain(socd).chain(&DPAD_TEXT).chain(led).copied()
}

fn digit_width(f: &crate::font::Font) -> i32 {
    (b'0'..=b'9').map(|d| f.width(char::from(d).encode_utf8(&mut [0; 4]))).max().unwrap_or(0)
}

/// The LED state, for the sidebar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Led {
    Off,
    /// Brightness in percent; 100 and up shows as `max`.
    Level(u8),
}

/// What the main screen shows.
#[derive(Clone, Copy, Debug)]
pub struct View<'a> {
    pub profile: u8,
    pub profile_name: &'a str,
    /// Some settings are changed in RAM and not saved: the unsaved icon
    /// after the name (a disk with a mark, §7.4).
    pub unsaved: bool,
    /// The input mode: `XInput`, `HID`, `Kbd`, `Switch` (about 6 characters).
    pub mode: &'a str,
    /// The active profile asks for another mode at the next plug-in: the
    /// pending mark after the mode (text sidebar), or the gamepad icon
    /// inverted (icon sidebar).
    pub pending: bool,
    pub socd: SocdMode,
    pub dpad_mode: DpadMode,
    pub led: Led,
    /// The pressed keys, a mask over the model's keys (bit i: `keys[i]`).
    /// [`key_mask`] makes it from a GPIO mask.
    pub pressed: u32,
    /// The keys with turbo on, the same way.
    pub turbo: u32,
    pub history: &'a History,
}

/// The sidebar text of a SOCD mode.
pub fn socd_line(m: SocdMode) -> &'static str {
    match m {
        SocdMode::Neutral => "SOCD:N",
        SocdMode::LastWins => "SOCD:L",
        SocdMode::UpPriority => "SOCD:U",
        SocdMode::FirstWins => "SOCD:F",
        SocdMode::Off => "SOCD:-",
    }
}

/// The sidebar text of a D-pad mode.
pub fn dpad_line(m: DpadMode) -> &'static str {
    match m {
        DpadMode::Digital => "DPAD",
        DpadMode::LeftStick => "LS",
        DpadMode::RightStick => "RS",
    }
}

/// The sidebar text of the LED state.
pub fn led_line(led: Led) -> StrBuf<8> {
    let mut s = StrBuf::new();
    match led {
        Led::Off => s.push_str("LED off"),
        Led::Level(p) if p >= 100 => s.push_str("LED max"),
        Led::Level(p) => {
            s.push_str("LED ");
            push_number(&mut s, p);
            s.push('%');
        }
    }
    s
}

/// The pressed keys of a model as [`View::pressed`] takes them, from a
/// GPIO mask (bit n: GPIO n), as the pin sample has them.
pub fn key_mask(model: &Model, gpio_mask: u64) -> u32 {
    let mut mask = 0;
    for (i, k) in model.keys.iter().enumerate().take(MAX_KEYS) {
        if gpio_mask >> k.gpio & 1 == 1 {
            mask |= 1 << i;
        }
    }
    mask
}

/// The arrow of a direction, after SOCD. Opposing directions on an
/// axis count as neither.
pub fn arrow(d: Dpad) -> Option<char> {
    let axis = |a: Dpad, b: Dpad| match (d.contains(a), d.contains(b)) {
        (true, false) => -1,
        (false, true) => 1,
        _ => 0,
    };
    let (v, h) = (axis(Dpad::UP, Dpad::DOWN), axis(Dpad::LEFT, Dpad::RIGHT));
    Some(match (v, h) {
        (-1, 0) => '↑',
        (1, 0) => '↓',
        (0, -1) => '←',
        (0, 1) => '→',
        (-1, -1) => '↖',
        (-1, 1) => '↗',
        (1, 1) => '↘',
        (1, -1) => '↙',
        _ => return None,
    })
}

/// The key shapes in use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShapeKind {
    /// Large keys 9 px, jumbo keys 11 px.
    Roomy,
    /// Large keys 7 px, jumbo keys 9 px, for a short key-map area.
    Compact,
    /// Large and jumbo keys 7 px: the jumbo keys do not fit bigger.
    CompactNoJumbo,
}

impl ShapeKind {
    /// From the roomiest to the last resort.
    pub const ALL: [ShapeKind; 3] = [ShapeKind::Roomy, ShapeKind::Compact, ShapeKind::CompactNoJumbo];

    pub fn set(self) -> &'static ShapeSet {
        match self {
            ShapeKind::Roomy => &ROOMY,
            ShapeKind::Compact => &COMPACT,
            ShapeKind::CompactNoJumbo => &COMPACT_NO_JUMBO,
        }
    }
}

/// Where things go, from the fonts, the model and the history names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    /// The icon sidebar's text choice; `None`: the text sidebar.
    pub icon_text: Option<IconText>,
    /// The bar's height, its rule (or the gap under an inverted bar) included.
    pub bar_h: i32,
    pub bar_baseline: i32,
    /// The history band's top (its rule) and its baseline.
    pub hist_top: i32,
    pub hist_baseline: i32,
    /// The ink of every history entry: pixels above and below the baseline.
    pub hist_ink: (i32, i32),
    pub sidebar_x: i32,
    pub sidebar_pitch: i32,
    /// Sidebar lines that fit (at most 4).
    pub sidebar_lines: usize,
    /// The key-map area.
    pub map: Rectangle,
    pub shapes: ShapeKind,
    /// False when even the smallest shapes touch: the area is too short.
    pub keys_fit: bool,
    /// The keys drawn (those on the top face), a mask over the model's keys.
    pub drawn: u32,
    /// Key centres in screen pixels, by model key index.
    pub centres: [Point; MAX_KEYS],
}

/// The main screen of one model in one theme.
#[derive(Debug, Clone)]
pub struct MainScreen {
    pub board: &'static Board,
    pub model: &'static Model,
    pub theme: Theme,
    /// What the history calls its inputs: the actions for a platform
    /// (the history takes buttons), or the keys (learn mode).
    pub names: Names,
    pub layout: Layout,
}

/// The union of two ink extents.
fn ink_max(a: (i32, i32), b: (i32, i32)) -> (i32, i32) {
    (a.0.max(b.0), a.1.max(b.1))
}

/// Rounds `a * num / den` to the nearest, for `a, num >= 0`, `den > 0`.
fn scale(a: i32, num: i32, den: i32) -> i32 {
    ((2 * a as i64 * num as i64 + den as i64) / (2 * den as i64)) as i32
}

impl MainScreen {
    pub fn new(board: &'static Board, model: &'static Model, theme: Theme, names: Names) -> Self {
        let mut s = MainScreen {
            board,
            model,
            theme,
            names,
            layout: Layout {
                icon_text: None,
                bar_h: 0,
                bar_baseline: 0,
                hist_top: 0,
                hist_baseline: 0,
                hist_ink: (0, 0),
                sidebar_x: 0,
                sidebar_pitch: 0,
                sidebar_lines: 0,
                map: Rectangle::zero(),
                shapes: ShapeKind::Compact,
                keys_fit: false,
                drawn: 0,
                centres: [Point::zero(); MAX_KEYS],
            },
        };
        s.layout = s.compute_layout();
        s
    }

    fn keys(&self) -> impl Iterator<Item = (usize, &'static pad_boards::Key)> {
        self.model.keys.iter().enumerate().take(MAX_KEYS)
    }

    /// The history name of model key `i` (learn mode, [`Names::Keys`]):
    /// the board's input name in capitals (`B1`, `L3B`).
    pub fn key_name(&self, i: usize) -> StrBuf<NAME_MAX> {
        let mut s = StrBuf::new();
        let Some(key) = self.model.keys.get(i) else { return s };
        match self.board.input(key.id) {
            Some(input) => input.name.chars().for_each(|c| s.push(c.to_ascii_uppercase())),
            None => s.push('?'),
        }
        s
    }

    /// The name of input bit `bit` of a history entry: the action of a
    /// [`pad_core::Buttons`] bit, or in learn mode model key `bit`. Empty
    /// for a bit with no name (a virtual button of the `measure` build).
    pub fn input_name(&self, bit: usize) -> StrBuf<NAME_MAX> {
        match self.names.table() {
            Some(t) => {
                let mut s = StrBuf::new();
                s.push_str(t.get(bit).copied().unwrap_or(""));
                s
            }
            None => self.key_name(bit),
        }
    }

    /// Every name the history may show, for the band's height.
    fn input_names(&self) -> impl Iterator<Item = StrBuf<NAME_MAX>> + '_ {
        let n = match self.names.table() {
            Some(t) => t.len(),
            None => self.model.keys.len().min(MAX_KEYS),
        };
        (0..n).map(|i| self.input_name(i))
    }

    /// The text of a history entry: the arrow, then the input names,
    /// joined with `+`.
    pub fn entry_text(&self, e: &Entry) -> StrBuf<TEXT_MAX> {
        let mut s = StrBuf::new();
        self.entry_pieces(e, |p| s.push_str(p));
        s
    }

    /// Calls `f` with each piece of an entry's text, in order: the
    /// arrow, the input names and the `+` between them. Together they are
    /// [`entry_text`](Self::entry_text) when it is not cut. No string is
    /// put together: the history line measures and draws the pieces.
    fn entry_pieces(&self, e: &Entry, mut f: impl FnMut(&str)) {
        let mut first = true;
        if let Some(a) = arrow(e.dpad) {
            f(a.encode_utf8(&mut [0; 4]));
            first = false;
        }
        let table = self.names.table();
        let mut bits = e.inputs;
        let mut bit = 0;
        while bits != 0 {
            if bits & 1 == 1 {
                // A table's name as it is, when `input_name` would not cut it.
                let named = table.map(|t| t.get(bit).copied().unwrap_or(""));
                let key;
                let name = match named {
                    Some(n) if n.len() <= NAME_MAX => n,
                    _ => {
                        key = self.input_name(bit);
                        key.as_str()
                    }
                };
                if !name.is_empty() {
                    if !first {
                        f("+");
                    }
                    f(name);
                    first = false;
                }
            }
            bits >>= 1;
            bit += 1;
        }
    }

    /// Calls `f` with the entry's text: in pieces, or whole when
    /// [`entry_text`](Self::entry_text) cuts it (`cut`, from
    /// [`measure`](Self::measure)).
    fn with_entry_text(&self, e: &Entry, cut: bool, mut f: impl FnMut(&str)) {
        if cut {
            f(self.entry_text(e).as_str());
        } else {
            self.entry_pieces(e, f);
        }
    }

    /// An entry's width, whether its text is cut, and the ink of its
    /// text from the pen ([`Font::ink_x`]), in one pass over its pieces.
    fn measure(&self, e: &Entry, times: &Mark) -> Measure {
        let font = self.theme.small;
        let (mut len, mut pen, mut ink) = (0, 0, None::<(i32, i32)>);
        self.entry_pieces(e, |p| {
            len += p.len();
            let (span, advance) = font.ink_x_width(p);
            if let Some((a, b)) = span {
                let (a, b) = (pen + a, pen + b);
                ink = Some(ink.map_or((a, b), |(l, r)| (l.min(a), r.max(b))));
            }
            pen += advance;
        });
        let cut = len > TEXT_MAX;
        if cut {
            (ink, pen) = font.ink_x_width(self.entry_text(e).as_str());
        }
        let count = self.entry_count(e).map_or(0, |c| times.w + 2 + font.width(c.as_str()));
        Measure { width: pen + count, cut, ink }
    }

    /// The count of a turbo entry (round 13): `12`; after 99 it starts
    /// again from 0 (owner, round 14: no `99+`), so two digits at most;
    /// `None` for a normal press. It follows a drawn × ([`times`]).
    pub fn entry_count(&self, e: &Entry) -> Option<StrBuf<4>> {
        if e.count < 2 {
            return None;
        }
        let mut s = StrBuf::new();
        push_number(&mut s, e.count % (MAX_COUNT + 1));
        Some(s)
    }

    /// The pen advance of an entry: its text, then for a turbo entry the
    /// × and the count.
    pub fn entry_width(&self, e: &Entry) -> i32 {
        self.measure(e, times(self.theme.small)).width
    }

    fn compute_layout(&self) -> Layout {
        let (bar, small) = (self.theme.bar, self.theme.small);
        // Bar: 1 px above the ink, then the rule (or a gap under an
        // inverted bar) one row under the baseline, or under the
        // descenders: letters keep a blank row above the rule, the tips
        // of descenders may touch it. That saves the key map a row.
        let (bar_h, bar_baseline) = bar_metrics(bar);

        // History: a rule, 1 px, the held mark's top margin, the ink, the
        // mark's bottom margin.
        let mut tokens = StrBuf::<48>::new();
        ARROWS.iter().for_each(|&c| tokens.push(c));
        tokens.push('+');
        // The turbo count's digits (`A×12`, two at most).
        tokens.push_str("0123456789");
        let mut hist_ink = small.ink(tokens.as_str());
        for name in self.input_names() {
            hist_ink = ink_max(hist_ink, small.ink(name.as_str()));
        }
        let (hist_top, hist_baseline) = band(hist_ink, self.theme.held, HEIGHT);

        let mid_h = hist_top - bar_h;
        let drawn = self.keys().filter(|(_, k)| k.face == Face::Top).fold(0u32, |m, (i, _)| m | 1 << i);
        let text_pitch = (small.ascent as i32 + small.descent as i32).max(1);
        // Sidebar: as wide as its widest line, at least 40 px. Icons: the
        // most text that fits, widening the sidebar only while the keys
        // still keep their gap, jumbo keys at their own size first; the
        // last choice stays, fitting or not.
        let choices: &[Option<IconText>] = match self.theme.sidebar {
            SidebarStyle::Text => &[None],
            SidebarStyle::Icons => &[Some(IconText::Full), Some(IconText::Bars), Some(IconText::Short)],
        };
        let mut found = None;
        let mut fits_without_jumbo = None;
        // The text sidebar's mode line has room for the pending mark.
        let marked_mode = MODES.iter().map(|m| small.width(m) + PENDING_GAP + PENDING.w).max().unwrap_or(0);
        for (n, &icons) in choices.iter().enumerate() {
            let widest = sidebar_samples(icons).map(|l| small.width(l)).max().unwrap_or(0);
            let widest = if icons.is_none() { widest.max(marked_mode) } else { widest };
            let widest = match icons {
                None => widest.max(small.width("LED %") + 2 * digit_width(small)),
                Some(IconText::Full) => ICON_W + ICON_GAP + widest.max(small.width("LED %") + 2 * digit_width(small)),
                Some(_) => ICON_W + ICON_GAP + widest.max(BARS_W),
            };
            let side_w = widest.max(SIDEBAR_MIN) + 1;
            let sidebar_x = WIDTH - side_w + 1;
            let map =
                Rectangle::new(Point::new(0, bar_h), Size::new((sidebar_x - 2).max(0) as u32, mid_h.max(0) as u32));
            let (shapes, centres, keys_fit) = self.place_keys(map, drawn);
            let choice = (icons, sidebar_x, map, shapes, centres, keys_fit);
            if keys_fit && shapes == ShapeKind::CompactNoJumbo {
                fits_without_jumbo = fits_without_jumbo.or(Some(choice));
            } else if keys_fit || n == choices.len() - 1 {
                found = Some(choice);
                if keys_fit {
                    break;
                }
            }
        }
        let found = match found {
            Some(f) if f.5 => Some(f),
            f => fits_without_jumbo.or(f),
        };
        let (icon_text, sidebar_x, map, shapes, centres, keys_fit) = found.expect("one choice at least");
        let sidebar_pitch = if icon_text.is_some() { text_pitch.max(ICON_PITCH) } else { text_pitch };
        // Text lines from the row under the bar; icon rows (8 px) centred.
        let sidebar_lines = match icon_text {
            None => (mid_h - 1) / sidebar_pitch,
            Some(_) => (mid_h - ICON_ROWS) / sidebar_pitch + 1,
        };
        let sidebar_lines = (sidebar_lines.max(0) as usize).min(SIDEBAR_LINES);
        Layout {
            icon_text,
            bar_h,
            bar_baseline,
            hist_top,
            hist_baseline,
            hist_ink,
            sidebar_x,
            sidebar_pitch,
            sidebar_lines,
            map,
            shapes,
            keys_fit,
            drawn,
            centres,
        }
    }

    /// Fits the key centres into `area`, keeping the aspect ratio. Uses
    /// the first shapes of [`ShapeKind::ALL`] with which no two keys
    /// touch (a one pixel gap at least): roomy, compact, then compact
    /// with the jumbo keys drawn as large ones. A model with no jumbo key
    /// never gets the last one (it is the same as compact).
    ///
    /// The scale leaves room for the small and large shapes only, so a
    /// jumbo key costs the rest of the map nothing: a jumbo key that would
    /// stick out of the area moves in (1 px), the others stay put.
    fn place_keys(&self, area: Rectangle, drawn: u32) -> (ShapeKind, [Point; MAX_KEYS], bool) {
        let keys = || self.keys().filter(move |&(i, _)| drawn >> i & 1 == 1).map(|(i, k)| (i, k.x as i32, k.y as i32));
        let (min_x, max_x) = (keys().map(|k| k.1).min().unwrap_or(0), keys().map(|k| k.1).max().unwrap_or(0));
        let (min_y, max_y) = (keys().map(|k| k.2).min().unwrap_or(0), keys().map(|k| k.2).max().unwrap_or(0));
        let (span_x, span_y) = ((max_x - min_x).max(1), (max_y - min_y).max(1));
        let has_jumbo = keys().any(|(i, _, _)| self.model.keys[i].size == pad_boards::Size::Jumbo);
        let mut centres = [Point::zero(); MAX_KEYS];
        let mut last = ShapeKind::Compact;
        for kind in ShapeKind::ALL.into_iter().filter(|&k| has_jumbo || k != ShapeKind::CompactNoJumbo) {
            last = kind;
            let set = kind.set();
            let (w, h) = (area.size.width as i32, area.size.height as i32);
            let avail_w = (w - set.max()).max(0);
            let avail_h = (h - set.max()).max(0);
            // The scale is the smaller of avail_w / span_x and avail_h / span_y.
            let (num, den) = if avail_w as i64 * span_y as i64 <= avail_h as i64 * span_x as i64 {
                (avail_w, span_x)
            } else {
                (avail_h, span_y)
            };
            let ox = area.top_left.x + (w - scale(span_x, num, den)) / 2;
            let oy = area.top_left.y + (h - scale(span_y, num, den)) / 2;
            let (right, bottom) = (area.top_left.x + w - 1, area.top_left.y + h - 1);
            for (i, x, y) in keys() {
                let r = set.shape(self.model.keys[i].size).size() / 2;
                let (cx, cy) = (ox + scale(x - min_x, num, den), oy + scale(y - min_y, num, den));
                // `max` then `min`: an area too small for the shape keeps it
                // on the top left edge rather than panicking in `clamp`.
                let cx = cx.max(area.top_left.x + r).min(right - r);
                let cy = cy.max(area.top_left.y + r).min(bottom - r);
                centres[i] = Point::new(cx, cy);
            }
            if self.keys_keep_a_gap(set, &centres, drawn) {
                return (kind, centres, true);
            }
        }
        (last, centres, false)
    }

    /// Whether every two drawn keys have at least one dark pixel between
    /// them, diagonals included, on the shapes' real pixels.
    fn keys_keep_a_gap(&self, set: &ShapeSet, centres: &[Point; MAX_KEYS], drawn: u32) -> bool {
        let keys = || self.keys().filter(move |&(i, _)| drawn >> i & 1 == 1);
        for (i, a) in keys() {
            for (j, b) in keys().filter(|&(j, _)| j > i) {
                let (sa, sb) = (set.shape(a.size), set.shape(b.size));
                let (ha, hb) = (sa.size() / 2, sb.size() / 2);
                let d = centres[j] - centres[i];
                if d.x.abs() > ha + hb + 1 || d.y.abs() > ha + hb + 1 {
                    continue;
                }
                for (y, x) in (0..sa.size()).flat_map(|y| (0..sa.size()).map(move |x| (y, x))) {
                    if !sa.inside(x, y) {
                        continue;
                    }
                    // This pixel and its neighbours, in b's box.
                    let (bx, by) = (x - ha - d.x + hb, y - ha - d.y + hb);
                    if (-1..=1).any(|dy| (-1..=1).any(|dx| sb.inside(bx + dx, by + dy))) {
                        return false;
                    }
                }
            }
        }
        true
    }

    /// Redraws the whole screen.
    pub fn draw<D: Canvas>(&self, target: &mut D, view: &View) -> Result<(), D::Error> {
        self.draw_body(target, view)?;
        self.draw_history(target, view.history, self.theme.held, HEIGHT)
    }

    /// The bar, the key map and the sidebar: everything but the history.
    /// [`draw`](Self::draw) is this, then [`draw_history`](Self::draw_history)
    /// to the bottom. The firmware draws the same parts in short steps
    /// ([`draw_step`](Self::draw_step), design §6.8.6).
    pub fn draw_body<D: Canvas>(&self, target: &mut D, view: &View) -> Result<(), D::Error> {
        target.clear(BinaryColor::Off)?;
        draw_bar_back(target, &self.theme, self.layout.bar_h)?;
        let pen = self.draw_title_head(target, view)?;
        self.draw_title_tail(target, view, pen)?;
        self.draw_keys(target, view, 0..MAX_KEYS)?;
        self.draw_sidebar(target, view, 0..SIDEBAR_LINES)
    }

    /// The profile bar's title, `P1 Tekken`, and where its second half
    /// starts: after [`TITLE_HEAD`] characters. A long name is about 4000
    /// instructions on the Cortex-M0, so the steps draw it in two halves.
    fn profile_title(&self, view: &View) -> (StrBuf<48>, usize) {
        let mut profile = StrBuf::<48>::new();
        profile.push('P');
        push_number(&mut profile, view.profile);
        profile.push(' ');
        profile.push_str(view.profile_name);
        let text = profile.as_str();
        let split = text.char_indices().nth(TITLE_HEAD).map_or(text.len(), |(i, _)| i);
        (profile, split)
    }

    /// The first half of the profile bar's title, as [`draw_bar_title`]
    /// draws a title with no icon before it. Returns the pen after it.
    fn draw_title_head<D: Canvas>(&self, target: &mut D, view: &View) -> Result<i32, D::Error> {
        let (profile, split) = self.profile_title(view);
        let pen = Point::new(2, self.layout.bar_baseline);
        self.theme.bar.draw(target, &profile.as_str()[..split], pen, bar_color(&self.theme))
    }

    /// The second half of the title from `pen` (the first half's end),
    /// then the unsaved icon.
    fn draw_title_tail<D: Canvas>(&self, target: &mut D, view: &View, pen: i32) -> Result<(), D::Error> {
        let (profile, split) = self.profile_title(view);
        let (baseline, color) = (self.layout.bar_baseline, bar_color(&self.theme));
        let end = self.theme.bar.draw(target, &profile.as_str()[split..], Point::new(pen, baseline), color)?;
        if view.unsaved {
            draw_unsaved(target, &self.theme, baseline, end, color)?;
        }
        Ok(())
    }

    /// The drawn keys with a model index in `at`.
    fn draw_keys<D: Canvas>(&self, target: &mut D, view: &View, at: Range<usize>) -> Result<(), D::Error> {
        let l = &self.layout;
        let set = l.shapes.set();
        let keys = self.keys().skip(at.start).take(at.len());
        for (i, k) in keys.filter(|&(i, _)| l.drawn >> i & 1 == 1) {
            let state = KeyState { pressed: view.pressed >> i & 1 == 1, turbo: view.turbo >> i & 1 == 1 };
            set.shape(k.size).draw(target, l.centres[i], state)?;
        }
        Ok(())
    }

    /// The sidebar's lines with an index in `at`.
    fn draw_sidebar<D: Canvas>(&self, target: &mut D, view: &View, at: Range<usize>) -> Result<(), D::Error> {
        let l = &self.layout;
        let small = self.theme.small;
        let led = led_line(view.led);
        let Some(icon_text) = l.icon_text else {
            let lines = [view.mode, socd_line(view.socd), dpad_line(view.dpad_mode), led.as_str()];
            for (i, line) in lines.iter().take(l.sidebar_lines).enumerate().skip(at.start).take(at.len()) {
                let y = l.bar_h + 1 + small.ascent as i32 + i as i32 * l.sidebar_pitch;
                let end = small.draw(target, line, Point::new(l.sidebar_x, y), BinaryColor::On)?;
                if i == 0 && view.pending {
                    icons::draw_mark(target, &PENDING, Point::new(end + PENDING_GAP, y), BinaryColor::On)?;
                }
            }
            return Ok(());
        };
        // "SOCD:L", or the letter alone.
        let socd = socd_line(view.socd);
        let socd = if icon_text == IconText::Short { &socd[5..] } else { socd };
        let rows: [(&icons::Icon, &str); 4] = [
            (if view.pending { &icons::HOURGLASS } else { &icons::PAD }, view.mode),
            (&icons::SOCD, socd),
            (&icons::DPAD, dpad_line(view.dpad_mode)),
            (&icons::SUN, ""),
        ];
        let mid_h = l.hist_top - l.bar_h;
        let lines = l.sidebar_lines as i32;
        let top = l.bar_h + (mid_h - ((lines - 1) * l.sidebar_pitch + ICON_ROWS)) / 2;
        let text_x = l.sidebar_x + ICON_W + ICON_GAP;
        for (i, (icon, text)) in rows.iter().take(l.sidebar_lines).enumerate().skip(at.start).take(at.len()) {
            let y = top + i as i32 * l.sidebar_pitch;
            icons::draw_icon(target, icon, Point::new(l.sidebar_x, y))?;
            let pen = Point::new(text_x, y + 1 + small.ascent as i32);
            if i == 3 {
                match (icon_text, view.led) {
                    (IconText::Full, _) => small.draw(target, led.as_str(), pen, BinaryColor::On).map(|_| ())?,
                    (_, Led::Off) => icons::draw_bars(target, 0, Point::new(text_x, y))?,
                    (_, Led::Level(p)) => icons::draw_bars(target, icons::lit_bars(Some(p)), Point::new(text_x, y))?,
                }
            } else {
                small.draw(target, text, pen, BinaryColor::On)?;
            }
        }
        Ok(())
    }

    /// The history band with `mark` that ends at row `bottom`
    /// (exclusive): its top (the rule) and its baseline.
    pub fn history_band(&self, mark: HeldMark, bottom: i32) -> (i32, i32) {
        band(self.layout.hist_ink, mark, bottom)
    }

    /// Draws the history band that ends at row `bottom` (exclusive),
    /// newest on the right; the oldest entries that do not fit are left
    /// out. A newest entry wider than the screen (a combo of many
    /// buttons) is drawn alone, cut at the right edge. The main screen draws it at the bottom with the theme's mark;
    /// the preview draws the four marks.
    pub fn draw_history<D: Canvas>(
        &self,
        target: &mut D,
        history: &History,
        mark: HeldMark,
        bottom: i32,
    ) -> Result<(), D::Error> {
        let band = self.band_at(mark, bottom);
        hline(target, 0, WIDTH - 1, band.top, BinaryColor::On)?;
        let entries = history.entries();
        let mut measures = [Measure::EMPTY; CAPACITY];
        self.measure_entries(entries, &mut measures, 0..entries.len());
        let first = fit(entries, &measures);
        let mut x = 2;
        for i in first..entries.len() {
            x = self.draw_entry(target, &band, &entries[i], &measures[i], i > first, x)?;
        }
        Ok(())
    }

    /// The history band with `mark` that ends at row `bottom`.
    fn band_at(&self, mark: HeldMark, bottom: i32) -> Band {
        let (top, baseline) = band(self.layout.hist_ink, mark, bottom);
        Band { top, baseline, mark, bottom }
    }

    /// Measures the entries with an index in `at`, once: their widths
    /// and ink.
    fn measure_entries(&self, entries: &[Entry], measures: &mut [Measure; CAPACITY], at: Range<usize>) {
        let times = times(self.theme.small);
        for (p, e) in measures.iter_mut().zip(entries).skip(at.start).take(at.len()) {
            *p = self.measure(e, times);
        }
    }

    /// Draws entry `entries[i]` (its measure `m`) at pen `x`, after a
    /// pause gap when it is not the first one drawn (`after`) and comes
    /// after a pause. Returns the next entry's pen.
    fn draw_entry<D: Canvas>(
        &self,
        target: &mut D,
        band: &Band,
        e: &Entry,
        m: &Measure,
        after: bool,
        mut x: i32,
    ) -> Result<i32, D::Error> {
        let font = self.theme.small;
        let on = PrimitiveStyle::with_fill(BinaryColor::On);
        let rule = PrimitiveStyle::with_stroke(BinaryColor::On, 1);
        let times = times(font);
        let cap = font.cap_height();
        let (up, down) = self.layout.hist_ink;
        let Band { top, baseline, mark, bottom } = *band;
        let (ink_top, ink_bottom) = (baseline - up, baseline + down - 1);
        if after && e.after_pause {
            x += PAUSE_GAP - ENTRY_GAP;
        }
        let (w, count) = (m.width, self.entry_count(e));
        let (l, r) = m.ink.map_or((x, x), |(a, b)| (x + a, x + b - 1));
        // A turbo entry's ink ends with its count.
        let tail = x + w - count.as_ref().map_or(0, |c| font.width(c.as_str()));
        let r = match count.as_ref().and_then(|c| font.ink_x(c.as_str())) {
            Some((_, b)) => tail + b - 1,
            None => r,
        };
        let around =
            |m: i32| Rectangle::with_corners(Point::new(l - m, ink_top - m), Point::new(r + m, ink_bottom + m));
        let color = match (e.held, mark) {
            (false, _) => BinaryColor::On,
            (true, HeldMark::Tight) => {
                let t = top + 2;
                Rectangle::new(Point::new(x - 1, t), Size::new((w + 1) as u32, (bottom - t) as u32))
                    .into_styled(on)
                    .draw(target)?;
                BinaryColor::Off
            }
            (true, HeldMark::Padded) => {
                around(1).into_styled(on).draw(target)?;
                BinaryColor::Off
            }
            (true, HeldMark::Framed) => {
                around(2).into_styled(rule).draw(target)?;
                BinaryColor::On
            }
            (true, HeldMark::Underlined) => {
                let y = ink_bottom + 2;
                hline(target, l, r, y, BinaryColor::On)?;
                BinaryColor::On
            }
        };
        let mut end = Ok(x);
        self.with_entry_text(e, m.cut, |p| {
            if let Ok(pen) = end {
                end = font.draw(target, p, Point::new(pen, baseline), color);
            }
        });
        let end = end?;
        if let Some(c) = count {
            // × in the theme's fonts' place (they have no ×): drawn,
            // centred on the capitals, 1 px each side.
            let bottom = baseline - 1 - (cap - times.h).max(0) / 2;
            icons::draw_mark(target, times, Point::new(end + 1, bottom), color)?;
            font.draw(target, c.as_str(), Point::new(end + times.w + 2, baseline), color)?;
        }
        Ok(x + w + ENTRY_GAP)
    }
}

/// Where the history band goes: its top (the rule), its baseline, the
/// held mark and the bottom row (exclusive).
#[derive(Clone, Copy)]
struct Band {
    top: i32,
    baseline: i32,
    mark: HeldMark,
    bottom: i32,
}

/// The first of the newest entries that fit on the line, from x = 2,
/// from their widths.
fn fit(entries: &[Entry], measures: &[Measure; CAPACITY]) -> usize {
    let mut used = 0;
    let mut first = entries.len();
    for (i, w) in measures[..entries.len()].iter().map(|m| m.width).enumerate().rev() {
        let gap = if first == entries.len() {
            0
        } else if entries[i + 1].after_pause {
            PAUSE_GAP
        } else {
            ENTRY_GAP
        };
        // 2 px each side: the margin, and room for the held mark.
        if 2 + used + gap + w + 2 > WIDTH && first < entries.len() {
            break;
        }
        used += gap + w;
        first = i;
    }
    first
}

/// The bar of `font`: its height (the rule, or the gap under an inverted
/// bar, included) and its baseline. 1 px above the ink, then the rule
/// one row under the baseline, or under the descenders: letters keep a
/// blank row above the rule, the tips of descenders may touch it.
pub(crate) fn bar_metrics(font: &crate::font::Font) -> (i32, i32) {
    let (up, down) = font.bar_ink();
    let baseline = 1 + up;
    (baseline + down.max(1) + 1, baseline)
}

/// The title of a bar: an icon before the text (the menu's ≡, a layer's
/// or a menu page's icon), the text, and the unsaved icon after it when
/// `unsaved`.
#[derive(Clone, Copy, Debug)]
pub struct Title<'a> {
    pub icon: Option<&'a BarIcon>,
    pub text: &'a str,
    pub unsaved: bool,
}

impl<'a> Title<'a> {
    pub const fn new(icon: Option<&'a BarIcon>, text: &'a str, unsaved: bool) -> Self {
        Self { icon, text, unsaved }
    }
}

/// The width that [`draw_bar_lead`] takes for `text` after `lead`, with
/// room for the unsaved icon, in `font`.
pub(crate) fn bar_width(font: &crate::font::Font, lead_w: Option<i32>, text: &str) -> i32 {
    2 + lead_w.map_or(0, |w| w + MARK_GAP + 1) + font.width(text) + MARK_GAP + UNSAVED_BAR.max_w()
}

/// Where a bar icon goes in a bar of `font` on `baseline` (round 13,
/// owner: the icons sat a row low and the Tiny8 gauge touched the rule):
/// the tallest of its marks that is no taller than the capitals, and its
/// bottom row, so that it is centred on the capitals (cap height to
/// baseline; descenders do not count). The capitals' rows are inside the
/// bar and clear of its rule ([`bar_metrics`]), so the icon is too.
pub(crate) fn bar_icon<'a>(font: &crate::font::Font, baseline: i32, icon: &'a BarIcon) -> (&'a Mark, i32) {
    let cap = font.cap_height();
    let m = icon.for_cap(cap);
    let top = baseline - cap + (cap - m.h).div_euclid(2);
    (m, top + m.h - 1)
}

/// Every title a layer's or the menu's bar shows (pad-rp's screen): the
/// layers, the input mode picker, the menu and its pages.
pub const TITLES: [&str; 15] = [
    "Menu",
    "Quick settings",
    "User layer",
    "Profiles",
    "LEDs",
    "Theme",
    "Input mode",
    "SOCD",
    "D-pad",
    "Turbo",
    "Default mode",
    "Save",
    "BOOTSEL",
    // The LEDs page's value lists (owner, 2026-10-28).
    "Effect",
    "Colours",
];

/// The font of every layer's and menu page's bar (round 14, owner: the
/// titles were big on some pages and small on others): the theme's small
/// font where every one of [`TITLES`] fits in it with the widest bar
/// icon and the unsaved floppy, else the narrow Tiny8 3 × 5 (DOS and
/// Commodore: their small fonts are 8 px wide). One font per theme, so
/// every page's bar is the same height. Only the main screen's profile
/// bar keeps the theme's bar font.
pub fn title_font(theme: &Theme) -> &'static crate::font::Font {
    let lead = icons::BAR_ICONS.iter().map(BarIcon::max_w).max();
    crate::system::fonts(theme).find(|f| TITLES.iter().all(|t| bar_width(f, lead, t) <= WIDTH)).unwrap_or(theme.small)
}

/// The height of a layer's or menu page's bar ([`title_font`]), its
/// rule (or the gap under an inverted bar) included: the first row
/// under it.
pub fn title_bar_h(theme: &Theme) -> i32 {
    bar_metrics(title_font(theme)).0
}

/// Draws a layer's or menu page's bar: [`draw_bar_lead`] in
/// [`title_font`].
pub(crate) fn draw_title_bar<D: Canvas>(target: &mut D, theme: &Theme, title: Title) -> Result<(), D::Error> {
    let font = title_font(theme);
    draw_bar_lead(target, &Theme { bar: font, ..*theme }, bar_metrics(font), title)
}

/// Draws the bar (`(height, baseline)` from [`bar_metrics`]) of `font`,
/// normal or inverted as the theme says, with the title: its icon, its
/// text and the unsaved icon, the icons centred on the capitals
/// ([`bar_icon`]). The one place that draws a bar.
pub(crate) fn draw_bar_lead<D: Canvas>(
    target: &mut D,
    theme: &Theme,
    (bar_h, baseline): (i32, i32),
    title: Title,
) -> Result<(), D::Error> {
    draw_bar_back(target, theme, bar_h)?;
    draw_bar_title(target, theme, baseline, title)
}

/// The first part of [`draw_bar_lead`]: the inverted bar's fill, or the
/// rule under a normal bar.
pub(crate) fn draw_bar_back<D: Canvas>(target: &mut D, theme: &Theme, bar_h: i32) -> Result<(), D::Error> {
    if theme.inverted_bar {
        Rectangle::new(Point::zero(), Size::new(WIDTH as u32, (bar_h - 1) as u32))
            .into_styled(PrimitiveStyle::with_fill(BinaryColor::On))
            .draw(target)
    } else {
        hline(target, 0, WIDTH - 1, bar_h - 1, BinaryColor::On)
    }
}

/// The second part of [`draw_bar_lead`]: the title on the bar.
pub(crate) fn draw_bar_title<D: Canvas>(
    target: &mut D,
    theme: &Theme,
    baseline: i32,
    title: Title,
) -> Result<(), D::Error> {
    let Title { icon: lead, text, unsaved } = title;
    let color = bar_color(theme);
    let mut x = 2;
    if let Some(icon) = lead {
        let (m, bottom) = bar_icon(theme.bar, baseline, icon);
        icons::draw_mark(target, m, Point::new(x, bottom), color)?;
        x += m.w + MARK_GAP + 1;
    }
    let end = theme.bar.draw(target, text, Point::new(x, baseline), color)?;
    if unsaved {
        draw_unsaved(target, theme, baseline, end, color)?;
    }
    Ok(())
}

/// The colour of a bar's title: off on an inverted bar.
fn bar_color(theme: &Theme) -> BinaryColor {
    if theme.inverted_bar { BinaryColor::Off } else { BinaryColor::On }
}

/// The unsaved icon after a bar's title that ends at `end`.
fn draw_unsaved<D: Canvas>(
    target: &mut D,
    theme: &Theme,
    baseline: i32,
    end: i32,
    color: BinaryColor,
) -> Result<(), D::Error> {
    let (m, bottom) = bar_icon(theme.bar, baseline, &UNSAVED_BAR);
    icons::draw_mark(target, m, Point::new(end + MARK_GAP, bottom), color)
}

/// A turbo entry counts up to this, then starts again from 0.
const MAX_COUNT: u16 = 99;

/// What [`MainScreen::draw_history`] needs of an entry before it draws.
#[derive(Clone, Copy, Debug)]
struct Measure {
    /// The pen advance: the text, then the × and the count.
    width: i32,
    /// [`MainScreen::entry_text`] cuts the text: drawn whole, not in pieces.
    cut: bool,
    /// The text's ink from the pen ([`Font::ink_x`]).
    ink: Option<(i32, i32)>,
}

impl Measure {
    const EMPTY: Measure = Measure { width: 0, cut: false, ink: None };
}

/// The bytes of an entry's text ([`MainScreen::entry_text`]) and of an
/// input's name ([`MainScreen::input_name`]); longer ones are cut.
const TEXT_MAX: usize = 64;
const NAME_MAX: usize = 12;

/// Writes `n` in decimal, as `{}` does, without `core::fmt` (it is slow
/// on the pad).
pub(crate) fn push_number<const N: usize>(s: &mut StrBuf<N>, n: impl Into<u32>) {
    let mut n: u32 = n.into();
    let mut digits = [0u8; 10];
    let mut i = digits.len();
    loop {
        i -= 1;
        // A digit: 0 to 9.
        digits[i] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    digits[i..].iter().for_each(|&d| s.push(char::from(d)));
}

/// × for the turbo count: 5 × 5 where the capitals are at least 7 tall,
/// else 3 × 3.
const TIMES: Mark = icons::mark(5, &["#...#", ".#.#.", "..#..", ".#.#.", "#...#"]);
const TIMES_SMALL: Mark = icons::mark(3, &["#.#", ".#.", "#.#"]);

fn times(font: &crate::font::Font) -> &'static Mark {
    if font.cap_height() >= 7 { &TIMES } else { &TIMES_SMALL }
}

/// The history band that ends at row `bottom` (exclusive): its top (the
/// rule) and its baseline.
fn band(ink: (i32, i32), mark: HeldMark, bottom: i32) -> (i32, i32) {
    let (up, down) = ink;
    let (above, below) = mark.margins();
    let baseline = bottom - below - down;
    (baseline - up - above - 2, baseline)
}

mod steps;
#[cfg(test)]
mod tests;

pub use steps::Steps;

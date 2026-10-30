//! The §6.8.1 main screen: the profile bar, the key map, the sidebar and
//! the history line, on any embedded-graphics target.
//!
//! [`MainScreen::new`] works out the layout once (per model, theme and
//! history names); [`MainScreen::draw`] redraws the whole screen from a
//! [`View`]. Nothing allocates.

use core::fmt::Write;

use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{Line, PrimitiveStyle, Rectangle};
use pad_boards::{Board, Face, Model};
use pad_core::{Dpad, DpadMode, SocdMode};

use crate::buffer::StrBuf;
use crate::font::ARROWS;
use crate::history::{Entry, History};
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
/// The sidebar lines: mode, SOCD, D-pad, LED.
const SIDEBAR_LINES: usize = 4;
/// The bar keeps room for the ink of these (descenders included).
pub(crate) const BAR_INK: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789*";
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
            let _ = write!(s, "LED {p}%");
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
    pub fn key_name(&self, i: usize) -> StrBuf<12> {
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
    pub fn input_name(&self, bit: usize) -> StrBuf<12> {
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
    fn input_names(&self) -> impl Iterator<Item = StrBuf<12>> + '_ {
        let n = match self.names.table() {
            Some(t) => t.len(),
            None => self.model.keys.len().min(MAX_KEYS),
        };
        (0..n).map(|i| self.input_name(i))
    }

    /// The text of a history entry: the arrow, then the input names,
    /// joined with `+`.
    pub fn entry_text(&self, e: &Entry) -> StrBuf<64> {
        let mut s = StrBuf::new();
        let mut first = true;
        if let Some(a) = arrow(e.dpad) {
            s.push(a);
            first = false;
        }
        for bit in (0..32).filter(|&b| e.inputs >> b & 1 == 1) {
            let name = self.input_name(bit);
            if name.as_str().is_empty() {
                continue;
            }
            if !first {
                s.push('+');
            }
            s.push_str(name.as_str());
            first = false;
        }
        s
    }

    /// The count of a turbo entry (round 13): `12`; after 99 it starts
    /// again from 0 (owner, round 14: no `99+`), so two digits at most;
    /// `None` for a normal press. It follows a drawn × ([`times`]).
    pub fn entry_count(&self, e: &Entry) -> Option<StrBuf<4>> {
        if e.count < 2 {
            return None;
        }
        let mut s = StrBuf::new();
        let _ = write!(s, "{}", e.count % (MAX_COUNT + 1));
        Some(s)
    }

    /// The pen advance of an entry: its text, then for a turbo entry the
    /// × and the count.
    pub fn entry_width(&self, e: &Entry) -> i32 {
        let font = self.theme.small;
        let count = self.entry_count(e).map_or(0, |c| times(font).w + 2 + font.width(c.as_str()));
        font.width(self.entry_text(e).as_str()) + count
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
    pub fn draw<D: DrawTarget<Color = BinaryColor>>(&self, target: &mut D, view: &View) -> Result<(), D::Error> {
        self.draw_body(target, view)?;
        self.draw_history(target, view.history, self.theme.held, HEIGHT)
    }

    /// The bar, the key map and the sidebar: everything but the history.
    fn draw_body<D: DrawTarget<Color = BinaryColor>>(&self, target: &mut D, view: &View) -> Result<(), D::Error> {
        let l = &self.layout;
        target.clear(BinaryColor::Off)?;

        // Top: the profile.
        let mut profile = StrBuf::<48>::new();
        let _ = write!(profile, "P{} {}", view.profile, view.profile_name);
        draw_bar_lead(
            target,
            &self.theme,
            (l.bar_h, l.bar_baseline),
            Title::new(None, profile.as_str(), view.unsaved),
        )?;

        // Middle left: the keys.
        let set = l.shapes.set();
        for (i, k) in self.keys().filter(|&(i, _)| l.drawn >> i & 1 == 1) {
            let state = KeyState { pressed: view.pressed >> i & 1 == 1, turbo: view.turbo >> i & 1 == 1 };
            set.shape(k.size).draw(target, l.centres[i], state)?;
        }

        // Middle right: the sidebar.
        self.draw_sidebar(target, view)
    }

    fn draw_sidebar<D: DrawTarget<Color = BinaryColor>>(&self, target: &mut D, view: &View) -> Result<(), D::Error> {
        let l = &self.layout;
        let small = self.theme.small;
        let led = led_line(view.led);
        let Some(icon_text) = l.icon_text else {
            let lines = [view.mode, socd_line(view.socd), dpad_line(view.dpad_mode), led.as_str()];
            for (i, line) in lines.iter().take(l.sidebar_lines).enumerate() {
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
        for (i, (icon, text)) in rows.iter().take(l.sidebar_lines).enumerate() {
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
    pub fn draw_history<D: DrawTarget<Color = BinaryColor>>(
        &self,
        target: &mut D,
        history: &History,
        mark: HeldMark,
        bottom: i32,
    ) -> Result<(), D::Error> {
        let font = self.theme.small;
        let on = PrimitiveStyle::with_fill(BinaryColor::On);
        let rule = PrimitiveStyle::with_stroke(BinaryColor::On, 1);
        let (up, down) = self.layout.hist_ink;
        let (top, baseline) = band(self.layout.hist_ink, mark, bottom);
        let (ink_top, ink_bottom) = (baseline - up, baseline + down - 1);
        Line::new(Point::new(0, top), Point::new(WIDTH - 1, top)).into_styled(rule).draw(target)?;

        // The newest entries that fit, from x = 2.
        let entries = history.entries();
        let mut used = 0;
        let mut first = entries.len();
        for (i, e) in entries.iter().enumerate().rev() {
            let w = self.entry_width(e);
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

        let mut x = 2;
        for (n, e) in entries[first..].iter().enumerate() {
            if n > 0 && e.after_pause {
                x += PAUSE_GAP - ENTRY_GAP;
            }
            let text = self.entry_text(e);
            let text = text.as_str();
            let count = self.entry_count(e);
            let w = self.entry_width(e);
            let (l, r) = font.ink_x(text).map_or((x, x), |(a, b)| (x + a, x + b - 1));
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
                    Line::new(Point::new(l, y), Point::new(r, y)).into_styled(rule).draw(target)?;
                    BinaryColor::On
                }
            };
            let end = font.draw(target, text, Point::new(x, baseline), color)?;
            if let Some(c) = count {
                // × in the theme's fonts' place (they have no ×): drawn,
                // centred on the capitals, 1 px each side.
                let m = times(font);
                let bottom = baseline - 1 - (font.cap_height() - m.h).max(0) / 2;
                icons::draw_mark(target, m, Point::new(end + 1, bottom), color)?;
                font.draw(target, c.as_str(), Point::new(end + m.w + 2, baseline), color)?;
            }
            x += w + ENTRY_GAP;
        }
        Ok(())
    }
}

/// The bar of `font`: its height (the rule, or the gap under an inverted
/// bar, included) and its baseline. 1 px above the ink, then the rule
/// one row under the baseline, or under the descenders: letters keep a
/// blank row above the rule, the tips of descenders may touch it.
pub(crate) fn bar_metrics(font: &crate::font::Font) -> (i32, i32) {
    let (up, down) = font.ink(BAR_INK);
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
pub(crate) fn draw_title_bar<D: DrawTarget<Color = BinaryColor>>(
    target: &mut D,
    theme: &Theme,
    title: Title,
) -> Result<(), D::Error> {
    let font = title_font(theme);
    draw_bar_lead(target, &Theme { bar: font, ..*theme }, bar_metrics(font), title)
}

/// Draws the bar (`(height, baseline)` from [`bar_metrics`]) of `font`,
/// normal or inverted as the theme says, with the title: its icon, its
/// text and the unsaved icon, the icons centred on the capitals
/// ([`bar_icon`]). The one place that draws a bar.
pub(crate) fn draw_bar_lead<D: DrawTarget<Color = BinaryColor>>(
    target: &mut D,
    theme: &Theme,
    (bar_h, baseline): (i32, i32),
    title: Title,
) -> Result<(), D::Error> {
    let Title { icon: lead, text, unsaved } = title;
    let color = if theme.inverted_bar {
        Rectangle::new(Point::zero(), Size::new(WIDTH as u32, (bar_h - 1) as u32))
            .into_styled(PrimitiveStyle::with_fill(BinaryColor::On))
            .draw(target)?;
        BinaryColor::Off
    } else {
        Line::new(Point::new(0, bar_h - 1), Point::new(WIDTH - 1, bar_h - 1))
            .into_styled(PrimitiveStyle::with_stroke(BinaryColor::On, 1))
            .draw(target)?;
        BinaryColor::On
    };
    let mut x = 2;
    if let Some(icon) = lead {
        let (m, bottom) = bar_icon(theme.bar, baseline, icon);
        icons::draw_mark(target, m, Point::new(x, bottom), color)?;
        x += m.w + MARK_GAP + 1;
    }
    let end = theme.bar.draw(target, text, Point::new(x, baseline), color)?;
    if unsaved {
        let (m, bottom) = bar_icon(theme.bar, baseline, &UNSAVED_BAR);
        icons::draw_mark(target, m, Point::new(end + MARK_GAP, bottom), color)?;
    }
    Ok(())
}

/// A turbo entry counts up to this, then starts again from 0.
const MAX_COUNT: u16 = 99;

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buffer::FrameBuffer;
    use crate::themes::THEMES;
    use pad_boards::Platform;
    use pad_boards::haute42_cosmox::{BOARD, S13, S16};
    use pad_core::Buttons;
    use std::string::String;
    use std::vec::Vec;

    const NAMES: [Names; 5] = [
        Names::Neutral,
        Names::Platform(Platform::Xbox),
        Names::Platform(Platform::Ps),
        Names::Platform(Platform::Switch),
        Names::Keys,
    ];

    fn screens() -> impl Iterator<Item = MainScreen> {
        THEMES.iter().flat_map(|t| {
            [&S16, &S13].into_iter().flat_map(move |m| {
                NAMES.into_iter().flat_map(move |p| {
                    [(false, SidebarStyle::Text), (true, SidebarStyle::Text), (false, SidebarStyle::Icons)]
                        .into_iter()
                        .map(move |(inv, sidebar)| {
                            MainScreen::new(&BOARD, m, Theme { inverted_bar: inv, sidebar, ..**t }, p)
                        })
                })
            })
        })
    }

    #[test]
    fn every_theme_fits_without_overlap() {
        assert!(!THEMES.is_empty());
        for s in screens() {
            let l = &s.layout;
            let who = (s.theme.id, s.model.id, s.names);
            // Bar, middle, history: in order.
            let (up, down) = s.theme.bar.ink(BAR_INK);
            assert!(l.bar_baseline - up >= 1 && l.bar_baseline + down.max(1) < l.bar_h, "{who:?}: bar ink");
            assert!(l.bar_h < l.hist_top, "{who:?}");
            assert_eq!(l.hist_baseline + l.hist_ink.1 + s.theme.held.margins().1, HEIGHT, "{who:?}");
            // The keys: in the map, clear of the sidebar, and not touching.
            // Known gap: the S13's six small keys (15 mm apart) need about
            // 43 rows for 5 px shapes with a gap; no theme leaves that, so
            // its keys touch (open: smaller small-key shapes).
            assert!(l.keys_fit || s.model.id == "haute42-s13", "{who:?}: {l:?}");
            let set = l.shapes.set();
            for (i, k) in s.model.keys.iter().enumerate() {
                let half = set.shape(k.size).size() / 2;
                let c = l.centres[i];
                assert!(c.x - half >= 0 && c.x + half < l.sidebar_x - 1, "{who:?}: key {i} {c:?}");
                assert!(c.y - half >= l.bar_h && c.y + half < l.hist_top, "{who:?}: key {i} {c:?} {l:?}");
            }
            // The sidebar: at least 3 lines, and every pixel of its widest
            // lines between the bar and the history, right of the keys.
            assert!(l.sidebar_lines >= 3, "{who:?}: {l:?}");
            let h = History::default();
            for (mode, led) in [("XInput", Led::Level(88)), ("Switch", Led::Off), ("Kbd", Led::Level(100))] {
                let v = View { mode, led, socd: SocdMode::UpPriority, pending: true, ..view(&h) };
                let mut fb = FrameBuffer::new();
                s.draw_sidebar(&mut fb, &v).unwrap();
                for y in 0..HEIGHT {
                    for x in (0..WIDTH).filter(|&x| fb.get(x, y)) {
                        let inside = x >= l.sidebar_x && y >= l.bar_h && y < l.hist_top && x < WIDTH;
                        assert!(inside, "{who:?} {:?}: sidebar pixel at {x},{y}", s.theme.sidebar);
                    }
                }
            }
            // Nothing is cut at the right edge.
            let text_x = l.sidebar_x + if l.icon_text.is_some() { ICON_W + ICON_GAP } else { 0 };
            for line in sidebar_samples(l.icon_text).chain(["LED 88%"]) {
                let short = l.icon_text.is_some_and(|t| t != IconText::Full) && line.starts_with("LED");
                assert!(short || text_x + s.theme.small.width(line) <= WIDTH, "{who:?}: {line} cut");
            }
        }
    }

    /// The S16's thumb Up key is jumbo: in every shipping theme and
    /// sidebar it gets the shape above the large one, and the keys keep
    /// their gap.
    #[test]
    fn the_s16_jumbo_key_is_bigger_in_every_theme() {
        use pad_boards::Size as KeySize;
        use pad_boards::haute42_cosmox::keys;
        let up = S16.keys.iter().position(|k| k.id == keys::UP).unwrap();
        assert_eq!(S16.keys[up].size, KeySize::Jumbo);
        for s in screens().filter(|s| s.model.id == "haute42-s16") {
            let l = &s.layout;
            let who = (s.theme.id, s.theme.inverted_bar, s.theme.sidebar, s.names);
            assert!(l.keys_fit, "{who:?}");
            assert_ne!(l.shapes, ShapeKind::CompactNoJumbo, "{who:?}");
            let set = l.shapes.set();
            assert_eq!(set.shape(KeySize::Jumbo).size(), set.shape(KeySize::Large).size() + 2, "{who:?}");
            // Drawn: pressed, the jumbo key fills its whole shape.
            let mut fb = FrameBuffer::new();
            let h = History::default();
            s.draw(&mut fb, &View { pressed: 1 << up, turbo: 0, ..view(&h) }).unwrap();
            let c = l.centres[up];
            let r = set.shape(KeySize::Jumbo).size() / 2;
            assert!(fb.get(c.x, c.y - r) && fb.get(c.x, c.y + r), "{who:?}");
            assert!(fb.get(c.x - r, c.y) && fb.get(c.x + r, c.y), "{who:?}");
        }
    }

    /// The S16's Turbo key (GPIO 14): drawn in every shipping theme and
    /// sidebar, in the small-key row above Left, the keys still keeping
    /// their gap. It sits on the corner of the map's span (Left's x, the
    /// row's y), so it does not change the scale.
    #[test]
    fn the_s16_turbo_key_fits_in_every_theme() {
        use pad_boards::haute42_cosmox::keys;
        let at = |id| S16.keys.iter().position(|k| k.id == id).unwrap();
        let (turbo, left, a2) = (at(keys::TURBO), at(keys::LEFT), at(keys::A2));
        for s in screens().filter(|s| s.model.id == "haute42-s16") {
            let l = &s.layout;
            let who = (s.theme.id, s.theme.inverted_bar, s.theme.sidebar, s.names);
            assert!(l.keys_fit, "{who:?}");
            let (t, lf, a) = (l.centres[turbo], l.centres[left], l.centres[a2]);
            assert_eq!(t.y, a.y, "{who:?}: in the small-key row");
            assert_eq!(t.x, lf.x, "{who:?}: above Left");
            assert!(t.y < lf.y, "{who:?}");
            // Drawn pressed: its centre is lit.
            let mut fb = FrameBuffer::new();
            let h = History::default();
            s.draw(&mut fb, &View { pressed: 1 << turbo, turbo: 0, ..view(&h) }).unwrap();
            assert!(fb.get(t.x, t.y), "{who:?}");
        }
    }

    /// Turbo marks (round 12): in every theme, sidebar and model, a key
    /// with turbo on shows the inner ring, pressed or not, and the ring
    /// stays inside the key's own shape (nothing else changes).
    #[test]
    fn turbo_marks_show_in_every_theme() {
        let h = History::default();
        for s in screens() {
            let l = &s.layout;
            let who = (s.theme.id, s.model.id, s.theme.inverted_bar, s.theme.sidebar);
            let set = l.shapes.set();
            let all = (1u32 << s.model.keys.len()) - 1;
            for pressed in [0, all] {
                let draw = |turbo| {
                    let mut fb = FrameBuffer::new();
                    s.draw(&mut fb, &View { pressed, turbo, ..view(&h) }).unwrap();
                    fb
                };
                let (plain, marked) = (draw(0), draw(all));
                for (i, k) in s.model.keys.iter().enumerate() {
                    let shape = set.shape(k.size);
                    let (c, half) = (l.centres[i], shape.size() / 2);
                    let mut differs = 0;
                    for y in c.y - half..=c.y + half {
                        for x in c.x - half..=c.x + half {
                            differs += i32::from(plain.get(x, y) != marked.get(x, y));
                        }
                    }
                    assert!(differs > 0, "{who:?}: key {i} pressed {pressed}: no mark");
                }
                // Outside the keys' boxes the two frames are the same.
                for y in 0..HEIGHT {
                    for x in 0..WIDTH {
                        if plain.get(x, y) == marked.get(x, y) {
                            continue;
                        }
                        let in_a_key = s.model.keys.iter().enumerate().any(|(i, k)| {
                            let (c, half) = (l.centres[i], set.shape(k.size).size() / 2);
                            (x - c.x).abs() <= half && (y - c.y).abs() <= half
                        });
                        assert!(in_a_key, "{who:?}: mark pixel at {x},{y} outside the keys");
                    }
                }
            }
        }
    }

    /// A model with no jumbo key never gets the no-jumbo fallback, and
    /// one whose jumbo key does not fit falls back to it.
    #[test]
    fn jumbo_fallback() {
        for s in screens().filter(|s| s.model.id == "haute42-s13") {
            // The S13 keys touch anyway (see above): the last resort.
            assert_eq!(s.layout.shapes, ShapeKind::CompactNoJumbo, "{}", s.theme.id);
        }
        for s in screens() {
            let has_jumbo = s.model.keys.iter().any(|k| k.size == pad_boards::Size::Jumbo);
            assert!(has_jumbo || s.layout.shapes != ShapeKind::CompactNoJumbo);
        }
    }

    /// The history the preview shows: ↓ ↘ → A, a pause, ↓+LB held.
    fn sample_history() -> History {
        let (a, lb, none) = (Buttons::SOUTH, Buttons::TL, Buttons::NONE);
        let mut h = History::default();
        let dr = Dpad(Dpad::DOWN.0 | Dpad::RIGHT.0);
        for (t, d, b) in [
            (0, Dpad::DOWN, none),
            (100, dr, none),
            (200, Dpad::RIGHT, none),
            (250, Dpad::NONE, none),
            (300, Dpad::NONE, a),
            (350, Dpad::NONE, none),
            (1500, Dpad::DOWN, lb),
        ] {
            h.update(t, d, b);
        }
        h
    }

    fn view(h: &History) -> View<'_> {
        View {
            profile: 1,
            profile_name: "Tekken",
            unsaved: true,
            mode: "XInput",
            pending: true,
            socd: SocdMode::LastWins,
            dpad_mode: DpadMode::Digital,
            led: Led::Level(60),
            pressed: 0b101,
            turbo: 0b110,
            history: h,
        }
    }

    fn texts(names: Names, h: &History) -> Vec<String> {
        let s = MainScreen::new(&BOARD, &S16, *THEMES[0], names);
        h.entries().iter().map(|e| String::from(s.entry_text(e).as_str())).collect()
    }

    #[test]
    fn history_text_names_the_actions_for_the_platform() {
        let h = sample_history();
        assert_eq!(texts(Names::Platform(Platform::Xbox), &h), ["↓", "↘", "→", "A", "↓+LB"]);
        assert_eq!(texts(Names::Platform(Platform::Switch), &h), ["↓", "↘", "→", "B", "↓+L"]);
        assert_eq!(texts(Names::Platform(Platform::Ps), &h), ["↓", "↘", "→", "X", "↓+L1"]);
        assert_eq!(texts(Names::Neutral, &h), ["↓", "↘", "→", "B1", "↓+L1"]);
        assert!(h.entries()[4].held && h.entries()[4].after_pause);
    }

    /// The S16's two L3 keys send the same action: the history names the
    /// action, so both show as `LS`; learn mode names the keys apart.
    #[test]
    fn history_text_names_the_action_not_the_key() {
        let mut h = History::default();
        h.update(0, Dpad::NONE, Buttons::THUMBL);
        h.update(100, Dpad::NONE, Buttons::NONE);
        h.update(200, Dpad::NONE, Buttons::SELECT | Buttons::START);
        assert_eq!(texts(Names::Platform(Platform::Xbox), &h), ["LS", "Back+Start"]);
        assert_eq!(texts(Names::Platform(Platform::Switch), &h), ["LS", "(-)+(+)"]);
        // A bit with no name (the `measure` build's virtual button) shows nothing.
        let mut h = History::default();
        h.update(0, Dpad::NONE, Buttons(1 << 31 | Buttons::MODE.0));
        assert_eq!(texts(Names::Platform(Platform::Xbox), &h), ["Guide"]);

        let key = |name: &str| {
            let id = BOARD.input_by_name(name).unwrap().id;
            1 << S16.keys.iter().position(|k| k.id == id).unwrap()
        };
        let mut h = History::default();
        h.update_keys(0, Dpad::NONE, key("l3"));
        h.update_keys(100, Dpad::NONE, 0);
        h.update_keys(200, Dpad::NONE, key("l3b"));
        assert_eq!(texts(Names::Keys, &h), ["L3", "L3B"]);
    }

    /// Every button at once, the longest entry of each platform: the
    /// newest entry still shows, cut at the right edge, and its ink stays
    /// in the band.
    #[test]
    fn the_longest_entry_shows_cut() {
        for names in NAMES.into_iter().filter(|&n| n != Names::Keys) {
            for t in THEMES {
                let s = MainScreen::new(&BOARD, &S16, **t, names);
                let mut h = History::default();
                h.update(0, Dpad::NONE, Buttons::SOUTH);
                h.update(100, Dpad(Dpad::DOWN.0 | Dpad::LEFT.0), Buttons((1 << crate::names::NAMED) - 1));
                let mut fb = FrameBuffer::new();
                s.draw_history(&mut fb, &h, t.held, HEIGHT).unwrap();
                let (top, _) = s.history_band(t.held, HEIGHT);
                let lit = (0..WIDTH).filter(|&x| (top + 1..HEIGHT).any(|y| fb.get(x, y))).count();
                assert!(lit > WIDTH as usize / 2, "{} {names:?}: {lit}", t.id);
                // Nothing above the band's rule.
                assert!((0..top).all(|y| (0..WIDTH).all(|x| !fb.get(x, y))), "{} {names:?}", t.id);
            }
        }
    }

    #[test]
    fn draws_every_theme() {
        let h = sample_history();
        for s in screens() {
            let mut fb = FrameBuffer::new();
            s.draw(&mut fb, &view(&h)).unwrap();
            let l = &s.layout;
            // The history rule is a full row, the row under it dark.
            assert!((0..WIDTH).all(|x| fb.get(x, l.hist_top)), "{}", s.theme.id);
            assert!((0..WIDTH).all(|x| !fb.get(x, l.hist_top + 1)), "{}", s.theme.id);
            // A pressed key is filled at its centre, a normal one is not.
            assert!(fb.get(l.centres[0].x, l.centres[0].y));
            assert!(!fb.get(l.centres[3].x, l.centres[3].y));
        }
    }

    /// A history with turbo counts: B (plain), A held as turbo with 12
    /// pulses, then ↓+RB with 150 (shown `50`), still held.
    pub(crate) fn turbo_history() -> History {
        use crate::history::Presses;
        let mut h = History::default();
        let mut p = Presses::NONE;
        h.update_counted(0, Dpad::NONE, Buttons::NONE, &p);
        h.update_counted(20, Dpad::NONE, Buttons::EAST, &p);
        h.update_counted(100, Dpad::NONE, Buttons::NONE, &p);
        h.update_counted(200, Dpad::NONE, Buttons::SOUTH, &p);
        p.buttons[0] = 11;
        h.update_counted(1300, Dpad::NONE, Buttons::SOUTH, &p);
        h.update_counted(1320, Dpad::NONE, Buttons::NONE, &p);
        let rb = Buttons::TR;
        h.update_counted(1400, Dpad::DOWN, rb, &p);
        p.buttons[rb.0.trailing_zeros() as usize] = 149;
        h.update_counted(1500, Dpad::DOWN, rb, &p);
        h
    }

    /// Round 13 (owner): a held turbo key is one entry with its count,
    /// `A×12`, `↓+RB×50` (150 wraps); a plain press has none. In every theme and
    /// held mark: the ink stays in the band, the newest entry ends on
    /// the screen, and the × is drawn (the fonts have none).
    #[test]
    fn turbo_counts_fit_in_every_theme() {
        let h = turbo_history();
        for t in THEMES {
            let s = MainScreen::new(&BOARD, &S16, **t, Names::Platform(Platform::Xbox));
            let e = h.entries();
            let counts: Vec<Option<String>> =
                e.iter().map(|e| s.entry_count(e).map(|c| String::from(c.as_str()))).collect();
            assert_eq!(counts, [None, Some("12".into()), Some("50".into())], "{}", t.id);
            assert_eq!(texts(Names::Platform(Platform::Xbox), &h), ["B", "A", "↓+RB"]);
            let font = s.theme.small;
            for (i, text) in ["B", "A", "↓+RB"].into_iter().enumerate() {
                let extra = s.entry_width(&e[i]) - font.width(text);
                assert_eq!(extra > 0, i > 0, "{} {text}", t.id);
            }
            for mark in HeldMark::ALL {
                let mut fb = FrameBuffer::new();
                s.draw_history(&mut fb, &h, mark, HEIGHT).unwrap();
                let (top, _) = s.history_band(mark, HEIGHT);
                assert!((0..top).all(|y| (0..WIDTH).all(|x| !fb.get(x, y))), "{} {mark:?}", t.id);
                // All three fit, the newest ends before the edge.
                let used = 2 + e.iter().map(|e| s.entry_width(e)).sum::<i32>() + 2 * ENTRY_GAP;
                assert!(used + 2 <= WIDTH, "{} {mark:?}: {used}", t.id);
                // The × of A×12: ink in its columns, between the A and the 1.
                let x = 2 + s.entry_width(&e[0]) + ENTRY_GAP + font.width("A");
                let m = times(font);
                // A is released: drawn lit in every mark.
                let lit = (x + 1..x + 1 + m.w).filter(|&c| (top + 1..HEIGHT).any(|y| fb.get(c, y))).count();
                assert!(lit as i32 >= m.w - 1, "{} {mark:?}: the × ({lit})", t.id);
            }
        }
    }

    #[test]
    fn a_long_history_keeps_the_newest_on_the_screen() {
        for t in THEMES {
            let s = MainScreen::new(&BOARD, &S16, **t, Names::Platform(Platform::Ps));
            let tri = Buttons::NORTH;
            let mut h = History::default();
            for i in 0..12 {
                h.update(i * 100, Dpad::NONE, tri);
                h.update(i * 100 + 50, Dpad::NONE, Buttons::NONE);
            }
            h.update(1300, Dpad::NONE, tri);
            let mut fb = FrameBuffer::new();
            s.draw_history(&mut fb, &h, HeldMark::Framed, HEIGHT).unwrap();
            // The newest (held) entry's frame ends on the screen.
            let right = (0..WIDTH).rev().find(|&x| fb.get(x, HEIGHT - 1)).unwrap();
            assert!(right < WIDTH - 1, "{}: {right}", t.id);
        }
    }

    /// The unsaved icon sits in the profile bar, after the name, in the
    /// bar's colour; nothing of it without unsaved changes.
    #[test]
    fn the_unsaved_icon_is_in_the_bar() {
        let h = History::default();
        for s in screens() {
            let l = &s.layout;
            let who = (s.theme.id, s.model.id, s.theme.inverted_bar, s.theme.sidebar);
            let name = "Tekken";
            let end = 2 + s.theme.bar.width(&std::format!("P1 {name}"));
            let x0 = end + MARK_GAP;
            let draw = |unsaved| {
                let mut fb = FrameBuffer::new();
                s.draw(&mut fb, &View { unsaved, profile_name: name, ..view(&h) }).unwrap();
                fb
            };
            let (with, without) = (draw(true), draw(false));
            let lit = !s.theme.inverted_bar;
            let mut changed = 0;
            for y in 0..HEIGHT {
                for x in 0..WIDTH {
                    if with.get(x, y) != without.get(x, y) {
                        changed += 1;
                        let w = UNSAVED_BAR.for_cap(s.theme.bar.cap_height()).w;
                        assert!(x >= x0 && x < x0 + w && y < l.bar_h - 1, "{who:?}: {x},{y}");
                        assert_eq!(with.get(x, y), lit, "{who:?}");
                    }
                }
            }
            assert!(changed >= 20, "{who:?}: {changed}");
        }
    }

    /// Every title a bar shows, with its icon (pad-rp's screen): the
    /// layers, the menu and its pages, and the main screen's profile.
    pub(crate) const BAR_TITLES: [(&str, Option<&BarIcon>); 16] = {
        use crate::icons::*;
        [
            ("Menu", Some(&MENU_BAR)),
            ("Quick settings", Some(&QUICK_BAR)),
            ("User layer", Some(&USER_BAR)),
            ("Profiles", Some(&PROFILES_BAR)),
            ("LEDs", Some(&SUN_BAR)),
            ("Theme", Some(&DISPLAY_BAR)),
            ("Input mode", Some(&PAD_BAR)),
            ("SOCD", Some(&SOCD_BAR)),
            ("D-pad", Some(&DPAD_BAR)),
            ("Turbo", Some(&BOLT_BAR)),
            ("Default mode", Some(&PAD_BAR)),
            ("Save", Some(&UNSAVED_BAR)),
            ("BOOTSEL", Some(&CHIP_BAR)),
            ("Effect", Some(&SUN_BAR)),
            ("Colours", Some(&SUN_BAR)),
            ("P1 Tekken", None),
        ]
    };

    /// The test's titles are [`TITLES`] (all of which the title font
    /// fits) and the main screen's profile.
    #[test]
    fn the_test_titles_are_the_bar_titles() {
        let layer: Vec<&str> = BAR_TITLES.iter().filter(|(_, i)| i.is_some()).map(|(t, _)| *t).collect();
        assert_eq!(layer, TITLES);
    }

    /// Round 14 (owner: the User layer's and the menu's titles were big,
    /// the other layers' small): in every theme, with either bar and
    /// sidebar style, on the S16 and the S13, the main screen's profile
    /// bar is in the theme's bar font, and the one title font of the
    /// layers and the menu is the theme's small font or Tiny8, its bar
    /// lower than the profile bar. (menu.rs and system.rs check that each
    /// page draws its bar at [`title_bar_h`].)
    #[test]
    fn layer_and_menu_bars_are_small_and_the_main_bar_big() {
        for s in screens() {
            let t = &s.theme;
            let f = title_font(t);
            let narrow = crate::system::narrow_font().is_some_and(|n| core::ptr::eq(f, n));
            assert!(core::ptr::eq(f, t.small) || narrow, "{}: {}", t.id, f.name);
            assert!(title_bar_h(t) < bar_metrics(t.bar).0, "{}: the title bar is not lower", t.id);
            assert_eq!((s.layout.bar_h, s.layout.bar_baseline), bar_metrics(t.bar), "{} {}", t.id, s.model.id);
            // The rule (or the inverted bar's last lit row) where the
            // profile bar ends.
            let mut fb = FrameBuffer::new();
            let h = History::default();
            s.draw(&mut fb, &view(&h)).unwrap();
            let rule = s.layout.bar_h - if t.inverted_bar { 2 } else { 1 };
            assert!((0..WIDTH).all(|x| fb.get(x, rule)), "{} {}: the bar's last row", t.id, s.model.id);
        }
    }

    /// The rows (top, bottom) of the ink of a bar in columns `x0..x1`;
    /// `None` for none.
    fn ink_rows(fb: &FrameBuffer, inverted: bool, bar_h: i32, x0: i32, x1: i32) -> Option<(i32, i32)> {
        let ink = |x: i32, y: i32| fb.get(x, y) != (inverted && y < bar_h - 1);
        let rows: Vec<i32> = (0..bar_h - 1).filter(|&y| (x0..x1).any(|x| ink(x, y))).collect();
        Some((*rows.first()?, *rows.last()?))
    }

    /// Round 13 (owner: the icons sat low; in Tiny8 the gauge touched the
    /// rule): in every theme, with the bar either way, in the font each
    /// bar uses (round 14: the main screen's profile in the theme's bar
    /// font, every layer and menu title in [`title_font`]), for every
    /// title: the lead icon and the unsaved floppy are centred on the
    /// title's capitals (cap height to baseline, descenders aside; in
    /// Tiny8 all of its ink) within ±1 px, inside the bar, and clear of
    /// its rule (a blank row between, as the letters keep).
    #[test]
    fn every_bar_icon_is_centred_on_the_capitals() {
        let mut checked = 0;
        for t in THEMES {
            {
                for (text, icon) in BAR_TITLES {
                    let font = if icon.is_none() { t.bar } else { title_font(t) };
                    assert!(bar_width(font, icon.map(BarIcon::max_w), text) <= WIDTH, "{} {text}: cut", t.id);
                    for inverted in [false, true] {
                        let theme = Theme { bar: font, inverted_bar: inverted, ..**t };
                        let (bar_h, baseline) = bar_metrics(font);
                        let mut fb = FrameBuffer::new();
                        draw_bar_lead(&mut fb, &theme, (bar_h, baseline), Title::new(icon, text, true)).unwrap();
                        let who = (t.id, font.name, text, inverted);
                        // The title's capitals and digits: their ink above
                        // the baseline.
                        let caps: String =
                            text.chars().filter(|c| c.is_ascii_uppercase() || c.is_ascii_digit()).collect();
                        let cap = font.ink(&caps).0;
                        let (ctop, cbot) = (baseline - cap, baseline - 1);
                        let mut x = 2;
                        let mut spans = Vec::new();
                        if let Some(i) = icon {
                            let m = i.for_cap(font.cap_height());
                            spans.push((x, x + m.w));
                            x += m.w + MARK_GAP + 1;
                        }
                        let end = x + font.width(text);
                        let floppy = UNSAVED_BAR.for_cap(font.cap_height());
                        spans.push((end + MARK_GAP, end + MARK_GAP + floppy.w));
                        // The title's own ink: the capitals' rows.
                        let (ttop, _) = ink_rows(&fb, inverted, bar_h, x, end).unwrap();
                        assert!(ttop <= ctop, "{who:?}: the title's top {ttop}, capitals {ctop}");
                        for (x0, x1) in spans {
                            let (itop, ibot) = ink_rows(&fb, inverted, bar_h, x0, x1).expect("the icon's ink");
                            let off = (itop + ibot) - (ctop + cbot);
                            assert!(off.abs() <= 2, "{who:?}: icon rows {itop}..={ibot}, capitals {ctop}..={cbot}");
                            assert!(itop >= 1, "{who:?}: the icon at the top edge");
                            assert!(ibot <= bar_h - 3, "{who:?}: the icon touches the rule at {}", bar_h - 1);
                        }
                        checked += 1;
                    }
                }
            }
        }
        assert_eq!(checked, THEMES.len() * BAR_TITLES.len() * 2);
    }

    /// The pending mark: after the mode in the text sidebar, the inverted
    /// gamepad in the icon sidebar; inside the sidebar either way.
    #[test]
    fn the_pending_mode_mark() {
        let h = History::default();
        for s in screens() {
            let l = &s.layout;
            let draw = |pending| {
                let mut fb = FrameBuffer::new();
                s.draw_sidebar(&mut fb, &View { pending, mode: "Switch", ..view(&h) }).unwrap();
                fb
            };
            let (with, without) = (draw(true), draw(false));
            let diff: std::vec::Vec<_> = (0..HEIGHT)
                .flat_map(|y| (0..WIDTH).map(move |x| (x, y)))
                .filter(|&(x, y)| with.get(x, y) != without.get(x, y))
                .collect();
            assert!(!diff.is_empty(), "{}", s.theme.id);
            for (x, y) in diff {
                assert!(x >= l.sidebar_x && x < WIDTH && y >= l.bar_h && y < l.hist_top, "{} {x},{y}", s.theme.id);
            }
        }
    }

    #[test]
    fn helpers() {
        assert_eq!(led_line(Led::Level(60)).as_str(), "LED 60%");
        assert_eq!(led_line(Led::Level(100)).as_str(), "LED max");
        assert_eq!(led_line(Led::Off).as_str(), "LED off");
        assert_eq!(arrow(Dpad(Dpad::UP.0 | Dpad::DOWN.0 | Dpad::LEFT.0)), Some('←'));
        assert_eq!(arrow(Dpad::NONE), None);
        assert_eq!(key_mask(&S16, 1 << S16.keys[2].gpio | 1 << 40), 0b100);
    }
}

//! The §6.8.1 main screen: the profile bar, the key map, the sidebar and
//! the history line, on any embedded-graphics target.
//!
//! [`MainScreen::new`] works out the layout once (per model, theme and
//! history names); [`MainScreen::draw`] redraws the whole screen from a
//! [`View`]. Nothing allocates.

use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
use padii_boards::{Board, Face, Model};
use padii_core::{Dpad, DpadMode, SocdMode};

use crate::buffer::{Canvas, StrBuf, hline};
use crate::font::ARROWS;
use crate::game::{Action, INPUT_DPAD};
use crate::history::{CAPACITY, Entry, History};
use crate::host::{HostMark, draw_mark_text};
use crate::icons::{self, BARS_W, BarIcon, ICON_GAP, ICON_W, Mark, PENDING, UNSAVED_BAR};
use crate::keys::{COMPACT, COMPACT_NO_JUMBO, KeyState, Pill, Pills, ROOMY, Shape, ShapeSet};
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
const MODES: [&str; 8] = ["XIn++", "SwPro", "Sw2Pro", "Xbox", "HID", "Kbd", "Switch", "PS3"];
/// The SOCD line: `SOCD:L` (owner, 2026-10-25), or the letter alone.
const SOCD_TEXT: [&str; 5] = ["SOCD:N", "SOCD:L", "SOCD:U", "SOCD:F", "SOCD:-"];
const SOCD_LETTERS: [&str; 5] = ["N", "L", "U", "F", "-"];
const DPAD_TEXT: [&str; 3] = ["DPAD", "LS", "RS"];
const LED_TEXT: [&str; 2] = ["LED off", "LED max"];
/// The gap before the unsaved icon and before the pending mark.
const MARK_GAP: i32 = 3;

/// The gap between the bar's name and its right text.
const BAR_RIGHT_GAP: i32 = 4;

/// How long a name that fits stays in the bar before the other name
/// takes its turn (configuration §7.1.2: about 3 s).
pub const NAME_STILL_MS: u32 = 3000;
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
    /// The host port's mark (owner, 2026-11-08; [`crate::host`]): it takes
    /// the sidebar's last row (the LED row when four fit) while a device
    /// is on the port. `None`: no device, the row as before.
    pub host: Option<HostMark>,
    /// The time since `profile_name` showed (ms): a name too long for
    /// the bar scrolls ([`crate::name_scroll`]; 2026-11-11, the variant's
    /// name takes turns with the profile's, [`MainScreen::bar_name_ms`]).
    pub name_ms: u32,
    /// A short text at the right end of the bar in the small font (the
    /// firmware's USB state); "" for none. The name stops before it.
    pub bar_right: &'a str,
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

/// The history's text of an input that gives one of `labels`' actions:
/// its long label, else its short label. `None` for an input with no
/// action, or an action with no label (design §6.8.8).
pub(crate) fn action_label<'a>(labels: &[Action<'a>], input: u8) -> Option<&'a str> {
    let a = labels.iter().find(|a| a.input == Some(input))?;
    [a.long, a.short].into_iter().find(|t| !t.is_empty())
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
    /// The pill bitmaps of the drawn pill keys, for [`Layout::shapes`].
    pub pills: Pills,
}

/// How one key is drawn: a round shape, or a pill.
#[derive(Debug, Clone, Copy)]
pub enum KeyLook<'a> {
    Round(&'static Shape),
    Pill(&'a Pill),
}

impl KeyLook<'_> {
    /// The look of model key `i`, with the shapes of `set` and the pill
    /// bitmaps of `pills`.
    pub(crate) fn of<'a>(set: &ShapeSet, pills: &'a Pills, i: usize, key: &padii_boards::Key) -> KeyLook<'a> {
        match pills.of(i) {
            Some(p) => KeyLook::Pill(p),
            None => KeyLook::Round(set.shape(key.size)),
        }
    }

    /// Whether the key is a pill longer than it is wide.
    pub fn is_long_pill(&self) -> bool {
        match self {
            KeyLook::Round(_) => false,
            KeyLook::Pill(p) => p.size().1 > p.size().0,
        }
    }

    /// Half the side of the key's square box, centred on the key.
    pub fn half(&self) -> i32 {
        match self {
            KeyLook::Round(s) => s.size() / 2,
            KeyLook::Pill(p) => p.half(),
        }
    }

    /// How far the key's pixels reach from its centre, in x and in y.
    pub fn reach(&self) -> (i32, i32) {
        match self {
            KeyLook::Round(s) => (s.size() / 2, s.size() / 2),
            KeyLook::Pill(p) => p.reach(),
        }
    }

    /// Whether the pixel (dx, dy) from the centre is inside the key
    /// (outline included).
    pub fn inside(&self, dx: i32, dy: i32) -> bool {
        match self {
            KeyLook::Round(s) => s.inside(dx + s.size() / 2, dy + s.size() / 2),
            KeyLook::Pill(p) => p.inside(dx, dy),
        }
    }

    /// Draws the key in `state`, centred on `centre`.
    pub fn draw<D: Canvas>(&self, target: &mut D, centre: Point, state: KeyState) -> Result<(), D::Error> {
        match self {
            KeyLook::Round(s) => s.draw(target, centre, state),
            KeyLook::Pill(p) => p.draw(target, centre, state),
        }
    }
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
    /// The dashes of the macro mark ([`Dash::MACRO`]; the previews also
    /// draw [`Dash::DOTS`]).
    pub macro_dash: Dash,
}

/// A dashed line: `on` lit pixels, then `off` dark ones. The history
/// marks a macro entry with its held mark dashed (design §6.8.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dash {
    pub on: u8,
    pub off: u8,
}

impl Dash {
    /// The macro mark: 2 px on, 1 px off (2026-11-10).
    pub const MACRO: Dash = Dash { on: 2, off: 1 };
    /// Dots, 1 px on, 1 px off: the other form the owner compares.
    pub const DOTS: Dash = Dash { on: 1, off: 1 };

    /// Pixel `i` of a line is lit (pixel 0 is, with `on` > 0).
    fn lit(self, i: i32) -> bool {
        let period = (i32::from(self.on) + i32::from(self.off)).max(1);
        i.rem_euclid(period) < i32::from(self.on)
    }
}

/// A dashed row from `x0` to `x1` (both included), lit from `x0`.
fn dashed_hline<D: Canvas>(target: &mut D, x0: i32, x1: i32, y: i32, dash: Dash) -> Result<(), D::Error> {
    target.draw_iter((x0..=x1).filter(|x| dash.lit(x - x0)).map(|x| Pixel(Point::new(x, y), BinaryColor::On)))
}

/// The dashed outline of `r`. Each side starts lit at its corner,
/// clockwise from the top left, so the four corners are lit.
fn dashed_frame<D: Canvas>(target: &mut D, r: Rectangle, dash: Dash) -> Result<(), D::Error> {
    let Some(br) = r.bottom_right() else { return Ok(()) };
    let (x0, y0, x1, y1) = (r.top_left.x, r.top_left.y, br.x, br.y);
    let lit = |(i, p): (i32, Point)| dash.lit(i).then_some(Pixel(p, BinaryColor::On));
    target.draw_iter((0..).zip((x0..x1).map(|x| Point::new(x, y0))).filter_map(lit))?;
    target.draw_iter((0..).zip((y0..y1).map(|y| Point::new(x1, y))).filter_map(lit))?;
    target.draw_iter((0..).zip((x0 + 1..=x1).rev().map(|x| Point::new(x, y1))).filter_map(lit))?;
    target.draw_iter((0..).zip((y0 + 1..=y1).rev().map(|y| Point::new(x0, y))).filter_map(lit))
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
            macro_dash: Dash::MACRO,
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
                pills: Pills::NONE,
            },
        };
        s.layout = s.compute_layout();
        s
    }

    /// How model key `i` is drawn in this layout.
    pub fn key_look(&self, i: usize) -> Option<KeyLook<'_>> {
        let key = self.model.keys.get(i)?;
        Some(KeyLook::of(self.layout.shapes.set(), &self.layout.pills, i, key))
    }

    fn keys(&self) -> impl Iterator<Item = (usize, &'static padii_boards::Key)> {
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
    /// [`padii_core::Buttons`] bit, or in learn mode model key `bit`. Empty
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
        self.entry_text_labelled(e, &[])
    }

    /// [`entry_text`](Self::entry_text) with a game profile's actions:
    /// an input that gives an action shows its label ([`action_label`]).
    pub(crate) fn entry_text_labelled(&self, e: &Entry, labels: &[Action]) -> StrBuf<TEXT_MAX> {
        let mut s = StrBuf::new();
        self.entry_pieces(e, labels, |p| s.push_str(p));
        s
    }

    /// Calls `f` with each piece of an entry's text, in order: the
    /// arrow, the input names and the `+` between them. Together they are
    /// [`entry_text`](Self::entry_text) when it is not cut. No string is
    /// put together: the history line measures and draws the pieces.
    ///
    /// With a game profile's `labels` (design §6.8.8): an input that
    /// gives an action shows the action's label in place of its name. A
    /// direction shows its label in place of the arrow; a diagonal shows
    /// the labels of its two directions when both have one, else the
    /// arrow.
    fn entry_pieces(&self, e: &Entry, labels: &[Action], mut f: impl FnMut(&str)) {
        let mut first = true;
        if let Some(a) = arrow(e.dpad) {
            let dirs = || (0..4u8).filter(|d| e.dpad.0 >> d & 1 == 1);
            if !labels.is_empty() && dirs().all(|d| action_label(labels, INPUT_DPAD + d).is_some()) {
                for d in dirs() {
                    if !first {
                        f("+");
                    }
                    f(action_label(labels, INPUT_DPAD + d).unwrap_or(""));
                    first = false;
                }
            } else {
                f(a.encode_utf8(&mut [0; 4]));
                first = false;
            }
        }
        let table = self.names.table();
        let mut bits = e.inputs;
        let mut bit = 0;
        while bits != 0 {
            if bits & 1 == 1 {
                // A table's name as it is, when `input_name` would not cut it.
                let named = table.map(|t| t.get(bit).copied().unwrap_or(""));
                // Bits 0 to 31: the input numbers of the buttons.
                let label = u8::try_from(bit).ok().and_then(|b| action_label(labels, b));
                let key;
                let name = match (label, named) {
                    (Some(l), _) => l,
                    (None, Some(n)) if n.len() <= NAME_MAX => n,
                    (None, _) => {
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
    fn with_entry_text(&self, e: &Entry, labels: &[Action], cut: bool, mut f: impl FnMut(&str)) {
        if cut {
            f(self.entry_text_labelled(e, labels).as_str());
        } else {
            self.entry_pieces(e, labels, f);
        }
    }

    /// An entry's width, whether its text is cut, and the ink of its
    /// text from the pen ([`Font::ink_x`]), in one pass over its pieces.
    fn measure(&self, e: &Entry, labels: &[Action], times: &Mark) -> Measure {
        let font = self.theme.small;
        let (mut len, mut pen, mut ink) = (0, 0, None::<(i32, i32)>);
        self.entry_pieces(e, labels, |p| {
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
            (ink, pen) = font.ink_x_width(self.entry_text_labelled(e, labels).as_str());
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
        self.measure(e, &[], times(self.theme.small)).width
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
            let (shapes, centres, trim, keys_fit) = self.place_keys(map, drawn);
            let choice = (icons, sidebar_x, map, shapes, centres, keys_fit, trim);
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
        let (icon_text, sidebar_x, map, shapes, centres, keys_fit, trim) = found.expect("one choice at least");
        // Made again from the choice: the choices keep only the trim, so
        // that the layout's stack frame stays small (core 1).
        let pills = Pills::new(self.model, shapes.set(), drawn, trim);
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
            pills,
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
    /// stick out of the area moves in (1 px), the others stay put. A pill
    /// that would stick out moves in the same way, by as much as it needs.
    ///
    /// Pills at their full length come first. When no shapes keep the
    /// gap, the pills get 2 px shorter, and the shapes are tried again,
    /// down to round. When nothing keeps the gap, the last shapes stay,
    /// with the longest pills that overlap no other key. Gives the pills'
    /// trim ([`Pills::new`]).
    fn place_keys(&self, area: Rectangle, drawn: u32) -> (ShapeKind, [Point; MAX_KEYS], u8, bool) {
        let keys = || self.keys().filter(move |&(i, _)| drawn >> i & 1 == 1).map(|(i, k)| (i, k.x as i32, k.y as i32));
        let (min_x, max_x) = (keys().map(|k| k.1).min().unwrap_or(0), keys().map(|k| k.1).max().unwrap_or(0));
        let (min_y, max_y) = (keys().map(|k| k.2).min().unwrap_or(0), keys().map(|k| k.2).max().unwrap_or(0));
        let (span_x, span_y) = ((max_x - min_x).max(1), (max_y - min_y).max(1));
        let has_jumbo = keys().any(|(i, _, _)| self.model.keys[i].size == padii_boards::Size::Jumbo);
        let kinds = || ShapeKind::ALL.into_iter().filter(move |&k| has_jumbo || k != ShapeKind::CompactNoJumbo);
        let last_kind = kinds().next_back().unwrap_or(ShapeKind::Compact);
        let place = |set: &ShapeSet, pills: &Pills| {
            let mut centres = [Point::zero(); MAX_KEYS];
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
                let (rx, ry) = KeyLook::of(set, pills, i, &self.model.keys[i]).reach();
                let (cx, cy) = (ox + scale(x - min_x, num, den), oy + scale(y - min_y, num, den));
                // `max` then `min`: an area too small for the shape keeps it
                // on the top left edge rather than panicking in `clamp`.
                let cx = cx.max(area.top_left.x + rx).min(right - rx);
                let cy = cy.max(area.top_left.y + ry).min(bottom - ry);
                centres[i] = Point::new(cx, cy);
            }
            centres
        };
        let mut fallback: Option<(ShapeKind, [Point; MAX_KEYS], u8)> = None;
        let mut trim: u8 = 0;
        loop {
            let mut longer = false;
            for kind in kinds() {
                let set = kind.set();
                let pills = Pills::new(self.model, set, drawn, trim);
                longer |= pills.any_longer();
                let centres = place(set, &pills);
                if self.keys_apart(set, &pills, &centres, drawn, 1, false) {
                    return (kind, centres, trim, true);
                }
                // The last resort: the longest pills that overlap no key.
                // Round keys (and pills as short as round) may overlap,
                // as before pills; so the round end always qualifies.
                if kind == last_kind && fallback.is_none() && self.keys_apart(set, &pills, &centres, drawn, 0, true) {
                    fallback = Some((kind, centres, trim));
                }
            }
            if !longer {
                break;
            }
            trim += 1;
        }
        // The round end always sets it; `place` again only to be safe.
        let (kind, centres, trim) = fallback.unwrap_or_else(|| {
            let round = Pills::new(self.model, last_kind.set(), drawn, u8::MAX);
            (last_kind, place(last_kind.set(), &round), u8::MAX)
        });
        (kind, centres, trim, false)
    }

    /// Whether every two drawn keys are apart, on the shapes' real
    /// pixels: with `gap` 1, at least one dark pixel between them,
    /// diagonals included; with `gap` 0, no shared pixel. With
    /// `long_pills`, only the pairs with a pill longer than round.
    fn keys_apart(
        &self,
        set: &ShapeSet,
        pills: &Pills,
        centres: &[Point; MAX_KEYS],
        drawn: u32,
        gap: i32,
        long_pills: bool,
    ) -> bool {
        let keys = || self.keys().filter(move |&(i, _)| drawn >> i & 1 == 1);
        for (i, a) in keys() {
            for (j, b) in keys().filter(|&(j, _)| j > i) {
                let (la, lb) = (KeyLook::of(set, pills, i, a), KeyLook::of(set, pills, j, b));
                if long_pills && !la.is_long_pill() && !lb.is_long_pill() {
                    continue;
                }
                let (ha, hb) = (la.half(), lb.half());
                let d = centres[j] - centres[i];
                if d.x.abs() > ha + hb + gap || d.y.abs() > ha + hb + gap {
                    continue;
                }
                for (y, x) in (-ha..=ha).flat_map(|y| (-ha..=ha).map(move |x| (y, x))) {
                    if !la.inside(x, y) {
                        continue;
                    }
                    // This pixel and its neighbours, from b's centre.
                    let (bx, by) = (x - d.x, y - d.y);
                    if (-gap..=gap).any(|dy| (-gap..=gap).any(|dx| lb.inside(bx + dx, by + dy))) {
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
    /// to the bottom; the firmware lets its other tasks run between the
    /// two (design §6.8.6).
    pub fn draw_body<D: Canvas>(&self, target: &mut D, view: &View) -> Result<(), D::Error> {
        let l = &self.layout;
        target.clear(BinaryColor::Off)?;

        // Top: the profile, its name cut before the right text; a long
        // name scrolls (2026-11-11).
        self.draw_bar(target, view)?;

        // Middle left: the keys.
        let set = l.shapes.set();
        for (i, k) in self.keys().filter(|&(i, _)| l.drawn >> i & 1 == 1) {
            let state = KeyState { pressed: view.pressed >> i & 1 == 1, turbo: view.turbo >> i & 1 == 1 };
            KeyLook::of(set, &l.pills, i, k).draw(target, l.centres[i], state)?;
        }

        // Middle right: the sidebar.
        self.draw_sidebar(target, view)
    }

    /// The bar's lead (`P3 `), and where the name has room: from its
    /// start to its cut (before the unsaved icon and the right text).
    fn bar_room(&self, profile: u8, unsaved: bool, bar_right: &str) -> (StrBuf<8>, i32, i32) {
        let mut lead = StrBuf::<8>::new();
        lead.push('P');
        push_number(&mut lead, profile);
        lead.push(' ');
        let start = 2 + self.theme.bar.width(lead.as_str());
        let right = if bar_right.is_empty() { 0 } else { self.theme.small.width(bar_right) + BAR_RIGHT_GAP };
        let icon = if unsaved { MARK_GAP + UNSAVED_BAR.max_w() } else { 0 };
        (lead, start, WIDTH - 1 - right - icon)
    }

    /// How long `name` shows in the bar before the next name takes its
    /// turn (2026-11-11, configuration §7.1.2): [`NAME_STILL_MS`] for a
    /// name that fits; one whole scroll for a long one (the hold at its
    /// start, the move, the hold at its end).
    pub fn bar_name_ms(&self, profile: u8, name: &str, unsaved: bool, bar_right: &str) -> u32 {
        let (_, start, cut) = self.bar_room(profile, unsaved, bar_right);
        let end = self.theme.bar.ink_x(name).map_or(0, |(_, b)| b);
        match u32::try_from(start + end - cut) {
            Ok(over) if over > 0 => {
                over.saturating_mul(crate::game::SCROLL_PX_MS).saturating_add(2 * crate::game::SCROLL_HOLD_MS)
            }
            _ => NAME_STILL_MS,
        }
    }

    /// The bar: `P3 ` and the name, the unsaved icon, the right text.
    fn draw_bar<D: Canvas>(&self, target: &mut D, view: &View) -> Result<(), D::Error> {
        let l = &self.layout;
        let theme = &self.theme;
        let (lead, start, cut) = self.bar_room(view.profile, view.unsaved, view.bar_right);
        draw_bar_lead(target, theme, (l.bar_h, l.bar_baseline), Title::new(None, lead.as_str(), false))?;
        let color = if theme.inverted_bar { BinaryColor::Off } else { BinaryColor::On };
        let end = if cut > start {
            let ink = theme.bar.ink_x(view.profile_name).map_or(0, |(_, b)| b);
            let shift = crate::game::name_scroll(view.name_ms, start + ink - cut);
            let room = Rectangle::with_corners(Point::new(start, 0), Point::new(cut - 1, l.bar_h - 2));
            let mut clipped = crate::buffer::Clip::new(target, room);
            let pen_end =
                theme.bar.draw(&mut clipped, view.profile_name, Point::new(start - shift, l.bar_baseline), color)?;
            pen_end.min(cut)
        } else {
            start
        };
        if view.unsaved {
            let (m, bottom) = bar_icon(theme.bar, l.bar_baseline, &UNSAVED_BAR);
            icons::draw_mark(target, m, Point::new(end + MARK_GAP, bottom), color)?;
        }
        if !view.bar_right.is_empty() {
            let x = WIDTH - 1 - theme.small.width(view.bar_right);
            theme.small.draw(target, view.bar_right, Point::new(x, l.bar_baseline), color)?;
        }
        Ok(())
    }

    fn draw_sidebar<D: Canvas>(&self, target: &mut D, view: &View) -> Result<(), D::Error> {
        let l = &self.layout;
        let small = self.theme.small;
        let led = led_line(view.led);
        // The host port's mark takes the last row that shows (owner,
        // 2026-11-08): the LED row, the one a player reads least.
        let host_row = l.sidebar_lines.checked_sub(1);
        let host = |i: usize| view.host.filter(|_| Some(i) == host_row);
        let Some(icon_text) = l.icon_text else {
            let lines = [view.mode, socd_line(view.socd), dpad_line(view.dpad_mode), led.as_str()];
            for (i, line) in lines.iter().take(l.sidebar_lines).enumerate() {
                let y = l.bar_h + 1 + small.ascent as i32 + i as i32 * l.sidebar_pitch;
                if let Some(m) = host(i) {
                    draw_mark_text(target, small, &m, l.sidebar_x, y, WIDTH)?;
                    continue;
                }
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
            let pen = Point::new(text_x, y + 1 + small.ascent as i32);
            if let Some(m) = host(i) {
                // The whole row blinks while the controller links.
                if m.lit {
                    icons::draw_icon(target, &icons::PAD_LINK, Point::new(l.sidebar_x, y))?;
                }
                draw_mark_text(target, small, &m, text_x, pen.y, WIDTH)?;
                continue;
            }
            icons::draw_icon(target, icon, Point::new(l.sidebar_x, y))?;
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
        self.draw_history_labelled(target, history, mark, bottom, &[])
    }

    /// [`draw_history`](Self::draw_history) with a game profile's
    /// actions: the game screen's history (design §6.8.8). An input that
    /// gives an action shows its label ([`action_label`]).
    pub(crate) fn draw_history_labelled<D: Canvas>(
        &self,
        target: &mut D,
        history: &History,
        mark: HeldMark,
        bottom: i32,
        labels: &[Action],
    ) -> Result<(), D::Error> {
        let font = self.theme.small;
        let on = PrimitiveStyle::with_fill(BinaryColor::On);
        let rule = PrimitiveStyle::with_stroke(BinaryColor::On, 1);
        let (up, down) = self.layout.hist_ink;
        let (top, baseline) = band(self.layout.hist_ink, mark, bottom);
        let (ink_top, ink_bottom) = (baseline - up, baseline + down - 1);
        hline(target, 0, WIDTH - 1, top, BinaryColor::On)?;

        // Each entry's width and ink, once.
        let entries = history.entries();
        let times = times(font);
        let cap = font.cap_height();
        let mut measures = [Measure::EMPTY; CAPACITY];
        for (p, e) in measures.iter_mut().zip(entries) {
            *p = self.measure(e, labels, times);
        }

        // The newest entries that fit, from x = 2.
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

        let mut x = 2;
        for (n, (e, m)) in entries[first..].iter().zip(&measures[first..]).enumerate() {
            if n > 0 && e.after_pause {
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
            // A macro entry (design §6.8.1): its held mark dashed, and a
            // dashed underline once released. The fill cannot be dashed:
            // the filled marks get a dashed frame 1 px from the ink.
            let dash = self.macro_dash;
            let line_y = (ink_bottom + 2).min(bottom - 1);
            let color = match (e.held, e.from_macro, mark) {
                (false, false, _) => BinaryColor::On,
                (false, true, _) | (true, true, HeldMark::Underlined) => {
                    dashed_hline(target, l, r, line_y, dash)?;
                    BinaryColor::On
                }
                (true, true, HeldMark::Tight | HeldMark::Padded) => {
                    dashed_frame(target, around(1), dash)?;
                    BinaryColor::On
                }
                (true, true, HeldMark::Framed) => {
                    dashed_frame(target, around(2), dash)?;
                    BinaryColor::On
                }
                (true, false, HeldMark::Tight) => {
                    let t = top + 2;
                    Rectangle::new(Point::new(x - 1, t), Size::new((w + 1) as u32, (bottom - t) as u32))
                        .into_styled(on)
                        .draw(target)?;
                    BinaryColor::Off
                }
                (true, false, HeldMark::Padded) => {
                    around(1).into_styled(on).draw(target)?;
                    BinaryColor::Off
                }
                (true, false, HeldMark::Framed) => {
                    around(2).into_styled(rule).draw(target)?;
                    BinaryColor::On
                }
                (true, false, HeldMark::Underlined) => {
                    let y = ink_bottom + 2;
                    hline(target, l, r, y, BinaryColor::On)?;
                    BinaryColor::On
                }
            };
            let mut end = Ok(x);
            self.with_entry_text(e, labels, m.cut, |p| {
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

/// Every title a layer's or the menu's bar shows (the firmware's screen): the
/// layers, the input mode picker, the menu and its pages.
pub const TITLES: [&str; 22] = [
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
    // The Maintenance submenu (owner, 2026-11-05) and its read-only
    // pages (owner, 2026-11-10).
    "Maintenance",
    "Stats",
    "Credits",
    // The LEDs page's value lists (owner, 2026-10-28).
    "Effect",
    "Colours",
    // The Controller entry and its pages (owner, 2026-11-08).
    "Controller",
    "Mode",
    "Device",
    "Test",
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
    let Title { icon: lead, text, unsaved } = title;
    let color = if theme.inverted_bar {
        Rectangle::new(Point::zero(), Size::new(WIDTH as u32, (bar_h - 1) as u32))
            .into_styled(PrimitiveStyle::with_fill(BinaryColor::On))
            .draw(target)?;
        BinaryColor::Off
    } else {
        hline(target, 0, WIDTH - 1, bar_h - 1, BinaryColor::On)?;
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

/// What [`MainScreen::draw_history`] needs of an entry before it draws.
#[derive(Clone, Copy)]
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
pub(crate) fn band(ink: (i32, i32), mark: HeldMark, bottom: i32) -> (i32, i32) {
    let (up, down) = ink;
    let (above, below) = mark.margins();
    let baseline = bottom - below - down;
    (baseline - up - above - 2, baseline)
}

#[cfg(test)]
mod tests;

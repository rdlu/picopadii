//! The game screen (design §6.8.8): the main screen of a game profile.
//!
//! This module holds the parts with no drawing: the label fonts, the
//! label area, the flow grids, the checks of a profile's actions and the
//! placement of their boxes. [`GameScreen`] (in `draw`) draws the screen;
//! [`render_game`] is the one call that makes a frame from the game data.
//! The pad and the configuration tool use the same code: the checks
//! decide, and the drawing uses only what they placed.
//!
//! **Positions.** An action on the screen has a box of its font's cell
//! size ([`LabelFont::cell`]). The box's position is its top-left pixel
//! in the **label area** ([`label_area`]), not on the screen: the bar's
//! height differs in each theme. Each theme centres the label area in
//! its own free room. With no positions, the pad uses the **flow**
//! ([`flow_font`], [`flow_pos`]).

use crate::themes::Theme;

#[cfg(all(feature = "modern-b", any(feature = "tiny8", feature = "arcade")))]
mod draw;
#[cfg(all(feature = "modern-b", any(feature = "tiny8", feature = "arcade")))]
pub use draw::{
    GameData, GameFrame, GameIcon, GameLayout, GameScreen, ICON_LARGE_BYTES, ICON_SMALL_BYTES, render_game,
};

#[cfg(test)]
mod tests;

/// The input number of the first D-pad direction (up): a direction's
/// input is this + its D-pad bit. The history names a direction with
/// an action by its label (design §6.8.8).
pub const INPUT_DPAD: u8 = 32;

/// The most actions of a profile: on the screen and in the history only.
pub const MAX_ACTIONS: usize = 32;
/// The most actions on the screen (the Tiny8 flow grid, 7 × 4).
pub const MAX_ON_SCREEN: usize = 28;
/// The most bytes of a short label (on the screen) and of a long label
/// (the history and the which-key page).
pub const SHORT_MAX: usize = 4;
pub const LONG_MAX: usize = 16;

/// The label area: the free room under the bar's rule and above the
/// history's rule that every theme has, less one dark row at each rule.
/// The smallest are Mac and Modern B (a test checks every theme).
const LABEL_AREA: (u8, u8) = (128, 34);

/// The label area's width and height in pixels: the same in every theme.
pub const fn label_area() -> (u8, u8) {
    LABEL_AREA
}

/// The three label fonts, from small to large. They are the same in
/// every theme, so a label has a known width.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LabelFont {
    /// Tiny8 (the PICO-8 font): 5 px capitals, a 4 px advance.
    Tiny8,
    /// Spleen 5x8: 6 px capitals, a 5 px advance.
    Spleen5x8,
    /// Cozette: 8 px capitals, a 6 px advance.
    Cozette,
}

impl LabelFont {
    /// From small to large.
    pub const ALL: [LabelFont; 3] = [LabelFont::Tiny8, LabelFont::Spleen5x8, LabelFont::Cozette];

    /// The size of a box (w × h, in px): the ink of [`SHORT_MAX`]
    /// characters, 1 px of the pressed box on each side, and a 1 px gap
    /// at the right and at the bottom.
    pub const fn cell(self) -> (u8, u8) {
        match self {
            LabelFont::Tiny8 => (18, 8),
            LabelFont::Spleen5x8 => (23, 10),
            LabelFont::Cozette => (27, 12),
        }
    }

    /// The pen advance of one character.
    pub const fn advance(self) -> u8 {
        match self {
            LabelFont::Tiny8 => 4,
            LabelFont::Spleen5x8 => 5,
            LabelFont::Cozette => 6,
        }
    }

    /// The most ink width of `n` printable ASCII characters: 4n − 1 in
    /// Tiny8 (its glyphs are 3 px wide at most), at most 5n in Spleen
    /// 5x8, at most 6n in Cozette. A test checks it against the fonts.
    pub const fn max_width(self, n: usize) -> usize {
        let w = n * self.advance() as usize;
        match self {
            LabelFont::Tiny8 => w.saturating_sub(1),
            LabelFont::Spleen5x8 | LabelFont::Cozette => w,
        }
    }

    /// The ink room of a box: the cell less the gap and the pressed box's
    /// pixel on each side.
    pub const fn ink_room(self) -> usize {
        self.cell().0 as usize - 3
    }

    /// The name, as the configuration tool shows it.
    pub const fn name(self) -> &'static str {
        match self {
            LabelFont::Tiny8 => "Tiny8",
            LabelFont::Spleen5x8 => "Spleen 5x8",
            LabelFont::Cozette => "Cozette",
        }
    }
}

/// The flow grid of a font: its columns and rows of boxes in the label
/// area. The same in every theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Grid {
    pub cols: u8,
    pub rows: u8,
    pub cell_w: u8,
    pub cell_h: u8,
}

impl Grid {
    /// The number of boxes.
    pub const fn cells(&self) -> usize {
        self.cols as usize * self.rows as usize
    }
}

/// The flow grid of `font`: as many boxes as fit in the label area. The
/// last box of a row or a column needs no gap, so a grid of `n` boxes
/// needs `n × cell − 1` px. Tiny8 7 × 4, Spleen 5x8 5 × 3, Cozette 4 × 2.
pub const fn game_grid(font: LabelFont) -> Grid {
    let (cell_w, cell_h) = font.cell();
    let (w, h) = LABEL_AREA;
    let cols = (w as u16 + 1) / cell_w as u16;
    let rows = (h as u16 + 1) / cell_h as u16;
    // Both fit in a u8: at most 129 / 18 and 35 / 8.
    Grid { cols: cols as u8, rows: rows as u8, cell_w, cell_h }
}

/// The signs of a short label, with the capitals, the digits and the
/// space: the ones whose ink stays in the capitals' rows in the three
/// label fonts (a test checks it). Brackets, slashes and quotes are
/// taller, and do not fit a box.
pub const SHORT_SIGNS: &str = "#*+-.:<=>@_~";

/// Whether `b` can be in a short label ([`SHORT_SIGNS`]).
pub fn short_char(b: u8) -> bool {
    b.is_ascii_uppercase() || b.is_ascii_digit() || b == b' ' || SHORT_SIGNS.as_bytes().contains(&b)
}

/// Whether `short` is 1 to [`SHORT_MAX`] characters of a short label
/// ([`short_char`]) whose ink fits in a box of `font`.
pub fn short_label_fits(font: LabelFont, short: &str) -> bool {
    let n = short.len();
    (1..=SHORT_MAX).contains(&n) && short.bytes().all(short_char) && font.max_width(n) <= font.ink_room()
}

fn printable(b: u8) -> bool {
    (0x20..=0x7E).contains(&b)
}

/// A box's top-left pixel in the label area.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Pos {
    pub x: u8,
    pub y: u8,
}

/// Where an action shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Place {
    /// On the screen, where the flow puts it: the profile gives no position.
    Flow,
    /// On the screen, at this position.
    At(Pos),
    /// In the input history only, not on the screen (for example Map or
    /// Pause). Its long label is the only text that the pad shows for it.
    HistoryOnly,
}

/// One action of a game profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Action<'a> {
    /// The input that gives the action: none for an action that never
    /// shows as pressed. The profile data's numbering: 0 to 31 a button
    /// (bit *n* of the history's buttons), [`INPUT_DPAD`] + *d* the
    /// direction of D-pad bit *d* (up, down, left, right).
    pub input: Option<u8>,
    pub place: Place,
    /// 1 to 4 printable ASCII characters, no small letters. It can be
    /// empty for a [`Place::HistoryOnly`] action.
    pub short: &'a str,
    /// At most 16 printable ASCII characters. Required for a
    /// [`Place::HistoryOnly`] action.
    pub long: &'a str,
}

/// Why the pad refuses a profile's actions. The numbers are indexes in
/// the action list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LabelError {
    /// More than [`MAX_ACTIONS`] actions in all.
    TooMany,
    /// More than [`MAX_ON_SCREEN`] actions on the screen.
    TooManyOnScreen,
    /// The flow in the profile's font has fewer boxes than the actions
    /// on the screen.
    NoRoom,
    /// The actions have positions but the profile names no font.
    NoFont,
    /// A label has a byte that is not printable ASCII.
    NotAscii(u8),
    /// A short label has a small letter.
    NotCapital(u8),
    /// A short label has a sign that is taller than the capitals: not
    /// one of [`SHORT_SIGNS`].
    TooTall(u8),
    /// A short label is longer than [`SHORT_MAX`], or wider than its box.
    TooWide(u8),
    /// An action on the screen has an empty short label.
    NoShort(u8),
    /// A long label is longer than [`LONG_MAX`].
    LongTooLong(u8),
    /// A history-only action has an empty long label.
    NoLong(u8),
    /// Some actions have positions and this one, on the screen, has none.
    NoPosition(u8),
    /// The box is not fully inside the label area.
    OutOfArea(u8),
    /// Two boxes share a pixel.
    Overlap(u8, u8),
    /// Two actions have the same input.
    SameInput(u8, u8),
}

/// The flow font for `n` actions on the screen: the largest font whose
/// grid has a box for each one. `None` above [`MAX_ON_SCREEN`].
pub fn flow_font(n: usize) -> Option<(LabelFont, Grid)> {
    LabelFont::ALL.into_iter().rev().map(|f| (f, game_grid(f))).find(|(_, g)| g.cells() >= n)
}

/// The flow position of the `k`-th of `n` actions on the screen in
/// `grid`: the boxes in list order, row by row, from left to right. The
/// rows and the columns in use are centred in the label area.
pub fn flow_pos(grid: Grid, n: usize, k: usize) -> Pos {
    let cols = usize::from(grid.cols.max(1));
    let (cw, ch) = (usize::from(grid.cell_w), usize::from(grid.cell_h));
    let (used_cols, used_rows) = (n.min(cols), n.div_ceil(cols));
    let (w, h) = (usize::from(LABEL_AREA.0), usize::from(LABEL_AREA.1));
    let x0 = (w + 1).saturating_sub(used_cols * cw) / 2;
    let y0 = (h + 1).saturating_sub(used_rows * ch) / 2;
    let (x, y) = (x0 + k % cols * cw, y0 + k / cols * ch);
    // Inside the label area (128 × 34) for a box of the grid.
    Pos { x: u8::try_from(x).unwrap_or(u8::MAX), y: u8::try_from(y).unwrap_or(u8::MAX) }
}

/// The font and the box of each action: what [`place`] decides.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Placement {
    pub font: LabelFont,
    pos: [Option<Pos>; MAX_ACTIONS],
    len: u8,
}

impl Placement {
    /// The position of action `i`; none for a history-only action.
    pub fn pos(&self, i: usize) -> Option<Pos> {
        self.pos.get(..usize::from(self.len)).and_then(|p| p.get(i)).copied().flatten()
    }

    /// The number of actions.
    pub fn len(&self) -> usize {
        usize::from(self.len)
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}

/// The checks of one label (design §6.8.8, the labels).
fn check_label(i: u8, a: &Action) -> Result<(), LabelError> {
    if !a.short.bytes().chain(a.long.bytes()).all(printable) {
        return Err(LabelError::NotAscii(i));
    }
    if a.short.bytes().any(|b| b.is_ascii_lowercase()) {
        return Err(LabelError::NotCapital(i));
    }
    if !a.short.bytes().all(short_char) {
        return Err(LabelError::TooTall(i));
    }
    if a.short.len() > SHORT_MAX {
        return Err(LabelError::TooWide(i));
    }
    if a.long.len() > LONG_MAX {
        return Err(LabelError::LongTooLong(i));
    }
    match a.place {
        Place::Flow | Place::At(_) if a.short.is_empty() => Err(LabelError::NoShort(i)),
        Place::HistoryOnly if a.long.is_empty() => Err(LabelError::NoLong(i)),
        Place::Flow | Place::At(_) | Place::HistoryOnly => Ok(()),
    }
}

/// The checks of a profile's actions, and their boxes: the one place
/// that decides. `font` is the profile's font: none for the largest
/// flow font that fits. With positions, the profile must name a font;
/// then every action on the screen has a position (`NoPosition`), each
/// box is inside the label area (`OutOfArea`) and no two boxes share a
/// pixel (`Overlap`). With no positions, the flow places the actions.
/// An input gives at most one action (`SameInput`), on the screen or not.
pub fn place(font: Option<LabelFont>, actions: &[Action]) -> Result<Placement, LabelError> {
    if actions.len() > MAX_ACTIONS {
        return Err(LabelError::TooMany);
    }
    let on_screen = actions.iter().filter(|a| a.place != Place::HistoryOnly).count();
    if on_screen > MAX_ON_SCREEN {
        return Err(LabelError::TooManyOnScreen);
    }
    // At most 32 actions: each index fits in a u8.
    let index = |i: usize| u8::try_from(i).unwrap_or(u8::MAX);
    for (i, a) in actions.iter().enumerate() {
        check_label(index(i), a)?;
    }
    let positioned = actions.iter().any(|a| matches!(a.place, Place::At(_)));
    let mut pos = [None; MAX_ACTIONS];
    let font = if positioned {
        let font = font.ok_or(LabelError::NoFont)?;
        let (cw, ch) = font.cell();
        let (w, h) = LABEL_AREA;
        for (i, a) in actions.iter().enumerate() {
            match a.place {
                Place::Flow => return Err(LabelError::NoPosition(index(i))),
                Place::At(p) => {
                    let inside = u16::from(p.x) + u16::from(cw) <= u16::from(w)
                        && u16::from(p.y) + u16::from(ch) <= u16::from(h);
                    if !inside {
                        return Err(LabelError::OutOfArea(index(i)));
                    }
                    pos[i] = Some(p);
                }
                Place::HistoryOnly => {}
            }
        }
        for i in 0..actions.len() {
            for j in i + 1..actions.len() {
                if let (Some(a), Some(b)) = (pos[i], pos[j])
                    && overlap(a, b, (cw, ch))
                {
                    return Err(LabelError::Overlap(index(i), index(j)));
                }
            }
        }
        font
    } else {
        let (font, grid) = match font {
            None => flow_font(on_screen).ok_or(LabelError::TooManyOnScreen)?,
            Some(f) => (f, game_grid(f)),
        };
        if on_screen > grid.cells() {
            return Err(LabelError::NoRoom);
        }
        let flowed = actions.iter().enumerate().filter(|(_, a)| a.place == Place::Flow);
        for (k, (i, _)) in flowed.enumerate() {
            pos[i] = Some(flow_pos(grid, on_screen, k));
        }
        font
    };
    for (i, a) in actions.iter().enumerate() {
        let Some(input) = a.input else { continue };
        if let Some(j) = actions[i + 1..].iter().position(|b| b.input == Some(input)) {
            return Err(LabelError::SameInput(index(i), index(i + 1 + j)));
        }
    }
    if let Some(i) = actions.iter().position(|a| a.place != Place::HistoryOnly && !short_label_fits(font, a.short)) {
        return Err(LabelError::TooWide(index(i)));
    }
    Ok(Placement { font, pos, len: index(actions.len()) })
}

/// The check alone: [`place`] without its result.
pub fn check_labels(font: Option<LabelFont>, actions: &[Action]) -> Result<(), LabelError> {
    place(font, actions).map(|_| ())
}

/// Whether two boxes of size `cell` share a pixel.
fn overlap(a: Pos, b: Pos, (cw, ch): (u8, u8)) -> bool {
    let apart = |p: u8, q: u8, size: u8| u16::from(p) + u16::from(size) <= u16::from(q);
    !(apart(a.x, b.x, cw) || apart(b.x, a.x, cw) || apart(a.y, b.y, ch) || apart(b.y, a.y, ch))
}

/// The inputs that are pressed: a set of input numbers (0 to 255).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct InputSet([u32; 8]);

impl InputSet {
    pub const EMPTY: InputSet = InputSet([0; 8]);

    /// The inputs 0 to 31 from a mask: bit `i` is input `i`.
    pub const fn from_mask(mask: u32) -> Self {
        InputSet([mask, 0, 0, 0, 0, 0, 0, 0])
    }

    pub fn insert(&mut self, input: u8) {
        self.0[usize::from(input / 32)] |= 1 << (input % 32);
    }

    pub fn contains(&self, input: u8) -> bool {
        self.0[usize::from(input / 32)] >> (input % 32) & 1 == 1
    }
}

/// How long a long name stays still at its start and at its end.
pub const SCROLL_HOLD_MS: u32 = 1500;
/// A long name moves 1 px each 20 ms: 1 px for each frame at 50 Hz.
pub const SCROLL_PX_MS: u32 = 20;

/// The left shift of a long name `elapsed_ms` after it shows, when it is
/// `overflow` px wider than its room: hold the start, move 1 px for each
/// [`SCROLL_PX_MS`] until the end shows, hold the end, then jump back.
/// 0 for a name that fits.
pub fn name_scroll(elapsed_ms: u32, overflow: i32) -> i32 {
    let Ok(over) = u32::try_from(overflow) else { return 0 };
    if over == 0 {
        return 0;
    }
    let travel = over.saturating_mul(SCROLL_PX_MS);
    let period = travel.saturating_add(2 * SCROLL_HOLD_MS);
    let t = elapsed_ms % period;
    let shift = t.saturating_sub(SCROLL_HOLD_MS) / SCROLL_PX_MS;
    // At most `over`, which came from an i32.
    i32::try_from(shift.min(over)).unwrap_or(overflow)
}

/// The side of the bar's game icon in `theme`, in px: 10 where the bar's
/// rows have room for it and a dark row above and below, else 8. The
/// pad never scales an icon: a profile with no icon of this size shows
/// none in this theme.
pub fn icon_side(theme: &Theme) -> u8 {
    let (bar_h, _) = crate::screen::bar_metrics(theme.bar);
    // The bar's rows: the rule (or the gap under an inverted bar) excluded.
    if bar_h - 1 - 2 >= 10 { 10 } else { 8 }
}

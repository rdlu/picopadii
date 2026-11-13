//! The drawing of the game screen (design §6.8.8): the bar (the icon,
//! the name, the mode), the labels in their boxes, and the history band.
//! It needs the three label fonts: the Modern B theme's two, and Tiny8.

use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::Rectangle;
use padii_boards::{Board, Model};

use super::{Action, InputSet, LABEL_AREA, LabelError, LabelFont, Placement, icon_side, name_scroll, place};
use crate::buffer::{Canvas, Clip, FrameBuffer};
use crate::font::{ARROWS, Font};
use crate::history::History;
use crate::names::Names;
use crate::screen::{MainScreen, Title, band, draw_bar_lead};
use crate::themes::Theme;
use crate::{HEIGHT, WIDTH, fonts};

/// The bytes of the 10 × 10 icon and of the 8 × 8 icon: the SSD1306 page
/// layout, a byte for each column of a page (bit 0 on top), page 0 first.
pub const ICON_LARGE_BYTES: usize = 20;
pub const ICON_SMALL_BYTES: usize = 8;

/// The gap between the icon and the name, and between the name and the mode.
const ICON_GAP: i32 = 3;
const MODE_GAP: i32 = 6;
/// The bar's left margin.
const LEFT: i32 = 2;

impl LabelFont {
    /// The font's glyphs.
    pub fn font(self) -> &'static Font {
        match self {
            LabelFont::Tiny8 => &fonts::tiny8::FONT,
            LabelFont::Spleen5x8 => &fonts::spleen_5x8::FONT,
            LabelFont::Cozette => &fonts::cozette::FONT,
        }
    }
}

/// The two game icons of a profile. Either can be absent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GameIcon<'a> {
    pub large: Option<&'a [u8; ICON_LARGE_BYTES]>,
    pub small: Option<&'a [u8; ICON_SMALL_BYTES]>,
}

/// What a game profile gives the screen.
#[derive(Clone, Copy, Debug)]
pub struct GameData<'a> {
    /// The profile's name.
    pub name: &'a str,
    pub icon: GameIcon<'a>,
    /// The profile's label font: none for the flow's choice.
    pub font: Option<LabelFont>,
    pub actions: &'a [Action<'a>],
}

/// What changes from frame to frame.
#[derive(Clone, Copy, Debug)]
pub struct GameFrame<'a> {
    /// The input mode's short name (`Xbox`), at the right of the bar.
    pub mode: &'a str,
    pub pressed: &'a InputSet,
    pub history: &'a History,
    /// The time since the name showed: a long name scrolls ([`name_scroll`]).
    pub name_ms: u32,
}

/// Where the parts of the game screen are in one theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GameLayout {
    /// The bar's rows (the rule, or the gap under an inverted bar, excluded).
    pub bar_rows: i32,
    pub bar_baseline: i32,
    /// The icon's side: 10 or 8 ([`icon_side`]).
    pub icon_side: i32,
    /// The label area ([`super::label_area`]) on the screen, centred in
    /// this theme's free room.
    pub area: Rectangle,
    /// The free room: from the row under the bar's rule to the row above
    /// the history's rule, less one dark row at each rule.
    pub room: Rectangle,
}

/// The game screen of a model, a theme and the history's names. Make it
/// once, then draw each frame.
#[derive(Clone, Debug)]
pub struct GameScreen {
    /// The main screen's history band and fonts. Its history band has
    /// room for the ink of every printable ASCII character: the history
    /// will show the long labels (design §6.8.8).
    pub main: MainScreen,
    pub layout: GameLayout,
}

impl GameScreen {
    pub fn new(board: &'static Board, model: &'static Model, theme: Theme, names: Names) -> Self {
        let mut main = MainScreen::new(board, model, theme, names);
        let small = theme.small;
        let mut ink = main.layout.hist_ink;
        let mut probe = [0u8; 4];
        for c in (' '..='~').chain(ARROWS) {
            let (u, d) = small.ink(c.encode_utf8(&mut probe));
            ink = (ink.0.max(u), ink.1.max(d));
        }
        let (hist_top, hist_baseline) = band(ink, theme.held, HEIGHT);
        let l = &mut main.layout;
        (l.hist_ink, l.hist_top, l.hist_baseline) = (ink, hist_top, hist_baseline);
        let room =
            Rectangle::new(Point::new(0, l.bar_h + 1), Size::new(WIDTH as u32, (hist_top - l.bar_h - 2).max(0) as u32));
        let (aw, ah) = (i32::from(LABEL_AREA.0), i32::from(LABEL_AREA.1));
        let at = room.top_left + Point::new((WIDTH - aw) / 2, (room.size.height as i32 - ah) / 2);
        let layout = GameLayout {
            bar_rows: l.bar_h - 1,
            bar_baseline: l.bar_baseline,
            icon_side: i32::from(icon_side(&theme)),
            area: Rectangle::new(at, Size::new(aw as u32, ah as u32)),
            room,
        };
        GameScreen { main, layout }
    }

    /// The box of a label at `pos` (the cell of its font) on the screen.
    pub fn cell_rect(&self, font: LabelFont, pos: super::Pos) -> Rectangle {
        let (cw, ch) = font.cell();
        let at = self.layout.area.top_left + Point::new(i32::from(pos.x), i32::from(pos.y));
        Rectangle::new(at, Size::new(u32::from(cw), u32::from(ch)))
    }

    /// Redraws the whole screen. `placement` comes from [`place`] with
    /// the same actions.
    pub fn draw<D: Canvas>(
        &self,
        target: &mut D,
        data: &GameData,
        placement: &Placement,
        frame: &GameFrame,
    ) -> Result<(), D::Error> {
        target.clear(BinaryColor::Off)?;
        self.draw_bar(target, data, frame)?;
        self.draw_labels(target, data.actions, placement, frame.pressed)?;
        self.draw_history(target, frame.history, data.actions)
    }

    /// The bar: the icon at the left, the name, the mode at the right.
    pub fn draw_bar<D: Canvas>(&self, target: &mut D, data: &GameData, frame: &GameFrame) -> Result<(), D::Error> {
        let (theme, l) = (&self.main.theme, &self.layout);
        let main = &self.main.layout;
        draw_bar_lead(target, theme, (main.bar_h, main.bar_baseline), Title::new(None, "", false))?;
        let color = if theme.inverted_bar { BinaryColor::Off } else { BinaryColor::On };

        // The icon of this theme's size, centred on the bar's rows.
        let top = (l.bar_rows - l.icon_side) / 2;
        let shown = if l.icon_side == 10 {
            data.icon.large.map(|b| draw_icon(target, b, 10, Point::new(LEFT, top), color)).transpose()?
        } else {
            data.icon.small.map(|b| draw_icon(target, b, 8, Point::new(LEFT, top), color)).transpose()?
        };

        // The mode at the right, in the small font, on the bar's baseline.
        let small = theme.small;
        let (ma, mb) = small.ink_x(frame.mode).unwrap_or((0, 0));
        let mode_x = WIDTH - LEFT - (mb - ma);
        small.draw(target, frame.mode, Point::new(mode_x - ma, l.bar_baseline), color)?;

        // The name, cut before the mode; a long name scrolls.
        let name_x = if shown.is_some() { LEFT + l.icon_side + ICON_GAP } else { LEFT };
        let cut = mode_x - MODE_GAP;
        let end = theme.bar.ink_x(data.name).map_or(0, |(_, b)| b);
        let shift = name_scroll(frame.name_ms, name_x + end - cut);
        if cut <= name_x {
            return Ok(());
        }
        let room = Rectangle::with_corners(Point::new(name_x, 0), Point::new(cut - 1, l.bar_rows - 1));
        let mut clipped = Clip::new(target, room);
        theme.bar.draw(&mut clipped, data.name, Point::new(name_x - shift, l.bar_baseline), color)?;
        Ok(())
    }

    /// The labels in their boxes; a pressed action's box inverted.
    pub fn draw_labels<D: Canvas>(
        &self,
        target: &mut D,
        actions: &[Action],
        placement: &Placement,
        pressed: &InputSet,
    ) -> Result<(), D::Error> {
        let font = placement.font.font();
        for (i, a) in actions.iter().enumerate() {
            let Some(pos) = placement.pos(i) else { continue };
            let cell = self.cell_rect(placement.font, pos);
            let (x, y) = (cell.top_left.x, cell.top_left.y);
            // The box: the cell less its gap.
            let (box_w, box_h) = (cell.size.width as i32 - 1, cell.size.height as i32 - 1);
            let down = a.input.is_some_and(|n| pressed.contains(n));
            if down {
                // Lit with the corners cut.
                let (w, h) = (box_w as u32, box_h as u32);
                target.fill_solid(&Rectangle::new(Point::new(x + 1, y), Size::new(w - 2, h)), BinaryColor::On)?;
                target.fill_solid(&Rectangle::new(Point::new(x, y + 1), Size::new(w, h - 2)), BinaryColor::On)?;
            }
            let (up, below) = font.ink(a.short);
            let (ia, ib) = font.ink_x(a.short).unwrap_or((0, 0));
            let pen = Point::new(x + (box_w - (ib - ia)) / 2 - ia, y + (box_h - (up + below)) / 2 + up);
            let color = if down { BinaryColor::Off } else { BinaryColor::On };
            font.draw(target, a.short, pen, color)?;
        }
        Ok(())
    }

    /// The history band at the bottom, as on the main screen, with the
    /// profile's labels (design §6.8.8, step 4): an input that gives an
    /// action shows its long label (else its short label), a
    /// history-only action's too. The other inputs keep their names. A
    /// direction with an action shows its label in place of the arrow.
    pub fn draw_history<D: Canvas>(
        &self,
        target: &mut D,
        history: &History,
        actions: &[Action],
    ) -> Result<(), D::Error> {
        self.main.draw_history_labelled(target, history, self.main.theme.held, HEIGHT, actions)
    }
}

/// Draws a square icon of `side` px (8 or 10) from its page bytes with
/// its top-left at `at`.
fn draw_icon<D: Canvas>(
    target: &mut D,
    bytes: &[u8],
    side: usize,
    at: Point,
    color: BinaryColor,
) -> Result<(), D::Error> {
    let mut cols = [0u16; 10];
    let mask = (1u16 << side) - 1;
    for (x, c) in cols.iter_mut().enumerate().take(side) {
        let low = u16::from(bytes.get(x).copied().unwrap_or(0));
        let high = u16::from(bytes.get(side + x).copied().unwrap_or(0));
        *c = (low | high << 8) & mask;
    }
    target.blit_columns(at.x, at.y, side as i32, &cols[..side], color)
}

/// The game screen as one frame: [`place`], then [`GameScreen::draw`].
/// The configuration tool's simulator and the pad use the same code.
pub fn render_game(
    board: &'static Board,
    model: &'static Model,
    theme: Theme,
    names: Names,
    data: &GameData,
    frame: &GameFrame,
) -> Result<FrameBuffer, LabelError> {
    let placement = place(data.font, data.actions)?;
    let screen = GameScreen::new(board, model, theme, names);
    let mut fb = FrameBuffer::new();
    match screen.draw(&mut fb, data, &placement, frame) {
        Ok(()) => Ok(fb),
        Err(e) => match e {},
    }
}

//! The game screen's data (design §6.8.8): the three image sections of a
//! profile slot. They are not config records of the settings map: the
//! pad keeps them in a separate flash region (configuration §7.2.1), and
//! the game slot keeps its own in RAM.
//!
//! - **`labels`**: the label font and the actions, a CBOR map
//!   ([`LabelsRecord`]). At most [`MAX_LABELS_LEN`] bytes.
//! - **`screen`**: the two bar icons and the zen logo, a CBOR map
//!   ([`ScreenRecord`]). At most [`MAX_SCREEN_LEN`] bytes.
//! - **`splash`**: the splash, raw: exactly [`SPLASH_LEN`] bytes, the
//!   128 × 64 frame buffer in the SSD1306 page layout. No CBOR.
//!
//! An empty section is "no part". The records here borrow their texts and
//! bytes from the section's bytes: no copy, no allocator.
//!
//! **An action** is a CBOR array, not a map, so that 32 actions with full
//! labels always fit in 1024 bytes (at most 29 bytes each; a map would
//! take up to 34). A reader skips the items after the fifth: a later
//! field goes at the end.
//!
//! **The input of an action** is a logical output of the profile, not a
//! key: `0`–`31` a button ([`Button`] code; `17`–`31` are kept for new
//! buttons), `32`–`35` a D-pad direction (`32` + the [`Direction`]
//! code). The pad finds the keys through the profile's key map, so one
//! action on two keys inverts one box. A number that the pad does not
//! know is kept and never shows as pressed.

use crate::section::CodecError;
use crate::{Button, Direction};
use minicbor::data::Type;
use minicbor::decode::{self, Decoder};
use minicbor::encode::write::{Cursor, EndOfSlice};
use minicbor::encode::{self, Encoder, Write};

/// The largest `labels` section.
pub const MAX_LABELS_LEN: usize = 1024;
/// The largest `screen` section: the three images (284 bytes) and their
/// CBOR map (at most 295 bytes).
pub const MAX_SCREEN_LEN: usize = 320;
/// The `splash` section: the 128 × 64 frame buffer, one bit a pixel.
pub const SPLASH_LEN: usize = 1024;
/// The 10 × 10 bar icon: 10 columns of 2 pages, bit 0 on top.
pub const ICON_10_LEN: usize = 20;
/// The 8 × 8 bar icon: 8 columns of 1 page.
pub const ICON_8_LEN: usize = 8;
/// The 64 × 32 zen logo: 64 columns of 4 pages.
pub const ZEN_LOGO_LEN: usize = 256;
/// The most actions in a `labels` section: on the screen and in the
/// history only (padii-screen's `MAX_ACTIONS`).
pub const MAX_ACTIONS: usize = 32;
/// An action's `x` that marks a history-only action.
pub const HISTORY_ONLY_X: u8 = 0xFF;
/// The first input number of the D-pad directions.
pub const INPUT_DPAD: u8 = 32;

/// The input number of a button.
pub const fn button_input(b: Button) -> u8 {
    b as u8
}

/// The input number of a D-pad direction.
pub const fn dpad_input(d: Direction) -> u8 {
    INPUT_DPAD + d as u8
}

/// One of the three image sections of a slot.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum ImagePart {
    Labels,
    Screen,
    Splash,
}

impl ImagePart {
    /// In the order of the sector and of the section codes.
    pub const ALL: [ImagePart; 3] = [Self::Labels, Self::Screen, Self::Splash];

    /// The largest section of this part.
    pub const fn max_len(self) -> usize {
        match self {
            Self::Labels => MAX_LABELS_LEN,
            Self::Screen => MAX_SCREEN_LEN,
            Self::Splash => SPLASH_LEN,
        }
    }

    /// The name in a field path: `labels[3]`, `game.labels`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Labels => "labels",
            Self::Screen => "screen",
            Self::Splash => "splash",
        }
    }

    /// The index in [`ImagePart::ALL`].
    pub const fn index(self) -> usize {
        match self {
            Self::Labels => 0,
            Self::Screen => 1,
            Self::Splash => 2,
        }
    }
}

/// The label font of a `labels` section (field 1). Not set, or `0`: the
/// flow picks the largest font with room.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum LabelFontCode {
    Tiny8 = 1,
    Spleen5x8 = 2,
    Cozette = 3,
}

impl LabelFontCode {
    pub const ALL: [LabelFontCode; 3] = [Self::Tiny8, Self::Spleen5x8, Self::Cozette];

    pub const fn code(self) -> u8 {
        self as u8
    }

    /// `None` for `0` and for a code this build does not know.
    pub const fn from_code(code: u8) -> Option<Self> {
        match code {
            1 => Some(Self::Tiny8),
            2 => Some(Self::Spleen5x8),
            3 => Some(Self::Cozette),
            _ => None,
        }
    }

    /// The stable key, as in a host's file.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Tiny8 => "tiny8",
            Self::Spleen5x8 => "spleen5x8",
            Self::Cozette => "cozette",
        }
    }
}

/// Where an action shows, from its `x` and `y`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum ActionPlace {
    /// No `x` and no `y`: the flow places it.
    Flow,
    /// The top-left pixel of its box in the label area (128 × 34).
    At { x: u8, y: u8 },
    /// `x` = [`HISTORY_ONLY_X`] and no `y`: in the input history only.
    HistoryOnly,
}

/// One action: `[input, x, y, short, long]`. `null` for an input, an `x`
/// or a `y` that is not set.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub struct ActionRecord<'a> {
    /// The logical output that gives the action (module docs); none for
    /// an action that never shows as pressed.
    pub input: Option<u8>,
    pub x: Option<u8>,
    pub y: Option<u8>,
    /// 0 to 4 bytes: capitals, digits, the space and `#*+-.:<=>@_~`.
    pub short: &'a str,
    /// At most 16 bytes of printable ASCII.
    pub long: &'a str,
}

impl<'a> ActionRecord<'a> {
    /// An action at `place`.
    pub const fn new(input: Option<u8>, place: ActionPlace, short: &'a str, long: &'a str) -> Self {
        let (x, y) = match place {
            ActionPlace::Flow => (None, None),
            ActionPlace::At { x, y } => (Some(x), Some(y)),
            ActionPlace::HistoryOnly => (Some(HISTORY_ONLY_X), None),
        };
        Self { input, x, y, short, long }
    }

    /// Its place; `None` for an `x` with no `y`, a `y` with no `x`, or a
    /// history-only `x` with a `y`.
    pub const fn place(&self) -> Option<ActionPlace> {
        match (self.x, self.y) {
            (None, None) => Some(ActionPlace::Flow),
            (Some(HISTORY_ONLY_X), None) => Some(ActionPlace::HistoryOnly),
            (Some(HISTORY_ONLY_X), Some(_)) | (Some(_), None) | (None, Some(_)) => None,
            (Some(x), Some(y)) => Some(ActionPlace::At { x, y }),
        }
    }
}

/// The `labels` section: `{ 0: schema, 1: font, 2: [* action] }`.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct LabelsRecord<'a> {
    pub schema: Option<u16>,
    /// A [`LabelFontCode`]; not set or `0`: the flow's choice.
    pub font: Option<u8>,
    /// In list order: the flow fills the boxes in this order.
    pub actions: heapless::Vec<ActionRecord<'a>, MAX_ACTIONS>,
}

impl LabelsRecord<'_> {
    /// The font: `Ok(None)` for the flow's choice, `Err(code)` for a code
    /// this build does not know.
    pub const fn font_code(&self) -> Result<Option<LabelFontCode>, u8> {
        match self.font {
            None | Some(0) => Ok(None),
            Some(c) => match LabelFontCode::from_code(c) {
                Some(f) => Ok(Some(f)),
                None => Err(c),
            },
        }
    }
}

/// The `screen` section: `{ 0: schema, 1: icon_10, 2: icon_8, 3: zen_logo }`,
/// each image a byte string of its exact length, in the SSD1306 page
/// layout (a byte for each column of a page, bit 0 on top, page 0 first).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub struct ScreenRecord<'a> {
    pub schema: Option<u16>,
    /// [`ICON_10_LEN`] bytes.
    pub icon_10: Option<&'a [u8]>,
    /// [`ICON_8_LEN`] bytes.
    pub icon_8: Option<&'a [u8]>,
    /// [`ZEN_LOGO_LEN`] bytes.
    pub zen_logo: Option<&'a [u8]>,
}

impl ScreenRecord<'_> {
    /// The name of the first image that is not of its length.
    pub fn bad_image(&self) -> Option<&'static str> {
        let bad = |b: Option<&[u8]>, n| b.is_some_and(|b| b.len() != n);
        if bad(self.icon_10, ICON_10_LEN) {
            Some("icon_10")
        } else if bad(self.icon_8, ICON_8_LEN) {
            Some("icon_8")
        } else if bad(self.zen_logo, ZEN_LOGO_LEN) {
            Some("zen_logo")
        } else {
            None
        }
    }
}

// --- the encoding ---------------------------------------------------------

fn encode_action<W: Write>(a: &ActionRecord<'_>, e: &mut Encoder<W>) -> Result<(), encode::Error<W::Error>> {
    e.array(5)?;
    for v in [a.input, a.x, a.y] {
        match v {
            Some(v) => e.u8(v)?,
            None => e.null()?,
        };
    }
    e.str(a.short)?.str(a.long)?.ok()
}

fn encode_labels_to<W: Write>(r: &LabelsRecord<'_>, e: &mut Encoder<W>) -> Result<(), encode::Error<W::Error>> {
    // The pad's choice of font is no field 1, never a 0 (one form).
    let font = r.font.filter(|&f| f != 0);
    let n = u64::from(r.schema.is_some()) + u64::from(font.is_some()) + u64::from(!r.actions.is_empty());
    e.map(n)?;
    if let Some(s) = r.schema {
        e.u8(0)?.u16(s)?;
    }
    if let Some(f) = font {
        e.u8(1)?.u8(f)?;
    }
    if !r.actions.is_empty() {
        // At most MAX_ACTIONS (32).
        e.u8(2)?.array(r.actions.len() as u64)?;
        for a in &r.actions {
            encode_action(a, e)?;
        }
    }
    Ok(())
}

fn encode_screen_to<W: Write>(r: &ScreenRecord<'_>, e: &mut Encoder<W>) -> Result<(), encode::Error<W::Error>> {
    let images = [(1u8, r.icon_10), (2, r.icon_8), (3, r.zen_logo)];
    let n = u64::from(r.schema.is_some()) + images.iter().filter(|(_, b)| b.is_some()).count() as u64;
    e.map(n)?;
    if let Some(s) = r.schema {
        e.u8(0)?.u16(s)?;
    }
    for (i, b) in images {
        if let Some(b) = b {
            e.u8(i)?.bytes(b)?;
        }
    }
    Ok(())
}

fn encode_with<F>(buf: &mut [u8], f: F) -> Result<usize, CodecError>
where
    F: FnOnce(&mut Encoder<Cursor<&mut [u8]>>) -> Result<(), encode::Error<EndOfSlice>>,
{
    let mut e = Encoder::new(Cursor::new(buf));
    f(&mut e).map_err(|_| CodecError::BufferTooSmall)?;
    Ok(e.into_writer().position())
}

/// Encodes a `labels` section into `buf`; returns the length. Check it
/// against [`MAX_LABELS_LEN`]: the pad refuses a longer one.
pub fn encode_labels(r: &LabelsRecord<'_>, buf: &mut [u8]) -> Result<usize, CodecError> {
    encode_with(buf, |e| encode_labels_to(r, e))
}

/// Encodes a `screen` section into `buf`; returns the length.
pub fn encode_screen(r: &ScreenRecord<'_>, buf: &mut [u8]) -> Result<usize, CodecError> {
    encode_with(buf, |e| encode_screen_to(r, e))
}

/// A definite length, or an error.
fn definite(n: Option<u64>) -> Result<u64, decode::Error> {
    n.ok_or_else(|| decode::Error::message("a length that is not definite"))
}

fn opt_u8(d: &mut Decoder<'_>) -> Result<Option<u8>, decode::Error> {
    if d.datatype()? == Type::Null {
        d.null()?;
        return Ok(None);
    }
    d.u8().map(Some)
}

fn text<'b>(d: &mut Decoder<'b>) -> Result<&'b str, decode::Error> {
    if d.datatype()? == Type::Null {
        d.null()?;
        return Ok("");
    }
    d.str()
}

fn decode_action<'b>(d: &mut Decoder<'b>) -> Result<ActionRecord<'b>, decode::Error> {
    let n = definite(d.array()?)?;
    if n < 5 {
        return Err(decode::Error::message("an action has fewer than 5 items"));
    }
    let a = ActionRecord { input: opt_u8(d)?, x: opt_u8(d)?, y: opt_u8(d)?, short: text(d)?, long: text(d)? };
    for _ in 5..n {
        d.skip()?;
    }
    Ok(a)
}

fn decode_labels_from<'b>(d: &mut Decoder<'b>) -> Result<LabelsRecord<'b>, decode::Error> {
    let mut r = LabelsRecord::default();
    let n = definite(d.map()?)?;
    for _ in 0..n {
        match d.u64()? {
            0 => r.schema = Some(d.u16()?),
            1 => r.font = Some(d.u8()?),
            2 => {
                let k = definite(d.array()?)?;
                for _ in 0..k {
                    let a = decode_action(d)?;
                    r.actions.push(a).map_err(|_| decode::Error::message("more than 32 actions"))?;
                }
            }
            _ => d.skip()?,
        }
    }
    Ok(r)
}

fn decode_screen_from<'b>(d: &mut Decoder<'b>) -> Result<ScreenRecord<'b>, decode::Error> {
    let mut r = ScreenRecord::default();
    let n = definite(d.map()?)?;
    for _ in 0..n {
        match d.u64()? {
            0 => r.schema = Some(d.u16()?),
            1 => r.icon_10 = Some(d.bytes()?),
            2 => r.icon_8 = Some(d.bytes()?),
            3 => r.zen_logo = Some(d.bytes()?),
            _ => d.skip()?,
        }
    }
    Ok(r)
}

fn decode_all<'b, T>(
    bytes: &'b [u8],
    max: usize,
    f: impl FnOnce(&mut Decoder<'b>) -> Result<T, decode::Error>,
) -> Result<T, CodecError> {
    if bytes.len() > max {
        return Err(CodecError::TooLarge);
    }
    let mut d = Decoder::new(bytes);
    let r = f(&mut d).map_err(CodecError::Decode)?;
    if d.position() != bytes.len() {
        return Err(CodecError::TrailingBytes);
    }
    Ok(r)
}

/// Decodes a `labels` section (all of `bytes`, at most
/// [`MAX_LABELS_LEN`]). It does not check the labels: padii-screen's
/// `check_labels` does.
pub fn decode_labels(bytes: &[u8]) -> Result<LabelsRecord<'_>, CodecError> {
    decode_all(bytes, MAX_LABELS_LEN, decode_labels_from)
}

/// Decodes a `screen` section (all of `bytes`, at most
/// [`MAX_SCREEN_LEN`]). [`ScreenRecord::bad_image`] checks the lengths.
pub fn decode_screen(bytes: &[u8]) -> Result<ScreenRecord<'_>, CodecError> {
    decode_all(bytes, MAX_SCREEN_LEN, decode_screen_from)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn worst_action(input: u8, place: ActionPlace) -> ActionRecord<'static> {
        ActionRecord::new(Some(input), place, "WXYZ", "abcdefghijklmnop")
    }

    /// 28 actions on the screen and 4 history-only ones, every field at
    /// its longest encoding, fit in [`MAX_LABELS_LEN`].
    #[test]
    fn the_largest_labels_fit() {
        let mut r = LabelsRecord { schema: Some(u16::MAX), font: Some(u8::MAX), actions: heapless::Vec::new() };
        for i in 0..28u8 {
            r.actions.push(worst_action(200 + i, ActionPlace::At { x: 100, y: 30 })).unwrap();
        }
        for i in 0..4u8 {
            r.actions.push(worst_action(240 + i, ActionPlace::HistoryOnly)).unwrap();
        }
        let mut buf = [0u8; 2048];
        let n = encode_labels(&r, &mut buf).unwrap();
        assert!(n <= MAX_LABELS_LEN, "{n} bytes");
        assert_eq!(decode_labels(&buf[..n]).unwrap(), r);
    }

    #[test]
    fn the_largest_screen_fits() {
        let (a, b, c) = ([1u8; ICON_10_LEN], [2u8; ICON_8_LEN], [3u8; ZEN_LOGO_LEN]);
        let r = ScreenRecord { schema: Some(u16::MAX), icon_10: Some(&a), icon_8: Some(&b), zen_logo: Some(&c) };
        let mut buf = [0u8; 512];
        let n = encode_screen(&r, &mut buf).unwrap();
        assert!(n <= MAX_SCREEN_LEN, "{n} bytes");
        assert_eq!(decode_screen(&buf[..n]).unwrap(), r);
        assert_eq!(r.bad_image(), None);
        let short = ScreenRecord { icon_8: Some(&a), ..r };
        assert_eq!(short.bad_image(), Some("icon_8"));
    }

    #[test]
    fn the_place_of_an_action() {
        let at = |x, y| ActionRecord { x, y, ..ActionRecord::default() }.place();
        assert_eq!(at(None, None), Some(ActionPlace::Flow));
        assert_eq!(at(Some(3), Some(4)), Some(ActionPlace::At { x: 3, y: 4 }));
        assert_eq!(at(Some(HISTORY_ONLY_X), None), Some(ActionPlace::HistoryOnly));
        assert_eq!(at(Some(HISTORY_ONLY_X), Some(0)), None);
        assert_eq!(at(Some(3), None), None);
        assert_eq!(at(None, Some(3)), None);
        for p in [ActionPlace::Flow, ActionPlace::At { x: 0, y: 33 }, ActionPlace::HistoryOnly] {
            assert_eq!(ActionRecord::new(None, p, "", "").place(), Some(p));
        }
    }

    /// A reader skips an action's items after the fifth and an unknown
    /// field of the map.
    #[test]
    fn later_items_and_fields_are_skipped() {
        // {2: [[0, null, null, "JUMP", "Jump", 9]], 7: 1}
        let bytes = [
            0xA2, 0x02, 0x81, 0x86, 0x00, 0xF6, 0xF6, 0x64, b'J', b'U', b'M', b'P', 0x64, b'J', b'u', b'm', b'p', 0x09,
            0x07, 0x01,
        ];
        let r = decode_labels(&bytes).unwrap();
        assert_eq!(r.actions[0], ActionRecord::new(Some(0), ActionPlace::Flow, "JUMP", "Jump"));
    }

    #[test]
    fn more_than_32_actions_do_not_decode() {
        let mut buf = [0u8; 2048];
        let mut e = Encoder::new(Cursor::new(&mut buf[..]));
        e.map(1).unwrap().u8(2).unwrap().array(33).unwrap();
        for _ in 0..33 {
            encode_action(&ActionRecord::default(), &mut e).unwrap();
        }
        let n = e.into_writer().position();
        assert!(matches!(decode_labels(&buf[..n]), Err(CodecError::Decode(_))));
    }

    #[test]
    fn the_input_numbers() {
        assert_eq!(button_input(Button::South), 0);
        assert_eq!(button_input(Button::Gripr), 16);
        assert_eq!(dpad_input(Direction::Up), 32);
        assert_eq!(dpad_input(Direction::Right), 35);
    }

    #[test]
    fn the_font_codes() {
        let font = |f| LabelsRecord { font: f, ..LabelsRecord::default() }.font_code();
        assert_eq!(font(None), Ok(None));
        assert_eq!(font(Some(0)), Ok(None));
        assert_eq!(font(Some(3)), Ok(Some(LabelFontCode::Cozette)));
        assert_eq!(font(Some(4)), Err(4));
    }
}

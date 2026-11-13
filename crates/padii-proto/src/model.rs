//! The model data (design §8.10): what a host needs to draw the pad with
//! no board file. The bytes of `GetSection(Model)`, read in parts.
//!
//! [`ModelData`] is the decoded form (a host). [`ModelView`] encodes the
//! same bytes straight from padii-boards' consts, with no list in RAM (the
//! firmware). A test checks that the two agree.

use crate::list::List;
use minicbor::encode::{self, Encoder, Write};
use minicbor::{Decode, Encode};
use padii_boards::{Board, Face, Model, Shape, Size, Status};
use padii_config::codes::lenient;
use padii_config::crc::Crc32;

/// The most keys in [`ModelData`].
pub const MAX_MODEL_KEYS: usize = 48;

/// The longest model data of any model in padii-boards (the `sizes` test
/// checks it).
pub const MAX_MODEL_DATA_LEN: usize = 2048;

/// How sure the data is (padii-boards' `Status`, design §6.7).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(index_only)]
pub enum Source {
    #[n(0)]
    Measured,
    #[n(1)]
    Verified,
    #[n(2)]
    Unverified,
}

impl From<Status> for Source {
    fn from(s: Status) -> Self {
        match s {
            Status::Measured => Self::Measured,
            Status::Verified => Self::Verified,
            Status::Unverified => Self::Unverified,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(index_only)]
pub enum FaceCode {
    #[n(0)]
    Top,
    #[n(1)]
    Front,
    #[n(2)]
    Side,
}

impl From<Face> for FaceCode {
    fn from(f: Face) -> Self {
        match f {
            Face::Top => Self::Top,
            Face::Front => Self::Front,
            Face::Side => Self::Side,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(index_only)]
pub enum SizeCode {
    #[n(0)]
    Large,
    #[n(1)]
    Small,
    #[n(2)]
    Jumbo,
}

impl From<Size> for SizeCode {
    fn from(s: Size) -> Self {
        match s {
            Size::Large => Self::Large,
            Size::Small => Self::Small,
            Size::Jumbo => Self::Jumbo,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(index_only)]
pub enum ShapeCode {
    #[n(0)]
    Round,
    #[n(1)]
    Pill,
}

/// The outline of a key that is not round (padii-boards' `Shape`). The
/// key's size stays its diameter; for a pill it is the width.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(map)]
pub struct ShapeData {
    /// Not set: a kind from a newer pad. Draw the key round.
    #[n(0)]
    #[cbor(decode_with = "lenient")]
    pub kind: Option<ShapeCode>,
    /// A pill: from end to end along the long axis, in tenths of a mm.
    #[n(1)]
    pub length: Option<u16>,
    /// A pill: the long axis, in degrees from the x axis (0 to 179),
    /// clockwise as seen from above (y goes down).
    #[n(2)]
    pub angle: Option<u16>,
}

impl ShapeData {
    /// `None` for a round key: the field is not written.
    pub const fn of(s: Shape) -> Option<Self> {
        match s {
            Shape::Round => None,
            Shape::Pill { length, angle } => {
                Some(Self { kind: Some(ShapeCode::Pill), length: Some(length), angle: Some(angle) })
            }
        }
    }
}

/// The labels printed on a key, per platform; not set: no print.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct LabelsData<'a> {
    #[b(0)]
    pub xbox: Option<&'a str>,
    #[b(1)]
    pub ps: Option<&'a str>,
    #[b(2)]
    pub switch: Option<&'a str>,
}

/// One key. Positions and sizes in tenths of a mm, the key's centre on
/// its face, origin top left.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(map)]
pub struct KeyData<'a> {
    /// The key ID (the bit in `InputState::keys`, the key in a key map).
    #[n(0)]
    pub id: u8,
    /// The board's name of the key (`b1`, `l3b`).
    #[b(1)]
    pub name: &'a str,
    #[n(2)]
    #[cbor(decode_with = "lenient")]
    pub face: Option<FaceCode>,
    #[n(3)]
    pub x: u16,
    #[n(4)]
    pub y: u16,
    #[n(5)]
    #[cbor(decode_with = "lenient")]
    pub size: Option<SizeCode>,
    /// The LED indexes under the key.
    #[b(6)]
    #[cbor(with = "minicbor::bytes")]
    pub leds: &'a [u8],
    #[b(7)]
    pub labels: LabelsData<'a>,
    /// Not set: round.
    #[n(8)]
    pub shape: Option<ShapeData>,
}

/// The model data.
#[derive(Clone, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(map)]
pub struct ModelData<'a> {
    #[b(0)]
    pub id: &'a str,
    #[b(1)]
    pub name: &'a str,
    /// The weakest status of the model file.
    #[n(2)]
    #[cbor(decode_with = "lenient")]
    pub source: Option<Source>,
    /// The top face, in tenths of a mm.
    #[n(3)]
    pub plate_width: u16,
    #[n(4)]
    pub plate_height: u16,
    /// Key diameters, in tenths of a mm.
    #[n(5)]
    pub large: u16,
    #[n(6)]
    pub small: u16,
    #[n(7)]
    pub jumbo: Option<u16>,
    /// In the model file's order.
    #[b(8)]
    pub keys: List<KeyData<'a>, MAX_MODEL_KEYS>,
    /// The Fn key's ID (configuration §7.4). Not set: the model has no
    /// Fn key, and the menu opens with the fallback combo.
    #[n(9)]
    pub fn_key: Option<u8>,
}

/// A model of a board, encoded as [`ModelData`] with no list in RAM.
#[derive(Clone, Copy)]
pub struct ModelView<'a> {
    pub board: &'a Board,
    pub model: &'a Model,
}

impl<'a> ModelView<'a> {
    pub const fn new(board: &'a Board, model: &'a Model) -> Self {
        Self { board, model }
    }

    fn key(&self, k: &'a padii_boards::Key) -> KeyData<'a> {
        KeyData {
            id: k.id.0,
            name: self.board.input(k.id).map_or("", |i| i.name),
            face: Some(k.face.into()),
            x: k.x,
            y: k.y,
            size: Some(k.size.into()),
            leds: k.leds,
            labels: LabelsData { xbox: k.labels.xbox, ps: k.labels.ps, switch: k.labels.switch },
            shape: ShapeData::of(k.shape),
        }
    }

    /// The decoded form (a host test, a host tool).
    pub fn data(&self) -> ModelData<'a> {
        let m = self.model;
        let mut keys = List::new();
        for k in m.keys.iter().take(MAX_MODEL_KEYS) {
            let _ = keys.push(self.key(k));
        }
        ModelData {
            id: m.id,
            name: m.name,
            source: Some(m.status.overall().into()),
            plate_width: m.plate_width,
            plate_height: m.plate_height,
            large: m.large,
            small: m.small,
            jumbo: m.jumbo,
            keys,
            fn_key: m.fn_key.map(|k| k.0),
        }
    }
}

impl<C> Encode<C> for ModelView<'_> {
    /// The same bytes as the derived encoding of [`ModelData`]: a map of
    /// the fields that are set, in index order.
    fn encode<W: Write>(&self, e: &mut Encoder<W>, ctx: &mut C) -> Result<(), encode::Error<W::Error>> {
        let m = self.model;
        e.map(8 + u64::from(m.jumbo.is_some()) + u64::from(m.fn_key.is_some()))?;
        e.u8(0)?.str(m.id)?;
        e.u8(1)?.str(m.name)?;
        e.u8(2)?;
        Source::from(m.status.overall()).encode(e, ctx)?;
        e.u8(3)?.u16(m.plate_width)?;
        e.u8(4)?.u16(m.plate_height)?;
        e.u8(5)?.u16(m.large)?;
        e.u8(6)?.u16(m.small)?;
        if let Some(j) = m.jumbo {
            e.u8(7)?.u16(j)?;
        }
        let n = m.keys.len().min(MAX_MODEL_KEYS);
        e.u8(8)?.array(n as u64)?;
        for k in &m.keys[..n] {
            self.key(k).encode(e, ctx)?;
        }
        if let Some(k) = m.fn_key {
            e.u8(9)?.u8(k.0)?;
        }
        Ok(())
    }
}

/// The model hash in `Hello`: the CRC-32 of the model data's bytes.
pub fn model_hash(board: &Board, model: &Model) -> u32 {
    let mut crc = Crc32::new();
    match minicbor::encode(ModelView::new(board, model), &mut crc) {
        Ok(()) => crc.finish(),
        Err(e) => match e.into_write() {
            Some(never) => match never {},
            // Nothing in the model data fails to encode.
            None => 0,
        },
    }
}

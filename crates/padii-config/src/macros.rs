//! The macros of one profile slot (design §7.1.1, decision 2026-11-10):
//! the section `macros[n]` of a stored slot and `game.macros` of the
//! game slot ([`MacrosRecord`]).
//!
//! A macro is a list of [`Step`]s. The key action `[11, i]`
//! ([`KeyAction::Macro`](crate::KeyAction::Macro)) in the key map or the
//! shift layer starts macro *i* of the profile. An index with no macro
//! does nothing.
//!
//! - **Play**: a macro plays one time. With `repeat`, it plays again
//!   while its key stays down, and stops at the end of the step in which
//!   the key goes up.
//! - **A press during play** (`again`, [`Again`]): `ignore`, the default,
//!   does nothing; `queue` keeps one press, and the macro plays again at
//!   its end. With `repeat`, the pad ignores `again`.
//!
//! **CBOR**: `{0: schema, 1: [* macro / null]}`. The index in the list is
//! the macro's index; `null` is an index with no macro. A macro is a map
//! `{0: [+ step], ? 1: true, ? 2: again, ? 3: name}`: `repeat` is written
//! only when it is on, `again` only when it is not `ignore`, `name`
//! (2026-11-11, at most [`MACRO_NAME_LEN`] bytes) only when it is not
//! empty. A reader skips an unknown field of either map. An encoder leaves out the `null`s at the
//! end of the list, and the list when it has no macro.
//!
//! **The limits** ([`MAX_MACROS_LEN`] is the one that counts): at most
//! [`MAX_MACROS`] macros, [`MAX_MACRO_STEPS`] steps in all, and
//! [`MAX_MACROS_LEN`] bytes. The shortest step is 4 bytes, so the bytes
//! stop a section before the step count can (a test).
//!
//! The record is not a map of `Option` fields as the other records: it
//! is checked, not resolved ([`MacrosRecord::check`]), and the pad keeps
//! its bytes as the canonical encoding of the decoded record.

use crate::section::CodecError;
use crate::step::{Step, StepError};
use crate::{MACRO_NAME_LEN, MAX_MACRO_STEPS, MAX_MACROS, MAX_MACROS_LEN, SCHEMA_VERSION};
use core::fmt;
use minicbor::data::Type;
use minicbor::decode::{self, Decoder};
use minicbor::encode::{self, Encoder, Write};
use minicbor::{Decode, Encode};

/// What a press of a macro's key does while the macro plays.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(index_only)]
pub enum Again {
    /// No effect (the default: not on the wire).
    #[default]
    #[n(0)]
    Ignore,
    /// The pad keeps one press: the macro plays again at once when it
    /// ends. A further press while one waits is dropped.
    #[n(1)]
    Queue,
}

impl Again {
    pub const ALL: [Again; 2] = [Self::Ignore, Self::Queue];

    pub const fn code(self) -> u8 {
        self as u8
    }

    /// `None` for a code that this build does not know.
    pub const fn from_code(code: u8) -> Option<Self> {
        match code {
            0 => Some(Self::Ignore),
            1 => Some(Self::Queue),
            _ => None,
        }
    }

    /// The stable key ([`crate::keyed`]).
    pub const fn key(self) -> &'static str {
        match self {
            Self::Ignore => "ignore",
            Self::Queue => "queue",
        }
    }
}

/// One macro, as the record holds it: its steps and its settings.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Macro<'a> {
    pub steps: &'a [Step],
    /// Plays again while the key stays down.
    pub repeat: bool,
    /// An [`Again`] code. A code that this build does not know is kept,
    /// refused by the check of a write, and plays as `ignore`.
    pub again: u8,
    /// The macro's name (field 3, 2026-11-11): at most
    /// [`MACRO_NAME_LEN`] bytes; empty: no name. The pad shows it where
    /// it shows the macro (the history, the game screen's labels).
    pub name: &'a str,
}

impl<'a> Macro<'a> {
    /// A macro that plays `steps` one time, with the defaults.
    pub const fn once(steps: &'a [Step]) -> Self {
        Self { steps, repeat: false, again: Again::Ignore.code(), name: "" }
    }

    /// The `again` setting as the pad plays it: an unknown code is
    /// `ignore`.
    pub const fn again(&self) -> Again {
        match Again::from_code(self.again) {
            Some(a) => a,
            None => Again::Ignore,
        }
    }
}

/// A macro's place in the record's step list.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Entry {
    first: u8,
    len: u8,
    repeat: bool,
    again: u8,
    name: heapless::String<MACRO_NAME_LEN>,
}

/// The record is full.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Full {
    /// More than [`MAX_MACROS`] macros.
    Macros,
    /// More than [`MAX_MACRO_STEPS`] steps in all.
    Steps,
    /// A name longer than [`MACRO_NAME_LEN`] bytes (2026-11-11).
    Name,
}

/// Why a record does not pass the check of a write.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MacroError {
    /// The macro's index.
    pub index: u8,
    /// The step's index in the macro, for an error in a step.
    pub step: Option<u8>,
    pub kind: MacroErrorKind,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MacroErrorKind {
    /// A macro with no step.
    NoSteps,
    /// An `again` code that this build does not know.
    UnknownAgain(u8),
    /// A step that is not valid.
    Step(StepError),
}

impl fmt::Display for MacroError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.kind {
            MacroErrorKind::NoSteps => f.write_str("a macro with no step"),
            MacroErrorKind::UnknownAgain(c) => write!(f, "again: code {c} not known"),
            MacroErrorKind::Step(StepError::UnknownButton) => f.write_str("buttons: an input not known"),
            MacroErrorKind::Step(StepError::UnknownDirection) => f.write_str("dpad: an input not known"),
            MacroErrorKind::Step(StepError::ZeroHold) => f.write_str("hold: out of range (1–65535)"),
        }
    }
}

/// The macros of one profile slot.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct MacrosRecord {
    pub schema: Option<u16>,
    /// One entry for each index; `None`: no macro there.
    entries: heapless::Vec<Option<Entry>, MAX_MACROS>,
    /// The steps of all the macros, macro after macro.
    steps: heapless::Vec<Step, MAX_MACRO_STEPS>,
}

impl Default for MacrosRecord {
    fn default() -> Self {
        Self::new()
    }
}

impl MacrosRecord {
    /// No macro, with this build's schema version.
    pub const fn new() -> Self {
        Self { schema: Some(SCHEMA_VERSION), entries: heapless::Vec::new(), steps: heapless::Vec::new() }
    }

    /// Adds the next index: a macro, or `None` for an index with none.
    pub fn push(&mut self, m: Option<Macro<'_>>) -> Result<(), Full> {
        if self.entries.is_full() {
            return Err(Full::Macros);
        }
        let entry = match m {
            None => None,
            Some(m) => {
                if self.steps.len() + m.steps.len() > MAX_MACRO_STEPS {
                    return Err(Full::Steps);
                }
                let name = heapless::String::try_from(m.name).map_err(|_| Full::Name)?;
                // Both below MAX_MACRO_STEPS (128): they fit a u8.
                #[allow(clippy::cast_possible_truncation, reason = "at most MAX_MACRO_STEPS, 128")]
                let e = Entry {
                    first: self.steps.len() as u8,
                    len: m.steps.len() as u8,
                    repeat: m.repeat,
                    again: m.again,
                    name,
                };
                let _ = self.steps.extend_from_slice(m.steps);
                Some(e)
            }
        };
        let _ = self.entries.push(entry);
        Ok(())
    }

    /// The macro at `index`; `None` for an index with no macro.
    pub fn get(&self, index: usize) -> Option<Macro<'_>> {
        let e = self.entries.get(index)?.as_ref()?;
        let steps = self.steps.get(usize::from(e.first)..usize::from(e.first) + usize::from(e.len))?;
        Some(Macro { steps, repeat: e.repeat, again: e.again, name: e.name.as_str() })
    }

    /// The number of indexes in the list (with the ones that hold no
    /// macro).
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// No index holds a macro.
    pub fn is_empty(&self) -> bool {
        self.entries.iter().all(Option::is_none)
    }

    /// The macros by index (`None`: no macro at that index).
    pub fn iter(&self) -> impl Iterator<Item = Option<Macro<'_>>> + '_ {
        (0..self.entries.len()).map(|i| self.get(i))
    }

    /// The steps of all the macros.
    pub fn step_count(&self) -> usize {
        self.steps.len()
    }

    /// The check of a write over the channel: each macro has a step, each
    /// step passes [`Step::check`], and each `again` code is known. A
    /// stored record is not checked again.
    pub fn check(&self) -> Result<(), MacroError> {
        for (i, m) in self.iter().enumerate() {
            let Some(m) = m else { continue };
            // At most MAX_MACROS (16) and MAX_MACRO_STEPS (128).
            #[allow(clippy::cast_possible_truncation, reason = "at most 16 macros and 128 steps")]
            let err = |step: Option<usize>, kind| MacroError { index: i as u8, step: step.map(|s| s as u8), kind };
            if m.steps.is_empty() {
                return Err(err(None, MacroErrorKind::NoSteps));
            }
            if Again::from_code(m.again).is_none() {
                return Err(err(None, MacroErrorKind::UnknownAgain(m.again)));
            }
            for (j, s) in m.steps.iter().enumerate() {
                s.check().map_err(|e| err(Some(j), MacroErrorKind::Step(e)))?;
            }
        }
        Ok(())
    }

    /// The macros as the player plays them (design §6.4): `set` is
    /// cleared, then holds each macro of this record. An unknown `again`
    /// code plays as `ignore`. A record that the player cannot hold (it
    /// has the same limits) leaves out what does not fit.
    pub fn to_set(&self, set: &mut padii_core::MacroSet) {
        set.clear();
        for (i, m) in self.iter().enumerate() {
            let Some(m) = m else { continue };
            let steps = m.steps.iter().map(|s| padii_core::MacroStep::new(s.buttons, s.dpad, s.hold_ms, s.wait_ms));
            let _ = set.add(i, steps, m.repeat, m.again() == Again::Queue);
        }
    }

    /// The indexes to write: the list without the `None`s at its end.
    fn written(&self) -> usize {
        self.entries.iter().rposition(Option::is_some).map_or(0, |i| i + 1)
    }
}

fn encode_macro<W: Write>(m: &Macro<'_>, e: &mut Encoder<W>) -> Result<(), encode::Error<W::Error>> {
    let n = 1 + u64::from(m.repeat) + u64::from(m.again != Again::Ignore.code()) + u64::from(!m.name.is_empty());
    e.map(n)?;
    e.u8(0)?.array(m.steps.len() as u64)?;
    for s in m.steps {
        s.encode(e)?;
    }
    if m.repeat {
        e.u8(1)?.bool(true)?;
    }
    if m.again != Again::Ignore.code() {
        e.u8(2)?.u8(m.again)?;
    }
    if !m.name.is_empty() {
        e.u8(3)?.str(m.name)?;
    }
    Ok(())
}

impl MacrosRecord {
    /// The macro list (a section's field 1, a variant's field 3): the
    /// indexes up to the last macro, `null` where none is.
    pub(crate) fn encode_list<W: Write>(&self, e: &mut Encoder<W>) -> Result<(), encode::Error<W::Error>> {
        let written = self.written();
        e.array(written as u64)?;
        for m in self.iter().take(written) {
            match m {
                Some(m) => encode_macro(&m, e)?,
                None => {
                    e.null()?;
                }
            }
        }
        Ok(())
    }

    /// No macro and no schema: the state before a decode.
    pub(crate) fn clear(&mut self) {
        self.schema = None;
        self.entries.clear();
        self.steps.clear();
    }
}

impl<C> Encode<C> for MacrosRecord {
    fn encode<W: Write>(&self, e: &mut Encoder<W>, _: &mut C) -> Result<(), encode::Error<W::Error>> {
        let written = self.written();
        e.map(u64::from(self.schema.is_some()) + u64::from(written > 0))?;
        if let Some(s) = self.schema {
            e.u8(0)?.u16(s)?;
        }
        if written > 0 {
            e.u8(1)?;
            self.encode_list(e)?;
        }
        Ok(())
    }
}

pub(crate) fn definite(n: Option<u64>) -> Result<u64, decode::Error> {
    n.ok_or_else(|| decode::Error::message("a length that is not definite"))
}

/// Reads one macro into `rec`.
fn decode_macro(d: &mut Decoder<'_>, rec: &mut MacrosRecord) -> Result<(), decode::Error> {
    let too_many = || decode::Error::message("more than 128 steps");
    let first = rec.steps.len();
    let (mut repeat, mut again) = (false, Again::Ignore.code());
    let mut name = heapless::String::new();
    let mut seen_steps = false;
    for _ in 0..definite(d.map()?)? {
        match d.u64()? {
            0 if !seen_steps => {
                seen_steps = true;
                for _ in 0..definite(d.array()?)? {
                    rec.steps.push(Step::decode(d)?).map_err(|_| too_many())?;
                }
            }
            0 => return Err(decode::Error::message("a macro with two step lists")),
            1 => repeat = d.bool()?,
            2 => again = d.u8()?,
            3 => {
                let at = d.position();
                name = heapless::String::try_from(d.str()?)
                    .map_err(|_| decode::Error::message("a macro name longer than 12 bytes").at(at))?;
            }
            _ => d.skip()?,
        }
    }
    // Below MAX_MACRO_STEPS (128): a u8.
    #[allow(clippy::cast_possible_truncation, reason = "at most MAX_MACRO_STEPS, 128")]
    let e = Entry { first: first as u8, len: (rec.steps.len() - first) as u8, repeat, again, name };
    rec.entries.push(Some(e)).map_err(|_| decode::Error::message("more than 16 macros"))
}

/// Reads a macro list (a section's field 1, a variant's field 3) into
/// `rec`, after the macros that it holds.
pub(crate) fn decode_list(d: &mut Decoder<'_>, rec: &mut MacrosRecord) -> Result<(), decode::Error> {
    for _ in 0..definite(d.array()?)? {
        if d.datatype()? == Type::Null {
            d.null()?;
            rec.entries.push(None).map_err(|_| decode::Error::message("more than 16 macros"))?;
        } else {
            decode_macro(d, rec)?;
        }
    }
    Ok(())
}

/// Reads one record into `rec`. It clears `rec` first, and makes no copy
/// of the record.
fn decode_into(d: &mut Decoder<'_>, rec: &mut MacrosRecord) -> Result<(), decode::Error> {
    rec.clear();
    let mut seen_list = false;
    for _ in 0..definite(d.map()?)? {
        match d.u64()? {
            0 => rec.schema = Some(d.u16()?),
            1 if !seen_list => {
                seen_list = true;
                decode_list(d, rec)?;
            }
            1 => return Err(decode::Error::message("two macro lists")),
            _ => d.skip()?,
        }
    }
    Ok(())
}

impl<'b, C> Decode<'b, C> for MacrosRecord {
    fn decode(d: &mut Decoder<'b>, _: &mut C) -> Result<Self, decode::Error> {
        let mut rec = Self { schema: None, entries: heapless::Vec::new(), steps: heapless::Vec::new() };
        decode_into(d, &mut rec)?;
        Ok(rec)
    }
}

/// Decodes all of `bytes` into `rec`, with the checks of
/// [`decode_section`], but in place. The record is about 1.6 KB: on a
/// small stack, decode it into a record that lives in a static. Do not
/// return it by value (design §10.9.1). After an error, `rec` holds a
/// part of the bytes.
///
/// [`decode_section`]: crate::decode_section
pub fn decode_macros_into(bytes: &[u8], rec: &mut MacrosRecord) -> Result<(), CodecError> {
    if bytes.len() > MAX_MACROS_LEN {
        return Err(CodecError::TooLarge);
    }
    let mut d = Decoder::new(bytes);
    decode_into(&mut d, rec).map_err(CodecError::Decode)?;
    if d.position() != bytes.len() {
        return Err(CodecError::TrailingBytes);
    }
    Ok(())
}

/// The bytes of `rec` as the pad keeps them: the canonical encoding,
/// with no section when no index holds a macro (`Ok(0)`).
pub fn encode_macros(rec: &MacrosRecord, buf: &mut [u8]) -> Result<usize, CodecError> {
    if rec.is_empty() {
        return Ok(0);
    }
    let n = crate::section::encode_section(rec, buf)?;
    if n > MAX_MACROS_LEN {
        return Err(CodecError::TooLarge);
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode_section;
    use padii_core::{Buttons, Dpad};

    fn step(buttons: u32, dpad: u8, hold_ms: u16, wait_ms: u16) -> Step {
        Step { buttons: Buttons(buttons), dpad: Dpad(dpad), hold_ms, wait_ms }
    }

    fn encoded(rec: &MacrosRecord) -> std::vec::Vec<u8> {
        let mut buf = [0u8; 2048];
        let n = crate::encode_section(rec, &mut buf).unwrap();
        buf[..n].to_vec()
    }

    #[test]
    fn push_get_and_the_trailing_nones() {
        let a = [step(1, 0, 10, 0), step(0, 2, 20, 5)];
        let mut r = MacrosRecord::new();
        r.push(None).unwrap();
        r.push(Some(Macro { repeat: true, ..Macro::once(&a) })).unwrap();
        r.push(None).unwrap();
        assert_eq!(r.len(), 3);
        assert_eq!(r.get(0), None);
        assert_eq!(r.get(1), Some(Macro { repeat: true, ..Macro::once(&a) }));
        assert_eq!(r.get(9), None);
        assert!(!r.is_empty());
        // The None at the end is not written: it reads back as 2 indexes.
        let back: MacrosRecord = decode_section(&encoded(&r)).unwrap();
        assert_eq!(back.len(), 2);
        assert_eq!(back.get(1), r.get(1));
        // No macro at all: no list.
        let mut none = MacrosRecord::new();
        none.push(None).unwrap();
        assert!(none.is_empty());
        assert_eq!(encoded(&none), [0xA1, 0x00, 0x01]);
        let mut buf = [0u8; 16];
        assert_eq!(encode_macros(&none, &mut buf).unwrap(), 0);
    }

    #[test]
    fn the_limits_of_push() {
        let mut r = MacrosRecord::new();
        let s = [step(1, 0, 1, 0); MAX_MACRO_STEPS];
        r.push(Some(Macro::once(&s))).unwrap();
        assert_eq!(r.push(Some(Macro::once(&s[..1]))), Err(Full::Steps));
        for _ in 1..MAX_MACROS {
            r.push(None).unwrap();
        }
        assert_eq!(r.push(None), Err(Full::Macros));
    }

    #[test]
    fn the_check() {
        let good = [step(1, 0, 1, 0)];
        let check = |m: Macro<'_>| {
            let mut r = MacrosRecord::new();
            r.push(None).unwrap();
            r.push(Some(m)).unwrap();
            r.check()
        };
        assert_eq!(check(Macro::once(&good)), Ok(()));
        assert_eq!(check(Macro { again: 1, ..Macro::once(&good) }), Ok(()));
        let e = |step, kind| Err(MacroError { index: 1, step, kind });
        assert_eq!(check(Macro::once(&[])), e(None, MacroErrorKind::NoSteps));
        assert_eq!(check(Macro { again: 2, ..Macro::once(&good) }), e(None, MacroErrorKind::UnknownAgain(2)));
        let bad = [good[0], step(0, 0, 0, 3)];
        assert_eq!(check(Macro::once(&bad)), e(Some(1), MacroErrorKind::Step(StepError::ZeroHold)));
        // An unknown again plays as ignore.
        assert_eq!(Macro { again: 7, ..Macro::once(&good) }.again(), Again::Ignore);
        assert_eq!(Macro { again: 1, ..Macro::once(&good) }.again(), Again::Queue);
    }

    #[test]
    fn unknown_fields_are_skipped_and_bad_shapes_refused() {
        // {0: 1, 1: [{0: [[1, 0, 5]], 9: "x"}], 7: 0}
        let b = [0xA3, 0x00, 0x01, 0x01, 0x81, 0xA2, 0x00, 0x81, 0x83, 0x01, 0x00, 0x05, 0x09, 0x61, b'x', 0x07, 0x00];
        let r: MacrosRecord = decode_section(&b).unwrap();
        assert_eq!(r.get(0), Some(Macro::once(&[step(1, 0, 5, 0)])));
        // 17 entries: {1: [null × 17]}
        let mut b = std::vec![0xA1, 0x01, 0x91];
        b.extend([0xF6; 17]);
        assert!(decode_section::<MacrosRecord>(&b).is_err());
        // Two step lists in one macro: {1: [{0: [], 0: []}]}
        let b = [0xA1, 0x01, 0x81, 0xA2, 0x00, 0x80, 0x00, 0x80];
        assert!(decode_section::<MacrosRecord>(&b).is_err());
    }

    /// The decode in place gives the record of `decode_section`, with
    /// nothing of the record that was there before, and the same errors.
    #[test]
    fn decode_into_is_decode_section_in_place() {
        let mut old = MacrosRecord::new();
        for _ in 0..MAX_MACROS {
            old.push(Some(Macro::once(&[step(2, 0, 9, 0); 8]))).unwrap();
        }
        // {0: 1, 1: [{0: [[1, 0, 5]], 9: "x"}], 7: 0}
        let b = [0xA3, 0x00, 0x01, 0x01, 0x81, 0xA2, 0x00, 0x81, 0x83, 0x01, 0x00, 0x05, 0x09, 0x61, b'x', 0x07, 0x00];
        let mut r = old.clone();
        decode_macros_into(&b, &mut r).unwrap();
        assert_eq!(r, decode_section::<MacrosRecord>(&b).unwrap());
        assert_eq!((r.len(), r.step_count()), (1, 1));
        // A record with no schema field has none after the decode.
        let mut r = old.clone();
        decode_macros_into(&[0xA0], &mut r).unwrap();
        assert_eq!(r, decode_section::<MacrosRecord>(&[0xA0]).unwrap());
        assert_eq!(r.schema, None);
        // The errors: bytes after the record, too many bytes, a bad shape.
        let mut tail = b.to_vec();
        tail.push(0x00);
        assert!(matches!(decode_macros_into(&tail, &mut r), Err(CodecError::TrailingBytes)));
        let long = std::vec![0u8; MAX_MACROS_LEN + 1];
        assert!(matches!(decode_macros_into(&long, &mut r), Err(CodecError::TooLarge)));
        assert!(matches!(decode_macros_into(&[0x01], &mut r), Err(CodecError::Decode(_))));
    }

    /// The bytes stop a section before the step count: a section of
    /// MAX_MACROS_LEN bytes holds fewer than MAX_MACRO_STEPS of the
    /// shortest steps.
    #[test]
    fn the_bytes_bind_before_the_steps() {
        let s = [step(0, 0, 1, 0); MAX_MACRO_STEPS];
        let mut r = MacrosRecord::new();
        r.push(Some(Macro::once(&s))).unwrap();
        // {0: 1, 1: [{0: [128 × [0, 0, 1]]}]}: the map head and field 0
        // (3), field 1's key and array head (2), the macro's map head and
        // key (2), the step array head (2), 4 bytes for each step.
        assert_eq!(encoded(&r).len(), 3 + 2 + 2 + 2 + 4 * 128);
        assert!(encoded(&r).len() > MAX_MACROS_LEN);
        let mut buf = [0u8; 1024];
        assert!(matches!(encode_macros(&r, &mut buf), Err(CodecError::TooLarge)));
    }
    /// The player's set holds the record's macros at their indexes, with
    /// `repeat` and `again`, and an unknown `again` code as `ignore`.
    #[test]
    fn to_set_gives_the_player_the_macros() {
        let a = [step(1, 0, 10, 5), step(0, 8, 20, 0)];
        let b = [Step::pause(7)];
        let mut r = MacrosRecord::new();
        r.push(None).unwrap();
        r.push(Some(Macro { again: Again::Queue.code(), ..Macro::once(&a) })).unwrap();
        r.push(Some(Macro { repeat: true, again: 9, ..Macro::once(&b) })).unwrap();
        let mut set = padii_core::MacroSet::new();
        set.add(5, [padii_core::MacroStep::new(Buttons(4), Dpad(0), 1, 0)], false, false).unwrap();
        r.to_set(&mut set);
        assert!(set.steps(0).is_empty());
        assert!(set.steps(5).is_empty(), "cleared first");
        let want = |s: &Step| padii_core::MacroStep::new(s.buttons, s.dpad, s.hold_ms, s.wait_ms);
        assert_eq!(set.steps(1), &[want(&a[0]), want(&a[1])]);
        assert_eq!(set.steps(2), &[want(&b[0])]);
        assert_eq!((set.steps(1)[1].dpad(), set.steps(1)[1].hold_ms()), (Dpad::RIGHT, 20));
    }
}

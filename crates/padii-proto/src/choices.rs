//! The pad's choice lists (owner, 2026-10-29: the pad describes its
//! choices): what `ListChoices` answers, from padii-config's tables. A
//! host builds its menus from the reply, so a new rumble effect or
//! colour is a firmware change only.

use crate::list::List;
use crate::msg::{ChoiceEntry, ChoiceKind, ChoiceList, ListChoices, MAX_CHOICES, Name};
use padii_config::{RumbleEffect, SolidColour, WireText};

/// The number of entries of kind `kind` (0 for a kind this firmware does
/// not have).
pub const fn total(kind: u8) -> usize {
    match ChoiceKind::from_code(kind) {
        Some(ChoiceKind::RumbleEffects) => RumbleEffect::ALL.len(),
        Some(ChoiceKind::RumbleColours) => SolidColour::ALL.len(),
        None => 0,
    }
}

fn name(s: &str) -> Name {
    // Every name and key in the tables is 16 bytes or fewer (a test).
    WireText::new(s).unwrap_or(WireText::Ok(heapless::String::new()))
}

/// Entry `index` of kind `kind`, in the menu's order.
pub fn entry(kind: u8, index: usize) -> Option<ChoiceEntry> {
    match ChoiceKind::from_code(kind)? {
        ChoiceKind::RumbleEffects => {
            let e = RumbleEffect::ALL.get(index)?;
            Some(ChoiceEntry {
                code: e.code(),
                name: name(e.name()),
                params: Some(e.params()),
                rgb: None,
                colour: e.own_colour().map(SolidColour::code),
                key: name(e.key()),
            })
        }
        ChoiceKind::RumbleColours => {
            let c = SolidColour::ALL.get(index)?;
            Some(ChoiceEntry {
                code: c.code(),
                name: name(c.name()),
                params: None,
                rgb: Some(c.rgb()),
                colour: None,
                key: name(c.key()),
            })
        }
    }
}

/// The reply to `req`: at most [`MAX_CHOICES`] entries from `first` on.
pub fn list(req: ListChoices) -> ChoiceList {
    let total = total(req.kind);
    let first = usize::from(req.first).min(total);
    let mut entries = List::new();
    let mut i = first;
    while i < total && entries.len() < MAX_CHOICES {
        if let Some(e) = entry(req.kind, i) {
            let _ = entries.push(e);
        }
        i += 1;
    }
    ChoiceList {
        kind: req.kind,
        // The tables have fewer than 256 entries (a test).
        total: u8::try_from(total).unwrap_or(u8::MAX),
        entries,
        next: if i < total { u8::try_from(i).ok() } else { None },
    }
}

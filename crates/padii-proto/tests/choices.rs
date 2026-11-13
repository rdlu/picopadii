//! `ListChoices` (2026-10-29): the pad lists the choices padii-config has,
//! paged, with every name and key on the wire; each reply fits a frame.

use padii_config::{RumbleEffect, SolidColour, WireText};
use padii_proto::choices::{entry, list, total};
use padii_proto::*;

fn text(t: &Name) -> &str {
    match t {
        WireText::Ok(s) => s.as_str(),
        WireText::TooLong(_) => panic!("a name or key over 16 bytes"),
    }
}

/// Every entry of `kind`, page by page, as a host reads them.
fn all(kind: u8) -> Vec<ChoiceEntry> {
    let mut out = Vec::new();
    let mut first = 0;
    loop {
        let l = list(ListChoices { kind, first });
        assert!(l.entries.len() <= MAX_CHOICES);
        out.extend(l.entries.iter().cloned());
        match l.next {
            Some(n) => first = n,
            None => return out,
        }
    }
}

#[test]
fn every_kind_lists_its_table() {
    let l = list(ListChoices { kind: 0, first: 0 });
    assert_eq!((l.kind, usize::from(l.total), l.next), (0, RumbleEffect::ALL.len(), Some(8)));
    let effects = all(0);
    assert_eq!(effects.len(), RumbleEffect::ALL.len());
    for (e, want) in effects.iter().zip(RumbleEffect::ALL) {
        assert_eq!((e.code, text(&e.name), e.params), (want.code(), want.name(), Some(want.params())));
        assert_eq!((text(&e.key), e.colour), (want.key(), want.own_colour().map(SolidColour::code)));
        assert_eq!(e.rgb, None);
    }
    let colours = all(1);
    assert_eq!(colours.len(), SolidColour::ALL.len());
    for (e, want) in colours.iter().zip(SolidColour::ALL) {
        assert_eq!((e.code, text(&e.name), e.rgb, e.params), (want.code(), want.name(), Some(want.rgb()), None));
        assert_eq!(text(&e.key), want.key());
    }
    for k in ChoiceKind::ALL {
        assert_eq!(ChoiceKind::from_code(k.code()), Some(k));
        assert!(total(k.code()) < 256);
    }
}

#[test]
fn paging_and_an_unknown_kind() {
    let l = list(ListChoices { kind: 0, first: 8 });
    assert_eq!((l.entries.len(), l.next), (RumbleEffect::ALL.len() - 8, None));
    assert_eq!(l.entries.iter().next().map(|e| e.code), Some(RumbleEffect::Lightning.code()));
    assert!(list(ListChoices { kind: 0, first: 200 }).entries.is_empty());
    let l = list(ListChoices { kind: 7, first: 0 });
    assert_eq!((l.total, l.entries.len(), l.next), (0, 0, None));
    assert_eq!(entry(7, 0), None);
    assert_eq!(entry(0, 11), None);
}

#[test]
fn every_reply_fits_a_frame() {
    for kind in 0..=2 {
        for first in 0..12 {
            let r = Reply::ListChoices(list(ListChoices { kind, first }));
            let mut buf = [0u8; MAX_FRAME_LEN];
            assert!(r.to_frame(Header::reply(0, 0), &mut buf).is_ok());
        }
    }
}

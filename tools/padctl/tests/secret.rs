//! `padctl xsm3 status`: the status text. The parser's tests are in
//! padii-client (`tests/key_file.rs`). No real key byte is in this file.

use padctl::secret::show;
use padii_proto::secret::{SecretKind, SecretStatusReply};

fn reply(stored: bool, in_use: bool, refusal: Option<u8>, answered: u32) -> SecretStatusReply {
    SecretStatusReply {
        kind: Some(SecretKind::Xsm3),
        stored,
        crc: stored.then_some(0x1234_ABCD),
        in_use,
        answered,
        refused: u32::from(refusal.is_some()),
        last_refusal: refusal,
        longest_us: (answered > 0).then_some(6_200),
    }
}

#[test]
fn the_status_text() {
    let s = show(SecretKind::Xsm3, &reply(true, true, None, 3), Some(0x1234_ABCD));
    assert!(s.contains("stored:   yes, CRC-32 1234abcd"), "{s}");
    assert!(s.contains("the same as the pad's"), "{s}");
    assert!(s.contains("in use:   yes"), "{s}");
    let s = show(SecretKind::Xsm3, &reply(true, false, Some(3), 0), Some(1));
    assert!(s.contains("NOT the pad's"), "{s}");
    assert!(s.contains("plug the pad in again"), "{s}");
    assert!(s.contains("the last: mac") && s.contains("can be wrong"), "{s}");
    let s = show(SecretKind::Xsm3, &reply(false, false, None, 0), None);
    assert!(s.contains("stored:   no") && s.contains("in use:   no\n"), "{s}");
}

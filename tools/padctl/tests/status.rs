//! `Status` as text, from padii-proto's golden fixtures
//! (`crates/padii-proto/tests/fixtures/`).

use padctl::status;
use padii_client::{mode_name, parse_status};
use padii_proto::frame::Header;
use std::path::PathBuf;

fn fixture(name: &str) -> Vec<u8> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../crates/padii-proto/tests/fixtures").join(name);
    std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn status_frame(name: &str) -> Vec<u8> {
    let mut f = Header::reply(0, 0).to_bytes().to_vec();
    f.extend_from_slice(&fixture(name));
    f
}

#[test]
fn status_gives_the_mode() {
    let s = parse_status(&status_frame("02-status.rep.cbor")).unwrap();
    assert_eq!(mode_name(s.mode), "xinput");
    // A pad built before 2026-10-28: unsaved, but not which sections.
    assert_eq!(status::unsaved(&s), "yes (this pad does not say which sections)");
    assert!(status::next(&s).starts_with("not sent"));
}

/// The fields of 2026-10-28, from the golden fixture.
#[test]
fn status_names_the_unsaved_sections_and_the_next_mode() {
    let s = parse_status(&status_frame("02-status-sync.rep.cbor")).unwrap();
    assert_eq!(status::unsaved(&s), "global, profile slots 1 2, preset slots 0");
    assert_eq!(status::next(&s), "switch, for one boot (a SetMode)");
    assert_eq!(status::flag_names(s.flags), "unsaved, restart-pending, unsaved-global, one-boot");
    assert_eq!(status::flag_names(1 << 20), "bit20");
    let text = status::show(&s);
    for line in [
        "default:      hid\n",
        "channel_gen:  40 (the pad changed the config since)\n",
        "presets_gen:  3\n",
        "profile:      slot 1 (the screen's P2)\n",
    ] {
        assert!(text.contains(line), "{line:?} not in:\n{text}");
    }
}

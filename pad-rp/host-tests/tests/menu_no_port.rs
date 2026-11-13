//! The menu of a build with no host port (the default build, builder
//! 2026-11-08): no Controller entry, as its port does not exist. Runs
//! with `--no-default-features` (`mise run check`).

#![cfg(not(feature = "host-port"))]

use pad_rp_host_tests::board::MODEL;
use pad_rp_host_tests::menu::{Entry, entries};
use padii_boards::haute42_cosmox::S13;

#[test]
fn no_controller_entry() {
    for model in [&MODEL, &S13] {
        let list = entries(model);
        assert!(!list.contains(&Entry::Controller));
        let at = list.iter().position(|e| *e == Entry::Rumble).expect("every list has Rumble");
        assert_eq!(list[at + 1], Entry::Zen, "the list of before 2026-11-08");
    }
    // 13 since the Variants entry (2026-11-11, `fda1919`).
    assert_eq!(entries(&MODEL).len(), 13);
    assert_eq!(entries(&S13).len(), 14);
}

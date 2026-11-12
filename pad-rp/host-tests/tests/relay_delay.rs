//! The relay's delays (2026-11-12, `pad-rp/src/relay_delay.rs`): core 0's
//! clock of the copies, the box to core 1, the reset.

use pad_proto::relay_delay::Delays;
use pad_rp_host_tests::relay_delay::{DelayBox, DelayClock};

/// A copy that came at 1000 µs goes to the endpoint at 1300 µs and to the
/// host at 7300 µs: 300 µs and 6.3 ms.
#[test]
fn a_copy_is_timed_twice() {
    let mut c = DelayClock::new();
    assert!(c.armed(Some(1_000), 1_300, 0));
    assert!(c.taken(7_300, 0));
    assert_eq!((c.to_endpoint.count, c.to_endpoint.max_us), (1, 300));
    assert_eq!((c.to_host.count, c.to_host.max_us), (1, 6_300));
    // The next take with no new copy: nothing.
    assert!(!c.taken(8_000, 0));
    assert_eq!(c.to_host.count, 1);
}

/// A neutral report or a reply in flight is no copy: its take is not timed.
#[test]
fn only_copies_count() {
    let mut c = DelayClock::new();
    assert!(!c.armed(None, 500, 0));
    assert!(!c.taken(900, 0));
    assert_eq!((c.to_endpoint.count, c.to_host.count), (0, 0));
    // A copy, then a reply armed before its take was seen: the reply
    // replaces it in flight.
    assert!(c.armed(Some(1_000), 1_200, 0));
    assert!(!c.armed(None, 2_000, 0));
    assert!(!c.taken(3_000, 0));
    assert_eq!((c.to_endpoint.count, c.to_host.count), (1, 0));
}

/// The timer's low word wraps after 71 minutes: the difference still holds.
#[test]
fn the_timer_wraps() {
    let mut c = DelayClock::new();
    assert!(c.armed(Some(u32::MAX - 99), 200, 0));
    assert_eq!(c.to_endpoint.max_us, 300);
}

/// A new reset number starts both counts again and drops the copy in
/// flight.
#[test]
fn a_reset_starts_again() {
    let mut c = DelayClock::new();
    c.armed(Some(0), 400, 0);
    assert!(!c.taken(5_000, 1), "the copy in flight is before the reset");
    assert_eq!((c.to_endpoint.count, c.to_host.count, c.reset()), (0, 0, 1));
    assert!(c.armed(Some(10_000), 10_250, 1));
    assert_eq!(c.to_endpoint.buckets[1], 1);
}

/// The box: core 1 reads what core 0 wrote; a reset that core 0 has not
/// taken yet reads as zeros; a torn read gives zeros, not wrong counts.
#[test]
fn the_box() {
    let b = DelayBox::new();
    let mut e = Delays::new();
    let mut h = Delays::new();
    for us in [120, 300, 900, 5_000_000_000u64 as u32] {
        e.record(us);
    }
    h.sum_us = u64::from(u32::MAX) + 7;
    h.count = 1;
    b.put(3, &e, &h);
    assert_eq!(b.get(), Some((3, e, h)));
    let r = b.reply(3, 1_234);
    assert_eq!((r.to_endpoint, r.to_host, r.since_ms), (e, h, 1_234));
    assert_eq!(r.to_host.sum_us, u64::from(u32::MAX) + 7, "the sum keeps its high word");
    let r = b.reply(4, 10);
    assert_eq!((r.to_endpoint.count, r.to_host.count, r.since_ms), (0, 0, 10));
    b.lock().begin();
    assert_eq!(b.get(), None);
    assert_eq!(b.reply(3, 0).to_endpoint.count, 0);
    b.lock().end();
    assert_eq!(b.reply(3, 0).to_endpoint.count, 4);
}

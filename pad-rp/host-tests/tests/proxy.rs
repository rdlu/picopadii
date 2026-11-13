//! The capture proxy, stage 2 (`pad-rp/src/proxy/queue.rs`, 2026-11-11):
//! the queue of reports between the two cores, and the rule that arms
//! the proxy.

use pad_rp_host_tests::mode::Mode;
use pad_rp_host_tests::proxy_queue::{OFF_MIN_MS, PACKET_LEN, Packet, QUEUE_LEN, Queue, may_return, runs};
use padii_config::Added;

/// A detach on the host port (2026-11-12, finding T8): the queues drop
/// what waits, so no report of the old device goes to the next session;
/// the counts stay.
#[test]
fn a_detach_clears_the_queue() {
    let mut q = Queue::new();
    q.put(&[0x81, 0x01]);
    q.put(&[0x81, 0x02]);
    q.clear();
    assert!(q.is_empty() && q.take().is_none());
    assert_eq!(q.counts(), (2, 0));
    q.put(&[0x81, 0x01]);
    assert_eq!(q.take().unwrap().as_slice(), &[0x81, 0x01]);
}

/// The device side comes back on the bus after a detach on the host port
/// only when the host port has a configured device again, and after it
/// was off for at least `OFF_MIN_MS`: the Switch sees the detach. In the
/// stage 2 capture (T8) the Adapter 2 was away 6.6 s after a sync.
#[test]
fn the_device_side_comes_back_with_the_device() {
    assert_eq!(OFF_MIN_MS, 500);
    assert!(!may_return(false, 0));
    assert!(!may_return(false, 60_000), "no device: the side stays off, no time limit");
    assert!(!may_return(true, OFF_MIN_MS - 1), "too short for the Switch to see");
    assert!(may_return(true, OFF_MIN_MS));
    assert!(may_return(true, 6_634));
}

/// The Switch's reports keep their length: `80 02` is 2 bytes, a
/// subcommand 49, a rumble report 10 (the stage 1 capture).
#[test]
fn a_report_keeps_its_length() {
    let mut q = Queue::new();
    q.put(&[0x80, 0x02]);
    let mut sub = [0u8; 49];
    sub[..2].copy_from_slice(&[0x01, 0x0C]);
    q.put(&sub);
    assert_eq!(q.take().unwrap().as_slice(), &[0x80, 0x02]);
    let p = q.take().unwrap();
    assert_eq!(p.as_slice().len(), 49);
    assert_eq!(p.padded()[..2], [0x01, 0x0C]);
    assert!(p.padded()[49..].iter().all(|b| *b == 0));
    assert!(q.take().is_none() && q.is_empty());
}

/// A report longer than 64 bytes is cut: a full-speed packet.
#[test]
fn a_long_report_is_cut() {
    let p = Packet::new(&[0xAA; 70]);
    assert_eq!(p.as_slice().len(), PACKET_LEN);
}

/// A full queue drops the oldest report and counts it; the order stays.
#[test]
fn a_full_queue_drops_the_oldest() {
    let mut q = Queue::new();
    for i in 0..(QUEUE_LEN as u8 + 3) {
        q.put(&[0x30, i]);
    }
    assert_eq!(q.counts(), (QUEUE_LEN as u32 + 3, 3));
    for i in 3..(QUEUE_LEN as u8 + 3) {
        assert_eq!(q.take().unwrap().as_slice(), &[0x30, i]);
    }
    assert!(q.take().is_none());
    // The ring goes on after it is empty.
    q.put(&[0x21]);
    assert_eq!(q.take().unwrap().as_slice(), &[0x21]);
}

/// The proxy runs only in a capture of the host-port build, as a Switch
/// Pro, with `added` at relay.
#[test]
fn the_rule_that_arms_the_proxy() {
    assert!(runs(true, true, Mode::SwitchPro, Added::Relay));
    assert!(!runs(false, true, Mode::SwitchPro, Added::Relay), "no capture");
    assert!(!runs(true, false, Mode::SwitchPro, Added::Relay), "the default build");
    assert!(!runs(true, true, Mode::XInput, Added::Relay), "another mode");
    assert!(!runs(true, true, Mode::SwitchPro, Added::Off), "stage 1: the pad alone");
    assert!(!runs(true, true, Mode::SwitchPro, Added::Merge));
}

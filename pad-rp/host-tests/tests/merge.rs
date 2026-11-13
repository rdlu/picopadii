//! The merge's handoff (`pad-rp/src/merge.rs`, 2026-11-13): the record
//! from core 1 to core 0, its torn read, the drop of a stale record, and
//! the rumble's level steps.

use pad_rp_host_tests::merge::*;
use padii_core::merge::Added;
use padii_core::{Buttons, Dpad};
use padii_identity::switch_pro::{IMU_LEN, button};

fn sample() -> (Added, [u8; IMU_LEN]) {
    let a = Added { buttons: Buttons(0x0003_2001), dpad: Dpad(0x05), left: [-32767, 1200], right: [32767, -1] };
    let imu = core::array::from_fn(|i| u8::try_from(i * 7 % 256).unwrap());
    (a, imu)
}

/// A record reads back as it was written: buttons, D-pad, the four signed
/// axes and the 36 IMU bytes.
#[test]
fn a_record_reads_back() {
    let b = MergeBox::new();
    assert_eq!(b.get(), Some(None), "no record: no input");
    let (a, imu) = sample();
    b.put(&a, &imu, 1_000_000);
    let r = b.get().unwrap().unwrap();
    assert_eq!((r.added, r.imu, r.time_us), (a, imu, 1_000_000));
    // A short IMU block is padded with zeros.
    b.put(&a, &imu[..5], 7);
    let r = b.get().unwrap().unwrap();
    assert_eq!(r.imu[..5], imu[..5]);
    assert!(r.imu[5..].iter().all(|x| *x == 0));
    // A detach: no input.
    b.clear(8);
    assert_eq!(b.get(), Some(None));
}

/// A torn read keeps the last good copy; the record counts while it is
/// younger than 100 ms (the relay's rule), across the timer's wrap.
#[test]
fn the_reader_keeps_the_last_copy_and_drops_a_stale_one() {
    let b = MergeBox::new();
    let mut r = Reader::new();
    let (a, imu) = sample();
    let t = u32::MAX - 10_000;
    b.put(&a, &imu, t);
    assert_eq!(r.read(b.get(), t).map(|x| x.added), Some(a));
    // A torn read: the last copy.
    b.lock().begin();
    assert_eq!(b.get(), None);
    assert_eq!(r.read(b.get(), t + 1).map(|x| x.added), Some(a));
    b.lock().end();
    // The timer wraps: 99.999 ms later still counts, 100 ms is the drop.
    let late = t.wrapping_add(FRESH_US - 1);
    assert_eq!(r.read(None, late).map(|x| x.added), Some(a));
    assert_eq!(r.read(None, t.wrapping_add(FRESH_US)), None);
    assert_eq!(FRESH_US, 100_000);
    // A detach clears it at once.
    b.put(&a, &imu, t);
    b.clear(t);
    assert_eq!(r.read(b.get(), t), None);
}

/// A poll reads the box only when its sequence number changed: with no
/// write, it keeps its copy, also through a torn write; a new write or a
/// detach shows at the next poll.
#[test]
fn a_poll_reads_only_a_changed_record() {
    let b = MergeBox::new();
    let mut r = Reader::new();
    assert_eq!(r.poll(&b, 0), None, "nothing written: no input");
    let (a, imu) = sample();
    b.put(&a, &imu, 10);
    assert_eq!(r.poll(&b, 10).map(|x| x.added), Some(a));
    // The same number: the copy, not the box.
    let seq = b.lock().seq();
    assert_eq!(r.poll(&b, 11).map(|x| (x.added, x.seq)), Some((a, seq)));
    // A write in progress: the last good copy.
    b.lock().begin();
    assert_eq!(r.poll(&b, 12).map(|x| x.added), Some(a));
    b.lock().end();
    // A new record shows at once.
    let a2 = Added { buttons: Buttons::SOUTH, ..a };
    b.put(&a2, &imu, 20);
    assert_eq!(r.poll(&b, 20).map(|x| x.added), Some(a2));
    // A detach clears it at once.
    b.clear(30);
    assert_eq!(r.poll(&b, 30), None);
    // A stale copy drops with no new write.
    b.put(&a, &imu, 40);
    assert!(r.poll(&b, 40).is_some());
    assert_eq!(r.poll(&b, 40 + FRESH_US), None);
}

/// The buttons go by position (`decode::logical`): the controller's A
/// (east) is the pad's east button.
#[test]
fn the_buttons_go_by_position() {
    let a = added_of(button::A | button::DOWN, [1, 2, 3, 4]);
    assert_eq!(a.buttons, Buttons::EAST);
    assert_eq!(a.dpad, Dpad::DOWN);
    assert_eq!((a.left, a.right), ([1, 2], [3, 4]));
}

/// A host level 0-255 is a rumble step 0-100: 0 stays 0, 255 is 100, and
/// the steps never go down.
#[test]
fn rumble_levels_are_steps() {
    assert_eq!(step_of(0), 0);
    assert_eq!(step_of(255), 100);
    assert_eq!(step_of(128), 50);
    for l in 1..=255u8 {
        assert!(step_of(l) >= step_of(l - 1));
        assert!(step_of(l) <= 100);
    }
}

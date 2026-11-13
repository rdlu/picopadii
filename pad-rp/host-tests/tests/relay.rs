//! The relay's handoffs and its mode rules (`pad-rp/src/relay.rs`, M6
//! part 3 step 2a, 2026-11-08): the seqlock and its torn reads, the
//! picker of core 0, the SPI hold, the restarts, and the hand-off's mode
//! to go back to.

#![cfg(feature = "host-port")]

use pad_rp_host_tests::board::MODEL;
use pad_rp_host_tests::config::Config;
use pad_rp_host_tests::handoff::{self, Handoff, LEN};
use pad_rp_host_tests::mode::Mode;
use pad_rp_host_tests::relay::{
    CAL_WAIT_MS, CalBox, CalRead, FRESH_MS, Pick, Picker, ReportBox, RumbleBox, SeqLock, carries, carry_back, hold_spi,
    plug_in, port_runs, replaces, restart_for,
};
use padii_config::Added;
use padii_identity::switch_pro::Calibration;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

fn report(fill: u8) -> [u8; 64] {
    let mut r = [fill; 64];
    r[0] = 0x30;
    r
}

// --- the seqlock -----------------------------------------------------------------

/// A read in the middle of a write is torn: `None`. After the write, the
/// new words, with a sequence number 2 higher.
#[test]
fn a_read_during_a_write_is_torn() {
    let l = SeqLock::<4>::new();
    l.write(&[1, 2, 3, 4]);
    let (s0, w) = l.read().unwrap();
    assert_eq!(w, [1, 2, 3, 4]);
    l.begin();
    l.put(0, 9);
    l.put(1, 9);
    assert_eq!(l.read(), None, "half written");
    l.end();
    let (s1, w) = l.read().unwrap();
    assert_eq!(w, [9, 9, 3, 4]);
    assert_eq!(s1, s0 + 2);
}

/// One writer, one reader, both at full speed: a read is never a mix of
/// two writes. Each write puts the same value in all the words.
#[test]
fn no_mixed_read_under_load() {
    let b = Arc::new(ReportBox::new());
    let stop = Arc::new(AtomicBool::new(false));
    let writer = {
        let (b, stop) = (b.clone(), stop.clone());
        std::thread::spawn(move || {
            let mut n = 0u8;
            while !stop.load(Ordering::Relaxed) {
                n = n.wrapping_add(1);
                b.put(&[n; 64], u32::from(n), u32::from(n));
            }
        })
    };
    let (mut good, mut torn) = (0u32, 0u32);
    while good < 200_000 {
        match b.get() {
            Some(h) => {
                if let Some(r) = h.report {
                    let n = r[0];
                    assert!(r.iter().all(|&x| x == n), "a mixed read: {r:02x?}");
                    assert_eq!(h.time_ms, u32::from(n));
                }
                good += 1;
            }
            None => torn += 1,
        }
    }
    stop.store(true, Ordering::Relaxed);
    writer.join().unwrap();
    // Torn reads are dropped, not counted as good.
    println!("good {good}, torn {torn}");
}

/// The report box: a report, its time and the fresh limit; a clear.
#[test]
fn the_report_box() {
    let b = ReportBox::new();
    assert_eq!(b.get().unwrap().report, None, "no report at boot");
    b.put(&report(0x11), 1000, 1_000_123);
    let h = b.get().unwrap();
    assert_eq!(h.report, Some(report(0x11)));
    assert_eq!((h.time_ms, h.time_us), (1000, 1_000_123), "both times of the arrival");
    assert!(h.fresh(1000 + FRESH_MS - 1).is_some());
    assert!(h.fresh(1000 + FRESH_MS).is_none());
    // A short report: zeros after it.
    b.put(&[0x30, 1, 2], 1010, 1_010_456);
    let r = b.get().unwrap().report.unwrap();
    assert_eq!(&r[..4], &[0x30, 1, 2, 0]);
    b.clear(1020);
    assert_eq!(b.get().unwrap().report, None);
    // A torn read of the box.
    b.lock().begin();
    assert_eq!(b.get(), None);
    b.lock().end();
}

#[test]
fn the_calibration_and_rumble_boxes() {
    let c = CalBox::new();
    assert_eq!(c.get().unwrap(), CalRead::default());
    let mut imu = [0u8; 24];
    imu.iter_mut().enumerate().for_each(|(i, b)| *b = i as u8);
    let sticks = [0xF0; 18];
    c.put(&Calibration { imu: Some(imu), sticks: None }, false);
    assert_eq!(c.get().unwrap().cal, Calibration { imu: Some(imu), sticks: None });
    c.put(&Calibration { imu: Some(imu), sticks: Some(sticks) }, true);
    let r = c.get().unwrap();
    assert!(r.done && r.cal.complete());
    assert_eq!(r.cal.sticks, Some(sticks));

    let r = RumbleBox::new();
    assert_eq!(r.get().unwrap().1, 0);
    let buzz = [0x28, 0x88, 0x60, 0x61, 0x28, 0x88, 0x60, 0x61];
    r.put(buzz);
    r.put(buzz);
    assert_eq!(r.get().unwrap(), (buzz, 2), "each put counts");
}

// --- core 0's picker -------------------------------------------------------------

/// Each report goes once; with none fresh, a neutral report at the
/// refresh time; a torn read sends nothing this pass.
#[test]
fn each_report_goes_once() {
    let b = ReportBox::new();
    let mut p = Picker::new();
    b.put(&report(1), 100, 100_000);
    let pick = p.pick(b.get(), 101, false);
    assert!(matches!(pick, Pick::Copy(_, r) if r == report(1)));
    p.sent(pick);
    assert_eq!(p.pick(b.get(), 102, true), Pick::Nothing, "sent already, even when stale");
    b.put(&report(2), 112, 112_000);
    assert!(matches!(p.pick(b.get(), 113, false), Pick::Copy(_, r) if r == report(2)));
    assert_eq!(p.pick(None, 113, true), Pick::Nothing, "a torn read");
    // Old: neutral when stale, else nothing.
    assert_eq!(p.pick(b.get(), 112 + FRESH_MS, false), Pick::Nothing);
    assert_eq!(p.pick(b.get(), 112 + FRESH_MS, true), Pick::Neutral);
    b.clear(300);
    assert_eq!(p.pick(b.get(), 301, true), Pick::Neutral);
}

/// Latest wins (2026-11-12): a newer copy takes the place of a full report
/// (`0x30`) that waits on the IN endpoint; never of a reply (`0x21`,
/// `0x81`), and not while a reply waits to go next. The host then reads
/// the newest copy at each read: with the 8BitDo USB Adapter 2 (about 135
/// reports a second, read each 8 ms) a copy waited a full read before.
#[test]
fn latest_wins() {
    let b = ReportBox::new();
    let mut p = Picker::new();
    b.put(&report(1), 100, 100_000);
    let first = p.pick(b.get(), 101, false);
    p.sent(first);
    // The first copy waits on the endpoint; nothing newer: no replacement.
    let again = p.pick(b.get(), 104, false);
    assert!(!replaces(Some(0x30), false, again));
    // A newer report came: it takes the place of the copy that waits.
    b.put(&report(2), 107, 107_000);
    let newer = p.pick(b.get(), 107, false);
    assert!(matches!(newer, Pick::Copy(_, r) if r == report(2)));
    // (A neutral report that waits is a 0x30 too: it gives its place.)
    assert!(replaces(Some(0x30), false, newer));
    // Never a subcommand reply or a USB reply.
    assert!(!replaces(Some(0x21), false, newer));
    assert!(!replaces(Some(0x81), false, newer));
    // Not while a reply waits to go next, and not with nothing armed.
    assert!(!replaces(Some(0x30), true, newer));
    assert!(!replaces(None, false, newer));
    // A neutral pick never replaces: only a fresh copy does.
    assert!(!replaces(Some(0x30), false, Pick::Neutral));
    assert!(!replaces(Some(0x30), false, Pick::Nothing));
    // After the replacement the newer copy counts as sent: no third copy
    // of the same report.
    p.sent(newer);
    assert_eq!(p.pick(b.get(), 108, false), Pick::Nothing);
}

/// The SPI reply of the calibration waits for it, at most `CAL_WAIT_MS`,
/// and not when the handshake is past the SPI reads.
#[test]
fn the_spi_hold() {
    let none = CalRead::default();
    assert!(hold_spi(0x6020, 0x18, &none, 0));
    assert!(hold_spi(0x603D, 0x19, &none, CAL_WAIT_MS - 1));
    assert!(!hold_spi(0x603D, 0x19, &none, CAL_WAIT_MS));
    assert!(!hold_spi(0x6000, 0x10, &none, 0), "the serial: no hold");
    let done = CalRead { done: true, ..none };
    assert!(!hold_spi(0x6020, 0x18, &done, 0), "it will not come");
    let full = CalRead { cal: Calibration { imu: Some([0; 24]), sticks: Some([0; 18]) }, done: false };
    assert!(!hold_spi(0x6020, 0x18, &full, 0));
}

// --- the mode --------------------------------------------------------------------

#[test]
fn the_restart_rules() {
    // Relay on: as a Switch Pro, back to the running mode.
    assert_eq!(restart_for(Added::Relay, Mode::XInput, None, false), Some((Mode::SwitchPro, Some(Mode::XInput))));
    assert_eq!(restart_for(Added::Relay, Mode::XInput, None, true), Some((Mode::SwitchPro, Some(Mode::XInput))));
    // A Switch Pro already: the relay starts now.
    assert_eq!(restart_for(Added::Relay, Mode::SwitchPro, None, false), None);
    assert_eq!(restart_for(Added::Relay, Mode::SwitchPro, Some(Mode::Hid), true), None);
    // Relay off in a relay boot: back.
    assert_eq!(restart_for(Added::Off, Mode::SwitchPro, Some(Mode::XInput), true), Some((Mode::XInput, None)));
    assert_eq!(restart_for(Added::Merge, Mode::SwitchPro, Some(Mode::Hid), true), Some((Mode::Hid, None)));
    // Off with the port off: nothing; merge starts the port with no restart.
    assert_eq!(restart_for(Added::Off, Mode::SwitchPro, None, false), None);
    assert_eq!(restart_for(Added::Merge, Mode::XInput, None, false), None);
    assert_eq!(restart_for(Added::Merge, Mode::XInput, None, true), None);
}

/// Gate 4 of the host port's default build (2026-11-12): off stops the
/// port. Only a restart stops its task and frees its PIO.
#[test]
fn off_stops_the_port() {
    assert!(!port_runs(Added::Off));
    assert!(port_runs(Added::Merge));
    assert!(port_runs(Added::Relay));
    // Merge to off in a normal boot: a restart in the same mode.
    assert_eq!(restart_for(Added::Off, Mode::XInput, None, true), Some((Mode::XInput, None)));
    // A boot key's Switch Pro (no relay boot) with merge, then off.
    assert_eq!(restart_for(Added::Off, Mode::SwitchPro, None, true), Some((Mode::SwitchPro, None)));
    // A relay boot goes back to its mode, not to the Switch Pro.
    assert_eq!(restart_for(Added::Off, Mode::SwitchPro, Some(Mode::Hid), true), Some((Mode::Hid, None)));
    // No carry to off: the port does not run after the restart.
    assert!(!carries(Added::Off, true));
    assert!(carries(Added::Merge, true));
    assert!(carries(Added::Relay, true));
    assert!(!carries(Added::Relay, false));
}

#[test]
fn the_plug_in() {
    // A boot key wins.
    assert_eq!(plug_in(Added::Relay, Some(Mode::Hid), None, Mode::XInput), (Mode::Hid, None));
    // Relay saved: a Switch Pro, back to the normal mode.
    assert_eq!(plug_in(Added::Relay, None, None, Mode::XInput), (Mode::SwitchPro, Some(Mode::XInput)));
    assert_eq!(plug_in(Added::Relay, None, Some(Mode::Hid), Mode::XInput), (Mode::SwitchPro, Some(Mode::Hid)));
    assert_eq!(plug_in(Added::Relay, None, None, Mode::SwitchPro), (Mode::SwitchPro, None));
    assert_eq!(plug_in(Added::Off, None, None, Mode::XInput), (Mode::XInput, None));
    assert_eq!(plug_in(Added::Merge, None, Some(Mode::Hid), Mode::XInput), (Mode::Hid, None));
}

#[test]
fn the_back_mode_through_other_restarts() {
    // The menu picks Switch Pro in a relay boot: the back mode stays.
    assert_eq!(carry_back(Added::Relay, Mode::SwitchPro, Some(Mode::XInput), Mode::SwitchPro), Some(Mode::XInput));
    // Another mode: the relay waits, no back mode.
    assert_eq!(carry_back(Added::Relay, Mode::SwitchPro, Some(Mode::XInput), Mode::Hid), None);
    assert_eq!(carry_back(Added::Off, Mode::SwitchPro, Some(Mode::XInput), Mode::SwitchPro), None);
    // From a normal boot into Switch Pro with relay on.
    assert_eq!(carry_back(Added::Relay, Mode::Hid, None, Mode::SwitchPro), Some(Mode::Hid));
}

/// The hand-off keeps the mode to go back to (flags bits 4–7), with the
/// picked bit.
#[test]
fn the_handoff_carries_the_back_mode() {
    let cfg = Config::factory(&MODEL);
    for m in Mode::ALL {
        for picked in [false, true] {
            let h = Handoff { mode: Mode::SwitchPro, slot: 2, picked, back: Some(m), variant_pick: None };
            let mut rec = [0xA5u8; LEN];
            handoff::write(&cfg, None, h, &mut rec);
            assert_eq!(handoff::read(&rec).unwrap().handoff, h);
        }
    }
    let h = Handoff { mode: Mode::XInput, slot: 0, picked: true, back: None, variant_pick: None };
    let mut rec = [0u8; LEN];
    handoff::write(&cfg, None, h, &mut rec);
    assert_eq!(rec[7], 1, "no back mode: the old flags byte");
    assert_eq!(handoff::read(&rec).unwrap().handoff, h);
}

// --- the restart waits for a quiet channel (2026-11-09) -----------------------

#[test]
fn the_relay_restart_waits_for_a_quiet_channel() {
    use pad_rp_host_tests::relay::{RESTART_MAX_MS, RESTART_QUIET_MS, restart_wait};
    // A client's Apply at 1000 changed `added`: no restart while it goes
    // on (a Save, a read back), then one quiet time after its last
    // request.
    assert_eq!(restart_wait(1000, 1000, 1000), RESTART_QUIET_MS);
    assert_eq!(restart_wait(1000, 1000, 1200), RESTART_QUIET_MS - 200);
    assert_eq!(restart_wait(1000, 1250, 1260), RESTART_QUIET_MS - 10);
    assert_eq!(restart_wait(1000, 1250, 1250 + RESTART_QUIET_MS), 0);
    // The menu's change: no request after it.
    assert_eq!(restart_wait(5000, 10, 5000), RESTART_QUIET_MS);
    assert_eq!(restart_wait(5000, 10, 5000 + RESTART_QUIET_MS), 0);
    // Requests that keep coming: at most RESTART_MAX_MS after the change.
    let changed = 1000;
    let last = changed + RESTART_MAX_MS - 1;
    assert_eq!(restart_wait(changed, last, last), 1);
    assert_eq!(restart_wait(changed, last + 1, last + 1), 0);
}

//! The carried session (2026-11-09; design §10.3.4): the order of the
//! relay's restart (the quiet channel, then the carry, then the restart),
//! its time limits, both directions and the menu's path (`relay.rs`);
//! the carry record across the restart, its validity, the adopt's
//! decisions and the watch of the first polls (`carry.rs`); the trace's
//! steps (`host_trace.rs`).
//!
//! The descriptors are a capture: a real Switch Pro Controller (tmk's
//! dump, padii-identity's `switch-pro-tmk.bin`), and the Pro 3 receiver's
//! device descriptor in its idle identity (the usbmon capture of the Linux
//! bind, `docs/m6-rounds.md`, 2026-11-07).

use pad_rp_host_tests::carry::{
    Adopt, CHECK_MS, CONFIG_ROOM, Carry, DATA_MS, LEN, SwitchCarry, Watch, Watched, attach_check, decide, read, write,
};
use pad_rp_host_tests::host_record::{Device, input_endpoint, output_endpoint};
use pad_rp_host_tests::host_trace::{Fault, Trace, carry_saved};
use pad_rp_host_tests::mode::Mode;
use pad_rp_host_tests::relay::{
    CARRY_MAX_MS, CarryState, RESTART_MAX_MS, RESTART_QUIET_MS, RestartStep, carries, carry_step, restart_after_change,
    restart_for, restart_step,
};
use padii_config::Added;
use padii_identity::switch_pro::decode::DeviceInfo;
use padii_identity::switch_pro::host::Learned;
use padii_proto::HostAdoptFailure;
use padii_proto::host::{HostFailure, HostSpeed};
use padii_proto::host_trace::{HostAnswer, HostLine, HostStage, HostStepKind, MAX_TRACE_STEPS};

// --- the order of the restart ------------------------------------------------

/// What the config service does, step by step, from a change of `added`
/// at `changed` (ms): the times of the carry's ask and of the restart.
/// `requests`: the times of the channel's requests after the change;
/// `session`: a streaming Switch Pro device is polled; `done_after`: the
/// host task stops this long after the ask (`None`: never).
fn run(changed: u64, requests: &[u64], session: bool, done_after: Option<u64>) -> (Option<u64>, u64) {
    let mut carry = CarryState::NotAsked;
    let mut asked = None;
    let mut last = changed;
    let mut now = changed;
    loop {
        for &r in requests {
            if r <= now {
                last = last.max(r);
            }
        }
        if let (CarryState::Asked(at), Some(d)) = (carry, done_after)
            && now >= at + d
        {
            carry = CarryState::Done;
        }
        match restart_step(changed, last, session, carry, now) {
            RestartStep::Restart => return (asked, now),
            RestartStep::Carry => {
                asked = Some(now);
                carry = CarryState::Asked(now);
            }
            // The service wakes at the wait's end, or at a request or the
            // host task's wake: look each 1 ms.
            RestartStep::Wait(ms) => {
                assert!(ms > 0);
                now += 1;
            }
        }
    }
}

#[test]
fn the_order_is_quiet_channel_then_carry_then_restart() {
    // The channel: padctl's `set` and its read back end at 1_020. The
    // carry takes one poll interval (8 ms).
    let (asked, restart) = run(1_000, &[1_005, 1_020], true, Some(8));
    assert_eq!(asked, Some(1_020 + RESTART_QUIET_MS), "the carry waits for the quiet channel");
    assert_eq!(restart, 1_020 + RESTART_QUIET_MS + 8, "the restart follows the carry");
}

#[test]
fn no_session_no_carry() {
    // An idle receiver (2dc8:310b), a keyboard, an empty port.
    let (asked, restart) = run(1_000, &[], false, None);
    assert_eq!(asked, None);
    assert_eq!(restart, 1_000 + RESTART_QUIET_MS);
}

#[test]
fn the_carry_has_a_time_limit() {
    // The host task never stops (it hangs).
    let (asked, restart) = run(1_000, &[], true, None);
    assert_eq!(restart, asked.unwrap() + CARRY_MAX_MS);
    // A busy channel: the quiet wait ends at RESTART_MAX_MS, the carry
    // adds at most CARRY_MAX_MS.
    let busy: Vec<u64> = (1_000..4_000).step_by(100).collect();
    let (asked, restart) = run(1_000, &busy, true, None);
    assert_eq!(asked, Some(1_000 + RESTART_MAX_MS));
    assert_eq!(restart, 1_000 + RESTART_MAX_MS + CARRY_MAX_MS);
}

#[test]
fn the_steps_one_by_one() {
    assert_eq!(restart_step(0, 0, true, CarryState::NotAsked, 10), RestartStep::Wait(RESTART_QUIET_MS - 10));
    assert_eq!(restart_step(0, 0, true, CarryState::NotAsked, RESTART_QUIET_MS), RestartStep::Carry);
    assert_eq!(restart_step(0, 0, false, CarryState::NotAsked, RESTART_QUIET_MS), RestartStep::Restart);
    assert_eq!(restart_step(0, 0, true, CarryState::Asked(300), 301), RestartStep::Wait(CARRY_MAX_MS - 1));
    assert_eq!(restart_step(0, 0, true, CarryState::Asked(300), 300 + CARRY_MAX_MS), RestartStep::Restart);
    assert_eq!(restart_step(0, 0, true, CarryState::Done, 301), RestartStep::Restart);
    // The session went away during the carry: the carry's state decides.
    assert_eq!(restart_step(0, 0, false, CarryState::Asked(300), 400), RestartStep::Wait(CARRY_MAX_MS - 100));
}

#[test]
fn the_menu_path() {
    // The menu changes `added` with no channel request: the quiet wait
    // counts from the change.
    let (asked, restart) = run(60_000, &[], true, Some(8));
    assert_eq!(asked, Some(60_000 + RESTART_QUIET_MS));
    assert_eq!(restart, 60_000 + RESTART_QUIET_MS + 8);
    assert_eq!(restart_step(60_000, 12, true, CarryState::NotAsked, 60_000), RestartStep::Wait(RESTART_QUIET_MS));
}

#[test]
fn both_directions_carry() {
    // Relay on in an XInput++ boot, relay off in a relay boot: each one a
    // restart, each one with the carry when a session streams.
    let on = restart_for(Added::Relay, Mode::XInputPlus, None, true);
    assert_eq!(on, Some((Mode::SwitchPro, Some(Mode::XInputPlus))));
    let off = restart_for(Added::Off, Mode::SwitchPro, Some(Mode::XInputPlus), true);
    assert_eq!(off, Some((Mode::XInputPlus, None)));
    for _ in [on, off] {
        let (asked, restart) = run(5_000, &[5_002], true, Some(8));
        assert_eq!(asked, Some(5_002 + RESTART_QUIET_MS));
        assert_eq!(restart, 5_002 + RESTART_QUIET_MS + 8);
    }
}

#[test]
fn a_change_back_after_the_ask_still_restarts() {
    // Relay asked in an XInput++ boot with the port off: the port did not
    // start (a restart waited), so off needs no restart.
    let back = restart_for(Added::Off, Mode::XInputPlus, None, false);
    assert_eq!(back, None);
    assert_eq!(restart_after_change(back, CarryState::NotAsked, Mode::XInputPlus, None), None);
    assert_eq!(
        restart_after_change(back, CarryState::Asked(10), Mode::XInputPlus, None),
        Some((Mode::XInputPlus, None))
    );
    assert_eq!(
        restart_after_change(None, CarryState::Done, Mode::SwitchPro, Some(Mode::Hid)),
        Some((Mode::SwitchPro, Some(Mode::Hid)))
    );
    let on = restart_for(Added::Relay, Mode::Hid, None, false);
    assert_eq!(restart_after_change(on, CarryState::Asked(10), Mode::Hid, None), on);
}

// --- every restart carries (2026-11-13, finding M10a) -----------------------

/// The config service's `carry_first` before a restart of the menu or the
/// channel, from `start` (ms) with the carry in state `carry`: the times
/// of the carry's ask and of the restart. `added`: the setting that runs;
/// `session`: a streaming Switch Pro device is polled; `done_after`: the
/// host task stops this long after the ask (`None`: never).
fn run_first(
    start: u64,
    added: Added,
    session: bool,
    mut carry: CarryState,
    done_after: Option<u64>,
) -> (Option<u64>, u64) {
    let mut asked = None;
    let mut now = start;
    loop {
        if let (CarryState::Asked(at), Some(d)) = (carry, done_after)
            && now >= at + d
        {
            carry = CarryState::Done;
        }
        match carry_step(carries(added, session), carry, now) {
            RestartStep::Restart => return (asked, now),
            RestartStep::Carry => {
                asked = Some(now);
                carry = CarryState::Asked(now);
            }
            RestartStep::Wait(ms) => {
                assert!(ms > 0);
                now += 1;
            }
        }
    }
}

#[test]
fn a_mode_change_with_the_merge_carries_at_once() {
    // `padctl mode xinput --one-boot` + `padctl restart`, or the menu's
    // restart: no quiet wait (the reply went already), the carry, then the
    // restart one poll interval later.
    let (asked, restart) = run_first(7_000, Added::Merge, true, CarryState::NotAsked, Some(8));
    assert_eq!(asked, Some(7_000));
    assert_eq!(restart, 7_008);
    // In a relay boot too (a menu restart while the relay runs).
    let (asked, restart) = run_first(7_000, Added::Relay, true, CarryState::NotAsked, Some(8));
    assert_eq!((asked, restart), (Some(7_000), 7_008));
}

#[test]
fn a_restart_with_nothing_to_carry_goes_at_once() {
    // An idle receiver, a keyboard, an empty port.
    assert_eq!(run_first(7_000, Added::Merge, false, CarryState::NotAsked, None), (None, 7_000));
    // The port does not run after the restart (off).
    assert_eq!(run_first(7_000, Added::Off, true, CarryState::NotAsked, None), (None, 7_000));
}

#[test]
fn the_restarts_carry_has_the_same_time_limit() {
    let (asked, restart) = run_first(7_000, Added::Merge, true, CarryState::NotAsked, None);
    assert_eq!(asked, Some(7_000));
    assert_eq!(restart, 7_000 + CARRY_MAX_MS);
}

#[test]
fn a_carry_asked_already_is_not_asked_again() {
    // The relay's restart asked first, then a channel restart came: the
    // host task has stopped; wait for it, ask no second time.
    let (asked, restart) = run_first(7_000, Added::Merge, true, CarryState::Asked(6_990), Some(30));
    assert_eq!(asked, None);
    assert_eq!(restart, 7_020);
    assert_eq!(run_first(7_000, Added::Merge, true, CarryState::Done, None), (None, 7_000));
}

#[test]
fn the_relays_restart_is_the_quiet_wait_then_the_same_step() {
    for now in [300, 301, 1_299, 1_300] {
        for carry in [CarryState::NotAsked, CarryState::Asked(300), CarryState::Done] {
            for session in [false, true] {
                let relay = restart_step(0, 0, session, carry, now);
                assert_eq!(relay, carry_step(session, carry, now), "{now} {carry:?} {session}");
            }
        }
    }
}

// --- the record ----------------------------------------------------------------

/// padii-identity's fixtures: captures.
fn fixture(name: &str) -> Vec<u8> {
    let path = format!("{}/../../crates/padii-identity/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The Pro Controller's device descriptor and configuration descriptor
/// (tmk's dump).
fn pro_controller() -> (Vec<u8>, Vec<u8>) {
    let capture = fixture("switch-pro-tmk.bin");
    let rest = &capture[18..];
    let total = usize::from(u16::from_le_bytes([rest[2], rest[3]]));
    (capture[..18].to_vec(), rest[..total].to_vec())
}

/// What the Switch host learned of the Pro 3 (its status reply and its
/// device info in the S16 rounds; the stick calibration `f0 07 7f` x6 of
/// the 8BitDo notes).
fn learned() -> Learned {
    let mut product = [0u8; 32];
    product[..14].copy_from_slice(b"Pro Controller");
    Learned {
        mac: Some([0xE4, 0x17, 0xD8, 0xA5, 0x95, 0xD3]),
        info: Some(DeviceInfo { firmware: [0x03, 0x48], kind: 3, mac: [0xD3, 0x95, 0xA5, 0xD8, 0x17, 0xE4] }),
        imu_cal: Some([0x11; 24]),
        stick_cal: None,
        stick_cal_raw: Some([
            0xF0, 0x07, 0x7F, 0xF0, 0x07, 0x7F, 0xF0, 0x07, 0x7F, 0xF0, 0x07, 0x7F, 0xF0, 0x07, 0x7F, 0xF0, 0x07, 0x7F,
        ]),
        product,
        product_len: 14,
    }
}

fn carry(toggles: (bool, bool)) -> Carry {
    let (dev, config) = pro_controller();
    let device = Device::parse(&dev).unwrap();
    let sw = SwitchCarry { learned: learned(), counter: 9 };
    Carry::new(52_310, 1, HostSpeed::Full, device, &config, toggles, sw).unwrap()
}

#[test]
fn the_record_goes_across_the_restart() {
    for toggles in [(false, false), (true, false), (false, true), (true, true)] {
        let c = carry(toggles);
        let mut rec = [0u8; LEN];
        write(&c, &mut rec);
        let back = read(&rec).unwrap();
        assert_eq!(back, c);
        assert_eq!((back.in_data1, back.out_data1), toggles, "the toggles are exact");
    }
    let c = carry((true, false));
    let (_, config) = pro_controller();
    assert_eq!(c.config(), config.as_slice());
    assert_eq!((c.device.vid, c.device.pid, c.device.max_packet0), (0x057E, 0x2009, 64));
    // The endpoints of the polls come from the carried bytes: IN 0x81,
    // OUT 0x01 (the Pro Controller's).
    let ep = input_endpoint(c.config()).unwrap();
    assert_eq!((ep.address, ep.max_packet), (0x81, 64));
    assert_eq!(output_endpoint(c.config(), ep.interface).map(|o| o.address), Some(0x01));
    assert_eq!(c.switch.counter, 9);
    assert_eq!(c.switch.learned, learned());
}

#[test]
fn a_record_after_a_power_up_does_not_count() {
    let mut rec = [0u8; LEN];
    write(&carry((true, true)), &mut rec);
    // A bit flip anywhere (a power cut leaves any bytes): no record.
    for at in (0..LEN).step_by(7) {
        let mut bad = rec;
        bad[at] ^= 0x10;
        assert_eq!(read(&bad), None, "byte {at}");
    }
    assert_eq!(read(&[0; LEN]), None);
    assert_eq!(read(&[0xA5; LEN]), None);
    assert_eq!(read(&[0xFF; LEN]), None);
}

#[test]
fn a_record_that_cannot_be_used_is_not_written() {
    let (dev, config) = pro_controller();
    let device = Device::parse(&dev).unwrap();
    let sw = SwitchCarry { learned: learned(), counter: 0 };
    // A configuration descriptor longer than the room.
    let mut long = config.clone();
    long.resize(CONFIG_ROOM + 1, 0);
    assert_eq!(Carry::new(0, 1, HostSpeed::Full, device, &long, (false, false), sw), None);
    // No input endpoint: a configuration with no interface.
    let bare = [0x09, 0x02, 0x09, 0x00, 0x00, 0x01, 0x00, 0xA0, 0x32];
    assert_eq!(Carry::new(0, 1, HostSpeed::Full, device, &bare, (false, false), sw), None);
    // Address 0 is the default state's, not a session's.
    assert_eq!(Carry::new(0, 0, HostSpeed::Full, device, &config, (false, false), sw), None);
    assert!(Carry::new(0, 127, HostSpeed::Low, device, &config, (false, false), sw).is_some());
}

// --- the adopt -------------------------------------------------------------------

#[test]
fn the_attach_must_be_warm_and_of_the_same_speed() {
    let c = carry((false, false));
    assert_eq!(attach_check(&c, true, HostSpeed::Full), None);
    assert_eq!(attach_check(&c, false, HostSpeed::Full), Some(HostAdoptFailure::Cold));
    assert_eq!(attach_check(&c, true, HostSpeed::Low), Some(HostAdoptFailure::Speed));
}

#[test]
fn the_check_on_the_old_address() {
    let c = carry((false, false));
    let (dev, _) = pro_controller();
    // The carried descriptor: use the device.
    assert_eq!(decide(&c, Ok(&dev)), Adopt::Yes);
    // The Pro 3 receiver in its idle identity (2dc8:310b): another device.
    let pro3 =
        [0x12, 0x01, 0x00, 0x02, 0x00, 0x00, 0x00, 0x40, 0xC8, 0x2D, 0x0B, 0x31, 0x00, 0x01, 0x01, 0x02, 0x00, 0x01];
    assert_eq!(decide(&c, Ok(&pro3)), Adopt::No(HostAdoptFailure::OtherDevice));
    // A short reply is not the descriptor.
    assert_eq!(decide(&c, Ok(&dev[..8])), Adopt::No(HostAdoptFailure::OtherDevice));
    // NAKs until the limit: the device holds the address, but is busy.
    assert_eq!(decide(&c, Err((HostFailure::Timeout, Some(HostAnswer::Nak)))), Adopt::OnTrial);
    // No answer (a device at address 0 does not answer here), a STALL, a
    // bad packet: reset and enumerate.
    for e in [
        (HostFailure::Timeout, Some(HostAnswer::NoAnswer)),
        (HostFailure::Stall, Some(HostAnswer::Stall)),
        (HostFailure::BadPacket, Some(HostAnswer::BadCrc)),
        (HostFailure::NoPipe, None),
    ] {
        assert_eq!(decide(&c, Err(e)), Adopt::No(HostAdoptFailure::Check), "{e:?}");
    }
    // The check fits a short budget: at most two stages of CHECK_MS.
    const { assert!(2 * CHECK_MS <= 400) };
}

#[test]
fn the_watch_of_the_first_polls() {
    // Adopted: no deadline; the first report shows once.
    let mut w = Watch::new(1_000, false);
    assert_eq!(w.poll(false, 60_000), None, "NAKs: the controller may be off");
    assert_eq!(w.poll(true, 60_008), Some(Watched::FirstReport));
    assert_eq!(w.poll(true, 60_016), None);
    // On trial: a report in time.
    let mut w = Watch::new(1_000, true);
    assert_eq!(w.poll(false, 1_000 + DATA_MS - 1), None);
    assert_eq!(w.poll(true, 1_000 + DATA_MS - 1), Some(Watched::FirstReport));
    assert_eq!(w.poll(false, 1_000 + DATA_MS + 50), None);
    // On trial: none in time.
    let mut w = Watch::new(1_000, true);
    assert_eq!(w.poll(false, 1_000 + DATA_MS), Some(Watched::NoData));
    // Across the ms clock's wrap.
    let mut w = Watch::new(u32::MAX - 10, true);
    assert_eq!(w.poll(false, 5), None);
    assert_eq!(w.poll(false, DATA_MS), Some(Watched::NoData));
}

// --- the trace -------------------------------------------------------------------

/// The data stage NAKed until the check's limit.
const NAKS: Fault = Fault {
    addr: 1,
    request: 6,
    value_hi: 1,
    stage: HostStage::Data,
    answer: HostAnswer::Nak,
    bad_pid: None,
    setups: 1,
};

#[test]
fn the_trace_of_a_carried_session() {
    let mut t = Trace::new();
    t.earlier(carry_saved(52_310, 1, 0x2009));
    t.boot_line(Some(HostLine::Full), 0, 1);
    t.attach(402, true);
    t.adopted(531, 1, 0x2009);
    t.first_report(540, 0);
    let s: Vec<_> = t.reply().steps.iter().map(|s| (s.kind.unwrap(), s.time_ms, s.value, s.addr)).collect();
    assert_eq!(
        s,
        [
            (HostStepKind::CarrySaved, 52_310, Some(0x2009), Some(1)),
            (HostStepKind::Attach, 402, Some(1), None),
            (HostStepKind::Adopted, 531, Some(0x2009), Some(1)),
            (HostStepKind::FirstReport, 540, Some(0), None),
        ]
    );
}

#[test]
fn the_trace_of_a_failed_adopt() {
    let mut t = Trace::new();
    t.earlier(carry_saved(52_310, 1, 0x2009));
    t.attach(402, true);
    t.adopt_failed(733, HostAdoptFailure::Check, Some(HostFailure::Timeout), Some(NAKS));
    t.adopt_failed(900, HostAdoptFailure::Poll, Some(HostFailure::Stall), None);
    t.enumerated(9_020, 0x310B);
    let steps = &t.reply().steps;
    let f = steps.iter().nth(2).unwrap();
    assert_eq!((f.kind, f.value, f.failure), (Some(HostStepKind::AdoptFailed), Some(2), Some(HostFailure::Timeout)));
    assert_eq!((f.addr, f.stage, f.answer, f.setups), (Some(1), Some(HostStage::Data), Some(HostAnswer::Nak), Some(1)));
    let p = steps.iter().nth(3).unwrap();
    assert_eq!((p.value, p.failure, p.request), (Some(6), Some(HostFailure::Stall), None));
    assert!(steps.len() <= MAX_TRACE_STEPS);
    // The first report's drops saturate.
    let mut t = Trace::new();
    t.first_report(1, 70_000);
    assert_eq!(t.reply().steps.iter().next().unwrap().value, Some(u16::MAX));
}

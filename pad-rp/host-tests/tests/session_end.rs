//! The session end before the relay's restart (2026-11-09; design
//! §10.3.3, "The session end"): the order of the restart (the quiet
//! channel, then the end, then the restart), its time limits, both
//! directions and the menu's path (`relay.rs`); the command, its reply,
//! the read after the reset and the note for the next boot
//! (`session_end.rs`, `host_trace.rs`).

use pad_config::Added;
use pad_proto::host::{HostFailure, HostSendResult};
use pad_proto::host_trace::{HostAnswer, HostLine, HostStage, HostStep, HostStepKind, MAX_TRACE_STEPS};
use pad_rp_host_tests::host_trace::{Fault, Trace, end_command, end_reply, end_reset};
use pad_rp_host_tests::mode::Mode;
use pad_rp_host_tests::relay::{
    END_MAX_MS, EndState, RESTART_MAX_MS, RESTART_QUIET_MS, RestartStep, restart_after_change, restart_for,
    restart_step,
};
use pad_rp_host_tests::session_end::{
    END_COMMAND, END_PROBE_MS, END_REPLY_MS, EndCommand, EndSteps, MAX_END_STEPS, NOTE_LEN, product_id, read_note,
    refusal, reply_code, write_note,
};

/// What the config service does, step by step, from a change of `added`
/// at `changed` (ms): the times of the end's ask and of the restart.
/// `requests`: the times of the channel's requests after the change;
/// `session`: a Switch Pro device is polled; `done_after`: the host task
/// ends this long after the ask (`None`: never).
fn run(changed: u64, requests: &[u64], session: bool, done_after: Option<u64>) -> (Option<u64>, u64) {
    let mut end = EndState::NotAsked;
    let mut asked = None;
    let mut last = changed;
    let mut now = changed;
    loop {
        for &r in requests {
            if r <= now {
                last = last.max(r);
            }
        }
        if let (EndState::Asked(at), Some(d)) = (end, done_after)
            && now >= at + d
        {
            end = EndState::Done;
        }
        match restart_step(changed, last, session, end, now) {
            RestartStep::Restart => return (asked, now),
            RestartStep::End => {
                asked = Some(now);
                end = EndState::Asked(now);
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
fn the_order_is_quiet_channel_then_end_then_restart() {
    // The channel: padctl's `set` and its read back end at 1_020.
    let (asked, restart) = run(1_000, &[1_005, 1_020], true, Some(250));
    assert_eq!(asked, Some(1_020 + RESTART_QUIET_MS), "the end waits for the quiet channel");
    assert_eq!(restart, 1_020 + RESTART_QUIET_MS + 250, "the restart follows the end");
}

#[test]
fn no_session_no_end() {
    // An idle receiver (2dc8:310b), a keyboard, an empty port.
    let (asked, restart) = run(1_000, &[], false, None);
    assert_eq!(asked, None);
    assert_eq!(restart, 1_000 + RESTART_QUIET_MS);
}

#[test]
fn the_end_has_a_time_limit() {
    // The host task never ends (its polls stopped, the device went).
    let (asked, restart) = run(1_000, &[], true, None);
    let asked = asked.unwrap();
    assert_eq!(restart, asked + END_MAX_MS);
    // Never more than END_MAX_MS after the quiet channel's restart.
    assert!(restart - (1_000 + RESTART_QUIET_MS) <= END_MAX_MS);
    // A busy channel: the quiet wait ends at RESTART_MAX_MS, the end
    // adds at most END_MAX_MS.
    let busy: Vec<u64> = (1_000..4_000).step_by(100).collect();
    let (asked, restart) = run(1_000, &busy, true, None);
    assert_eq!(asked, Some(1_000 + RESTART_MAX_MS));
    assert_eq!(restart, 1_000 + RESTART_MAX_MS + END_MAX_MS);
}

#[test]
fn the_steps_one_by_one() {
    assert_eq!(restart_step(0, 0, true, EndState::NotAsked, 10), RestartStep::Wait(RESTART_QUIET_MS - 10));
    assert_eq!(restart_step(0, 0, true, EndState::NotAsked, RESTART_QUIET_MS), RestartStep::End);
    assert_eq!(restart_step(0, 0, false, EndState::NotAsked, RESTART_QUIET_MS), RestartStep::Restart);
    assert_eq!(restart_step(0, 0, true, EndState::Asked(300), 301), RestartStep::Wait(END_MAX_MS - 1));
    assert_eq!(restart_step(0, 0, true, EndState::Asked(300), 300 + END_MAX_MS), RestartStep::Restart);
    assert_eq!(restart_step(0, 0, true, EndState::Done, 301), RestartStep::Restart);
    // The session went away during the end: the end's state decides.
    assert_eq!(restart_step(0, 0, false, EndState::Asked(300), 400), RestartStep::Wait(END_MAX_MS - 100));
}

#[test]
fn the_menu_path() {
    // The menu changes `added` with no channel request: the last request
    // is long before the change. The quiet wait counts from the change.
    let (asked, restart) = run(60_000, &[], true, Some(300));
    assert_eq!(asked, Some(60_000 + RESTART_QUIET_MS));
    assert_eq!(restart, 60_000 + RESTART_QUIET_MS + 300);
    assert_eq!(restart_step(60_000, 12, true, EndState::NotAsked, 60_000), RestartStep::Wait(RESTART_QUIET_MS));
}

#[test]
fn both_directions_end_first() {
    // Relay on in an XInput++ boot, relay off in a relay boot: each one a
    // restart, each one with the end when a session runs.
    let on = restart_for(Added::Relay, Mode::XInputPlus, None);
    assert_eq!(on, Some((Mode::SwitchPro, Some(Mode::XInputPlus))));
    let off = restart_for(Added::Off, Mode::SwitchPro, Some(Mode::XInputPlus));
    assert_eq!(off, Some((Mode::XInputPlus, None)));
    for _ in [on, off] {
        let (asked, restart) = run(5_000, &[5_002], true, Some(400));
        assert_eq!(asked, Some(5_002 + RESTART_QUIET_MS));
        assert_eq!(restart, 5_002 + RESTART_QUIET_MS + 400);
    }
}

#[test]
fn a_change_back_after_the_ask_still_restarts() {
    // Relay on, then off again before the restart.
    let back = restart_for(Added::Off, Mode::XInputPlus, None);
    assert_eq!(back, None);
    // Before the ask: no restart.
    assert_eq!(restart_after_change(back, EndState::NotAsked, Mode::XInputPlus, None), None);
    // After the ask the host task has stopped: a restart in this boot's mode.
    assert_eq!(restart_after_change(back, EndState::Asked(10), Mode::XInputPlus, None), Some((Mode::XInputPlus, None)));
    assert_eq!(
        restart_after_change(None, EndState::Done, Mode::SwitchPro, Some(Mode::Hid)),
        Some((Mode::SwitchPro, Some(Mode::Hid)))
    );
    // A change that restarts anyway keeps its own target.
    let on = restart_for(Added::Relay, Mode::Hid, None);
    assert_eq!(restart_after_change(on, EndState::Asked(10), Mode::Hid, None), on);
}

#[test]
fn the_command_and_its_limits() {
    // dekuNukem, USB-HID-Notes.md: 80 05 ends the USB-only mode; 80 06 is
    // the fallback.
    assert_eq!(END_COMMAND, EndCommand::AllowTimeout);
    assert_eq!(EndCommand::AllowTimeout.bytes(), [0x80, 0x05]);
    assert_eq!(EndCommand::Reset.bytes(), [0x80, 0x06]);
    assert_eq!(EndCommand::AllowTimeout.code(), 0x8005);
    // The host task's part fits the config service's limit: the send's
    // tries (about 100 ms), the reply, the reset (60 ms SE0 and 50 frames),
    // the read with its two stages.
    let reset_ms = 60 + 50;
    assert!(100 + END_REPLY_MS + reset_ms + 2 * END_PROBE_MS < END_MAX_MS);
}

#[test]
fn the_reply_and_the_descriptor() {
    assert_eq!(reply_code(&[0x81, 0x05, 0x00]), Some(0x8105));
    assert_eq!(reply_code(&[0x30, 0x12]), None);
    assert_eq!(reply_code(&[0x81]), None);
    // The Pro 3 receiver idle: 2dc8:310b (descriptor bytes 8 to 11).
    let d = [0x12, 0x01, 0x00, 0x02, 0, 0, 0, 0x40, 0xC8, 0x2D, 0x0B, 0x31, 0, 1, 1, 2, 3, 1];
    assert_eq!(product_id(&d), Some(0x310B));
    assert_eq!(product_id(&d[..8]), None);
    assert_eq!(product_id(&[0x09, 0x02, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]), None);
}

#[test]
fn the_refusals() {
    assert_eq!(refusal(HostSendResult::Sent, None), None);
    assert_eq!(refusal(HostSendResult::NakTimeout, None), Some((HostFailure::Timeout, Some(HostAnswer::Nak), None)));
    assert_eq!(refusal(HostSendResult::NoAnswer, None), Some((HostFailure::Timeout, Some(HostAnswer::NoAnswer), None)));
    assert_eq!(
        refusal(HostSendResult::BadHandshake, Some(0xD2)),
        Some((HostFailure::BadPacket, Some(HostAnswer::BadPid), Some(0xD2)))
    );
    assert_eq!(refusal(HostSendResult::Stall, None), Some((HostFailure::Stall, Some(HostAnswer::Stall), None)));
    assert_eq!(refusal(HostSendResult::Failed, None), Some((HostFailure::Other, None, None)));
}

/// The data stage NAKed until the read's limit, as G2's first reads.
const NAKS: Fault = Fault {
    addr: 0,
    request: 6,
    value_hi: 1,
    stage: HostStage::Data,
    answer: HostAnswer::Nak,
    bad_pid: None,
    setups: 1,
};

fn steps(s: &[HostStep]) -> EndSteps {
    EndSteps::from_slice(s)
}

#[test]
fn the_note_goes_across_the_restart() {
    let s = steps(&[end_command(41_230, 0x8005, None), end_reply(41_246, 0x8105), end_reset(41_402, Ok(Some(0x310B)))]);
    let mut rec = [0u8; NOTE_LEN];
    write_note(&s, &mut rec);
    assert_eq!(read_note(&rec), Some(s.clone()));
    // A bit flip (a power cut leaves any bytes): no note.
    for at in [0, 5, 7, 12, 30] {
        let mut bad = rec;
        bad[at] ^= 0x10;
        assert_eq!(read_note(&bad), None, "byte {at}");
    }
    assert_eq!(read_note(&[0; NOTE_LEN]), None);
    assert_eq!(read_note(&[0xA5; NOTE_LEN]), None);
}

#[test]
fn the_largest_note_fits() {
    let big = HostStep {
        kind: Some(HostStepKind::EndReset),
        time_ms: u32::MAX,
        value: Some(u16::MAX),
        failure: Some(HostFailure::Other),
        addr: Some(u8::MAX),
        request: Some(u8::MAX),
        value_hi: Some(u8::MAX),
        stage: Some(HostStage::Status),
        answer: Some(HostAnswer::Overflow),
        bad_pid: Some(u8::MAX),
        setups: Some(u8::MAX),
    };
    let s = steps(&[big; MAX_END_STEPS]);
    let mut rec = [0u8; NOTE_LEN];
    write_note(&s, &mut rec);
    assert_eq!(read_note(&rec), Some(s));
}

#[test]
fn the_steps_of_a_refused_command_and_a_busy_device() {
    let c = end_command(900, 0x8005, Some((HostFailure::Timeout, Some(HostAnswer::Nak), None)));
    assert_eq!(
        (c.kind, c.value, c.failure, c.answer),
        (Some(HostStepKind::EndCommand), Some(0x8005), Some(HostFailure::Timeout), Some(HostAnswer::Nak))
    );
    let r = end_reset(1_420, Err((HostFailure::Timeout, Some(NAKS))));
    assert_eq!((r.kind, r.value, r.failure), (Some(HostStepKind::EndReset), None, Some(HostFailure::Timeout)));
    assert_eq!((r.addr, r.stage, r.answer, r.setups), (Some(0), Some(HostStage::Data), Some(HostAnswer::Nak), Some(1)));
}

#[test]
fn the_note_comes_first_in_the_trace() {
    let s = steps(&[end_command(41_230, 0x8005, None), end_reset(41_402, Ok(Some(0x310B)))]);
    let mut t = Trace::new();
    for st in s.iter() {
        t.earlier(*st);
    }
    t.boot_line(Some(HostLine::Full), 0, 1);
    t.attach(498, true);
    t.enumerated(631, 0x310B);
    let kinds: Vec<_> = t.reply().steps.iter().map(|s| s.kind.unwrap()).collect();
    assert_eq!(
        kinds,
        [HostStepKind::EndCommand, HostStepKind::EndReset, HostStepKind::Attach, HostStepKind::Enumerated]
    );
    assert!(t.reply().steps.len() <= MAX_TRACE_STEPS);
}

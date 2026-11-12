//! The host port's frame clock (§10.3.1; `src/host_record.rs`): the
//! frame interrupt's alarm rule, the wait between two polls, and a model
//! of core 1's time with the frame interrupt and thread mode.
//!
//! The model is the evidence for the core 1 stall of the step 2 round
//! (2026-11-07): with the step 2 rule, a late frame interrupt while thread
//! mode holds the bus sets an alarm in the past, for ever. The interrupt
//! then runs again and again, and thread mode never runs again: the stall
//! watch fires with every place marker at its wait part.

use pad_rp_host_tests::host_record::{
    FRAME_US, FrameAlarm, GIVE_UP_US, LEAD_US, MAX_RETRIES, RETRY_US, frame_alarm, poll_wait_us,
};

/// The frame interrupt's next alarm, also across the wrap of the timer's
/// low word.
#[test]
fn the_frame_alarm() {
    assert_eq!((LEAD_US, RETRY_US, MAX_RETRIES, GIVE_UP_US, FRAME_US), (10, 20, 4, 50, 1000));
    for base in [0u32, 1_000_000, u32::MAX - 500, u32::MAX - 1500] {
        let at = |dt: u32| base.wrapping_add(dt);
        let next = |dt: u32| FrameAlarm { at: at(dt), retries: 0 };
        let again = |dt: u32, retries: u8| FrameAlarm { at: at(dt), retries };
        // The step started the frame: the next one is 1 ms later.
        assert_eq!(frame_alarm(at(10), at(1000), false, 0), next(990));
        // Early (the step did nothing): the same frame.
        assert_eq!(frame_alarm(at(900), at(1000), false, 0), next(990));
        assert_eq!(frame_alarm(at(989), at(1000), false, 0), next(990));
        // Held, the frame far away: its time minus the lead.
        assert_eq!(frame_alarm(at(500), at(1000), true, 0), next(990));
        // Held at the frame's time, before and after it: again 20 µs later.
        assert_eq!(frame_alarm(at(995), at(1000), true, 0), again(1015, 1));
        assert_eq!(frame_alarm(at(1030), at(1000), true, 2), again(1050, 3));
        // The fifth look: no more. The next frame on the grid.
        assert_eq!(frame_alarm(at(1040), at(1000), true, MAX_RETRIES), next(1990));
        // Held 50 µs past the frame: the next frame on the grid.
        assert_eq!(frame_alarm(at(1050), at(1000), true, 1), next(1990));
        // The transfer started the frame already (the next frame moved).
        assert_eq!(frame_alarm(at(1003), at(2000), true, 3), next(1990));
        // Not held, the step did nothing although the frame was due (it
        // cannot, but the rule must not give the past).
        assert_eq!(frame_alarm(at(1005), at(1000), false, 0), next(1990));
        // The step 2 stall: the interrupt came at the give-up alarm, 995 µs
        // past the frame, and the bus is still held. The step 2 rule gave
        // 1990 again, in the past; now it is the next frame's alarm.
        assert_eq!(frame_alarm(at(1995), at(1000), true, 0), next(2990));
        // Far behind (core 1 paused by a flash erase, 45 ms).
        assert_eq!(frame_alarm(at(46_100), at(1000), true, 0), next(46_990));
        assert_eq!(frame_alarm(at(46_990), at(1000), false, 0), next(47_990));
    }
}

/// The alarm is always ahead of `now` (never in the past), for every
/// offset to the frame, held or not, at every look.
#[test]
fn the_frame_alarm_is_always_ahead() {
    for base in [0u32, u32::MAX - 3000] {
        for offset in -5000i32..5000 {
            let now = base.wrapping_add(10_000).wrapping_add_signed(offset);
            let next_frame = base.wrapping_add(10_000);
            for held in [false, true] {
                for retries in 0..=MAX_RETRIES {
                    let a = frame_alarm(now, next_frame, held, retries);
                    let ahead = a.at.wrapping_sub(now) as i32;
                    // At most one frame ahead, or the alarm of a frame
                    // that is further ahead than that.
                    let most = 1000.max(-offset - LEAD_US as i32);
                    assert!(ahead > 0 && ahead <= most, "{offset} {held} {retries}: {ahead}");
                    assert!(a.retries <= MAX_RETRIES);
                }
            }
        }
    }
}

/// The wait after a poll: `bInterval` frames, at least one frame.
#[test]
fn the_wait_between_polls() {
    assert_eq!(poll_wait_us(0), 1000);
    assert_eq!(poll_wait_us(1), 1000);
    assert_eq!(poll_wait_us(4), 4000);
    assert_eq!(poll_wait_us(10), 10_000);
    assert_eq!(poll_wait_us(255), 255_000);
    for i in 0..=255u8 {
        assert!(poll_wait_us(i) >= FRAME_US);
    }
}

/// The step 2 rule (`host_record::frame_alarm` at `df91ad8`), for the
/// model only.
fn step2_rule(now: u32, next_frame: u32, held: bool, _: &mut u8) -> u32 {
    let until = next_frame.wrapping_sub(now) as i32;
    if !held || until > 30 {
        next_frame.wrapping_sub(30)
    } else if until > -50 {
        now.wrapping_add(5)
    } else {
        next_frame.wrapping_add(970)
    }
}

/// The rule of step 2b.
fn step2b_rule(now: u32, next_frame: u32, held: bool, retries: &mut u8) -> u32 {
    let a = frame_alarm(now, next_frame, held, *retries);
    *retries = a.retries;
    a.at
}

/// A model of core 1, in steps of 1 µs: the frame interrupt (alarm 1)
/// and thread mode, which takes the bus lock for the steps in `holds`.
struct Core1 {
    /// The rule of the alarm.
    rule: fn(u32, u32, bool, &mut u8) -> u32,
    /// The patched driver of step 2b starts an overdue frame when thread
    /// mode releases the bus lock.
    start_at_release: bool,
    /// One run of the interrupt: the time before its step, and the time
    /// from its `now_us()` for the rule to the check in `arm`.
    entry_us: u64,
    after_us: u64,
    /// The thread's holds of the bus lock: (from, work in µs of thread
    /// time). Sorted by `from`. A hold starts at the first thread step at
    /// or after `from`.
    holds: Vec<(u64, u64)>,
    /// The long-packet fix (2026-11-07): the last `masked_us` of each hold
    /// run with core 1's interrupts off (one transaction); a pended
    /// interrupt waits for their end. 0: none.
    masked_us: u64,
    /// Before the masked part, the hold starts the next frame if it is
    /// `guard_us` or less away (the driver's frame guard, 100 µs at full
    /// speed): it waits for the frame's time and starts it. 0: no guard.
    guard_us: u64,
}

impl Core1 {
    /// No masked part and no guard (the models of steps 2 and 2b).
    const NO_MASK: Core1 = Core1 {
        rule: step2b_rule,
        start_at_release: true,
        entry_us: 4,
        after_us: 6,
        holds: Vec::new(),
        masked_us: 0,
        guard_us: 0,
    };
}

/// What the model saw.
#[derive(Debug, Default)]
struct Seen {
    /// The longest time with no thread step at all.
    longest_starve_us: u64,
    /// The most interrupt runs in a span of 1 ms.
    most_runs_in_1ms: usize,
    /// The longest time between two frame starts.
    longest_gap_us: u64,
    frames: u64,
    /// The latest frame start after its time on the grid.
    latest_frame_us: u64,
    /// The longest wait of a pended interrupt for the end of a masked part.
    longest_mask_wait_us: u64,
}

/// The timer's low word at the model's start: it wraps after 5 ms.
const BASE: u32 = u32::MAX - 5000;

fn low(t: u64) -> u32 {
    BASE.wrapping_add(t as u32)
}

impl Core1 {
    fn run(&self, end_us: u64) -> Seen {
        let mut seen = Seen::default();
        let mut t = 0u64;
        let mut next_frame = low(1000);
        let mut last_frame: Option<u64> = None;
        let mut alarm = Some(low(1000 - u64::from(LEAD_US)));
        let mut pending = false;
        let mut retries = 0u8;
        // Thread mode: the hold in work (µs left), the next hold.
        let mut holding: Option<u64> = None;
        let mut hold_ix = 0usize;
        let mut starve_from: Option<u64> = None;
        let mut runs: std::collections::VecDeque<u64> = Default::default();
        // When the interrupt was pended.
        let mut pended_at = 0u64;

        let mut start_frame = |at: u64, next_frame: &mut u32, seen: &mut Seen| {
            if let Some(l) = last_frame {
                seen.longest_gap_us = seen.longest_gap_us.max(at - l);
            }
            last_frame = Some(at);
            seen.frames += 1;
            let late = low(at).wrapping_sub(*next_frame) as i32;
            seen.latest_frame_us = seen.latest_frame_us.max(late.max(0) as u64);
            let missed = low(at).wrapping_sub(*next_frame) / FRAME_US;
            *next_frame = next_frame.wrapping_add((missed + 1) * FRAME_US);
        };

        while t < end_us {
            // Inside a hold's masked part the interrupt waits.
            let masked = holding.is_some_and(|left| left <= self.masked_us);
            if pending && !masked {
                // One run of the interrupt; thread mode gets nothing.
                pending = false;
                seen.longest_mask_wait_us = seen.longest_mask_wait_us.max(t - pended_at);
                starve_from.get_or_insert(t);
                runs.push_back(t);
                while runs.front().is_some_and(|&r| r + 1000 <= t) {
                    runs.pop_front();
                }
                seen.most_runs_in_1ms = seen.most_runs_in_1ms.max(runs.len());
                t += self.entry_us;
                let held = holding.is_some();
                if !held {
                    // `frame_due(LEAD_US)`: wait for the frame's time, start it.
                    let until = next_frame.wrapping_sub(low(t)) as i32;
                    if until <= LEAD_US as i32 {
                        t += until.max(0) as u64;
                        start_frame(t, &mut next_frame, &mut seen);
                    }
                }
                let at = (self.rule)(low(t), next_frame, held, &mut retries);
                t += self.after_us;
                if (at.wrapping_sub(low(t)) as i32) <= 0 {
                    // `arm`: the time has passed, pend at once (a tail-chain).
                    pending = true;
                    pended_at = t;
                    alarm = None;
                } else {
                    alarm = Some(at);
                }
                continue;
            }
            // A thread step.
            if let Some(from) = starve_from.take() {
                seen.longest_starve_us = seen.longest_starve_us.max(t - from);
            }
            match holding {
                Some(left) if left > 1 => {
                    if self.guard_us > 0 && left - 1 == self.masked_us {
                        // The frame guard: start a near frame first.
                        let until = next_frame.wrapping_sub(low(t)) as i32;
                        if until <= self.guard_us as i32 {
                            let wait = until.max(0) as u64;
                            if let Some(a) = alarm
                                && (1..=wait as i32).contains(&(a.wrapping_sub(low(t)) as i32))
                            {
                                pending = true;
                                pended_at = t + u64::from(a.wrapping_sub(low(t)));
                                alarm = None;
                            }
                            t += wait;
                            start_frame(t, &mut next_frame, &mut seen);
                            // Simpler than the pad: on the pad the interrupt
                            // runs during the guard's wait (it finds the bus
                            // held). Here it waits; only its wait for the
                            // masked part counts.
                            pended_at = pended_at.max(t);
                        }
                    }
                    holding = Some(left - 1);
                }
                Some(_) => {
                    holding = None;
                    if self.start_at_release && (next_frame.wrapping_sub(low(t)) as i32) <= 0 {
                        start_frame(t, &mut next_frame, &mut seen);
                    }
                }
                None => {
                    if let Some(&(from, work)) = self.holds.get(hold_ix)
                        && from <= t
                    {
                        holding = Some(work);
                        hold_ix += 1;
                    }
                }
            }
            t += 1;
            if alarm == Some(low(t)) {
                pending = true;
                pended_at = t;
                alarm = None;
            }
        }
        if let Some(from) = starve_from {
            seen.longest_starve_us = seen.longest_starve_us.max(t - from);
        }
        seen
    }
}

/// The step 2 round's stall, as a script: a hold that the interrupt
/// meets at a frame's time (the frame is given up), then a hold at the
/// given-up frame's next alarm, 970 µs after it.
fn the_stall_script() -> Vec<(u64, u64)> {
    vec![(4965, 15), (5960, 20)]
}

/// The step 2 rule with the script: core 1's thread mode stops for good
/// at 5.97 ms. The stall watch fires 2 s later (the round's records).
#[test]
fn the_step_2_rule_stops_thread_mode() {
    let core = Core1 {
        rule: step2_rule,
        start_at_release: false,
        entry_us: 4,
        after_us: 6,
        holds: the_stall_script(),
        ..Core1::NO_MASK
    };
    let seen = core.run(2_500_000);
    assert!(seen.longest_starve_us > 2_000_000, "{seen:?}");
}

/// The rule of step 2b with the same script: thread mode runs, and the
/// frames go on.
#[test]
fn the_step_2b_rule_keeps_thread_mode() {
    let core = Core1 {
        rule: step2b_rule,
        start_at_release: true,
        entry_us: 4,
        after_us: 6,
        holds: the_stall_script(),
        ..Core1::NO_MASK
    };
    let seen = core.run(100_000);
    assert!(seen.longest_starve_us <= 60, "{seen:?}");
    assert!(seen.longest_gap_us <= 1100, "{seen:?}");
    assert!(seen.frames >= 98, "{seen:?}");
}

/// The rule of step 2b for 3 s against many holds of many lengths (a
/// poll, a line-state sample, a control stage), at all offsets to the
/// frames: thread mode never waits long, the interrupt runs at most
/// 1 + MAX_RETRIES times in a frame, and a frame is late only by about a
/// hold.
#[test]
fn the_step_2b_rule_with_many_holds() {
    for (entry_us, after_us) in [(2, 2), (4, 6), (10, 10)] {
        let mut holds = Vec::new();
        // A small linear congruential generator: the same numbers each run.
        let mut x = 12345u64;
        let mut rand = |m: u64| {
            x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (x >> 33) % m
        };
        let mut t = 0u64;
        while t < 3_000_000 {
            let work = [3, 12, 15, 40, 120][rand(5) as usize];
            holds.push((t, work));
            t += work + 200 + rand(1100);
        }
        let core = Core1 { rule: step2b_rule, start_at_release: true, entry_us, after_us, holds, ..Core1::NO_MASK };
        let seen = core.run(3_000_000);
        let one_run = entry_us + after_us + u64::from(LEAD_US);
        assert!(seen.longest_starve_us <= one_run + 5, "{entry_us} {after_us}: {seen:?}");
        assert!(seen.most_runs_in_1ms <= 1 + usize::from(MAX_RETRIES) + 1, "{entry_us} {after_us}: {seen:?}");
        // The longest hold (120 µs of work, with the interrupt's runs in it).
        assert!(seen.longest_gap_us <= 1000 + 200, "{entry_us} {after_us}: {seen:?}");
        assert!(seen.frames >= 2990, "{entry_us} {after_us}: {seen:?}");
    }
}

/// The long-packet fix (2026-11-07): each transaction runs with core 1's
/// interrupts off, after the frame guard. A send's hold: up to about 45 µs
/// to encode a 64-byte packet (interrupts on), the guard (100 µs), then
/// the transaction, at most about 65 µs with the interrupts off. For 3 s
/// at all offsets to the frames: no frame starts late by more than a
/// hold's unmasked part and two runs of the interrupt, the frames go on,
/// and a pended interrupt never waits longer than one masked part.
#[test]
fn masked_transactions_keep_the_frames() {
    for (entry_us, after_us) in [(2, 2), (4, 6), (10, 10)] {
        for masked_us in [15, 40, 65] {
            let mut holds = Vec::new();
            let mut x = 777u64;
            let mut rand = |m: u64| {
                x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                (x >> 33) % m
            };
            let mut t = 0u64;
            while t < 3_000_000 {
                let work = masked_us + [1, 10, 45][rand(3) as usize];
                holds.push((t, work));
                t += work + 150 + rand(1100);
            }
            let core = Core1 { entry_us, after_us, holds, masked_us, guard_us: 100, ..Core1::NO_MASK };
            let seen = core.run(3_000_000);
            let one_run = entry_us + after_us + u64::from(LEAD_US);
            let label = format!("{entry_us} {after_us} {masked_us}: {seen:?}");
            assert!(seen.frames >= 2990, "{label}");
            assert!(seen.latest_frame_us <= 45 + 2 * one_run, "{label}");
            assert!(seen.longest_gap_us <= 1000 + 45 + 2 * one_run, "{label}");
            assert!(seen.longest_mask_wait_us <= masked_us + 1, "{label}");
            assert!(seen.longest_starve_us <= one_run + 5, "{label}");
        }
    }
}

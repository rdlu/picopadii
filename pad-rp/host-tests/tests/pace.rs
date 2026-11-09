//! The input loop's pace (`pad-rp/src/pace.rs`, 2026-11-09): the relay
//! boot's EP0 hang. A pass longer than the scan period must not keep the
//! other core 0 tasks (the USB task, EP0) from running.
//!
//! The executor model: two tasks, polled in turn. The input loop is the
//! firmware's wait on embassy-time's own `Timer` (and, for the cause, its
//! `Ticker`), on the mock clock. The other task stands for the USB task:
//! it runs each time the input loop gives the executor back.

use core::cell::Cell;
use core::future::Future;
use core::pin::pin;
use core::task::{Context, Waker};
use embassy_time::{Duration, Instant, MockDriver, Ticker, Timer};
use pad_rp_host_tests::pace::Pace;
use pad_rp_host_tests::profile::SCAN_US;

/// A pass longer than the period (the relay boot's pass on the S16).
const SLOW_PASS_US: u64 = SCAN_US + 10;
const PASSES: u32 = 100;

fn pass(passes: &Cell<u32>, us: u64) {
    MockDriver::get().advance(Duration::from_micros(us));
    passes.set(passes.get() + 1);
}

/// Runs `input` to its end, the other task after each poll that
/// returns. The most passes that ran with no turn of the other task.
fn most_passes_in_one_turn(input: impl Future<Output = ()>, passes: &Cell<u32>) -> u32 {
    let mut input = pin!(input);
    let mut cx = Context::from_waker(Waker::noop());
    let mut most = 0;
    loop {
        let before = passes.get();
        let done = input.as_mut().poll(&mut cx).is_ready();
        most = most.max(passes.get() - before);
        if done {
            return most;
        }
        // The other task runs; the clock goes on.
        MockDriver::get().advance(Duration::from_micros(1));
    }
}

/// The firmware's loop: a new timer at each pass (`main.rs`, input task).
async fn paced(passes: &Cell<u32>, pass_us: u64) {
    let mut pace = Pace::new(Instant::now().as_micros(), SCAN_US);
    for _ in 0..PASSES {
        let start = pace.next(Instant::now().as_micros());
        Timer::at(Instant::from_micros(start)).await;
        pass(passes, pass_us);
    }
}

/// The loop before the fix: a `Ticker`.
async fn ticked(passes: &Cell<u32>, pass_us: u64) {
    let mut ticker = Ticker::every(Duration::from_micros(SCAN_US));
    for _ in 0..PASSES {
        ticker.next().await;
        pass(passes, pass_us);
    }
}

// One test: the mock clock is global.
#[test]
fn a_slow_pass_gives_the_executor_back() {
    MockDriver::get().reset();

    // The cause: a late ticker never waits, so a pass longer than the
    // period runs every later pass in one turn. The USB task (EP0) never
    // runs again.
    let passes = Cell::new(0);
    assert_eq!(most_passes_in_one_turn(ticked(&passes, SLOW_PASS_US), &passes), PASSES);

    // The fix: one pass for each turn, however long the pass.
    let passes = Cell::new(0);
    assert_eq!(most_passes_in_one_turn(paced(&passes, SLOW_PASS_US), &passes), 1);
    assert_eq!(passes.get(), PASSES);

    // A short pass: one pass for each turn too, and the passes keep the
    // period (the latency of a key press does not change).
    let passes = Cell::new(0);
    let start = Instant::now();
    assert_eq!(most_passes_in_one_turn(paced(&passes, 5), &passes), 1);
    let took = Instant::now().duration_since(start).as_micros();
    let period = u64::from(PASSES) * SCAN_US;
    assert!((period..period + SCAN_US + 10).contains(&took), "{took} µs for {PASSES} passes");
}

#[test]
fn the_pace_keeps_the_period_and_drops_missed_ticks() {
    let mut p = Pace::new(1000, 50);
    // On time: one period after the last start.
    assert_eq!(p.next(1010), 1050);
    assert_eq!(p.next(1060), 1100);
    // Late (a pass of 120 µs): now, not the missed ticks one by one.
    assert_eq!(p.next(1220), 1220);
    // Then the period again, from the late start.
    assert_eq!(p.next(1230), 1270);
    // A flash step stopped both cores: one period from the restart.
    p.restart(50_000);
    assert_eq!(p.next(50_010), 50_050);
}

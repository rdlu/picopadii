//! The core 1 stall watch (design §6.5.1), the `core1-watch` feature: a
//! hang of core 1 ends in the crash record and BOOTSEL, not in a pad
//! that needs a person's hands (M6 round 7).
//!
//! - [`beat`], a core 1 task, moves [`stall::BEATS`] each
//!   [`stall::BEAT_MS`].
//! - [`check`], a core 0 task, looks each [`stall::CHECK_MS`] at the
//!   heartbeat and at the channel's inboxes ([`stall::Judge`]). It is not
//!   on the input pass: the input task never waits for it, and it holds
//!   the channel's lock for a copy of two words only.
//! - On a stall, [`check`] panics with the place markers
//!   ([`stall::Report`]). The panic handler (`crash.rs`) needs nothing
//!   from core 1: it writes the record and resets the whole chip with
//!   the watchdog, or with the ROM's BOOTSEL call after
//!   `crash::BOOTSEL_AFTER` crashes.
//! - [`paint`] fills core 1's stack before it starts, so the report
//!   tells how much of it was never used.
//!
//! The `stall-test` feature adds the triggers ([`beat`]): see
//! `profile::STALL_TEST_KEYS`.

use crate::link::FRONT;
use crate::stall::{self, Judge, Report, STACK_PAINT, Seen};
use core::sync::atomic::{AtomicUsize, Ordering};
use embassy_time::{Instant, Timer};

/// Core 1's stack: its lowest address and its length in words (0: not
/// painted).
static STACK_AT: AtomicUsize = AtomicUsize::new(0);
static STACK_WORDS: AtomicUsize = AtomicUsize::new(0);

/// Fills core 1's stack with [`STACK_PAINT`], before core 1 starts.
pub fn paint(stack: &mut [u8]) {
    for b in stack.as_chunks_mut::<4>().0 {
        *b = STACK_PAINT.to_ne_bytes();
    }
    STACK_AT.store(stack.as_ptr() as usize, Ordering::Relaxed);
    STACK_WORDS.store(stack.len() / 4, Ordering::Relaxed);
}

/// The bytes at the bottom of core 1's stack that it never used.
fn stack_free() -> u32 {
    let (at, words) = (STACK_AT.load(Ordering::Relaxed), STACK_WORDS.load(Ordering::Relaxed));
    let words = (0..words).map(|i| {
        // SAFETY: `paint` stored a static stack of `words` aligned words
        // (`Stack` is 32-byte aligned). Core 1 may write it meanwhile: a
        // volatile read of a word, used as a number only.
        unsafe { core::ptr::read_volatile((at as *const u32).add(i)) }
    });
    stall::unused(words)
}

/// Core 1: the heartbeat.
#[embassy_executor::task]
pub async fn beat() {
    let mut n = 0u32;
    #[cfg(feature = "stall-test")]
    let mut test = Test::default();
    loop {
        Timer::after_millis(stall::BEAT_MS).await;
        n = n.wrapping_add(1);
        // One writer: a store.
        stall::BEATS.store(n, Ordering::Relaxed);
        #[cfg(feature = "stall-test")]
        test.tick();
    }
}

/// `stall-test`: the keys held for [`crate::profile::STALL_TEST_HOLD_MS`]
/// stop core 1 in a busy loop (the heartbeat stops), or stop the config
/// service (the channel watch fires at the next channel request).
#[cfg(feature = "stall-test")]
#[derive(Default)]
struct Test {
    held_beats: u32,
}

#[cfg(feature = "stall-test")]
impl Test {
    fn tick(&mut self) {
        use crate::profile::{STALL_TEST_CHANNEL_KEYS, STALL_TEST_HOLD_MS, STALL_TEST_KEYS};
        let pins = crate::snapshot::read().pins.0;
        let core = pins & STALL_TEST_KEYS == STALL_TEST_KEYS;
        let channel = pins & STALL_TEST_CHANNEL_KEYS == STALL_TEST_CHANNEL_KEYS;
        if !core && !channel {
            self.held_beats = 0;
            return;
        }
        self.held_beats += 1;
        if u64::from(self.held_beats) * stall::BEAT_MS < STALL_TEST_HOLD_MS {
            return;
        }
        if core {
            defmt::info!("stall-test: core 1 stops");
            loop {
                cortex_m::asm::nop();
            }
        }
        defmt::info!("stall-test: the config service stops");
        crate::config_service::stop_for_test();
        self.held_beats = 0;
    }
}

/// Core 0: the watch.
#[embassy_executor::task]
pub async fn check() {
    let mut judge = Judge::new(Instant::now().as_millis());
    loop {
        Timer::after_millis(stall::CHECK_MS).await;
        let progress = FRONT.lock(|f| f.borrow().progress());
        let seen = Seen {
            beats: stall::BEATS.load(Ordering::Relaxed),
            waiting: progress.waiting,
            moves: progress.moves,
            flash_steps: crate::storage::steps(),
        };
        let Some(what) = judge.check(Instant::now().as_millis(), seen) else { continue };
        let report = Report {
            stall: what,
            beats: seen.beats,
            oled: stall::OLED.get(),
            lights: stall::LIGHTS.get(),
            config: stall::CONFIG.get(),
            events: stall::EVENTS.get(),
            host: stall::HOST.get(),
            stack_free: stack_free(),
        };
        panic!("{}", report);
    }
}

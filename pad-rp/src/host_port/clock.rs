//! The frame clock and the system clock of the host port.
//!
//! **The frame clock** (step 2, 2026-11-07; §10.3.1). The keep-alive
//! frames do not come from core 1's executor: its tasks share one
//! cooperative executor, and the round measured 15 ms between two ticks.
//! A hardware alarm of the timer (alarm 1; embassy's time driver has alarm
//! 0) interrupts core 1 [`LEAD_US`] before each frame start, on a fixed
//! 1 ms grid. The interrupt waits for the frame's time and sends the SOF
//! (the EOP at low speed). A transfer that holds the bus starts the frame
//! itself before its next transaction, or when it releases the bus after
//! the frame's time. The alarm's interrupt is enabled on core 1's NVIC
//! only: core 0 never takes it. The constants and the alarm's rule are in
//! `host_record.rs` ([`frame_alarm`]), with host tests.
//!
//! **Core 1 must always get time** (step 2b, 2026-11-07; §10.3.1, "The
//! core 1 stall"). The alarm is always ahead of the time now, and the
//! interrupt runs at most 1 + `MAX_RETRIES` times in a frame. Each poll is
//! one transaction, then a wait on the task's timer. The task's place
//! marker (`stall::HOST`) goes into the stall watch's crash message.
//!
//! **The frame clock only with a device** (2026-11-08). The driver
//! samples the line each 1 ms in thread mode (the attach and detach
//! events). [`watch_executor`] starts the frame interrupt when the line
//! shows a device (in the 100 ms debounce, before the attach event) and
//! stops it when the line is empty again. An empty port costs no
//! interrupt. The 1 ms line sample of [`watch_executor`] and the driver's
//! attach watch still run with an empty port.
//!
//! **The clock.** The driver runs its PIO programs at 48 MHz (send) and
//! 96 MHz (receive). It needs a system clock of 96 MHz or more, ideally
//! one with a short PIO divider: [`hal_config`] sets 132 MHz on the RP2040
//! (dividers 2.75 and 1.375) and 150 MHz on the RP2350 (3.125 and
//! 1.5625), owner 2026-11-08. The `clk-144` test build sets 144 MHz on
//! the RP2040 (dividers 3 and 1.5), 2026-11-09.

use super::publish_view;
use crate::host_record::{LEAD_US, frame_alarm};
use crate::stall;
use core::sync::atomic::{AtomicBool, AtomicPtr, AtomicU8, AtomicU32, Ordering};
use embassy_rp::clocks::{ClockConfig, PllConfig};
use embassy_rp::interrupt;
use embassy_rp::interrupt::InterruptExt;
use embassy_rp::peripherals::PIO0;
use embassy_time::Timer;
use padii_proto::host::MAX_LATE_PLACES;
use rp_pio_usb_host::Bus;

#[cfg(feature = "rp2040")]
use embassy_rp::pac::TIMER;
#[cfg(feature = "rp235x")]
use embassy_rp::pac::TIMER0 as TIMER;

/// The timer's alarm of the frame clock. embassy-rp's time driver has
/// alarm 0.
const ALARM: usize = 1;

/// The bus, for the frame interrupt (set once in [`super::run`], before the
/// interrupt is enabled).
pub(super) static BUS: AtomicPtr<Bus<'static, PIO0>> = AtomicPtr::new(core::ptr::null_mut());

/// The frame interrupt's numbers. Only the interrupt writes them (a load
/// and a store, on one core); [`super::reply`] reads them.
pub(super) static LONGEST_GAP_US: AtomicU32 = AtomicU32::new(0);
pub(super) static LONGEST_WAIT_US: AtomicU32 = AtomicU32::new(0);
pub(super) static LATE_PLACES: [AtomicU32; MAX_LATE_PLACES] = [const { AtomicU32::new(0) }; MAX_LATE_PLACES];
/// When [`watch_executor`] last ran, in µs of the timer's low word.
static TASK_RAN_AT: AtomicU32 = AtomicU32::new(0);
/// The frame interrupt's looks at the current frame while a transfer holds
/// the bus ([`frame_alarm`]). Only the interrupt reads and writes it.
static RETRIES: AtomicU8 = AtomicU8::new(0);

/// The HAL's config (owner, 2026-11-08): the system PLL from the 12 MHz
/// crystal at 132 MHz on the RP2040 (VCO 12 MHz × 132 = 1584 MHz, then ÷ 6
/// ÷ 2) and at 150 MHz on the RP2350 (VCO 1500 MHz, ÷ 5 ÷ 2; its own
/// default). The driver's PIO dividers: 2.75 and 1.375, 3.125 and 1.5625
/// (fractional; design §10.3.1 has what that does to the line). The USB
/// PLL (48 MHz), the ADC and the timer do not change. The WS2812 PIO
/// program and the I2C take their dividers from the clock at init. The
/// flash: boot2 (RP2040) reads with command 03h at clk_sys ÷ 2 (the
/// `rp2040-boot2` blob), so 66 MHz at 132 MHz.
///
/// The 144 MHz test build (`clk-144`, 2026-11-09): VCO 12 MHz × 120 =
/// 1440 MHz, ÷ 5 ÷ 2, the core at 1.15 V (the RP2040 datasheet's voltage
/// above 133 MHz), and boot2 at clk_sys ÷ 4, 36 MHz (`boot2.rs`). The
/// driver's dividers are 3, 1.5 and 24 (EOP).
pub fn hal_config() -> embassy_rp::config::Config {
    let mut config = embassy_rp::config::Config::default();
    config.clocks = ClockConfig::crystal(12_000_000);
    #[cfg(all(feature = "rp2040", not(feature = "clk-144")))]
    let pll = PllConfig { refdiv: 1, fbdiv: 132, post_div1: 6, post_div2: 2 };
    #[cfg(all(feature = "rp2040", feature = "clk-144"))]
    let pll = {
        config.clocks.core_voltage = embassy_rp::clocks::CoreVoltage::V1_15;
        PllConfig { refdiv: 1, fbdiv: 120, post_div1: 5, post_div2: 2 }
    };
    #[cfg(feature = "rp235x")]
    let pll = PllConfig { refdiv: 1, fbdiv: 125, post_div1: 5, post_div2: 2 };
    if let Some(xosc) = config.clocks.xosc.as_mut() {
        xosc.sys_pll = Some(pll);
    }
    config
}

/// The timer's low word: µs since the boot, wrapping.
pub(super) fn now_us() -> u32 {
    TIMER.timerawl().read()
}

/// The frame clock runs (core 1's thread code writes it).
static CLOCK_ON: AtomicBool = AtomicBool::new(false);

/// Starts the frame clock: the alarm's interrupt, on this core (core 1).
fn start_frame_clock(bus: &'static Bus<'static, PIO0>) {
    TASK_RAN_AT.store(now_us(), Ordering::Relaxed);
    // `inte` is shared with the time driver's alarm 0. Core 0 writes it
    // once, at its init, before core 1 starts: no race.
    TIMER.inte().modify(|w| w.set_alarm(ALARM, true));
    let irq = frame_irq();
    irq.unpend();
    irq.set_priority(embassy_rp::interrupt::Priority::P0);
    // SAFETY: the handler (`TIMER_IRQ_1`) takes no lock that thread code on
    // this core holds across an await; it only tries the bus lock. The
    // interrupt is enabled on core 1's NVIC only.
    unsafe { irq.enable() };
    CLOCK_ON.store(true, Ordering::Relaxed);
    arm(bus.next_frame_us().wrapping_sub(LEAD_US));
}

/// Stops the frame clock: the line is empty. The alarm is disarmed and its
/// interrupt disabled; `inte` stays as it is (shared with the time
/// driver). The driver's thread-mode line samples keep the frame grid
/// current (each lock's release starts a frame that is due), so a start
/// later takes up the grid.
fn stop_frame_clock() {
    let irq = frame_irq();
    irq.disable();
    // A 1 disarms the alarm (RP2040 datasheet §4.6.5, ARMED).
    TIMER.armed().write(|w| w.set_armed(1 << ALARM));
    TIMER.intr().write(|w| w.set_alarm(ALARM, true));
    irq.unpend();
    CLOCK_ON.store(false, Ordering::Relaxed);
}

#[cfg(feature = "rp2040")]
fn frame_irq() -> embassy_rp::interrupt::Interrupt {
    embassy_rp::interrupt::TIMER_IRQ_1
}

#[cfg(feature = "rp235x")]
fn frame_irq() -> embassy_rp::interrupt::Interrupt {
    embassy_rp::interrupt::TIMER0_IRQ_1
}

/// Sets the alarm to `at` (µs, the timer's low word). If `at` has passed,
/// the alarm would wait for the low word to wrap (72 minutes): the
/// interrupt is pended at once instead.
fn arm(at: u32) {
    TIMER.alarm(ALARM).write_value(at);
    // The wrapping difference as a signed number.
    if (at.wrapping_sub(now_us()) as i32) <= 0 {
        TIMER.armed().write(|w| w.set_armed(1 << ALARM));
        cortex_m::peripheral::NVIC::pend(frame_irq());
    }
}

#[cfg(feature = "rp2040")]
#[interrupt]
fn TIMER_IRQ_1() {
    frame_interrupt();
}

#[cfg(feature = "rp235x")]
#[interrupt]
fn TIMER0_IRQ_1() {
    frame_interrupt();
}

/// The frame clock's interrupt (core 1): starts the frame, measures, and
/// sets the alarm for the next one.
fn frame_interrupt() {
    TIMER.intr().write(|w| w.set_alarm(ALARM, true));
    let p = BUS.load(Ordering::Acquire);
    // SAFETY: `run` stores a `&'static Bus` before it enables the
    // interrupt; it is never freed. Null: not started (cannot happen).
    let Some(bus) = (unsafe { p.as_ref() }) else { return };
    let now = now_us();
    note_wait(now);
    let tick = bus.frame_interrupt(LEAD_US);
    if let Some(t) = tick
        && t.longest_gap_us > LONGEST_GAP_US.load(Ordering::Relaxed)
    {
        LONGEST_GAP_US.store(t.longest_gap_us, Ordering::Relaxed);
    }
    // `None`: a transfer holds the bus. It starts the frame itself before
    // its next transaction, or when it releases the bus; `frame_alarm`
    // looks again a few times, then goes to the next frame. The alarm is
    // always ahead: the interrupt costs at most 1 + MAX_RETRIES runs a frame.
    let alarm = frame_alarm(now_us(), bus.next_frame_us(), tick.is_none(), RETRIES.load(Ordering::Relaxed));
    RETRIES.store(alarm.retries, Ordering::Relaxed);
    arm(alarm.at);
}

/// Core 1's executor delay: the time since [`watch_executor`] last ran.
/// At the longest delay, the place markers show which task holds core 1
/// (the one that is not at its `WAIT` part; design §6.5.1).
fn note_wait(now: u32) {
    let wait = now.wrapping_sub(TASK_RAN_AT.load(Ordering::Relaxed));
    if wait <= LONGEST_WAIT_US.load(Ordering::Relaxed) {
        return;
    }
    LONGEST_WAIT_US.store(wait, Ordering::Relaxed);
    let places = [stall::OLED.get(), stall::LIGHTS.get(), stall::CONFIG.get(), stall::EVENTS.get()];
    for (to, p) in LATE_PLACES.iter().zip(places) {
        to.store(p, Ordering::Relaxed);
    }
}

/// A 1 ms task on core 1's executor: it notes when it runs, so that the
/// frame interrupt measures how late the executor is (the round's 15 ms).
/// It also starts the frame clock when the line shows a device, and stops
/// it when the line is empty (2026-11-08).
pub(super) async fn watch_executor(bus: &'static Bus<'static, PIO0>) {
    let mut ticks = 0u32;
    loop {
        ticks = ticks.wrapping_add(1);
        // The screen's view of the port, each 50 ms (step 2b).
        if ticks.is_multiple_of(50) {
            publish_view();
        }
        TASK_RAN_AT.store(now_us(), Ordering::Relaxed);
        let busy = bus.line_busy();
        if busy != CLOCK_ON.load(Ordering::Relaxed) {
            if busy {
                start_frame_clock(bus);
            } else {
                stop_frame_clock();
            }
        }
        Timer::after_micros(1000).await;
    }
}

//! The host port (M6, 2026-11-06; hard parts §9.1, the Rust stack
//! §10.3): a USB host on PIO0, D+ on GPIO 23 and D- on GPIO 24 (the
//! S16's board file). In the `host-port` build only.
//!
//! One task on core 1 owns the port ([`run`]): the PIO driver
//! (`rp-pio-usb-host`, patched), the bus layer (`embassy_usb::host`), the
//! enumeration (`host_enum.rs`), the retries, and the polls of the
//! device's input endpoint. It keeps a
//! [`Record`] that the channel answers (`HostPort`, `padctl host`). It
//! forwards nothing to the pad's own USB device and does not touch the
//! input pipeline (the relays come later, console authentication §2.6).
//!
//! **Why core 1.** The driver does a transaction as a busy loop in RAM.
//! A control transfer's stage takes the core for at most about 1 ms (the
//! patched driver waits a frame between the polls of a busy device). On
//! core 0 that would stop the input loop (CLAUDE.md: nothing blocks the
//! 1 ms input path). On core 1 it delays only the lights, the OLED and
//! the config service.
//!
//! **The modules** (2026-11-13; design §10.3.6). Each part has its own
//! file in this directory:
//!
//! - `clock.rs`: the frame clock (the alarm's interrupt and the 1 ms
//!   line watch) and the system clock (§10.3.1);
//! - `attach.rs`: the attach and detach events, the enumeration and its
//!   retries (§10.3.1);
//! - `serve.rs`: the polls of a configured device and the relay's report
//!   (§10.3.3);
//! - `switch_steps.rs`: the Switch host's steps after each poll (§10.3.2);
//! - `link.rs`: the channel's send, control transfer and record (§10.3.1);
//! - `adopt.rs`: the carried session (§10.3.4);
//! - `proxy.rs`: the capture proxy (stage 2);
//! - `power.rs`: the way off (gate 4).
//!
//! This file has the task ([`run`]), the state that the parts share, and
//! the screen's view of the port.
//!
//! **The way off** (2026-11-12, gate 4; `power.rs`). With the global
//! `added` at off, the task waits before it takes PIO0: no PIO program,
//! no line sample, no frame clock. Off to merge or relay starts it with
//! no restart; back to off restarts the pad (`relay::restart_for`).

mod adopt;
mod attach;
mod clock;
mod link;
pub mod power;
mod proxy;
mod serve;
mod switch_steps;

pub use adopt::{ask_carry, can_carry, carry_done};
pub use clock::hal_config;
pub use link::{LINK, reply};

use crate::host_record::Record;
use crate::host_switch::SwitchHost;
use crate::host_trace::{Trace, carry_saved};
use crate::{host_view, mode, relay, snapshot};
use attach::events;
use clock::{BUS, watch_executor};
use core::cell::RefCell;
use core::sync::atomic::Ordering;
use defmt::info;
use embassy_futures::join::join;
use embassy_rp::Peri;
use embassy_rp::bind_interrupts;
use embassy_rp::peripherals::{PIN_23, PIN_24, PIO0};
use embassy_sync::blocking_mutex::Mutex;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::signal::Signal;
use embassy_time::{Instant, Timer};
use rp_pio_usb_host::{Bus, Pulldown};
use static_cell::StaticCell;

bind_interrupts!(struct Irqs {
    PIO0_IRQ_0 => embassy_rp::pio::InterruptHandler<PIO0>;
});

/// The lock of the state that only core 1's tasks use (2026-11-12, gate 1
/// of the gates rerun): the record, the Switch host, the trace, the send
/// and the control transfer. A critical section takes hardware spinlock 31
/// and turns this core's interrupts off. Core 0 then waits at each of its
/// own critical sections (each input pass has one) while core 1 holds it,
/// and core 1's code here runs from the flash, with a cold cache after the
/// host task's other work: a rare 90 µs on core 0's pass with a device
/// streaming (A7). The frame interrupt waited too. These need no lock
/// between the cores: only core 1's thread mode uses them (the host task
/// and the config service), never an interrupt or core 0. The core 1 lock
/// (`core1_lock`; embassy-sync's `ThreadModeRawMutex` until 2026-12-11)
/// takes no spinlock and turns no interrupt off. It panics on core 0 and
/// in an interrupt.
type Core1 = crate::core1_lock::Core1RawMutex;

/// The record. The host task writes it, the config service reads it
/// (both on core 1, thread mode).
static RECORD: Mutex<Core1, RefCell<Record>> = Mutex::new(RefCell::new(Record::new()));
/// Wakes the host task's wait between two polls: a send or a control
/// transfer is queued.
static QUEUED: Signal<CriticalSectionRawMutex, ()> = Signal::new();
/// The Switch host (2026-11-07): the host task drives it; the config
/// service reads it and sets its rumble (both on core 1, thread mode).
static SWITCH: Mutex<Core1, RefCell<SwitchHost>> = Mutex::new(RefCell::new(SwitchHost::new()));

/// Wakes the host task's wait between two polls (core 0, the capture
/// proxy: a report of the Switch waits for the device).
pub fn wake() {
    QUEUED.signal(());
}

fn switch<R>(f: impl FnOnce(&mut SwitchHost) -> R) -> R {
    SWITCH.lock(|s| f(&mut s.borrow_mut()))
}

/// The attach trace (2026-11-09): the host task writes it, the config
/// service reads it (both on core 1, thread mode).
static TRACE: Mutex<Core1, RefCell<Trace>> = Mutex::new(RefCell::new(Trace::new()));

fn trace(f: impl FnOnce(&mut Trace)) {
    TRACE.lock(|t| f(&mut t.borrow_mut()));
}

/// The time for the record's log and the send's reply: ms since the boot.
#[allow(clippy::cast_possible_truncation, reason = "wraps after 49 days; the log's times are for one round")]
fn now_ms() -> u32 {
    Instant::now().as_millis() as u32
}

fn record(f: impl FnOnce(&mut Record)) {
    RECORD.lock(|r| f(&mut r.borrow_mut()));
}

/// Owns the host port: the frame clock, the attach and detach events,
/// the enumeration and the polls, on core 1. Never returns.
#[embassy_executor::task]
pub async fn run(pio: Peri<'static, PIO0>, dp: Peri<'static, PIN_23>, dm: Peri<'static, PIN_24>) -> ! {
    // The carried session of the boot before (2026-11-09), read and
    // cleared at the boot: it counts only for a port that runs from the
    // boot (`power.rs`). Not in a proxy boot (2026-11-13): the proxy runs
    // no handshake of its own, and an adopt starts the Switch host's.
    // Since 2026-11-13 any restart carries, also into a capture boot.
    let carry = crate::restart::take_carry().filter(|_| !crate::proxy::on());
    // With `added` at off, the task waits here: no PIO, no line samples,
    // no frame clock (gate 4, 2026-11-12).
    let carry = match power::wait().await {
        power::Start::Boot => carry,
        power::Start::Later => {
            info!("host port: on after a change of added");
            None
        }
    };
    // On core 1: `Pio::new` enables the PIO interrupt on the core that
    // calls it. The internal pull-downs (about 50 kΩ): the S16's
    // pull-downs on the port are not checked.
    static CELL: StaticCell<Bus<'static, PIO0>> = StaticCell::new();
    let bus: &'static Bus<'static, PIO0> = CELL.init(Bus::new(pio, dp, dm, Irqs, Pulldown::Internal));
    info!("host port: PIO0, D+ GPIO 23, D- GPIO 24");
    BUS.store(core::ptr::from_ref(bus).cast_mut(), Ordering::Release);
    // The carried session: first in the trace. The next warm attach gets
    // no reset.
    if let Some(c) = &carry {
        info!("host port: a carried session: {:04x}:{:04x} on address {}", c.device.vid, c.device.pid, c.address);
        trace(|t| t.earlier(carry_saved(c.saved_ms, c.address, c.device.pid)));
        rp_pio_usb_host::keep_warm_session();
    }
    join(watch_executor(bus), events(bus, carry)).await;
    // Both loop for ever.
    loop {
        Timer::after_secs(3600).await;
    }
}

/// The host port's view for the screen, into the snapshot when it changed.
fn publish_view() {
    let now = now_ms();
    let added = relay::added();
    let fresh = relay::REPORT.get().is_some_and(|h| h.fresh(now).is_some());
    let view = switch(|s| {
        let gyro = s.gyro_view();
        let r = s.view(now);
        let mut v = snapshot::HostView::NONE.with_product(r.product);
        v.state = r.state;
        v.battery = r.battery;
        v.rate = r.rate;
        v.firmware = r.firmware;
        v.added = added;
        v.relay = added == padii_config::Added::Relay && mode::active() == mode::Mode::SwitchPro;
        v.fresh = fresh;
        v.live = r.input.map(|(buttons, sticks)| host_view::live_of(buttons, sticks, gyro));
        v
    });
    if snapshot::read().host != view {
        snapshot::publish(|s| s.host = view);
    }
}

/// The menu's Test page (core 1's config service, 2026-11-08): a short
/// buzz of the controller ([`SwitchHost::buzz`]). Nothing without a
/// streaming controller.
pub fn buzz() {
    switch(|s| s.buzz(now_ms()));
}

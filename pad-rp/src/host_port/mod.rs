//! The host port (M6, 2026-11-06; hard parts §9.1, the Rust stack
//! §10.3): a USB host on PIO0, D+ on GPIO 23 and D- on GPIO 24 (the
//! S16's board file). In the `host-port` build only.
//!
//! One task on core 1 owns the port ([`run`]): the PIO driver
//! (`rp-pio-usb-host`, patched), the enumeration (`embassy-usb-host`), the
//! retries, and the polls of the device's input endpoint. It keeps a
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
//! **The send** (2026-11-07; §10.3.1). The channel's `HostSend` gives
//! bytes to this task through [`LINK`] (a [`SendBox`]). Between two
//! polls, the task sends them as one interrupt OUT transaction on the OUT
//! endpoint of the polled interface. A NAK, no answer or a bad handshake:
//! the task waits the endpoint's `bInterval` on its timer and tries again,
//! for about 100 ms ([`send_tries`]); the reply counts each kind
//! ([`SendTally`], the long-packet fix). Each try takes the bus lock through the guard,
//! as a poll does. The polls wait while a send runs.
//!
//! **The control transfer** (2026-11-07; §10.3.1). The channel's
//! `HostControl` gives one control transfer through [`LINK`] (a
//! [`ControlBox`]). Between two polls, the task runs it on the device's
//! EP0, as a send. The driver takes the bus lock for each transaction and
//! waits a frame after a NAK; a stage ends in 500 ms (50 ms with no data
//! stage). The polls wait while it runs.
//!
//! **The enumeration** (2026-11-11; §10.3.1). The task enumerates a
//! device in the order of a Switch 1 ([`enumerate`], the table of
//! `host_enum.rs`), not with `embassy-usb-host`'s `enumerate`: the 8BitDo
//! USB Adapter 2 left at that one's `SET_CONFIGURATION`.
//!
//! **The Switch host** (2026-11-07, M6 part 3; §10.3.2). After the
//! enumeration of a Switch Pro device (`057e:2009`), the task runs the
//! Switch handshake by itself: [`SWITCH`] (a [`SwitchHost`], with the
//! pure state machine of `pad-identity`) says what to do after each poll:
//! a string read on EP0 or an OUT report. It decodes each full
//! report into the record that the channel's `HostSwitch` reads. The
//! channel sets the rumble there; the task sends it as report `0x10`.
//!
//! **The relay** (2026-11-08, M6 part 3 step 2a; `relay.rs`). Each full
//! report of a streaming controller goes to core 0 through
//! [`relay::REPORT`], and its calibration through [`relay::CAL`]. A detach
//! clears them. The host's rumble from core 0 ([`relay::RUMBLE`]) goes to
//! the controller after each poll.
//!
//! **The carried session** (2026-11-09; `carry.rs`, design §10.3.4).
//! Before the relay's restart, the config service asks the task to carry
//! the session of a streaming Switch Pro device ([`ask_carry`]). Between
//! two polls, the task stops, reads the data toggles of its pipes, writes
//! the carry record for the next boot, and waits for the restart. The
//! frames go on until then. At the next boot, a warm attach gets its
//! resume and no reset; the task checks the device on its old address
//! and uses it with no enumeration ([`adopt`]), or resets the port and
//! enumerates as before.
//!
//! **The frame clock only with a device** (2026-11-08). The driver
//! samples the line each 1 ms in thread mode (the attach and detach
//! events). [`watch_executor`] starts the frame interrupt when the line
//! shows a device (in the 100 ms debounce, before the attach event) and
//! stops it when the line is empty again. An empty port costs no
//! interrupt. The 1 ms line sample of [`watch_executor`] and the driver's
//! attach watch still run with an empty port.
//!
//! **The way off** (2026-11-12, gate 4; `power.rs`). With the global
//! `added` at off, the task waits before it takes PIO0: no PIO program,
//! no line sample, no frame clock. Off to merge or relay starts it with
//! no restart; back to off restarts the pad (`relay::restart_for`).
//!
//! **The clock.** The driver runs its PIO programs at 48 MHz (send) and
//! 96 MHz (receive). It needs a system clock of 96 MHz or more, ideally
//! one with a short PIO divider: [`hal_config`] sets 132 MHz on the RP2040
//! (dividers 2.75 and 1.375) and 150 MHz on the RP2350 (3.125 and
//! 1.5625), owner 2026-11-08. The `clk-144` test build sets 144 MHz on
//! the RP2040 (dividers 3 and 1.5), 2026-11-09.

pub mod power;
mod proxy;

use crate::carry::{self, Adopt, Carry, Watch, Watched};
use crate::host_enum::{ADDRESS, ENUMERATION, EnumFacts, EnumStep, FIRST_READ_LEN, hid_report};
use crate::host_record::{
    ControlBox, ControlRequest, Device, Endpoint, LEAD_US, Next, Record, SendBox, SendTally, Tries, TryAnswer,
    control_reply, first_descriptor, frame_alarm, input_endpoint, output_endpoint, poll_wait_us, send_tries,
};
use crate::host_switch::{RelayFacts, SwitchHost};
use crate::host_trace::{Fault, OLD_ADDRESS, OLD_ADDRESS_MS, Trace, carry_saved};
use crate::{capture, host_view, mode, relay, snapshot, stall};
use core::cell::RefCell;
use core::sync::atomic::{AtomicBool, AtomicPtr, AtomicU8, AtomicU32, Ordering};
use defmt::{info, warn};
use embassy_futures::join::join;
use embassy_futures::select::{Either, select};
use embassy_rp::Peri;
use embassy_rp::bind_interrupts;
use embassy_rp::clocks::{ClockConfig, PllConfig};
use embassy_rp::interrupt;
use embassy_rp::interrupt::InterruptExt;
use embassy_rp::peripherals::{PIN_23, PIN_24, PIO0};
use embassy_sync::blocking_mutex::Mutex;
use embassy_sync::blocking_mutex::raw::{CriticalSectionRawMutex, ThreadModeRawMutex};
use embassy_sync::signal::Signal;
use embassy_sync::waitqueue::AtomicWaker;
use embassy_time::{Instant, Timer};
use embassy_usb::driver::host::{DeviceEvent, PipeError, UsbHostAllocator, UsbHostController, pipe};
use embassy_usb::driver::{Direction, EndpointAddress, EndpointInfo, EndpointType, Speed};
use embassy_usb_host::{BusController, BusHandle, BusState};
use pad_identity::switch_pro::host::{Out as SwitchOut, STRING_LEN};
use pad_proto::capture::{EP0_IN, Event as LogEvent};
use pad_proto::host::{
    HostControl, HostControlData, HostControlReply, HostControlResult, HostFailure, HostPortReply, HostSendReply,
    HostSendResult, HostSpeed, MAX_HOST_CONTROL_IN, MAX_HOST_REPORT, MAX_LATE_PLACES,
};
use pad_proto::{HostAdoptFailure, HostSwitch, HostSwitchReply};
use rp_pio_usb_host::{Bus, Handshake, PioUsbAllocator, PioUsbController, Pulldown};
use static_cell::StaticCell;

#[cfg(feature = "rp2040")]
use embassy_rp::pac::TIMER;
#[cfg(feature = "rp235x")]
use embassy_rp::pac::TIMER0 as TIMER;

bind_interrupts!(struct Irqs {
    PIO0_IRQ_0 => embassy_rp::pio::InterruptHandler<PIO0>;
});

/// The longest configuration descriptor that the record reads. A wired
/// Xbox 360 pad has 153 bytes; USB 2.0 allows 65535.
const CONFIG_LEN: usize = 512;

/// The timer's alarm of the frame clock. embassy-rp's time driver has
/// alarm 0.
const ALARM: usize = 1;

/// The lock of the state that only core 1's tasks use (2026-11-12, gate 1
/// of the gates rerun): the record, the Switch host, the trace, the send
/// and the control transfer. A critical section takes hardware spinlock 31
/// and turns this core's interrupts off. Core 0 then waits at each of its
/// own critical sections (each input pass has one) while core 1 holds it,
/// and core 1's code here runs from the flash, with a cold cache after the
/// host task's other work: a rare 90 µs on core 0's pass with a device
/// streaming (A7). The frame interrupt waited too. These need no lock
/// between the cores: only core 1's thread mode uses them (the host task
/// and the config service), never an interrupt or core 0. A
/// `ThreadModeRawMutex` takes no spinlock and turns no interrupt off; it
/// panics in an interrupt.
type Core1 = ThreadModeRawMutex;

/// The record. The host task writes it, the config service reads it
/// (both on core 1, thread mode).
static RECORD: Mutex<Core1, RefCell<Record>> = Mutex::new(RefCell::new(Record::new()));

/// The bus, for the frame interrupt (set once in [`run`], before the
/// interrupt is enabled).
static BUS: AtomicPtr<Bus<'static, PIO0>> = AtomicPtr::new(core::ptr::null_mut());

/// The frame interrupt's numbers. Only the interrupt writes them (a load
/// and a store, on one core); [`reply`] reads them.
static LONGEST_GAP_US: AtomicU32 = AtomicU32::new(0);
static LONGEST_WAIT_US: AtomicU32 = AtomicU32::new(0);
static LATE_PLACES: [AtomicU32; MAX_LATE_PLACES] = [const { AtomicU32::new(0) }; MAX_LATE_PLACES];
/// When [`watch_executor`] last ran, in µs of the timer's low word.
static TASK_RAN_AT: AtomicU32 = AtomicU32::new(0);
/// The frame interrupt's looks at the current frame while a transfer holds
/// the bus ([`frame_alarm`]). Only the interrupt reads and writes it.
static RETRIES: AtomicU8 = AtomicU8::new(0);

/// The send's hand-off (2026-11-07): the config service (through
/// [`LINK`]) and the host task, both on core 1, thread mode.
static SEND: Mutex<Core1, RefCell<SendBox>> = Mutex::new(RefCell::new(SendBox::new()));
/// Wakes the host task's wait between two polls: a send or a control
/// transfer is queued.
static QUEUED: Signal<CriticalSectionRawMutex, ()> = Signal::new();
/// Wakes the config service: a send ended.
static SEND_DONE: AtomicWaker = AtomicWaker::new();
/// The control transfer's hand-off (2026-11-07), as [`SEND`].
static CONTROL: Mutex<Core1, RefCell<ControlBox>> = Mutex::new(RefCell::new(ControlBox::new()));
/// Wakes the config service: a control transfer ended.
static CONTROL_DONE: AtomicWaker = AtomicWaker::new();
/// The Switch host (2026-11-07): the host task drives it; the config
/// service reads it and sets its rumble (both on core 1, thread mode).
static SWITCH: Mutex<Core1, RefCell<SwitchHost>> = Mutex::new(RefCell::new(SwitchHost::new()));

/// The carried session (2026-11-09): the config service asks for the
/// carry ([`ask_carry`]); the host task says when it stopped
/// ([`carry_done`]).
static CARRY_ASKED: AtomicBool = AtomicBool::new(false);
static CARRY_DONE: AtomicBool = AtomicBool::new(false);
/// The host task polls a device: it can take the carry between two polls.
static POLLING: AtomicBool = AtomicBool::new(false);

/// The relay's restart carries the session first: a Switch Pro device that
/// the task polls and that streams (2026-11-09). An idle receiver
/// (`2dc8:310b`), another device, a handshake that did not end or an
/// empty port: no carry.
pub fn can_carry() -> bool {
    POLLING.load(Ordering::Relaxed) && switch(|s| s.carry().is_some())
}

/// Asks the host task to carry the session (core 1's config service).
pub fn ask_carry() {
    CARRY_ASKED.store(true, Ordering::Relaxed);
    QUEUED.signal(());
}

/// The host task stopped its polls (with the carry record, or with
/// nothing to carry); the restart can go.
pub fn carry_done() -> bool {
    CARRY_DONE.load(Ordering::Relaxed)
}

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

/// The trace for the channel, with the driver's facts of the boot.
fn trace_reply() -> pad_proto::HostTrace {
    let line = rp_pio_usb_host::boot_line();
    let first = line.first.map(|l| match l {
        None => pad_proto::HostLine::Empty,
        Some(Speed::Low) => pad_proto::HostLine::Low,
        Some(Speed::Full | Speed::High) => pad_proto::HostLine::Full,
    });
    TRACE.lock(|t| {
        let mut t = t.borrow_mut();
        t.boot_line(first, line.empty_before_attach, rp_pio_usb_host::warm_resumes());
        t.reply().clone()
    })
}

/// The driver's last failed control transfer, as plain values.
fn take_fault() -> Option<Fault> {
    use pad_proto::{HostAnswer, HostStage};
    use rp_pio_usb_host::{Answer, Step};
    let f = rp_pio_usb_host::take_control_fault()?;
    let stage = match f.step {
        Step::Setup => HostStage::Setup,
        Step::Data => HostStage::Data,
        Step::Status => HostStage::Status,
    };
    let (answer, bad_pid) = match f.answer {
        Answer::NoAnswer => (HostAnswer::NoAnswer, None),
        Answer::Nak => (HostAnswer::Nak, None),
        Answer::Stall => (HostAnswer::Stall, None),
        Answer::BadPid(p) => (HostAnswer::BadPid, Some(p)),
        Answer::BadCrc => (HostAnswer::BadCrc, None),
        Answer::Toggle => (HostAnswer::Toggle, None),
        Answer::Overflow => (HostAnswer::Overflow, None),
    };
    Some(Fault { addr: f.addr, request: f.request, value_hi: f.value_hi, stage, answer, bad_pid, setups: f.setups })
}

/// The host task's side of the channel's `HostSend`: the config service
/// sets it at the start (`Service::set_host_link`).
pub struct Link;

/// The one [`Link`].
pub static LINK: Link = Link;

impl crate::channel::HostLink for Link {
    fn submit(&self, bytes: &[u8]) -> Result<(), HostSendReply> {
        SEND.lock(|b| b.borrow_mut().submit(bytes, now_ms()))?;
        QUEUED.signal(());
        Ok(())
    }

    fn poll_done(&self, cx: &mut core::task::Context<'_>) -> core::task::Poll<HostSendReply> {
        SEND_DONE.register(cx.waker());
        SEND.lock(|b| b.borrow_mut().collect()).map_or(core::task::Poll::Pending, core::task::Poll::Ready)
    }

    fn submit_control(&self, control: &HostControl<'_>) -> Option<HostControlReply> {
        let refused = control_box(|b| b.submit(control, now_ms()));
        if refused.is_none() {
            QUEUED.signal(());
        }
        refused
    }

    fn poll_control(&self, cx: &mut core::task::Context<'_>) -> core::task::Poll<HostControlReply> {
        CONTROL_DONE.register(cx.waker());
        control_box(ControlBox::collect).map_or(core::task::Poll::Pending, core::task::Poll::Ready)
    }

    fn switch(&self, req: &HostSwitch) -> HostSwitchReply {
        let now = now_ms();
        let facts = RelayFacts {
            added: relay::added(),
            switch_pro: mode::active() == mode::Mode::SwitchPro,
            handed: relay::REPORT.get(),
            sent: relay::sent_counts(),
        };
        let mut reply = switch(|s| {
            let mut r = s.request(req, now);
            r.relay = Some(s.relay_record(&facts, now));
            r
        });
        reply.trace = Some(trace_reply());
        // A new rumble goes at once, not after the poll's wait.
        if req.rumble.is_some() || req.auto.is_some() {
            QUEUED.signal(());
        }
        reply
    }

    fn relay_delay(&self, reset: bool) -> pad_proto::RelayDelayReply {
        crate::relay_delay::reply(reset, now_ms())
    }
}

fn control_box<R>(f: impl FnOnce(&mut ControlBox) -> R) -> R {
    CONTROL.lock(|b| f(&mut b.borrow_mut()))
}

fn send_box<R>(f: impl FnOnce(&mut SendBox) -> R) -> R {
    SEND.lock(|b| f(&mut b.borrow_mut()))
}

/// The time for the record's log and the send's reply: ms since the boot.
#[allow(clippy::cast_possible_truncation, reason = "wraps after 49 days; the log's times are for one round")]
fn now_ms() -> u32 {
    Instant::now().as_millis() as u32
}

/// The record as the channel's reply, for the config service.
pub fn reply() -> HostPortReply {
    // A critical section: the frame interrupt (core 1) does not write the
    // places in the middle of the copy.
    let (gap, wait, places) = cortex_m::interrupt::free(|_| {
        let places = LATE_PLACES.each_ref().map(|p| p.load(Ordering::Relaxed));
        (LONGEST_GAP_US.load(Ordering::Relaxed), LONGEST_WAIT_US.load(Ordering::Relaxed), places)
    });
    RECORD.lock(|r| {
        let mut r = r.borrow_mut();
        if gap != 0 {
            r.tick(gap);
        }
        if wait != 0 {
            r.late(wait, &places);
        }
        let mut reply = r.reply().clone();
        (reply.in_bad_crc, reply.in_toggle_drops) = rp_pio_usb_host::in_drops();
        reply.in_bad_packets = rp_pio_usb_host::in_bad_packets();
        reply
    })
}

fn record(f: impl FnOnce(&mut Record)) {
    RECORD.lock(|r| f(&mut r.borrow_mut()));
}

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
fn now_us() -> u32 {
    TIMER.timerawl().read()
}

/// Owns the host port: the frame clock, the attach and detach events,
/// the enumeration and the polls, on core 1. Never returns.
#[embassy_executor::task]
pub async fn run(pio: Peri<'static, PIO0>, dp: Peri<'static, PIN_23>, dm: Peri<'static, PIN_24>) -> ! {
    // The carried session of the boot before (2026-11-09), read and
    // cleared at the boot: it counts only for a port that runs from the
    // boot (`power.rs`).
    let carry = crate::restart::take_carry();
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
async fn watch_executor(bus: &'static Bus<'static, PIO0>) {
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

type Ctrl = BusController<'static, PioUsbController<'static, 'static, PIO0>>;
type Handle = BusHandle<'static, PioUsbAllocator<'static, 'static, PIO0>>;

/// The attach and detach events; for each attach, a session. The first
/// attach may carry on the session of the boot before (`carry`).
async fn events(bus: &'static Bus<'static, PIO0>, mut carry: Option<Carry>) {
    static STATE: BusState = BusState::new();
    static CONFIG: StaticCell<[u8; CONFIG_LEN]> = StaticCell::new();
    let config = CONFIG.init([0; CONFIG_LEN]);
    let (mut ctrl, handle) = embassy_usb_host::bus(bus.controller(), &STATE);
    loop {
        stall::HOST.at(stall::host::WAIT, 0);
        let resumes = rp_pio_usb_host::warm_resumes();
        let speed = match ctrl.wait_for_device_event().await {
            DeviceEvent::Connected(speed) => speed,
            DeviceEvent::Disconnected => {
                detached();
                continue;
            }
            // Overcurrent: the S16's port has no sense line.
            _ => continue,
        };
        let Some(s) = host_speed(speed) else {
            warn!("host port: a high-speed device");
            record(|r| {
                r.attach(HostSpeed::Full, now_ms());
                r.failed(HostFailure::Other);
            });
            stall::HOST.at(stall::host::DETACH, 0);
            wait_detach(&mut ctrl).await;
            record(|r| r.detach(now_ms()));
            continue;
        };
        record(|r| r.attach(s, now_ms()));
        capture::host_event(LogEvent::Attach);
        // A warm attach: the driver resumed the device (before its reset,
        // or with no reset for a carried session).
        let warm = rp_pio_usb_host::warm_resumes() != resumes;
        let kept = rp_pio_usb_host::take_kept_session();
        trace(|t| t.attach(now_ms(), warm));
        info!("host port: attach, {} speed, warm {}, no reset {}", s.name(), warm, kept);
        let adopted = match carry.take() {
            Some(c) => adopt(&mut ctrl, &handle, s, kept, &c, config).await,
            None => Adopted::No,
        };
        match adopted {
            Adopted::Detached => {}
            Adopted::No => {
                // The driver resumed the device and did not reset it: the
                // enumeration needs the reset.
                if kept {
                    stall::HOST.at(stall::host::RESET, 0);
                    ctrl.controller_mut().bus_reset().await;
                }
                session(&mut ctrl, &handle, speed, s, config).await;
            }
        }
        // A carry asked while no session could take it: nothing to carry.
        if CARRY_ASKED.load(Ordering::Relaxed) && !CARRY_DONE.load(Ordering::Relaxed) {
            CARRY_DONE.store(true, Ordering::Relaxed);
            crate::config_service::wake();
        }
        free_addresses(&handle);
        info!("host port: detach");
        if crate::proxy::on() {
            let ((to_device, lost_out), (to_console, lost_in)) = crate::proxy::counts();
            info!(
                "proxy: {} reports to the device ({} lost), {} to the Switch ({} lost)",
                to_device, lost_out, to_console, lost_in
            );
        }
        detached();
    }
}

/// The device went away: the log, the record, the trace, the Switch host
/// and the relay. In a proxy boot the device side leaves the bus too
/// (2026-11-12, `proxy::host_detached`).
fn detached() {
    capture::host_event(LogEvent::Detach);
    record(|r| r.detach(now_ms()));
    trace(|t| t.detach(now_ms()));
    switch(SwitchHost::detach);
    relay_reset();
    crate::proxy::host_detached();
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
        v.relay = added == pad_config::Added::Relay && mode::active() == mode::Mode::SwitchPro;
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

/// A detach: the relay has no report and no calibration (core 0 then
/// sends neutral reports).
fn relay_reset() {
    relay::REPORT.clear(now_ms());
    relay::CAL.put(&pad_identity::switch_pro::Calibration::default(), false);
}

/// One attach, until its detach: the enumeration with its retries, then
/// the polls of the input endpoint.
async fn session(ctrl: &mut Ctrl, handle: &Handle, speed: Speed, s: HostSpeed, config: &mut [u8; CONFIG_LEN]) {
    let mut tries = Tries::new();
    loop {
        // One device on the root port, no hub: every address is free
        // again. (A failed `enumerate` can keep its address.)
        free_addresses(handle);
        stall::HOST.at(stall::host::ENUM, 0);
        // The try starts after its reset; no fault of an earlier transfer.
        let start = now_ms();
        let _ = rp_pio_usb_host::take_control_fault();
        // The root port's first request (2026-11-11, as a Switch 1): 18
        // bytes of the device descriptor on address 0, then a second reset.
        if let Err(f) = first_read(handle, speed).await {
            warn!("host port: the first descriptor read failed: {}", f.name());
            record(|r| r.failed(f));
            let fault = take_fault();
            let now = now_ms();
            trace(|t| t.failed(true, now, now.wrapping_sub(start), f, fault));
            if TRACE.lock(|t| t.borrow().probe_old_address(fault.as_ref())) {
                let result = read_old_address(handle, speed).await.map_err(|f| (f, take_fault()));
                trace(|t| t.old_address(now_ms(), result));
            }
            switch(|s| s.set_asleep(f == HostFailure::Timeout));
            if retry(ctrl, &mut tries, f).await {
                continue;
            }
            return;
        }
        stall::HOST.at(stall::host::RESET, 0);
        ctrl.controller_mut().bus_reset().await;
        capture::host_event(LogEvent::Reset);
        stall::HOST.at(stall::host::ENUM, 0);
        let failure = match enumerate(handle, speed, config).await {
            Ok((device, n)) => {
                info!("host port: {:04x}:{:04x}, class {:02x}", device.vid, device.pid, device.class);
                trace(|t| t.enumerated(now_ms(), device.pid));
                let bytes = config.get(..n).unwrap_or(&[]);
                match RECORD.lock(|r| r.borrow_mut().enumerated(&device, bytes, now_ms())) {
                    // The device is configured (`enumerate` sent
                    // SET_CONFIGURATION): read its reports until it goes.
                    Ok(()) => {
                        switch(|sw| sw.set_asleep(false));
                        // The capture proxy runs no handshake of its own.
                        if crate::proxy::on() {
                            proxy::enumerated();
                        } else {
                            switch(|sw| sw.enumerated(device.vid, device.pid, now_ms()));
                        }
                        let target = Target { addr: ADDRESS, speed: s, device, config: bytes };
                        match serve(ctrl, handle, &target, None).await {
                            Served::Stopped(_) | Served::NoData => {
                                stall::HOST.at(stall::host::DETACH, 0);
                                wait_detach(ctrl).await;
                            }
                            Served::Detached => {}
                        }
                        return;
                    }
                    Err(f) => f,
                }
            }
            Err(f) => {
                record(|r| r.failed(f));
                f
            }
        };
        let fault = take_fault();
        let now = now_ms();
        trace(|t| t.failed(false, now, now.wrapping_sub(start), failure, fault));
        warn!("host port: the enumeration failed: {}", failure.name());
        switch(|s| s.set_asleep(failure == HostFailure::Timeout));
        if !retry(ctrl, &mut tries, failure).await {
            return;
        }
    }
}

/// After a failed try: the back-off and a bus reset, then `true` (try
/// again); or `false` when the session ends (a detach, or no more tries:
/// then it waits for the detach).
async fn retry(ctrl: &mut Ctrl, tries: &mut Tries, failure: HostFailure) -> bool {
    match tries.failed(failure) {
        Next::Retry { after_ms } => {
            // The back-off; a detach ends the session.
            stall::HOST.at(stall::host::BACK_OFF, 0);
            if let Either::Second(()) = select(Timer::after_millis(after_ms), wait_detach(ctrl)).await {
                return false;
            }
            record(Record::retry);
            info!("host port: retry after {} ms, with a bus reset", after_ms);
            stall::HOST.at(stall::host::RESET, 0);
            ctrl.controller_mut().bus_reset().await;
            true
        }
        Next::GiveUp => {
            stall::HOST.at(stall::host::DETACH, 0);
            wait_detach(ctrl).await;
            false
        }
    }
}

/// The root port's first request (USB 2.0 §9.1.2; 2026-11-11, as a
/// Switch 1, `host_enum.rs`): GET_DESCRIPTOR of the device descriptor with
/// `wLength` 18 on address 0, on an EP0 of the speed's largest packet. A
/// device sends 18 bytes or its first packet (a short packet ends the
/// stage); [`first_descriptor`] checks it. The enumeration then starts
/// after a second reset.
async fn first_read(handle: &Handle, speed: Speed) -> Result<u8, HostFailure> {
    use embassy_usb::driver::host::UsbPipe;
    let ep0 = EndpointInfo {
        addr: EndpointAddress::from_parts(0, Direction::In),
        ep_type: EndpointType::Control,
        max_packet_size: speed.max_packet_size(),
        interval_ms: 0,
    };
    let mut p = handle.alloc_pipe::<pipe::Control, pipe::InOut>(0, &ep0, None).map_err(|_| HostFailure::NoPipe)?;
    let mut buf = [0u8; FIRST_READ_LEN];
    // wLength 18: `FIRST_READ_LEN`.
    const _: () = assert!(FIRST_READ_LEN == 0x12);
    let setup = [0x80, 0x06, 0x00, 0x01, 0x00, 0x00, 0x12, 0x00];
    let n = p.control_in(&setup, &mut buf).await.map_err(pipe_failure)?;
    first_descriptor(buf.get(..n).unwrap_or(&[])).ok_or(HostFailure::BadDescriptor)
}

/// The length of the buffer for the optional reads of the enumeration
/// (string 0, the HID report descriptor). A longer HID report descriptor
/// is read in part.
const SCRATCH_LEN: usize = 256;

/// The enumeration after the second reset, in the order of a Switch 1
/// (2026-11-11; `host_enum.rs`, design §10.3.1): the steps of
/// [`ENUMERATION`] on EP0. A needed step that fails ends the try; an
/// optional one is logged and skipped. Returns the device and the
/// configuration descriptor's length in `config`; the device has
/// [`ADDRESS`] and is configured.
async fn enumerate(
    handle: &Handle,
    speed: Speed,
    config: &mut [u8; CONFIG_LEN],
) -> Result<(Device, usize), HostFailure> {
    use embassy_usb::driver::host::UsbPipe;
    const _: () = assert!(ADDRESS == OLD_ADDRESS);
    let mut facts = EnumFacts { address: ADDRESS, ..EnumFacts::default() };
    let mut p = ep0_pipe(handle, 0, speed.max_packet_size())?;
    let mut max_packet0 = 8;
    let mut device = None;
    let mut dev = [0u8; 18];
    // In the task's future (a static), not on core 1's stack.
    let mut scratch = [0u8; SCRATCH_LEN];
    for step in ENUMERATION {
        let Some(setup) = step.setup(&facts) else { continue };
        capture::host_setup(&setup);
        let done: Result<(), HostFailure> = match step {
            EnumStep::Device8 => {
                let n = control_in_tries(&mut p, &setup, &mut dev[..8], step.tries()).await?;
                max_packet0 = first_descriptor(dev.get(..n).unwrap_or(&[])).ok_or(HostFailure::BadDescriptor)?;
                // EP0 with the device's packet size, still on address 0.
                p = ep0_pipe(handle, 0, u16::from(max_packet0))?;
                Ok(())
            }
            EnumStep::Device18 => {
                let n = control_in_tries(&mut p, &setup, &mut dev, step.tries()).await?;
                capture::host_input(EP0_IN, dev.get(..n).unwrap_or(&[]));
                device = Some(Device::parse(dev.get(..n).unwrap_or(&[])).ok_or(HostFailure::BadDescriptor)?);
                Ok(())
            }
            EnumStep::SetAddress => {
                // The driver waits 10 ms after it.
                p.control_out(&setup, &[]).await.map_err(pipe_failure)?;
                p = ep0_pipe(handle, ADDRESS, u16::from(max_packet0))?;
                Ok(())
            }
            EnumStep::Config9 => {
                let n = control_in_tries(&mut p, &setup, &mut config[..9], step.tries()).await?;
                if n < 9 || !facts.header(&config[..9]) {
                    return Err(HostFailure::BadDescriptor);
                }
                if usize::from(facts.total_len) > CONFIG_LEN {
                    return Err(HostFailure::TooLarge);
                }
                Ok(())
            }
            EnumStep::Config => {
                let total = usize::from(facts.total_len);
                let n = control_in_tries(&mut p, &setup, &mut config[..total], step.tries()).await?;
                // The first 64 bytes into the capture log.
                capture::host_input(EP0_IN, config.get(..n).unwrap_or(&[]));
                // USB 2.0 §9.4.3: all `wTotalLength` bytes.
                if n != total {
                    return Err(HostFailure::BadDescriptor);
                }
                let cap = u16::try_from(SCRATCH_LEN).unwrap_or(u16::MAX);
                facts.hid = hid_report(&config[..n]).map(|(i, len)| (i, len.min(cap)));
                Ok(())
            }
            EnumStep::SetConfiguration => p.control_out(&setup, &[]).await.map_err(pipe_failure),
            // The same bytes again.
            EnumStep::ConfigAgain => {
                let total = usize::from(facts.total_len);
                p.control_in(&setup, &mut config[..total]).await.map(|_| ()).map_err(pipe_failure)
            }
            EnumStep::Languages(_) | EnumStep::HidReport => {
                let want = usize::from(u16::from_le_bytes([setup[6], setup[7]])).min(SCRATCH_LEN);
                p.control_in(&setup, &mut scratch[..want]).await.map(|_| ()).map_err(pipe_failure)
            }
        };
        if let Err(f) = done {
            capture::host_event(if f == HostFailure::Stall { LogEvent::Stall } else { LogEvent::Abort });
            if step.needed() {
                return Err(f);
            }
            info!("host port: the optional request {=[u8]:02x} failed: {}", setup, f.name());
        }
    }
    let device = device.ok_or(HostFailure::BadDescriptor)?;
    Ok((device, usize::from(facts.total_len)))
}

/// EP0 of the device on `addr`, packets of `max_packet` bytes.
fn ep0_pipe(handle: &Handle, addr: u8, max_packet: u16) -> Result<ControlPipe, HostFailure> {
    let ep0 = EndpointInfo {
        addr: EndpointAddress::from_parts(0, Direction::In),
        ep_type: EndpointType::Control,
        max_packet_size: max_packet,
        interval_ms: 0,
    };
    handle.alloc_pipe::<pipe::Control, pipe::InOut>(addr, &ep0, None).map_err(|_| HostFailure::NoPipe)
}

/// A control read, tried `tries` times 1 ms apart (as embassy-usb-host's
/// enumeration did for the device descriptor). The bytes' count.
async fn control_in_tries(
    p: &mut ControlPipe,
    setup: &[u8; 8],
    buf: &mut [u8],
    tries: u8,
) -> Result<usize, HostFailure> {
    use embassy_usb::driver::host::UsbPipe;
    let mut last = HostFailure::Other;
    for t in 0..tries {
        if t > 0 {
            Timer::after_millis(1).await;
        }
        match p.control_in(setup, buf).await {
            Ok(n) => return Ok(n),
            Err(e) => last = pipe_failure(e),
        }
    }
    Err(last)
}

/// The warm attach diagnosis (2026-11-09): a read of the device
/// descriptor (18 bytes) on [`OLD_ADDRESS`], with a short time limit. A
/// device that answers there kept the address of the last session: it
/// did not take the reset.
async fn read_old_address(handle: &Handle, speed: Speed) -> Result<(), HostFailure> {
    use embassy_usb::driver::host::{TimeoutConfig, UsbPipe};
    let ep0 = EndpointInfo {
        addr: EndpointAddress::from_parts(0, Direction::In),
        ep_type: EndpointType::Control,
        max_packet_size: speed.max_packet_size(),
        interval_ms: 0,
    };
    let mut p =
        handle.alloc_pipe::<pipe::Control, pipe::InOut>(OLD_ADDRESS, &ep0, None).map_err(|_| HostFailure::NoPipe)?;
    let limit = core::time::Duration::from_millis(OLD_ADDRESS_MS);
    let mut timeout = TimeoutConfig::default();
    timeout.data_timeout = limit;
    timeout.no_data_timeout = limit;
    p.set_timeout(timeout);
    let mut buf = [0u8; 18];
    let setup = [0x80, 0x06, 0x00, 0x01, 0x00, 0x00, 0x12, 0x00];
    p.control_in(&setup, &mut buf).await.map_err(pipe_failure)?;
    Ok(())
}

/// How [`adopt`] ended.
enum Adopted {
    /// The carried session was not used (or none): reset and enumerate.
    No,
    /// The adopted device went away.
    Detached,
}

/// The carried session after the restart (2026-11-09, `carry.rs`): the
/// attach of `speed`, `kept` with no reset. The device descriptor on the
/// old address, at most [`carry::CHECK_MS`] for each stage, decides
/// ([`carry::decide`]). Then the polls run with the carried endpoints and
/// data toggles, and the Switch host goes on from what it learned. A
/// failure goes into the trace; the caller resets the port and
/// enumerates.
async fn adopt(
    ctrl: &mut Ctrl,
    handle: &Handle,
    speed: HostSpeed,
    kept: bool,
    c: &Carry,
    config: &mut [u8; CONFIG_LEN],
) -> Adopted {
    let failed = |why: HostAdoptFailure, failure: Option<HostFailure>, fault: Option<Fault>| {
        warn!("host port: the carried session was not used: {}", why.name());
        trace(|t| t.adopt_failed(now_ms(), why, failure, fault));
        relay_reset();
        Adopted::No
    };
    if let Some(why) = carry::attach_check(c, kept, speed) {
        return failed(why, None, None);
    }
    stall::HOST.at(stall::host::ADOPT, 0);
    let _ = rp_pio_usb_host::take_control_fault();
    let mut buf = [0u8; 18];
    let check = match check_old_address(handle, c, &mut buf).await {
        Ok(n) => Ok(buf.get(..n).unwrap_or(&[])),
        Err(f) => Err((f, take_fault())),
    };
    let decision = carry::decide(c, check.map_err(|(f, fault)| (f, fault.map(|x| x.answer))));
    let on_trial = match decision {
        Adopt::Yes => false,
        Adopt::OnTrial => true,
        Adopt::No(why) => {
            let (failure, fault) = match check {
                Ok(_) => (None, None),
                Err((f, fault)) => (Some(f), fault),
            };
            return failed(why, failure, fault);
        }
    };
    let n = c.config().len();
    config[..n].copy_from_slice(c.config());
    let bytes = config.get(..n).unwrap_or(&[]);
    let now = now_ms();
    // The record shows the device as after an enumeration. The descriptor
    // parsed when the carry was written.
    let _ = RECORD.lock(|r| r.borrow_mut().enumerated(&c.device, bytes, now));
    switch(|sw| sw.resumed(c.device.vid, c.device.pid, &c.switch, now));
    trace(|t| t.adopted(now, c.address, c.device.pid));
    info!("host port: the carried session goes on: address {}, on trial {}", c.address, on_trial);
    let target = Target { addr: c.address, speed, device: c.device, config: bytes };
    let start = Start { watch: Watch::new(now, on_trial), in_data1: c.in_data1, out_data1: c.out_data1 };
    match serve(ctrl, handle, &target, Some(start)).await {
        Served::Detached => Adopted::Detached,
        Served::NoData => failed(HostAdoptFailure::NoData, None, None),
        Served::Stopped(None) => failed(HostAdoptFailure::NoPipe, None, None),
        Served::Stopped(Some(f)) => failed(HostAdoptFailure::Poll, Some(f), None),
    }
}

/// The adopt's check: the device descriptor (18 bytes) on the carried
/// address, on an EP0 of the carried `bMaxPacketSize0`. A standard request
/// that changes no state (USB 2.0 §9.4.3). The bytes' count.
async fn check_old_address(handle: &Handle, c: &Carry, buf: &mut [u8; 18]) -> Result<usize, HostFailure> {
    use embassy_usb::driver::host::{TimeoutConfig, UsbPipe};
    let ep0 = EndpointInfo {
        addr: EndpointAddress::from_parts(0, Direction::In),
        ep_type: EndpointType::Control,
        max_packet_size: u16::from(c.device.max_packet0),
        interval_ms: 0,
    };
    let mut p =
        handle.alloc_pipe::<pipe::Control, pipe::InOut>(c.address, &ep0, None).map_err(|_| HostFailure::NoPipe)?;
    let limit = core::time::Duration::from_millis(carry::CHECK_MS);
    let mut timeout = TimeoutConfig::default();
    timeout.data_timeout = limit;
    timeout.no_data_timeout = limit;
    p.set_timeout(timeout);
    let setup = [0x80, 0x06, 0x00, 0x01, 0x00, 0x00, 0x12, 0x00];
    p.control_in(&setup, buf).await.map_err(pipe_failure)
}

/// How [`serve`] ended.
enum Served {
    /// The polls stopped: a poll failed (`Some`), or no pipe or no input
    /// endpoint (`None`). Not on trial: the session waits for the detach.
    Stopped(Option<HostFailure>),
    /// An adopted session on trial got no input report in time.
    NoData,
    /// The device went away.
    Detached,
}

/// The polls of a configured device until they stop or the device goes;
/// or the carry before the relay's restart, which does not return.
/// `start`: an adopted session's toggles and watch.
async fn serve(ctrl: &mut Ctrl, handle: &Handle, t: &Target<'_>, start: Option<Start>) -> Served {
    let endpoint = input_endpoint(t.config);
    let out = endpoint.and_then(|ep| output_endpoint(t.config, ep.interface));
    POLLING.store(true, Ordering::Relaxed);
    let polled = select(poll(handle, t, endpoint, out, start), wait_detach(ctrl)).await;
    POLLING.store(false, Ordering::Relaxed);
    // No more sends: the polls stopped.
    close_sends();
    match polled {
        Either::First(Polled::Stopped(f)) => Served::Stopped(f),
        Either::First(Polled::NoData) => Served::NoData,
        Either::First(Polled::Carry(toggles)) => carry_session(t, toggles).await,
        Either::Second(()) => Served::Detached,
    }
}

/// The carry before the relay's restart (2026-11-09): the polls stopped
/// with the data toggles `(IN, OUT)`. Writes the carry record and waits
/// for the restart; the frame interrupt keeps the frames until then.
async fn carry_session(t: &Target<'_>, toggles: (bool, bool)) -> ! {
    stall::HOST.at(stall::host::CARRY, 0);
    let now = now_ms();
    let carry = switch(|s| s.carry()).and_then(|sw| Carry::new(now, t.addr, t.speed, t.device, t.config, toggles, sw));
    match carry {
        Some(c) => {
            crate::restart::put_carry(&c);
            info!("host port: the session is carried: address {}, toggles {} {}", c.address, toggles.0, toggles.1);
        }
        None => info!("host port: nothing to carry"),
    }
    CARRY_DONE.store(true, Ordering::Relaxed);
    crate::config_service::wake();
    loop {
        stall::HOST.at(stall::host::CARRY, 0);
        Timer::after_secs(3600).await;
    }
}

/// Waits for the detach of the attached device. Only a detach can come
/// while a device is attached, so this future may be dropped (the
/// driver's rule).
async fn wait_detach(ctrl: &mut Ctrl) {
    loop {
        if let DeviceEvent::Disconnected = ctrl.wait_for_device_event().await {
            return;
        }
    }
}

/// Ends the sends and the control transfers of a session: one that is not
/// done gets its reply.
fn close_sends() {
    send_box(|b| b.close(now_ms()));
    SEND_DONE.wake();
    control_box(|b| b.close(now_ms()));
    CONTROL_DONE.wake();
}

/// The polled device: its address, speed, device descriptor and
/// configuration descriptor (all `wTotalLength` bytes).
#[derive(Clone, Copy)]
struct Target<'c> {
    addr: u8,
    speed: HostSpeed,
    device: Device,
    config: &'c [u8],
}

/// An adopted session's start (2026-11-09): the watch of its first polls
/// and the carried data toggles.
#[derive(Clone, Copy)]
struct Start {
    watch: Watch,
    in_data1: bool,
    out_data1: bool,
}

fn pipe_info(ep: &Endpoint, direction: Direction) -> EndpointInfo {
    EndpointInfo {
        addr: EndpointAddress::from_parts(usize::from(ep.address & 0x0F), direction),
        ep_type: EndpointType::Interrupt,
        max_packet_size: ep.max_packet,
        interval_ms: ep.interval,
    }
}

type OutPipe = <PioUsbAllocator<'static, 'static, PIO0> as UsbHostAllocator<'static>>::Pipe<pipe::Interrupt, pipe::Out>;
type ControlPipe =
    <PioUsbAllocator<'static, 'static, PIO0> as UsbHostAllocator<'static>>::Pipe<pipe::Control, pipe::InOut>;

/// Polls the input endpoint at its `bInterval` and keeps each report in
/// the record; between two polls, sends what the channel queued on `out`
/// and runs the channel's control transfer on EP0.
/// Returns when a poll fails (the session then waits for the detach), or
/// at once when the device has no input endpoint; or with the data
/// toggles, when the config service asks for the carry ([`ask_carry`]).
/// An adopted session (`start`) starts with the carried toggles, and its
/// watch can end it ([`Watch`]).
///
/// Each poll is one IN transaction with no retry in the driver; after a
/// report, a NAK or no answer alike, the task waits [`poll_wait_us`] (at
/// least one frame) on its timer. So a device that NAKs for ever costs
/// one transaction each `bInterval` (step 2b, §10.3.1). A queued send or
/// control transfer ends the wait early; the next poll still waits for
/// its time.
async fn poll(
    handle: &Handle,
    target: &Target<'_>,
    endpoint: Option<Endpoint>,
    out: Option<Endpoint>,
    start: Option<Start>,
) -> Polled {
    let addr = target.addr;
    let Some(ep) = endpoint else {
        info!("host port: no input endpoint");
        return Polled::Stopped(None);
    };
    let mut pipe = match handle.alloc_pipe::<pipe::Interrupt, pipe::In>(addr, &pipe_info(&ep, Direction::In), None) {
        Ok(p) => p,
        Err(_) => {
            // The driver takes packets of 64 bytes at most.
            record(|r| r.poll_failed(HostFailure::NoPipe));
            return Polled::Stopped(None);
        }
    };
    // The OUT endpoint: a pipe the driver cannot make counts as none.
    let mut out_pipe = out.and_then(|o| {
        let p = handle.alloc_pipe::<pipe::Interrupt, pipe::Out>(addr, &pipe_info(&o, Direction::Out), None).ok()?;
        Some((p, o))
    });
    let out = out_pipe.as_ref().map(|(_, o)| *o);
    // An adopted session (2026-11-09): the toggles go on from the boot
    // before (USB 2.0 §8.6: a resume keeps the device's toggles).
    let mut watch = start.map(|s| {
        pipe.set_data_toggle(s.in_data1);
        if let Some((p, _)) = out_pipe.as_mut() {
            p.set_data_toggle(s.out_data1);
        }
        s.watch
    });
    // EP0 for the channel's control transfers: a pipe the driver cannot
    // make refuses them (`no-device`).
    let ep0 = EndpointInfo {
        addr: EndpointAddress::from_parts(0, Direction::In),
        ep_type: EndpointType::Control,
        max_packet_size: u16::from(target.device.max_packet0),
        interval_ms: 0,
    };
    let mut control_pipe = handle.alloc_pipe::<pipe::Control, pipe::InOut>(addr, &ep0, None).ok();
    record(|r| r.polling(&ep, out.as_ref()));
    send_box(|b| b.open(out.map(|o| o.max_packet)));
    if control_pipe.is_some() {
        control_box(ControlBox::open);
    }
    info!("host port: polling interface {}, endpoint {:02x}", ep.interface, ep.address);
    let mut buf = [0u8; MAX_HOST_REPORT];
    loop {
        if CARRY_ASKED.load(Ordering::Relaxed) {
            // Between two polls: no transfer runs, so the toggles are
            // final.
            let out_toggle = out_pipe.as_ref().is_some_and(|(p, _)| p.data_toggle());
            return Polled::Carry((pipe.data_toggle(), out_toggle));
        }
        stall::HOST.next(stall::host::POLL);
        let polled = pipe.poll_in(&mut buf).await;
        if let Some(w) = watch.as_mut() {
            match w.poll(matches!(polled, Ok(Some(_))), now_ms()) {
                Some(Watched::FirstReport) => {
                    let (_, drops) = rp_pio_usb_host::in_drops();
                    trace(|t| t.first_report(now_ms(), drops));
                }
                Some(Watched::NoData) => return Polled::NoData,
                None => {}
            }
        }
        match polled {
            Ok(Some(n)) => {
                // The arrival, for the relay's delays (`relay_delay.rs`).
                let at_us = now_us();
                let report = buf.get(..n).unwrap_or(&buf);
                let now = now_ms();
                // A streaming controller's full report: to core 0 for the
                // relay (always: core 0 reads it only in a relay boot).
                // First, before the record and the capture: core 0 can
                // send the copy while core 1 does the rest (2026-11-12,
                // the relay delay; design §10.3.5).
                if switch(|s| s.input(report, now)) {
                    relay::REPORT.put(report, now, at_us);
                }
                capture::host_input(ep.address, report);
                if crate::proxy::on() {
                    crate::proxy::to_console(report);
                }
                record(|r| r.report(report, now));
            }
            // A NAK (no new report) or no answer: poll again after the wait.
            Ok(None) => {}
            Err(e) => {
                let f = pipe_failure(e);
                warn!("host port: the polls stopped: {}", f.name());
                record(|r| r.poll_failed(f));
                return Polled::Stopped(Some(f));
            }
        }
        // The Switch host's next steps (2026-11-07), after each poll.
        drive_switch(out_pipe.as_mut(), control_pipe.as_mut()).await;
        // At most one poll each `bInterval` (USB 2.0 §5.7.4). The sends
        // go in this wait.
        let next = Instant::now() + embassy_time::Duration::from_micros(u64::from(poll_wait_us(ep.interval)));
        loop {
            stall::HOST.at(stall::host::POLL_WAIT, 0);
            match select(Timer::at(next), QUEUED.wait()).await {
                Either::First(()) => break,
                Either::Second(()) => {
                    if CARRY_ASKED.load(Ordering::Relaxed) {
                        break;
                    }
                    if let Some((p, o)) = out_pipe.as_mut() {
                        send(p, o).await;
                    }
                    if let Some(p) = control_pipe.as_mut() {
                        control(p).await;
                    }
                    drive_switch(out_pipe.as_mut(), control_pipe.as_mut()).await;
                }
            }
        }
    }
}

/// How [`poll`] ended.
enum Polled {
    /// A poll failed (`Some`), or no pipe or no input endpoint.
    Stopped(Option<HostFailure>),
    /// An adopted session on trial got no input report in time.
    NoData,
    /// The carry asked: the data toggles of the next IN and OUT
    /// transaction.
    Carry((bool, bool)),
}

/// The most Switch host steps after one poll: the string reads and the
/// steps that need no reply go at once; a step with a reply waits for the
/// next poll.
const SWITCH_STEPS_AT_ONCE: usize = 4;

/// Does what the Switch host asks now (2026-11-07): a string read on EP0
/// (logged as a control transfer), or an OUT report on `out` (not
/// logged: the Switch record counts them). A device with no OUT endpoint
/// or no EP0 pipe: the step fails, and the handshake's timeout handles it.
async fn drive_switch(mut out: Option<&mut (OutPipe, Endpoint)>, mut ep0: Option<&mut ControlPipe>) {
    if crate::proxy::on() {
        proxy::drive(out, ep0).await;
        return;
    }
    // The relay (2026-11-08): the host's rumble from core 0, and the
    // controller's calibration to core 0 once it is read.
    let rumble = relay::RUMBLE.get();
    let cal = switch(|s| {
        if let Some((bytes, _)) = rumble {
            s.relay_rumble(bytes);
        }
        s.take_cal()
    });
    if let Some(c) = cal {
        relay::CAL.put(&c, true);
    }
    for _ in 0..SWITCH_STEPS_AT_ONCE {
        let Some(step) = switch(|s| s.next(now_ms())) else { return };
        stall::HOST.at(stall::host::SWITCH, 0);
        match step {
            SwitchOut::ReadString(n) => {
                let c = string_request(n);
                // In the task's future (a static), not on core 1's stack.
                let mut buf = [0u8; MAX_HOST_CONTROL_IN];
                let got = match ep0.as_deref_mut() {
                    Some(p) => run_control(p, &c, &mut buf).await,
                    None => Err(PipeError::Disconnected),
                };
                let reply = match got {
                    Ok(n) => HostControlReply {
                        result: Some(HostControlResult::Done),
                        time_ms: now_ms(),
                        data: n.map(|n| HostControlData::from_slice(buf.get(..n).unwrap_or(&[]))),
                    },
                    Err(e) => control_reply(control_result(e), now_ms()),
                };
                record(|r| r.controlled(&reply, c.value()));
                let bytes = reply.data.as_ref().map(HostControlData::as_slice);
                switch(|s| s.string_read(n, bytes, now_ms()));
            }
            SwitchOut::Report(r) => {
                let ok = match out.as_deref_mut() {
                    Some((p, o)) => send_bytes(p, o, &r).await.0 == HostSendResult::Sent,
                    None => false,
                };
                switch(|s| s.sent(ok, now_ms()));
            }
        }
    }
}

/// GET_DESCRIPTOR of string `n` in US English (USB 2.0 §9.4.3), `wLength`
/// 0x40 as a Switch 1 (2026-11-11, the capture round, stage 1).
fn string_request(n: u8) -> ControlRequest {
    let [l, h] = STRING_LEN.to_le_bytes();
    ControlRequest { setup: [0x80, 0x06, n, 0x03, 0x09, 0x04, l, h], data: pad_proto::HostReport::new() }
}

/// Sends `bytes` on the OUT endpoint `o`: one try each `bInterval` while
/// the device NAKs or does not answer, at most [`send_tries`].
async fn send_bytes(p: &mut OutPipe, o: &Endpoint, bytes: &[u8]) -> (HostSendResult, SendTally) {
    let tries = send_tries(o.interval);
    let mut tally = SendTally::new();
    let result = loop {
        stall::HOST.at(stall::host::SEND, 0);
        let answer = match p.send_out(bytes).await {
            Ok(Handshake::Ack) => break HostSendResult::Sent,
            Ok(Handshake::Nak) => TryAnswer::Nak,
            Ok(Handshake::NoAnswer) => TryAnswer::NoAnswer,
            Ok(Handshake::Bad(pid)) => TryAnswer::Bad(pid),
            Err(PipeError::Stall) => break HostSendResult::Stall,
            Err(_) => break HostSendResult::Failed,
        };
        tally.add(answer);
        if tally.tries() >= tries {
            break tally.timeout();
        }
        stall::HOST.at(stall::host::SEND_WAIT, 0);
        Timer::after_micros(u64::from(poll_wait_us(o.interval))).await;
    };
    (result, tally)
}

/// Sends the queued bytes, if any, on the OUT endpoint `o` ([`send_bytes`]).
/// The reply goes to the record's log and to the channel.
async fn send(p: &mut OutPipe, o: &Endpoint) {
    let Some(bytes) = send_box(SendBox::take) else { return };
    let (result, tally) = send_bytes(p, o, bytes.as_slice()).await;
    let reply = tally.reply(result, now_ms());
    record(|r| r.sent(&reply));
    send_box(|b| b.finish(reply));
    SEND_DONE.wake();
    info!(
        "host port: send of {} bytes: {} after {} NAKs, {} no answers, {} bad handshakes",
        bytes.as_slice().len(),
        result.name(),
        reply.naks,
        reply.no_answers,
        reply.bad_handshakes
    );
}

/// Runs the queued control transfer, if any, on EP0. The driver polls a
/// stage that the device NAKs once a frame, until its time ends. The
/// reply goes to the record's log, with its time, and to the channel.
async fn control(p: &mut ControlPipe) {
    let Some(c) = control_box(ControlBox::take) else { return };
    stall::HOST.at(stall::host::CONTROL, 0);
    // In the task's future (a static), not on core 1's stack.
    let mut buf = [0u8; MAX_HOST_CONTROL_IN];
    let reply = match run_control(p, &c, &mut buf).await {
        Ok(n) => HostControlReply {
            result: Some(HostControlResult::Done),
            time_ms: now_ms(),
            data: n.map(|n| HostControlData::from_slice(buf.get(..n).unwrap_or(&[]))),
        },
        Err(e) => control_reply(control_result(e), now_ms()),
    };
    record(|r| r.controlled(&reply, c.value()));
    let result = reply.result.map_or("?", HostControlResult::name);
    let n = reply.data.as_ref().map_or(0, |d| d.as_slice().len());
    control_box(|b| b.finish(reply));
    CONTROL_DONE.wake();
    info!("host port: control {=[u8]:02x}: {}, {} bytes in", c.setup, result, n);
}

/// One control transfer: `Some(n)`, the IN data's length; `None`, an OUT.
async fn run_control(p: &mut ControlPipe, c: &ControlRequest, buf: &mut [u8]) -> Result<Option<usize>, PipeError> {
    use embassy_usb::driver::host::UsbPipe;
    if c.is_in() {
        let want = usize::from(c.length()).min(buf.len());
        let n = p.control_in(&c.setup, buf.get_mut(..want).unwrap_or_default()).await?;
        Ok(Some(n))
    } else {
        p.control_out(&c.setup, c.data.as_slice()).await?;
        Ok(None)
    }
}

fn control_result(p: PipeError) -> HostControlResult {
    match p {
        PipeError::Stall => HostControlResult::Stall,
        PipeError::Timeout => HostControlResult::Timeout,
        // A bad packet, a detach, and the codes of a later
        // embassy-usb-driver.
        _ => HostControlResult::Failed,
    }
}

/// Frees every device address: one device on the root port, no hub.
fn free_addresses(handle: &Handle) {
    for a in 1..=127 {
        handle.free_address(a);
    }
}

const fn host_speed(s: Speed) -> Option<HostSpeed> {
    match s {
        Speed::Low => Some(HostSpeed::Low),
        Speed::Full => Some(HostSpeed::Full),
        Speed::High => None,
    }
}

fn pipe_failure(p: PipeError) -> HostFailure {
    match p {
        PipeError::Timeout => HostFailure::Timeout,
        PipeError::Stall => HostFailure::Stall,
        PipeError::BadResponse | PipeError::Babble | PipeError::DataToggleError => HostFailure::BadPacket,
        PipeError::Disconnected => HostFailure::Disconnected,
        PipeError::BufferOverflow => HostFailure::TooLarge,
        // Canceled, and the codes of a later embassy-usb-driver.
        _ => HostFailure::Other,
    }
}

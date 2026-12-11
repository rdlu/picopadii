//! Async `embassy` integration for sharing the direct PIO USB bus.
//!
//! The wrapper serializes access to the physical root port, provides the frame
//! clock's entry points (a frame interrupt, or an idle task), and exposes the
//! host-controller/allocator types used by `embassy-usb-host`.
//!
//! picopadii patch (2026-12-11): the traits are embassy-usb-driver 0.3's, and
//! the host stack is `embassy_usb::host` of embassy-usb 0.7.
//!
//! picopadii patch (2026-11-07): the keep-alives come from a frame clock with a
//! fixed 1 ms grid ([`Bus::frame_interrupt`], called from a hardware timer
//! interrupt by the firmware), not from an async task that runs when its
//! executor gets to it. A control transfer polls a busy device's stage again
//! after a frame, with no new SETUP. A root-port reset releases the bus lock
//! while it waits.
//!
//! picopadii patch (2026-11-07, step 2b): thread mode takes the bus lock
//! through `Bus::lock`, whose guard starts an overdue frame before the lock
//! goes; `PioPipe::poll_in` is one IN transaction with no retry.
//!
//! picopadii patch (2026-11-07, the send): `PioPipe::send_out` is one OUT
//! transaction with no retry, for the same caller-side waits.
//!
//! picopadii patch (2026-11-09, the warm attach): a device that was on the
//! line at the first sample after the boot gets a resume (K, a low-speed
//! EOP, then frames) before its first reset.
//!
//! picopadii patch (2026-11-09, the carried session): after
//! [`keep_warm_session`], the next warm attach gets its resume and no
//! reset ([`take_kept_session`]); a pipe's data toggle can be read and set
//! ([`PioPipe::data_toggle`], [`PioPipe::set_data_toggle`]), so that a
//! session goes on at the device's address with no enumeration.
//!
//! picopadii patch (2026-11-09, the warm attach diagnostics): a failed
//! control transfer leaves a [`ControlFault`] ([`take_control_fault`]); the
//! line at the first sample is in [`boot_line`].

use crate::bus::{
    Bus as PioUsbBus, InStage, KEEP_SESSION, KEPT_SESSION, Pulldown, RESET_RECOVERY_FRAMES, RESET_SE0_US,
    RESUME_K_US, RESUME_RECOVERY_FRAMES, RESUMES, Stage,
};
pub use crate::bus::Handshake;
use crate::fault::{Answer, ControlFault, Step};
use core::cell::Cell;
use crate::pio_instance::UsbPioInstance;
use core::marker::PhantomData;
use core::sync::atomic::Ordering;
use embassy_rp::Peri;
use embassy_rp::interrupt::typelevel::Binding;
use embassy_rp::peripherals::PIO0;
use embassy_rp::pio::{Instance, InterruptHandler, PioPin};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::mutex::Mutex;
use embassy_time::{Duration, Instant, Timer};
use embassy_usb_driver::host::{
    DeviceEvent, HostError, PipeError, SplitInfo, TimeoutConfig, UsbHostAllocator,
    UsbHostController, UsbPipe, pipe,
};
use embassy_usb_driver::{EndpointInfo, EndpointType};

const FRAME_INTERVAL_US: u32 = 1000; // 1 ms

/// picopadii patch (2026-11-09, the genuine Pro Controller): the wait after
/// a SET_ADDRESS, before the next request. USB 2.0 §9.2.6.3 gives a device
/// 2 ms; Linux waits 10 ms ("let SET_ADDRESS settle, some device hardware
/// wants it", `hub_port_init`). The host stack's own 2 ms come after it.
const SET_ADDRESS_SETTLE_MS: u64 = 10;

/// picopadii patch (2026-11-09): the warm attaches that got a resume before
/// their reset, since the boot.
pub fn warm_resumes() -> u32 {
    RESUMES.load(Ordering::Relaxed)
}

/// picopadii patch (2026-11-09, the carried session): the next attach, if it
/// is warm (the device was on the line at the first sample), gets its
/// resume and no reset. Any attach clears the request. Call it before the
/// first device event.
pub fn keep_warm_session() {
    KEEP_SESSION.store(true, Ordering::Relaxed);
}

/// picopadii patch (2026-11-09): the last attach got its resume and no
/// reset (see [`keep_warm_session`]). Clears it. A caller that cannot use
/// the device as it is resets the port (`bus_reset`) before the
/// enumeration.
pub fn take_kept_session() -> bool {
    let kept = KEPT_SESSION.load(Ordering::Relaxed);
    KEPT_SESSION.store(false, Ordering::Relaxed);
    kept
}

/// picopadii patch (2026-11-09, the warm attach diagnostics): the last
/// failed control transfer, until [`take_control_fault`]. One bus per
/// firmware.
static FAULT: critical_section::Mutex<Cell<Option<ControlFault>>> = critical_section::Mutex::new(Cell::new(None));

/// picopadii patch (2026-11-09): the last failed control transfer since the
/// last call, and clears it.
pub fn take_control_fault() -> Option<ControlFault> {
    critical_section::with(|cs| FAULT.borrow(cs).take())
}

/// picopadii patch (2026-11-09): the line after the boot, for the warm
/// attach diagnostics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BootLine {
    /// The line at the first sample: `None` not sampled yet; `Some(None)`
    /// empty; else the speed of the device on it.
    pub first: Option<Option<embassy_usb_driver::Speed>>,
    /// The samples with no device before the first attach.
    pub empty_before_attach: u32,
}

/// picopadii patch (2026-11-09): see [`BootLine`].
pub fn boot_line() -> BootLine {
    let first = match crate::bus::FIRST_LINE.load(Ordering::Relaxed) {
        0 => None,
        1 => Some(None),
        3 => Some(Some(embassy_usb_driver::Speed::Low)),
        _ => Some(Some(embassy_usb_driver::Speed::Full)),
    };
    BootLine { first, empty_before_attach: crate::bus::EMPTY_BEFORE_ATTACH.load(Ordering::Relaxed) }
}

/// picopadii patch (2026-11-09): keeps the fault of a control transfer that
/// failed with `e`.
fn record_fault(e: PipeError, addr: u8, setup: &[u8; 8], step: Step, last: Answer, setups: u16, start: Instant) {
    let answer = match e {
        PipeError::Stall => Answer::Stall,
        PipeError::BufferOverflow | PipeError::Babble => Answer::Overflow,
        _ => last,
    };
    let ms = u16::try_from(start.elapsed().as_millis()).unwrap_or(u16::MAX);
    let fault = ControlFault::of(addr, setup, step, answer, setups, ms);
    critical_section::with(|cs| FAULT.borrow(cs).set(Some(fault)));
}

/// picopadii patch (2026-11-07, the long-packet fix): the IN DATA packets
/// that the host dropped since the boot: (a bad CRC16, the wrong data
/// toggle).
pub fn in_drops() -> (u32, u32) {
    (crate::bus::IN_BAD_CRC.load(Ordering::Relaxed), crate::bus::IN_TOGGLE_DROPS.load(Ordering::Relaxed))
}

/// picopadii patch (2026-11-09, the genuine Pro Controller): the replies
/// to an IN poll that the host dropped since the boot as bad packets:
/// longer than a DATA packet of 64 bytes (no EOP in time), or with a PID
/// that is not DATA0, DATA1, NAK or STALL. Not ACKed: the device sends
/// its data again.
pub fn in_bad_packets() -> u32 {
    crate::bus::IN_BAD_PACKETS.load(Ordering::Relaxed)
}

/// picopadii patch: what one call of [`Bus::frame_interrupt`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameTick {
    /// A frame started in this call.
    pub started: bool,
    /// The longest time between two keep-alives in a row since the last
    /// call, in µs (0: fewer than two). picopadii patch (2026-11-12): only
    /// while a device is attached and no reset or resume runs.
    pub longest_gap_us: u32,
}

/// Shared, interior-mutable bus state referenced by the controller and all pipes.
///
/// Construct once (typically into a `StaticCell`) and hand out a controller via
/// [`Bus::controller`]; pipes obtained through the controller's allocator
/// borrow the same `&'d` shared bus.
pub struct Bus<'d, PIO: UsbPioInstance = PIO0> {
    /// The single physical bus shared by the controller and all allocated pipes.
    bus: Mutex<CriticalSectionRawMutex, PioUsbBus<'d, PIO>>,
}

impl<'d, PIO: UsbPioInstance> Bus<'d, PIO> {
    /// Construct a shared async bus from the raw PIO peripheral, USB pins, and IRQ binding.
    pub fn new<Irq0>(
        pio: Peri<'d, PIO>,
        dp: Peri<'d, impl PioPin>,
        dm: Peri<'d, impl PioPin>,
        irq0: Irq0,
        pulldown: Pulldown,
    ) -> Self
    where
        Irq0: Binding<<PIO as Instance>::Interrupt, InterruptHandler<PIO>>,
    {
        let bus = PioUsbBus::new(pio, dp, dm, irq0, pulldown);
        Self {
            bus: Mutex::new(bus),
        }
    }

    /// Obtain the root-port controller handle.
    pub fn controller<'a>(&'a self) -> PioUsbController<'a, 'd, PIO> {
        PioUsbController { shared: self }
    }

    /// picopadii patch: the frame clock's step, for a timer interrupt on the
    /// core that runs the transfers.
    ///
    /// If the next frame starts in `lead_us` µs or less, waits for it in a busy
    /// loop and starts it (the keep-alive, if a device is attached). `None`: a
    /// transfer holds the bus now. That transfer starts the frame itself before
    /// its next transaction (`Bus::frame_guard`), or when it releases the lock
    /// if the frame's time has passed (`Held`). So the caller only comes back
    /// a little later, or at the next frame ([`Self::next_frame_us`]).
    ///
    /// The interrupt must not preempt a transaction: call it only near a frame
    /// start, where no transaction runs.
    pub fn frame_interrupt(&self, lead_us: u32) -> Option<FrameTick> {
        let mut bus = self.bus.try_lock().ok()?;
        let started = bus.frame_due(lead_us);
        Some(FrameTick {
            started,
            longest_gap_us: bus.take_longest_gap(),
        })
    }

    /// picopadii patch (2026-11-08): the line shows a device, the attach
    /// debounce counts, or a device is attached (the last 1 ms sample). Read
    /// without the bus lock.
    pub fn line_busy(&self) -> bool {
        crate::bus::LINE_BUSY.load(Ordering::Relaxed)
    }

    /// picopadii patch: the time of the next frame start, in µs of the
    /// hardware timer's low word. Read without the bus lock.
    pub fn next_frame_us(&self) -> u32 {
        crate::bus::NEXT_FRAME_US.load(Ordering::Relaxed)
    }

    /// Run the keep-alive task for as long as the bus is in use.
    ///
    /// This future never returns. Without a frame interrupt, spawn it once beside
    /// the USB host stack so full-speed devices receive SOFs and low-speed devices
    /// receive keep-alive EOPs between transfers. Its frames are only as punctual
    /// as its executor (picopadii patch: the firmware uses
    /// [`Self::frame_interrupt`] instead).
    pub async fn idle_task(&self) {
        loop {
            if let Ok(mut bus) = self.bus.try_lock() {
                bus.frame_due(0);
            }
            PioUsbBus::<PIO>::wait_for_next_frame().await;
        }
    }

    /// picopadii patch (2026-11-07, step 2b): the bus lock, for thread mode.
    /// When the guard goes, it starts a frame whose time has passed
    /// (`Held`).
    async fn lock(&self) -> Held<'_, 'd, PIO> {
        Held(self.bus.lock().await)
    }

    /// picopadii patch (2026-11-09): a resume of a suspended device (a warm
    /// attach), as [`Self::reset_port`]: K without the bus lock, a low-speed
    /// EOP, then frames with SOFs. The future must run to its end.
    async fn resume_port(&self) {
        self.lock().await.begin_resume();
        Timer::after_micros(RESUME_K_US).await;
        self.lock().await.end_resume();
        RESUMES.store(RESUMES.load(Ordering::Relaxed).wrapping_add(1), Ordering::Relaxed);
        // The frames with SOFs (USB 2.0 §7.1.7.7: within 3 ms of the EOP).
        for _ in 0..RESUME_RECOVERY_FRAMES {
            if let Ok(mut bus) = self.bus.try_lock() {
                bus.frame_due(0);
            }
            PioUsbBus::<PIO>::wait_for_next_frame().await;
        }
    }

    /// picopadii patch: a root-port reset that releases the bus lock while it
    /// waits, so the frame clock keeps its grid (no keep-alive while SE0 is
    /// driven). The future must run to its end: dropped in the SE0 wait, it
    /// leaves the reset driven until the next reset.
    async fn reset_port(&self) {
        self.lock().await.begin_reset();
        Timer::after_micros(RESET_SE0_US).await;
        self.lock().await.end_reset();
        // Reset recovery (USB 2.0 §7.1.7.5): frames only. A frame interrupt
        // starts them; without one, these calls do.
        for _ in 0..RESET_RECOVERY_FRAMES {
            if let Ok(mut bus) = self.bus.try_lock() {
                bus.frame_due(0);
            }
            PioUsbBus::<PIO>::wait_for_next_frame().await;
        }
    }
}

/// picopadii patch (2026-11-07, step 2b): the bus lock of thread mode.
///
/// The frame interrupt does nothing while thread mode holds the lock; after a
/// few looks it gives the frame up. So before the lock goes, the holder starts
/// a frame whose time has passed (`frame_due(0)`: no wait, as the time has
/// passed). A frame is then late by the rest of the holder's step only, not by
/// a whole frame.
struct Held<'g, 'd, PIO: UsbPioInstance>(
    embassy_sync::mutex::MutexGuard<'g, CriticalSectionRawMutex, PioUsbBus<'d, PIO>>,
);

impl<'d, PIO: UsbPioInstance> core::ops::Deref for Held<'_, 'd, PIO> {
    type Target = PioUsbBus<'d, PIO>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<PIO: UsbPioInstance> core::ops::DerefMut for Held<'_, '_, PIO> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<PIO: UsbPioInstance> Drop for Held<'_, '_, PIO> {
    fn drop(&mut self) {
        // Then the guard in the field goes, and with it the lock.
        self.0.frame_due(0);
    }
}

/// A single endpoint pipe; implements [`UsbPipe`].
///
/// Carries the addressing it needs to build tokens at runtime plus its own data-toggle and timeout state.
pub struct PioPipe<'a, 'd, T: pipe::Type, D: pipe::Direction, PIO: UsbPioInstance = PIO0> {
    /// Shared root-port bus used to execute this pipe's transactions.
    shared: &'a Bus<'d, PIO>,
    /// USB device address.
    addr: u8,
    /// Endpoint number without direction bit.
    ep: u8,
    /// Endpoint maximum packet size.
    mps: u16,
    /// Polling interval for interrupt endpoints, in microseconds.
    interval_us: u32,
    /// Next OUT/IN data toggle (`true` ⇒ DATA1). Initialised to DATA0.
    toggle_data1: bool,
    /// Transfer timeouts supplied by the host stack.
    timeout: TimeoutConfig,
    /// Type-level endpoint kind and direction markers.
    _markers: PhantomData<(T, D)>,
}

fn needs_terminating_zlp(len: usize, mps: usize, ensure_transaction_end: bool) -> bool {
    ensure_transaction_end && len != 0 && len.is_multiple_of(mps)
}

impl<'a, 'd: 'a, T: pipe::Type, D: pipe::Direction, PIO: UsbPioInstance>
    PioPipe<'a, 'd, T, D, PIO>
{
    /// picopadii patch (2026-11-07, step 2b): one IN transaction of an
    /// interrupt or bulk endpoint, with no retry. `Ok(Some(n))`: a packet of
    /// `n` bytes; `Ok(None)`: a NAK or no answer. The caller waits before the
    /// next poll (its own timer), so a device that NAKs for ever costs one
    /// transaction each wait.
    pub async fn poll_in(&mut self, buf: &mut [u8]) -> Result<Option<usize>, PipeError>
    where
        D: pipe::IsIn,
    {
        let res = self.shared.lock().await.request_in(self.addr, self.ep, buf, &mut self.toggle_data1);
        match res {
            Ok(n) => Ok(Some(n)),
            Err(PipeError::Timeout) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// picopadii patch (2026-11-07, the send): one OUT transaction of an
    /// interrupt or bulk endpoint, with no retry. The device's [`Handshake`]
    /// (the long-packet fix: was `Ok(true)` for an ACK, `Ok(false)` for all
    /// else). After an ACK the data toggle moves on; after anything else the
    /// next try sends the same toggle. The caller waits before the next try
    /// (its own timer), as for [`Self::poll_in`].
    pub async fn send_out(&mut self, data: &[u8]) -> Result<Handshake, PipeError>
    where
        D: pipe::IsOut,
    {
        self.shared.lock().await.send_out_once(self.addr, self.ep, data, &mut self.toggle_data1)
    }

    /// picopadii patch (2026-11-09, the carried session): the data toggle of
    /// the next transaction (`true`: DATA1).
    pub fn data_toggle(&self) -> bool {
        self.toggle_data1
    }

    /// picopadii patch (2026-11-09, the carried session): sets the data
    /// toggle of the next transaction (`true`: DATA1), as a session before
    /// a restart left it.
    pub fn set_data_toggle(&mut self, data1: bool) {
        self.toggle_data1 = data1;
    }

    /// The body of `control_in`; `at` follows the stage and counts the
    /// SETUP packets (picopadii patch, 2026-11-09).
    async fn control_in_staged(&mut self, setup: &[u8; 8], buf: &mut [u8], at: &mut (Step, u16)) -> Result<usize, PipeError> {
        // The trait contract is retry-until-timeout. picopadii patch: a stage that
        // the device NAKs is polled again after a frame, with no new SETUP (a new
        // SETUP restarts the request); only a SETUP or a stage with no answer at
        // all sends the SETUP again. The frame clock keeps the frames meanwhile.
        let deadline =
            Instant::now() + Duration::from_millis(self.timeout.data_timeout.as_millis() as u64);
        let wlen = usize::from(u16::from_le_bytes([setup[6], setup[7]]));
        let (addr, ep, mps) = (self.addr, self.ep, self.mps);
        'transfer: loop {
            *at = (Step::Setup, at.1.saturating_add(1));
            let res = self.shared.lock().await.control_setup(addr, ep, setup);
            match res {
                Ok(()) => {}
                Err(PipeError::Timeout) if Instant::now() < deadline => {
                    PioUsbBus::<PIO>::wait_for_next_frame().await;
                    continue 'transfer;
                }
                Err(e) => return Err(e),
            }
            let mut stage = InStage::new();
            at.0 = Step::Data;
            loop {
                let res =
                    self.shared.lock().await.control_in_data(addr, ep, mps, wlen, buf, &mut stage);
                match res {
                    Ok(Stage::Done) => break,
                    Ok(Stage::Busy) if Instant::now() < deadline => {
                        PioUsbBus::<PIO>::wait_for_next_frame().await;
                    }
                    Ok(Stage::Busy) => return Err(PipeError::Timeout),
                    Err(PipeError::Timeout) if Instant::now() < deadline => {
                        PioUsbBus::<PIO>::wait_for_next_frame().await;
                        continue 'transfer;
                    }
                    Err(e) => return Err(e),
                }
            }
            at.0 = Step::Status;
            loop {
                let res = self.shared.lock().await.control_in_status(addr, ep);
                match res {
                    Ok(Stage::Done) => return Ok(stage.total),
                    Ok(Stage::Busy) if Instant::now() < deadline => {
                        PioUsbBus::<PIO>::wait_for_next_frame().await;
                    }
                    Ok(Stage::Busy) => return Err(PipeError::Timeout),
                    // picopadii patch (2026-11-09): no answer at all to the
                    // status OUT: the transfer starts again with a new SETUP
                    // (a device takes a SETUP at any time, USB 2.0
                    // §8.5.3), as a stage with no answer does above.
                    Err(PipeError::Timeout) if Instant::now() < deadline => {
                        PioUsbBus::<PIO>::wait_for_next_frame().await;
                        continue 'transfer;
                    }
                    Err(e) => return Err(e),
                }
            }
        }
    }

    /// The body of `control_out`, as [`Self::control_in_staged`].
    async fn control_out_staged(&mut self, setup: &[u8; 8], buf: &[u8], at: &mut (Step, u16)) -> Result<(), PipeError> {
        // Same retry-until-timeout contract as `control_in`. No-data control
        // writes use `no_data_timeout`; writes with an OUT data stage use
        // `data_timeout`.
        let timeout = if buf.is_empty() {
            self.timeout.no_data_timeout
        } else {
            self.timeout.data_timeout
        };
        let deadline = Instant::now() + Duration::from_millis(timeout.as_millis() as u64);
        let (addr, ep, mps) = (self.addr, self.ep, self.mps);
        'transfer: loop {
            // The SETUP and an OUT data stage are one call: `Setup` for both.
            *at = (Step::Setup, at.1.saturating_add(1));
            let res = self.shared.lock().await.control_out_setup(addr, ep, mps, setup, buf);
            match res {
                Ok(()) => {}
                Err(PipeError::Timeout) if Instant::now() < deadline => {
                    PioUsbBus::<PIO>::wait_for_next_frame().await;
                    continue 'transfer;
                }
                Err(e) => return Err(e),
            }
            at.0 = Step::Status;
            loop {
                let res = self.shared.lock().await.control_out_status(addr, ep);
                match res {
                    Ok(Stage::Done) => return Ok(()),
                    Ok(Stage::Busy) if Instant::now() < deadline => {
                        PioUsbBus::<PIO>::wait_for_next_frame().await;
                    }
                    Ok(Stage::Busy) => return Err(PipeError::Timeout),
                    Err(PipeError::Timeout) if Instant::now() < deadline => {
                        PioUsbBus::<PIO>::wait_for_next_frame().await;
                        continue 'transfer;
                    }
                    Err(e) => return Err(e),
                }
            }
        }
    }


    /// Send one OUT packet, retrying NAK/no-response until cancellation.
    async fn request_out_packet(&mut self, data: &[u8]) -> Result<(), PipeError> {
        loop {
            let res = {
                let mut bus = self.shared.lock().await;
                bus.request_out(self.addr, self.ep, data, &mut self.toggle_data1)
            };

            match res {
                Err(PipeError::Timeout) => {
                    Timer::after(Duration::from_micros(self.interval_us as u64)).await;
                }
                _ => return res,
            }
        }
    }
}

impl<'a, 'd: 'a, T: pipe::Type, D: pipe::Direction, PIO: UsbPioInstance> UsbPipe<T, D>
    for PioPipe<'a, 'd, T, D, PIO>
{
    async fn control_in(&mut self, setup: &[u8; 8], buf: &mut [u8]) -> Result<usize, PipeError>
    where
        T: pipe::IsControl,
        D: pipe::IsIn,
    {
        // picopadii patch (2026-11-09): the fault of a failed transfer.
        let start = Instant::now();
        let mut at = (Step::Setup, 0u16);
        let res = self.control_in_staged(setup, buf, &mut at).await;
        if let Err(e) = res {
            let last = self.shared.lock().await.answer;
            record_fault(e, self.addr, setup, at.0, last, at.1, start);
        }
        res
    }

    async fn control_out(&mut self, setup: &[u8; 8], buf: &[u8]) -> Result<(), PipeError>
    where
        T: pipe::IsControl,
        D: pipe::IsOut,
    {
        // picopadii patch (2026-11-09): the fault of a failed transfer.
        let start = Instant::now();
        let mut at = (Step::Setup, 0u16);
        let res = self.control_out_staged(setup, buf, &mut at).await;
        if let Err(e) = res {
            let last = self.shared.lock().await.answer;
            record_fault(e, self.addr, setup, at.0, last, at.1, start);
        }
        // picopadii patch (2026-11-09): a standard SET_ADDRESS settles.
        if res.is_ok() && setup[0] == 0x00 && setup[1] == 0x05 {
            Timer::after_millis(SET_ADDRESS_SETTLE_MS).await;
        }
        res
    }

    async fn request_in(&mut self, buf: &mut [u8]) -> Result<usize, PipeError>
    where
        D: pipe::IsIn,
    {
        // Interrupt/bulk IN: NAK means no data yet; wait one endpoint polling
        // interval (minimum one frame) and retry. Callers impose cancellation by
        // dropping this future.
        loop {
            let res = {
                let mut bus = self.shared.lock().await;
                bus.request_in(self.addr, self.ep, buf, &mut self.toggle_data1)
            };

            match res {
                Err(PipeError::Timeout) => {
                    Timer::after(Duration::from_micros(self.interval_us as u64)).await;
                }
                _ => return res,
            }
        }
    }

    async fn request_out(
        &mut self,
        buf: &[u8],
        ensure_transaction_end: bool,
    ) -> Result<(), PipeError>
    where
        D: pipe::IsOut,
    {
        let mps = usize::from(self.mps);
        for chunk in buf.chunks(mps) {
            self.request_out_packet(chunk).await?;
        }
        if buf.is_empty() || needs_terminating_zlp(buf.len(), mps, ensure_transaction_end) {
            self.request_out_packet(&[]).await?;
        }
        Ok(())
    }

    fn set_timeout(&mut self, timeout: TimeoutConfig)
    where
        T: pipe::IsControl,
    {
        self.timeout = timeout;
    }

    fn reset_data_toggle(&mut self)
    where
        T: pipe::IsBulkOrInterrupt,
    {
        self.toggle_data1 = false;
    }
}

/// Pipe allocator handle; implements [`UsbHostAllocator`].
pub struct PioUsbAllocator<'a, 'd, PIO: UsbPioInstance = PIO0> {
    /// Shared root-port bus state.
    shared: &'a Bus<'d, PIO>,
}

// Manual `Clone` (not `#[derive]`): the only field is a shared reference, so cloning
// never touches `PIO` — deriving would spuriously require `PIO: Clone`, which the PIO
// peripheral singleton is not.
impl<'a, 'd, PIO: UsbPioInstance> Clone for PioUsbAllocator<'a, 'd, PIO> {
    fn clone(&self) -> Self {
        Self {
            shared: self.shared,
        }
    }
}

impl<'a, 'd: 'a, PIO: UsbPioInstance> UsbHostAllocator<'a> for PioUsbAllocator<'a, 'd, PIO> {
    type Pipe<T: pipe::Type, D: pipe::Direction> = PioPipe<'a, 'd, T, D, PIO>;

    fn alloc_pipe<T: pipe::Type, D: pipe::Direction>(
        &self,
        addr: u8,
        endpoint: &EndpointInfo,
        split: Option<SplitInfo>,
    ) -> Result<Self::Pipe<T, D>, HostError> {
        if split.is_some() {
            // `split == None` covers root-port devices AND full-speed devices behind a
            // full-speed hub (the host stack's hub routing yields no split there), so
            // those work. A `Some(split)` is either low-speed-behind-a-hub (legacy PRE)
            // or a high-speed Transaction-Translator split — neither implemented.
            return Err(HostError::Other(
                "split transactions (LS-via-hub PRE / HS TT) unsupported",
            ));
        }
        if endpoint.ep_type != T::ep_type() {
            return Err(HostError::Other("pipe and endpoint types do not match"));
        }
        if endpoint.ep_type == EndpointType::Isochronous {
            return Err(HostError::Other("isochronous endpoints unsupported"));
        }
        if endpoint.max_packet_size == 0
            || usize::from(endpoint.max_packet_size) > crate::encoding::MAX_DATA_PAYLOAD_BYTES
        {
            return Err(HostError::Other("unsupported endpoint maximum packet size"));
        }
        Ok(PioPipe {
            shared: self.shared,
            addr,
            ep: endpoint.addr.index() as u8,
            mps: endpoint.max_packet_size,
            // picopadii patch (2026-12-11): embassy-usb-driver 0.3 gives the
            // interval as an `EndpointInterval` (125 µs microframes).
            interval_us: (endpoint.interval.microframes() * 125).max(FRAME_INTERVAL_US),
            toggle_data1: false,
            timeout: TimeoutConfig::default(),
            _markers: PhantomData,
        })
    }
}

/// Root-port controller; implements [`UsbHostController`].
pub struct PioUsbController<'a, 'd, PIO: UsbPioInstance = PIO0> {
    /// Shared root-port bus state.
    shared: &'a Bus<'d, PIO>,
}

impl<'a, 'd: 'a, PIO: UsbPioInstance> UsbHostController<'a> for PioUsbController<'a, 'd, PIO> {
    type Allocator = PioUsbAllocator<'a, 'd, PIO>;

    fn allocator(&self) -> Self::Allocator {
        PioUsbAllocator {
            shared: self.shared,
        }
    }

    /// picopadii patch: the reset after an attach releases the bus lock while it
    /// waits ([`Bus::reset_port`]). Drop this future only while a device is
    /// attached (then only a detach can come, and it needs no reset).
    async fn wait_for_device_event(&mut self) -> DeviceEvent {
        loop {
            let (event, resume) = {
                let mut bus = self.shared.lock().await;
                let event = bus.poll_device_event();
                let resume = matches!(event, Some(DeviceEvent::Connected(_))) && bus.take_resume_first();
                (event, resume)
            };
            if let Some(event) = event {
                if matches!(event, DeviceEvent::Connected(_)) {
                    // picopadii patch (2026-11-09): a warm attach wakes the
                    // suspended device before its reset.
                    if resume {
                        self.shared.resume_port().await;
                    }
                    // picopadii patch (2026-11-09, the carried session): a
                    // warm attach that the firmware asked to keep gets no
                    // reset. Thread mode on one core: a load and a store.
                    let keep = KEEP_SESSION.load(Ordering::Relaxed);
                    KEEP_SESSION.store(false, Ordering::Relaxed);
                    let kept = resume && keep;
                    KEPT_SESSION.store(kept, Ordering::Relaxed);
                    if !kept {
                        self.shared.reset_port().await;
                    }
                }
                return event;
            }
            PioUsbBus::<PIO>::wait_for_next_frame().await;
        }
    }

    async fn bus_reset(&mut self) {
        self.shared.reset_port().await
    }
}

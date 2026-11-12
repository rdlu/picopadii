//! Direct root-port USB bus built from one RP PIO block and two adjacent GPIOs.
//!
//! This layer owns packet transmission, packet reception, speed detection, debounce,
//! reset, and low-/full-speed keep-alives. Higher-level adapters can build control,
//! bulk, and interrupt transfers on top of these primitives.

use crate::fault::Answer;
use crate::pio_instance::UsbPioInstance;
use crate::ram::now_us;
use crate::rx_driver::{RxDriver, RxPacketStatus};
use crate::tx_driver::TxDriver;
use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};
use embassy_rp::Peri;
use embassy_rp::interrupt::typelevel::Binding;
use embassy_rp::pio::{Common, Instance, InterruptHandler, Pin, Pio, PioPin};
use embassy_time::Timer;
use embassy_usb_driver::Speed;
use embassy_usb_driver::host::{DeviceEvent, PipeError};

/// Root-port reset SE0 duration.
///
/// picopadii patch (2026-11-07): 60 ms. A root port drives the reset for
/// at least 50 ms (T_DRSTR, USB 2.0 §7.1.7.5, table 7-14); 10 ms (T_DRST)
/// is the minimum of a hub's downstream port only. Linux drives about 60
/// ms. The 8BitDo USB Adapter 2 detached 30 to 80 ms after the attach with
/// the old 15 ms (docs/m6-rounds.md).
pub(crate) const RESET_SE0_US: u64 = 60_000;

/// Reset-recovery hold: after releasing reset, emit SOF-only frames (no transactions)
/// for this many frames before talking to the device. USB 2.0 §7.1.7.5 reset-recovery
/// interval T_RSTRCY (table 7-14) is ≥10 ms. picopadii patch (2026-11-07): 50
/// frames (was 15), about 50 ms, as Linux waits before its first request.
pub(crate) const RESET_RECOVERY_FRAMES: u32 = 50;

/// picopadii patch (2026-11-09): the resume's K before the first reset of a
/// device that was on the line at the first sample (a warm attach: it kept
/// its power through the pad's restart, and the restart's idle line
/// suspended it). USB 2.0 §7.1.7.7: the host drives K for at least 20 ms
/// (T_DRSMDN), then a low-speed EOP.
pub(crate) const RESUME_K_US: u64 = 25_000;

/// picopadii patch (2026-11-09): the frames with SOFs after the resume,
/// before the reset. T_RSMRCY (USB 2.0 table 7-14) is at least 10 ms; the
/// device's firmware gets time to wake.
pub(crate) const RESUME_RECOVERY_FRAMES: u32 = 100;

/// picopadii patch (2026-11-09): the warm attaches that got a resume
/// since the boot.
pub(crate) static RESUMES: AtomicU32 = AtomicU32::new(0);

/// picopadii patch (2026-11-09, the carried session): the next warm attach
/// gets its resume and no reset, so that the device keeps its address and
/// its configuration (USB 2.0 §7.1.7.7). The firmware sets it once, at
/// the start, when it has a session to carry on. Any attach clears it.
pub(crate) static KEEP_SESSION: AtomicBool = AtomicBool::new(false);

/// picopadii patch (2026-11-09): the last attach got its resume and no
/// reset ([`KEEP_SESSION`]). The firmware reads and clears it.
pub(crate) static KEPT_SESSION: AtomicBool = AtomicBool::new(false);

/// picopadii patch (2026-11-09, the warm attach diagnostics): the line at
/// the first sample after the boot: 0 not sampled yet, 1 empty, 2 a
/// full-speed device, 3 a low-speed device. One bus per firmware, as
/// [`NEXT_FRAME_US`].
pub(crate) static FIRST_LINE: AtomicU8 = AtomicU8::new(0);

/// picopadii patch (2026-11-09): the samples with no device before the
/// first attach since the boot. One of them makes the attach a plug-in (no
/// resume).
pub(crate) static EMPTY_BEFORE_ATTACH: AtomicU32 = AtomicU32::new(0);

/// picopadii patch (2026-11-07): the frame clock.
///
/// Before each transaction, the bus starts the next frame if its time is
/// nearer than this (full speed), so that no transaction runs over a frame
/// start. The longest full-speed transaction (a token, 64 data bytes and the
/// handshake, with the reply waits) is about 70 µs.
const FS_FRAME_GUARD_US: u32 = 100;

/// The same for low speed: an 8-byte transaction is about 120 µs at 1.5 Mbit/s.
const LS_FRAME_GUARD_US: u32 = 200;

/// picopadii patch: the time of the next frame start, in µs of [`now_us`].
///
/// [`Bus::frame_due`] writes it under the bus lock; a frame interrupt reads it
/// without the lock, to know when to come back. One bus per firmware (the
/// picopadii host port): a second bus would share this value.
pub(crate) static NEXT_FRAME_US: AtomicU32 = AtomicU32::new(0);

/// picopadii patch (2026-11-07, the long-packet fix): the IN DATA packets
/// of [`Bus::in_once`] that the host dropped since the boot: a bad CRC16 (not
/// ACKed: the device sends it again), and a DATA PID of the wrong toggle
/// (ACKed and dropped: a repeat, USB 2.0 §8.6.4). A diagnosis for a device
/// whose reports do not come. One bus per firmware, as [`NEXT_FRAME_US`].
pub(crate) static IN_BAD_CRC: AtomicU32 = AtomicU32::new(0);
/// See [`IN_BAD_CRC`].
pub(crate) static IN_TOGGLE_DROPS: AtomicU32 = AtomicU32::new(0);
/// picopadii patch (2026-11-09): the replies to an IN poll of
/// [`Bus::in_once`] that the host dropped as bad packets: an overflow (more
/// than a DATA packet of 64 bytes before the EOP: a lost EOP or a bad
/// decode), or a PID that a device does not send there. Neither is ACKed,
/// so the device sends its data again. Before, an overflow ended the polls
/// of the device for good (`Babble`): a genuine Pro Controller stopped
/// after 10 to 20 s. One bus per firmware, as [`NEXT_FRAME_US`].
pub(crate) static IN_BAD_PACKETS: AtomicU32 = AtomicU32::new(0);

/// picopadii patch (2026-11-08): the line shows a device, or the debounce
/// counts, or a device is attached. [`Bus::poll_device_event`] writes it at
/// each sample (1 ms); the firmware runs its frame clock only while it is
/// true, so an empty port costs no interrupt. One bus per firmware, as
/// [`NEXT_FRAME_US`].
pub(crate) static LINE_BUSY: AtomicBool = AtomicBool::new(false);

/// Adds 1 to a counter. A load and a store, as the RP2040 has no atomic
/// add: the holder of the bus lock is the only writer.
fn bump(c: &AtomicU32) {
    c.store(c.load(Ordering::Relaxed).wrapping_add(1), Ordering::Relaxed);
}

/// Debounce counter
///
/// A device has to be plugged in for at least this many frames (1 ms each) before we
/// consider it "attached". picopadii patch (2026-11-07): 100 frames of a stable
/// attach (T_ATTDB, USB 2.0 §7.1.7.3, table 7-14), as Linux; was 15. A frame
/// with no device before the attach starts the count again.
const DEBOUNCE_FRAMES: u32 = 100;

/// Debounce cap
///
/// A device has to be unplugged for at least this many frames (1 ms each), but longer
/// than the time spent plugged in, before we consider it "detached". picopadii
/// patch (2026-11-07): 100 (was 60), so that the count can reach
/// [`DEBOUNCE_FRAMES`]; a detach shows after 100 ms.
const DEBOUNCE_CAP: u32 = 100;

/// picopadii patch: the STATUS-stage IN polls of one call of
/// [`Bus::control_out_status`] (was one busy loop of 400 polls).
///
/// Devices may NAK the write-status IN while processing requests such as
/// `SET_CONFIGURATION`; retrying the whole transfer too early restarts the request.
/// So after these polls with NAKs, the caller waits a frame and polls the
/// STATUS stage again, with no new SETUP.
const STATUS_POLLS_PER_CALL: u32 = 64;

/// picopadii patch: where one call of a control transfer's stage ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stage {
    /// The stage is complete.
    Done,
    /// The device NAKed: it is busy. Wait a frame, then call again (no new SETUP).
    Busy,
}

/// picopadii patch: a control-IN DATA stage across calls of
/// [`Bus::control_in_data`].
pub(crate) struct InStage {
    /// The bytes received so far.
    pub(crate) total: usize,
    /// The PID of the next DATA packet: the first of a control-IN is DATA1.
    expect_data1: bool,
}

impl InStage {
    pub(crate) const fn new() -> Self {
        Self {
            total: 0,
            expect_data1: true,
        }
    }
}

/// Maximum CRC errors tolerated during a STATUS-stage IN poll loop.
///
/// A separate budget from NAK retries lets us distinguish a noisy/broken link
/// (many CRC failures) from a device that is simply busy (many NAKs).
const STATUS_CRC_ERROR_BUDGET: u32 = 8;

/// `control_in` DATA-stage NAK-poll budget per packet.
///
/// The budget resets after each successfully received packet so a slow multi-packet
/// descriptor cannot spend the entire allowance before later packets are ready.
const DATA_STALL_BUDGET: u32 = 64;

/// Absolute `control_in` poll cap for the whole DATA stage.
///
/// This bounds devices that keep returning full-size packets or NAK forever.
const DATA_TOTAL_CAP: u32 = 400;

/// Full-speed frame interval in microseconds.
///
/// USB 2.0 §7.1.12 and §8.4.3 define one full-speed frame every 1.000 ms
/// ±0.0005 ms. This is used as the SOF/low-speed keep-alive period, presence-poll
/// period, and retry cadence. The bus-idle test uses the RAM-safe [`now_us`]
/// helper because it runs in the synchronous transaction path.
const FRAME_INTERVAL_US: u32 = 1000;

/// Pull-down configuration for the USB bus.
///
/// The USB spec mandates 15k pull-downs on the D+/D- lines to detect device presence.
/// The PIO-USB host transport can either drive internal pull-downs
/// on the D+/D- lines or leave it to external pull-down resistors. External pull-downs
/// are preferable, as the internal ones do not meet the USB spec.
///
/// Using the internal pull-downs may let you get away with wiring the D+/D- lines
/// directly to a socket, but it is not recommended for production use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pulldown {
    /// Enable the RP's internal D+/D- pull-downs.
    Internal,
    /// Leave D+/D- pull-downs to external resistors.
    External,
}

/// Classified response to an IN token.
enum InReply {
    /// No response was captured after the IN token.
    NoReply,
    /// Device returned a NAK handshake.
    Nak,
    /// Device returned DATA0/DATA1.
    Data {
        /// Raw PID byte (`DATA0` or `DATA1`).
        pid: u8,
        /// Whether CRC16 and DATA PID checks passed.
        valid_crc: bool,
        /// Payload bytes, excluding SYNC, PID, and CRC16.
        payload_len: usize,
    },
    /// Any other non-terminal response.
    Other,
}

/// picopadii patch (2026-11-07, the long-packet fix): the device's answer
/// to an OUT or SETUP transaction (a STALL is `Err(PipeError::Stall)`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Handshake {
    /// The device took the DATA packet.
    Ack,
    /// The device is busy: a NAK handshake.
    Nak,
    /// No packet came back in the receive window: the device saw no valid
    /// transaction (for example a bad DATA packet), or is gone.
    NoAnswer,
    /// A packet came back, but not an ACK, NAK or STALL handshake: the
    /// byte where its PID should be (0 if the packet had no second byte).
    Bad(u8),
}

/// Physical USB bus, implemented with a PIO block and two GPIO pins.
pub struct Bus<'a, PIO: UsbPioInstance> {
    /// Shared PIO ownership state kept alive for the loaded programs and claimed pins.
    _common: Common<'a, PIO>,
    /// D+ PIO pin
    dp: Pin<'a, PIO>,
    /// D- PIO pin
    dm: Pin<'a, PIO>,

    /// The speed the transport is currently configured for.
    speed: Speed,

    /// Whether a device is currently attached to the bus.
    attached: bool,

    /// Saturating attach/detach debounce accumulator.
    debounce: u32,

    /// picopadii patch: the frame clock. The time of the next frame start, in
    /// µs of [`now_us`]: a fixed 1 ms grid (USB 2.0 §8.4.3.1).
    next_frame: u32,

    /// The number of the last frame started (11 bits, USB 2.0 §8.4.3.1).
    frame: u16,

    /// A reset (SE0) or a resume (K) is driven: no keep-alive goes out.
    resetting: bool,

    /// picopadii patch (2026-11-09): no line sample yet since the boot.
    first_sample: bool,

    /// picopadii patch (2026-11-09): the device on the line was there at the
    /// first sample, with no empty sample since: its attach starts with a
    /// resume ([`Self::take_resume_first`]).
    resume_first: bool,

    /// picopadii patch (2026-11-09): a device was attached since the boot.
    attached_once: bool,

    /// picopadii patch (2026-11-09, the warm attach diagnostics): the
    /// device's last answer in the last stage call that made no progress.
    pub(crate) answer: Answer,

    /// When the last keep-alive went, in µs of [`now_us`] (`None`: the last
    /// frame had none: no device, or a reset or a resume).
    last_frame_at: Option<u32>,

    /// The longest time between two keep-alives in a row since the last
    /// [`Self::take_longest_gap`], in µs (0: none). picopadii patch
    /// (2026-11-12, the gates rerun): only the gaps that a device sees.
    /// Before, the frames with no device counted too: with an empty port
    /// the frame clock is off and only the thread-mode line samples start
    /// frames (as late as core 1's executor), and the frame interrupt
    /// reported that gap at its first run after an attach (14.8 ms).
    longest_gap: u32,

    /// Scratch buffer for the NRZI/bit-stuff encoder.
    enc: [u8; crate::encoding::MAX_ENCODED_PACKET_BYTES],

    /// Transmit driver for sending packets on the bus.
    tx: TxDriver<'a, PIO>,

    /// Receive driver for receiving packets from the bus.
    rx: RxDriver<'a, PIO>,
}

impl<'a, PIO: UsbPioInstance> Bus<'a, PIO> {
    /// Construct a root-port bus from a PIO block, adjacent D+/D- pins, and IRQ binding.
    ///
    /// The PIO state machines are assigned as TX on SM0, RX edge detection on SM1, and
    /// RX decoding on SM2. `dp` and `dm` must be adjacent GPIOs; the constructor panics
    /// otherwise.
    pub fn new<Irq0>(
        pio: Peri<'a, PIO>,
        dp: Peri<'a, impl PioPin>,
        dm: Peri<'a, impl PioPin>,
        irq0: Irq0,
        pulldown: Pulldown,
    ) -> Self
    where
        Irq0: Binding<<PIO as Instance>::Interrupt, InterruptHandler<PIO>>,
    {
        let (dpn, dmn) = (dp.pin(), dm.pin());
        assert_eq!(
            dpn.abs_diff(dmn),
            1,
            "PIO USB bus requires adjacent USB pins"
        );

        // All three USB state machines on the chosen PIO: TX = sm0, detector = sm1,
        // decoder = sm2.
        let Pio {
            mut common,
            sm0: tx_sm,
            sm1: rx_det_sm,
            sm2: rx_dec_sm,
            ..
        } = Pio::new(pio, irq0);

        // Convert GPIO peripherals into PIO-owned pins before configuring pads.
        let mut dp = common.make_pio_pin(dp);
        let mut dm = common.make_pio_pin(dm);

        let pulldown_cfg = match pulldown {
            Pulldown::Internal => embassy_rp::gpio::Pull::Down,
            Pulldown::External => embassy_rp::gpio::Pull::None,
        };
        dp.set_pull(pulldown_cfg);
        dm.set_pull(pulldown_cfg);

        // The PIO programs are written for inverted line sense.
        // Most of the interesting states are SE0 (both low) and J/K (one high, one low).
        // PIO only supports waiting/conditionally jumping when a pin is high,
        // so invert the inputs to simplify the PIO programs.
        crate::chip::set_gpio_input_inversion(dpn, true);
        crate::chip::set_gpio_input_inversion(dmn, true);

        let gpio_high_window = crate::chip::configure_pio_gpio_base::<PIO>(dpn, dmn);

        let tx = TxDriver::init(&mut common, tx_sm, &dp, &dm, gpio_high_window);
        let rx = RxDriver::init(
            &mut common,
            rx_det_sm,
            rx_dec_sm,
            &dp,
            &dm,
            gpio_high_window,
        );

        let next_frame = now_us().wrapping_add(FRAME_INTERVAL_US);
        NEXT_FRAME_US.store(next_frame, Ordering::Relaxed);

        Self {
            _common: common,
            dp,
            dm,
            speed: Speed::Full,
            attached: false,
            debounce: 0,
            next_frame,
            frame: 0,
            resetting: false,
            first_sample: true,
            resume_first: false,
            attached_once: false,
            answer: Answer::NoAnswer,
            last_frame_at: None,
            longest_gap: 0,
            enc: [0u8; crate::encoding::MAX_ENCODED_PACKET_BYTES],
            tx,
            rx,
        }
    }

    /// Sense the attached device speed from the idle line state.
    ///
    /// A full-speed device pulls D+ high; a low-speed device pulls D- high
    /// (USB 2.0 §7.1.5.1). Both GPIO inputs are inverted for the RX PIO programs,
    /// so a real high level reads as `false` through [`crate::chip::gpio_input_level`].
    /// Returns `None` for SE0/no-device or transient invalid states; callers use
    /// [`Self::poll_device_event`] to debounce that raw state.
    fn detect_speed(&self) -> Option<Speed> {
        let dp_high = !crate::chip::gpio_input_level(self.dp.pin()); // real D+ high (inverted input reads 0)
        let dm_high = !crate::chip::gpio_input_level(self.dm.pin()); // real D- high
        match (dp_high, dm_high) {
            (true, false) => Some(Speed::Full), // D+ pulled up ⇒ full-speed device
            (false, true) => Some(Speed::Low),  // D- pulled up ⇒ low-speed device
            _ => None,                          // SE0 (no device) or transient/invalid
        }
    }

    fn set_speed(&mut self, speed: Speed) {
        self.speed = speed;
        self.tx.set_speed(speed);
        self.rx.set_speed(speed);
    }

    /// picopadii patch (2026-11-07): the frame clock, in place of a keep-alive
    /// task (USB 2.0 §8.4.3.1, §7.1.7.6, §11.8.4.1).
    ///
    /// Starts the next frame when its time is `lead_us` µs away or less: waits
    /// for the time in a busy loop, then sends the keep-alive if a device is
    /// attached and no reset is driven (a SOF at full speed, an EOP at low
    /// speed: [`Self::ls_keepalive`]). Missed frames advance the frame number;
    /// the next frame stays on the 1 ms grid. Returns `false`, and does
    /// nothing, when the next frame is further away than `lead_us`.
    ///
    /// Callers: a frame interrupt (shortly before each frame start), and each
    /// transaction (through [`Self::frame_guard`]), so that a frame start never
    /// falls inside a transaction.
    pub(crate) fn frame_due(&mut self, lead_us: u32) -> bool {
        // The wrapping difference as a signed number: the grid never lags
        // 35 minutes behind, as the frame interrupt calls this each 1 ms.
        let until = self.next_frame.wrapping_sub(now_us()) as i32;
        if until > lead_us as i32 {
            return false;
        }
        let send = self.attached && !self.resetting;
        let frame = (self.frame + 1) & 0x7ff;
        // Encode before the wait, so that the SOF goes out at the frame's time.
        let sof = crate::encoding::build_sof(frame);
        while (self.next_frame.wrapping_sub(now_us()) as i32) > 0 {}
        let now = now_us();
        if send {
            match self.speed {
                Speed::Low => self.ls_keepalive(),
                _ => self.tx.transmit(&sof),
            }
            if let Some(last) = self.last_frame_at {
                self.longest_gap = self.longest_gap.max(now.wrapping_sub(last));
            }
        }
        self.last_frame_at = send.then_some(now);
        // The frames missed since `next_frame` (0 normally).
        let missed = now.wrapping_sub(self.next_frame) / FRAME_INTERVAL_US;
        self.next_frame = self.next_frame.wrapping_add((missed + 1) * FRAME_INTERVAL_US);
        self.frame = (frame + (missed & 0x7ff) as u16) & 0x7ff;
        NEXT_FRAME_US.store(self.next_frame, Ordering::Relaxed);
        true
    }

    /// Starts the next frame first if a transaction that starts now could run
    /// over it.
    #[inline(never)]
    fn frame_guard(&mut self) {
        let guard = match self.speed {
            Speed::Low => LS_FRAME_GUARD_US,
            _ => FS_FRAME_GUARD_US,
        };
        self.frame_due(guard);
    }

    /// The longest time between two frame starts since the last call, in µs
    /// (0: fewer than two frames). Resets it.
    pub(crate) fn take_longest_gap(&mut self) -> u32 {
        core::mem::take(&mut self.longest_gap)
    }

    /// Starts a root-port reset: SE0 on both lines, and no keep-alive until
    /// [`Self::end_reset`]. The caller times the SE0 (≥ 10 ms, USB 2.0
    /// §7.1.7.5) without the bus lock, so the frame clock keeps its grid.
    pub(crate) fn begin_reset(&mut self) {
        self.resetting = true;
        self.tx.drive_reset_se0();
    }

    /// Ends the reset: the bus goes to idle J; the frames carry keep-alives again.
    pub(crate) fn end_reset(&mut self) {
        self.tx.release_reset();
        self.resetting = false;
    }

    /// picopadii patch (2026-11-09): starts a resume: K on the lines, and no
    /// keep-alive until [`Self::end_resume`]. The caller times the K
    /// ([`RESUME_K_US`]) without the bus lock.
    pub(crate) fn begin_resume(&mut self) {
        self.resetting = true;
        self.tx.drive_resume_k();
    }

    /// picopadii patch (2026-11-09): ends the resume with a low-speed EOP,
    /// then idle J; the frames carry keep-alives again.
    pub(crate) fn end_resume(&mut self) {
        self.tx.end_resume();
        self.resetting = false;
    }

    /// picopadii patch (2026-11-09): the attach that just came is a warm
    /// attach: the device was on the line from the first sample. Once.
    pub(crate) fn take_resume_first(&mut self) -> bool {
        core::mem::take(&mut self.resume_first)
    }

    /// picopadii patch (2026-11-09, the warm attach diagnostics): keeps a
    /// handshake that is not an ACK as the stage's last answer.
    fn note(&mut self, h: Handshake) {
        self.answer = match h {
            Handshake::Ack => return,
            Handshake::Nak => Answer::Nak,
            Handshake::NoAnswer => Answer::NoAnswer,
            Handshake::Bad(pid) => Answer::BadPid(pid),
        };
    }

    /// Low-speed keep-alive: send a single low-speed **EOP** via the TX player. Encoding
    /// an empty payload yields just `[SE0, COMP]`, so the player drives SE0 for its EOP
    /// slot — `irq 0 side 0b00 [7]` = 8 SM cycles = **1.33 µs at the LS clock = exactly 2
    /// LS bit-times** — then releases. A spec-correct keep-alive (USB 2.0 §7.1.7.4 /
    /// §11.8.4.1); LS devices have no SOF, so this per-frame EOP is what keeps them awake
    /// and gives them a bus-derived frame timebase.
    ///
    /// The precise width matters because reset detection can begin after roughly
    /// 2.5 µs of SE0 (T_DETRST, USB 2.0 table 7-14). Letting the PIO player time
    /// the EOP from the low-speed divider keeps it at two bit-times.
    fn ls_keepalive(&mut self) {
        self.tx.transmit(&crate::encoding::LS_KEEPALIVE_PACKET);
    }

    /// Sample and debounce the root-port line state once without waiting.
    ///
    /// A connected event leaves reset to the caller so adapters can keep the
    /// shared bus locked across the state transition and reset, while releasing
    /// it between ordinary debounce samples.
    pub(crate) fn poll_device_event(&mut self) -> Option<DeviceEvent> {
        let speed = self.detect_speed();
        // picopadii patch (2026-11-09): a device at the first sample was on
        // the line before the boot; an empty sample before its attach makes
        // it a new plug-in.
        if self.first_sample {
            self.first_sample = false;
            self.resume_first = speed.is_some();
            let line = match speed {
                None => 1,
                Some(Speed::Low) => 3,
                Some(_) => 2,
            };
            FIRST_LINE.store(line, Ordering::Relaxed);
        } else if speed.is_none() && !self.attached {
            self.resume_first = false;
        }
        if speed.is_none() && !self.attached_once {
            bump(&EMPTY_BEFORE_ATTACH);
        }
        if speed.is_some() {
            self.debounce = (self.debounce + 1).min(DEBOUNCE_CAP);
        } else if self.attached {
            self.debounce = self.debounce.saturating_sub(1);
        } else {
            // picopadii patch (2026-11-07): before the attach, a stable
            // attach only (T_ATTDB).
            self.debounce = 0;
        }

        LINE_BUSY.store(speed.is_some() || self.attached || self.debounce > 0, Ordering::Relaxed);

        if !self.attached
            && self.debounce >= DEBOUNCE_FRAMES
            && let Some(speed) = speed
        {
            self.set_speed(speed);
            self.attached = true;
            self.attached_once = true;
            // picopadii patch (2026-11-09, the carried session's reset): a
            // warm attach gets no keep-alive before its resume. A SOF would
            // wake the suspended device before the resume's K.
            if self.resume_first {
                self.resetting = true;
            }

            return Some(DeviceEvent::Connected(speed));
        }

        if self.attached && self.debounce == 0 && speed.is_none() {
            self.attached = false;
            self.tx.release_bus();
            return Some(DeviceEvent::Disconnected);
        }

        None
    }

    #[inline(always)]
    pub(crate) async fn wait_for_next_frame() {
        Timer::after_micros(FRAME_INTERVAL_US as u64).await;
    }

    /// Send an IN token, catch the device reply, and ACK valid DATA before returning.
    ///
    /// This spans the TX→RX turnaround (`transmit_for_reply_inner` returns with RX armed, then
    /// `receive_data_and_ack` pre-stages/fires the host ACK), so keep the wrapper itself in
    /// RAM as well as the transmit/receive helpers it calls.
    #[unsafe(link_section = ".data.ram_func")]
    #[inline(never)]
    fn in_reply(&mut self, in_tok: &[u32], pkt: &mut [u8]) -> Result<InReply, PipeError> {
        // picopadii patch: no frame start inside the transaction, and no
        // interrupt of this core in it (the long-packet fix).
        self.frame_guard();
        let primask = crate::ram::irq_save();
        let reply = self.in_reply_masked(in_tok, pkt);
        crate::ram::irq_restore(primask);
        reply
    }

    /// The body of [`Self::in_reply`], with this core's interrupts off.
    ///
    /// picopadii patch (2026-11-07, the long-packet fix): the whole IN
    /// transaction (the token, the device's DATA packet of up to about 54 µs,
    /// the ACK) runs with this core's interrupts off, at most about 70 µs.
    /// The RX FIFO holds 8 bytes (about 5 µs on the wire); a longer interrupt
    /// lost bytes of a long packet, and one at its EOP lost the ACK. The frame
    /// guard before it keeps the frame interrupt away (100 µs).
    #[inline(always)]
    fn in_reply_masked(&mut self, in_tok: &[u32], pkt: &mut [u8]) -> Result<InReply, PipeError> {
        self.transmit_for_reply_inner(in_tok);
        let (n, status, ack_sent) = self.receive_data_and_ack(pkt);
        if status == RxPacketStatus::Overflow {
            return Err(PipeError::Babble);
        }
        if n < 2 {
            return Ok(InReply::NoReply);
        }

        use crate::pid;

        match (ack_sent, pkt[1]) {
            (_, pid::USB_PID_STALL) => Err(PipeError::Stall),
            (_, pid::USB_PID_NAK) => Ok(InReply::Nak),
            (_, pid @ (pid::USB_PID_DATA0 | pid::USB_PID_DATA1)) => {
                let valid_crc = status == RxPacketStatus::ValidData;
                if ack_sent && valid_crc {
                    self.tx.wait();
                }
                Ok(InReply::Data {
                    pid,
                    valid_crc,
                    payload_len: n.saturating_sub(4),
                })
            }
            _ => Ok(InReply::Other),
        }
    }

    /// Transmit one symbol stream, then arm RX for the device reply.
    ///
    /// picopadii patch (2026-11-07, the long-packet fix): one stream (was a
    /// first and an optional second packet): a token alone, or a token and
    /// its DATA packet ([`crate::encoding::build_token_data`]). The callers
    /// run the frame guard first and turn this core's interrupts off.
    #[inline(always)]
    fn transmit_for_reply_inner(&mut self, words: &[u32]) {
        self.rx.prepare_for_receive();
        self.tx.transmit(words);
        self.rx.start_receive();
    }

    /// Transmit a token and its DATA packet as one stream, and read the
    /// device handshake.
    ///
    /// picopadii patch (2026-11-07, the long-packet fix): returns the
    /// [`Handshake`] (was `Ok(true)` for an ACK and `Ok(false)` for all
    /// else), so that a caller can tell a NAK from no answer. `Err(Stall)`
    /// for a STALL. The frame guard runs first (no frame start inside the
    /// transaction); then the whole transaction runs with this core's
    /// interrupts off: the feed of the TX FIFO and the catch of the
    /// handshake, which comes 2 to 7.5 bit times after the EOP. At most
    /// about 65 µs at full speed.
    #[unsafe(link_section = ".data.ram_func")]
    #[inline(never)]
    pub(crate) fn transmit_and_handshake(&mut self, words: &[u32]) -> Result<Handshake, PipeError> {
        self.frame_guard();
        let primask = crate::ram::irq_save();
        self.transmit_for_reply_inner(words);
        let mut hbuf = [0u8; 8];
        let (hlen, _) = self.rx.receive(&mut hbuf);
        crate::ram::irq_restore(primask);
        match hlen {
            0 => Ok(Handshake::NoAnswer),
            1 => Ok(Handshake::Bad(0)),
            _ => match hbuf[1] {
                crate::pid::USB_PID_ACK => Ok(Handshake::Ack),
                crate::pid::USB_PID_NAK => Ok(Handshake::Nak),
                crate::pid::USB_PID_STALL => Err(PipeError::Stall),
                other => Ok(Handshake::Bad(other)),
            },
        }
    }

    /// Receive one device DATA packet and ACK it immediately if valid.
    ///
    /// `out` receives `[SYNC, PID, payload..., CRC16_lo, CRC16_hi]`. Returns the
    /// packet length, receive status, and whether the pre-staged ACK was sent.
    ///
    /// USB handshakes have tight response timing after EOP (USB 2.0 §7.1.18.2), so
    /// the ACK is preloaded before receiving and fired with a single SM-enable write.
    /// CRC16 is updated per byte as data arrives, letting the EOP path decide validity
    /// with a residue comparison instead of a post-packet CRC pass.
    #[unsafe(link_section = ".data.ram_func")]
    #[inline(never)]
    pub(crate) fn receive_data_and_ack(&mut self, out: &mut [u8]) -> (usize, RxPacketStatus, bool) {
        // Pre-stage the ACK off the EOP→ACK path. Release the bus last so the
        // device reply is not collided with during capture.
        self.tx.prepare_ack_and_release_bus();

        let (n, status) = self.rx.receive(out);
        if status == RxPacketStatus::ValidData {
            // Fire the pre-staged ACK with one MMIO write.
            self.tx.start_tx();
        }
        (n, status, status == RxPacketStatus::ValidData)
    }

    /// One **IN** transaction (interrupt/bulk): send IN, catch the device reply.
    /// Returns `Ok(Some(payload_len))` on a valid ACKed DATA packet (payload copied
    /// into `out`, SYNC/PID/CRC stripped), `Ok(None)` on NAK / no reply (caller
    /// should poll again), or `Err(Stall)` on a stalled endpoint.
    pub(crate) fn in_once(
        &mut self,
        addr: u8,
        ep: u8,
        expect_data1: bool,
        out: &mut [u8],
    ) -> Result<Option<usize>, PipeError> {
        let in_tok = crate::encoding::build_token(crate::pid::USB_PID_IN, addr, ep);

        let mut pkt = [0u8; crate::encoding::MAX_DATA_PACKET_BYTES];
        // picopadii patch (2026-11-09): an overflow is a bad packet that the
        // host did not ACK, as a bad CRC16: the device sends it again. It
        // does not end the polls ([`IN_BAD_PACKETS`]).
        let reply = match self.in_reply(&in_tok, &mut pkt) {
            Err(PipeError::Babble) => {
                bump(&IN_BAD_PACKETS);
                return Ok(None);
            }
            r => r?,
        };
        match reply {
            InReply::NoReply => Ok(None), // no reply caught
            InReply::Data {
                pid,
                valid_crc: true,
                payload_len,
            } => {
                let is_data1 = pid == crate::pid::USB_PID_DATA1;
                if is_data1 != expect_data1 {
                    bump(&IN_TOGGLE_DROPS);
                    return Ok(None);
                }
                if payload_len > out.len() {
                    return Err(PipeError::BufferOverflow);
                }
                let copy = payload_len.min(out.len());
                out[..copy].copy_from_slice(&pkt[2..2 + copy]);
                Ok(Some(copy))
            }
            InReply::Data {
                valid_crc: false, ..
            } => {
                // DATA caught but CRC failed
                bump(&IN_BAD_CRC);
                Ok(None)
            }
            InReply::Nak => Ok(None),
            InReply::Other => {
                // picopadii patch (2026-11-09): counted, see IN_BAD_PACKETS.
                bump(&IN_BAD_PACKETS);
                Ok(None)
            }
        }
    }

    /// One **OUT** transaction (interrupt/bulk or one control-OUT data packet): OUT token + DATA →
    /// device handshake. `data1` selects the DATA1/DATA0 toggle. Returns the
    /// [`Handshake`] (picopadii patch: was `Ok(true)` on an ACK and `Ok(false)`
    /// on all else), `Err(Stall)` on stall.
    ///
    /// This helper sends a single DATA packet; callers that need multi-packet OUT
    /// transfers must split the payload and manage toggles.
    pub(crate) fn out_once(
        &mut self,
        addr: u8,
        ep: u8,
        data1: bool,
        data: &[u8],
    ) -> Result<Handshake, PipeError> {
        let pid = if data1 {
            crate::pid::USB_PID_DATA1
        } else {
            crate::pid::USB_PID_DATA0
        };
        self.token_data(crate::pid::USB_PID_OUT, addr, ep, pid, data)
    }

    /// picopadii patch (2026-11-07, the long-packet fix): a token and its
    /// DATA packet as one symbol stream, then the handshake.
    fn token_data(
        &mut self,
        token_pid: u8,
        addr: u8,
        ep: u8,
        data_pid: u8,
        data: &[u8],
    ) -> Result<Handshake, PipeError> {
        let mut dbuf = [0u8; crate::encoding::MAX_DATA_PACKET_BYTES];
        let mut words = [0u32; crate::encoding::MAX_DATA_PACKET_WORDS];
        let words = crate::encoding::build_token_data(
            token_pid,
            addr,
            ep,
            data_pid,
            data,
            &mut dbuf,
            &mut self.enc,
            &mut words,
        )
        .ok_or(PipeError::BufferOverflow)?;
        self.transmit_and_handshake(words)
    }

    /// Send the SETUP token and DATA0 setup packet, expecting an ACK handshake.
    ///
    /// picopadii patch: `pub(crate)`, the first step of a staged control
    /// transfer (`embassy.rs`).
    pub(crate) fn control_setup(&mut self, addr: u8, ep: u8, setup: &[u8; 8]) -> Result<(), PipeError> {
        let h = self.token_data(crate::pid::USB_PID_SETUP, addr, ep, crate::pid::USB_PID_DATA0, setup)?;
        self.note(h);
        match h {
            Handshake::Ack => Ok(()),
            Handshake::Nak | Handshake::NoAnswer | Handshake::Bad(_) => Err(PipeError::Timeout),
        }
    }

    /// picopadii patch (2026-11-07): one call of a control-IN transfer's DATA
    /// stage, from `stage.total` bytes on.
    ///
    /// Polls IN, ACKs each valid DATA packet and copies it into `data`, until
    /// the stage completes (`wLength` bytes or a short packet), or until
    /// [`DATA_STALL_BUDGET`] polls in a row bring no packet. Then:
    /// [`Stage::Busy`] if the device NAKed (it prepares the data: the caller
    /// waits a frame and calls again, with no new SETUP: USB 2.0 §9.2.6.4 lets
    /// a device take up to 500 ms), or `Err(Timeout)` if it never answered.
    ///
    /// Before the patch, a device that NAKed for about 0.6 ms got a new SETUP,
    /// which restarts its request: a slow device never completed it.
    pub(crate) fn control_in_data(
        &mut self,
        addr: u8,
        ep: u8,
        mps: u16,
        wlen: usize,
        data: &mut [u8],
        stage: &mut InStage,
    ) -> Result<Stage, PipeError> {
        if wlen > data.len() {
            return Err(PipeError::BufferOverflow);
        }
        if stage.total >= wlen {
            return Ok(Stage::Done);
        }
        let in_tok = crate::encoding::build_token(crate::pid::USB_PID_IN, addr, ep);
        let mut pkt = [0u8; crate::encoding::MAX_DATA_PACKET_BYTES];
        // Each packet gets its own poll budget, reset on a received packet;
        // DATA_TOTAL_CAP bounds one call.
        let mut stall_polls = 0u32;
        let mut total_polls = 0u32;
        let mut naks = false;
        while stall_polls < DATA_STALL_BUDGET && total_polls < DATA_TOTAL_CAP {
            stall_polls += 1;
            total_polls += 1;

            let (is_data1, payload_len) = match self.in_reply(&in_tok, &mut pkt)? {
                InReply::Data {
                    pid: crate::pid::USB_PID_DATA0,
                    valid_crc: true,
                    payload_len,
                } => (false, payload_len),
                InReply::Data {
                    pid: crate::pid::USB_PID_DATA1,
                    valid_crc: true,
                    payload_len,
                } => (true, payload_len),
                InReply::Nak => {
                    naks = true;
                    self.answer = Answer::Nak;
                    continue;
                }
                InReply::NoReply => {
                    self.answer = Answer::NoAnswer;
                    continue;
                }
                InReply::Data { pid, .. } => {
                    self.answer = if pid == crate::pid::USB_PID_DATA0 || pid == crate::pid::USB_PID_DATA1 {
                        Answer::BadCrc
                    } else {
                        Answer::BadPid(pid)
                    };
                    continue;
                }
                InReply::Other => {
                    self.answer = Answer::BadPid(pkt[1]);
                    continue;
                }
            };

            if is_data1 == stage.expect_data1 {
                if stage.total + payload_len > data.len() {
                    return Err(PipeError::BufferOverflow);
                }
                data[stage.total..stage.total + payload_len].copy_from_slice(&pkt[2..2 + payload_len]);
                stage.total += payload_len;
                stage.expect_data1 = !stage.expect_data1;
                stall_polls = 0; // progress — give the next packet a fresh budget
                if payload_len < mps as usize || stage.total >= wlen {
                    return Ok(Stage::Done);
                }
            } else {
                self.answer = Answer::Toggle;
            }
        }
        if naks {
            Ok(Stage::Busy)
        } else {
            Err(PipeError::Timeout)
        }
    }

    /// picopadii patch: one call of a control-IN transfer's STATUS stage (OUT,
    /// a zero-length DATA1: USB 2.0 §8.5.3). [`Stage::Busy`] after
    /// [`DATA_STALL_BUDGET`] tries with no ACK and a NAK among them: the
    /// caller waits a frame and calls again. `Err(Timeout)` when no try got
    /// a NAK (2026-11-09: no answer or a bad handshake each time, as the
    /// genuine Pro Controller at a failed plug-in): the caller sends the
    /// SETUP again, as for a data stage with no answer.
    pub(crate) fn control_in_status(&mut self, addr: u8, ep: u8) -> Result<Stage, PipeError> {
        let mut naks = false;
        for _ in 0..DATA_STALL_BUDGET {
            let h = self.out_once(addr, ep, true, &[])?;
            self.note(h);
            match h {
                Handshake::Ack => return Ok(Stage::Done),
                Handshake::Nak => naks = true,
                Handshake::NoAnswer | Handshake::Bad(_) => {}
            }
        }
        if naks {
            Ok(Stage::Busy)
        } else {
            Err(PipeError::Timeout)
        }
    }

    /// One **control-OUT** transfer's SETUP and OUT **data stage**: SETUP(token +
    /// DATA0 request), then the data, if any. The STATUS stage is
    /// [`Self::control_out_status`] (picopadii patch: a separate call, so that the
    /// caller can wait between its polls).
    ///
    /// With `data` empty this is a no-data control write (`SET_ADDRESS`,
    /// `SET_CONFIGURATION`, HID `SET_IDLE`/`SET_PROTOCOL`, hub port features). With `data`
    /// non-empty it is a control write *with* an OUT data stage — e.g. HID `SET_REPORT`.
    /// The data stage starts on the **DATA1** toggle and is split into `mps`-sized packets;
    /// each is retried on NAK. The control STATUS stage of a write is always an **IN**
    /// (device returns a ZLP), regardless of whether there was an OUT data stage.
    pub(crate) fn control_out_setup(
        &mut self,
        addr: u8,
        ep: u8,
        mps: u16,
        setup: &[u8; 8],
        data: &[u8],
    ) -> Result<(), PipeError> {
        // ---- SETUP stage. ----
        self.control_setup(addr, ep, setup)?;

        // ---- OUT data stage (control write with data): DATA1, DATA0, … per `mps`. ----
        if !data.is_empty() {
            let mps = mps.max(1) as usize;
            let mut toggle_data1 = true; // first control-OUT data packet is DATA1
            let mut off = 0usize;
            while off < data.len() {
                let end = (off + mps).min(data.len());
                let chunk = &data[off..end];
                let mut acked = false;
                for _ in 0..DATA_STALL_BUDGET {
                    let h = self.out_once(addr, ep, toggle_data1, chunk)?;
                    self.note(h);
                    if h == Handshake::Ack {
                        acked = true;
                        break;
                    }
                    // NAK / no handshake — device busy, retry this same packet/toggle.
                }
                if !acked {
                    return Err(PipeError::Timeout);
                }
                toggle_data1 = !toggle_data1;
                off = end;
            }
        }
        Ok(())
    }

    /// One call of a control-OUT transfer's STATUS stage: IN → the device sends
    /// a zero-length DATA1 → host ACK.
    ///
    /// A device NAKs the status IN while it completes the request:
    /// SET_CONFIGURATION on a multi-interface device can take milliseconds to
    /// bring up all its endpoints. A new SETUP would restart the request, so the
    /// caller polls the STATUS stage again, without a new SETUP, while this
    /// returns [`Stage::Busy`] (picopadii patch: [`STATUS_POLLS_PER_CALL`] polls
    /// for each call, with a wait of a frame between calls, in place of one busy
    /// loop of up to about 4 ms). No reply at all: `Err(Timeout)`.
    pub(crate) fn control_out_status(&mut self, addr: u8, ep: u8) -> Result<Stage, PipeError> {
        let in_tok = crate::encoding::build_token(crate::pid::USB_PID_IN, addr, ep);
        let mut pkt = [0u8; 8];
        let mut crc_errors = 0u32;
        let mut naks = false;
        for _ in 0..STATUS_POLLS_PER_CALL {
            match self.in_reply(&in_tok, &mut pkt)? {
                // The USB 2.0 specification (§8.5.3.1) mandates that the STATUS stage
                // of a control-write transfer uses a DATA1 PID for the zero-length status packet,
                // but we accept either DATA0 or DATA1 here to accommodate non-compliant devices
                // that send DATA0.
                InReply::Data {
                    pid: crate::pid::USB_PID_DATA0 | crate::pid::USB_PID_DATA1,
                    valid_crc: true,
                    payload_len: 0,
                } => return Ok(Stage::Done),
                InReply::Data {
                    valid_crc: false, ..
                } => {
                    crc_errors += 1;
                    self.answer = Answer::BadCrc;
                    if crc_errors >= STATUS_CRC_ERROR_BUDGET {
                        return Err(PipeError::BadResponse);
                    }
                }
                InReply::Data { pid, .. } => {
                    self.answer = Answer::BadPid(pid);
                    return Err(PipeError::BadResponse);
                }
                InReply::Nak => {
                    naks = true;
                    self.answer = Answer::Nak;
                }
                InReply::NoReply => self.answer = Answer::NoAnswer,
                InReply::Other => {
                    self.answer = Answer::BadPid(pkt[1]);
                    return Err(PipeError::BadResponse);
                }
            }
        }
        if naks || crc_errors > 0 {
            Ok(Stage::Busy)
        } else {
            Err(PipeError::Timeout)
        }
    }

    /// Single nonblocking step of a bulk/interrupt IN transfer.
    pub(crate) fn request_in(
        &mut self,
        addr: u8,
        ep: u8,
        out: &mut [u8],
        toggle_data1: &mut bool,
    ) -> Result<usize, PipeError> {
        match self.in_once(addr, ep, *toggle_data1, out) {
            Ok(Some(n)) => {
                *toggle_data1 = !*toggle_data1;
                Ok(n)
            }
            Ok(None) => Err(PipeError::Timeout),
            Err(err) => Err(err),
        }
    }

    /// Single nonblocking step of a bulk/interrupt OUT transfer.
    pub(crate) fn request_out(
        &mut self,
        addr: u8,
        ep: u8,
        data: &[u8],
        toggle_data1: &mut bool,
    ) -> Result<(), PipeError> {
        match self.send_out_once(addr, ep, data, toggle_data1)? {
            Handshake::Ack => Ok(()),
            Handshake::Nak | Handshake::NoAnswer | Handshake::Bad(_) => Err(PipeError::Timeout),
        }
    }

    /// picopadii patch (2026-11-07, the long-packet fix): one step of a
    /// bulk/interrupt OUT transfer with the device's [`Handshake`]. The data
    /// toggle moves on after an ACK only.
    pub(crate) fn send_out_once(
        &mut self,
        addr: u8,
        ep: u8,
        data: &[u8],
        toggle_data1: &mut bool,
    ) -> Result<Handshake, PipeError> {
        let h = self.out_once(addr, ep, *toggle_data1, data)?;
        if h == Handshake::Ack {
            *toggle_data1 = !*toggle_data1;
        }
        Ok(h)
    }
}

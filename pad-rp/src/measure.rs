//! Self-timing and injected presses (design §9.6), for the `measure` and
//! `inject` builds. Without `measure`, [`Timing`] does nothing and costs
//! nothing.
//!
//! The input loop sends on change: it arms a report when the state
//! changes and the IN buffer is free, and it sees the report taken when
//! the buffer is free again, at most one scan later (`profile::SCAN_US`).
//! An edge is timed from the scan that saw it to the scan that saw its
//! report taken.
//!
//! The stats go out through a test-only vendor request on EP0, laid out
//! by `padii_core::latency` and documented in `docs/spike-m0.md` ("Measure
//! stats request").

/// `inject-key` (a test build): the S16's B1 (GPIO 6, `board.toml`) is
/// down for 40 ms in each 137 ms. Core 0 adds it to the pins it reads, so
/// the press goes through the debounce, the events and the LEDs as a real
/// one. 137 ms drifts against the 1 ms scan and the LED and OLED frames.
/// Without the feature: no pins.
#[inline]
pub fn injected_pins(now_us: u64) -> u64 {
    #[cfg(feature = "inject-key")]
    {
        if now_us % 137_000 < 40_000 { 1 << 6 } else { 0 }
    }
    #[cfg(not(feature = "inject-key"))]
    {
        let _ = now_us;
        0
    }
}

#[cfg(feature = "measure")]
pub use imp::*;
#[cfg(not(feature = "measure"))]
pub use off::*;

#[cfg(not(feature = "measure"))]
mod off {
    use padii_core::{Buttons, PinSample};

    pub struct Timing;

    pub fn set_interfaces(_n: u8) {}

    impl Timing {
        pub fn new() -> Self {
            Self
        }
        pub fn start(&mut self, _now_us: u64) {}
        pub fn sampled(&mut self, _sample: PinSample) -> Buttons {
            Buttons::NONE
        }
        pub fn armed(&mut self, _now_us: u64) {}
        pub fn taken(&mut self, _now_us: u64) {}
        pub fn pass_end(&mut self) {}
    }
}

#[cfg(feature = "measure")]
mod imp {
    use core::cell::RefCell;
    use embassy_sync::blocking_mutex::{Mutex, raw::CriticalSectionRawMutex};
    use embassy_time::Instant;
    use embassy_usb::control::{InResponse, OutResponse, Recipient, Request as Setup, RequestType};
    use padii_core::latency::{FLAG_INJECT, Stats};
    use padii_core::{Buttons, PinSample};

    /// `bRequest` of the measure stats request ('M'). The control channel
    /// will use 0x47 ('G').
    pub const REQUEST: u8 = 0x4D;

    const FLAGS: u8 = if cfg!(feature = "inject") { FLAG_INJECT } else { 0 };

    /// `interfaces` is set at boot, for the mode of this boot
    /// ([`set_interfaces`]).
    static STATS: Mutex<CriticalSectionRawMutex, RefCell<Stats>> =
        Mutex::new(RefCell::new(Stats::new(FLAGS, 0, crate::profile::DEBOUNCE_US as u16)));

    /// The `interfaces` field of the stats: `bNumInterfaces` of the
    /// identity of this boot (4, 2 or 1 for XInput; 1 for the HID modes).
    pub fn set_interfaces(n: u8) {
        STATS.lock(|s| s.borrow_mut().interfaces = n);
    }

    fn now_us() -> u64 {
        Instant::now().as_micros()
    }

    /// The timing state of the input task.
    pub struct Timing {
        pass_start: u64,
        last_pins: PinSample,
        /// The edges of this pass: the time of the edge.
        key_edge: Option<u64>,
        inject_edge: Option<u64>,
        /// The edges of the report armed last: `(edge, armed)`.
        key_in_flight: Option<(u64, u64)>,
        inject_in_flight: Option<(u64, u64)>,
        #[cfg(feature = "inject")]
        last_injected: Option<u64>,
    }

    impl Timing {
        pub fn new() -> Self {
            Self {
                pass_start: 0,
                last_pins: PinSample(0),
                key_edge: None,
                inject_edge: None,
                key_in_flight: None,
                inject_in_flight: None,
                #[cfg(feature = "inject")]
                last_injected: None,
            }
        }

        /// The pass starts: `now_us` is the time of the pin read.
        pub fn start(&mut self, now_us: u64) {
            self.pass_start = now_us;
        }

        /// Notes a key edge in the debounced sample, and returns the
        /// virtual buttons to add to the frame. Edges that come while a
        /// report waits go out in the next report; the first one is timed.
        pub fn sampled(&mut self, sample: PinSample) -> Buttons {
            if sample != self.last_pins {
                self.last_pins = sample;
                self.key_edge.get_or_insert(self.pass_start);
            }
            #[cfg(feature = "inject")]
            {
                let injected = INJECTED.lock(core::cell::Cell::get);
                if injected.is_some() && injected != self.last_injected {
                    self.inject_edge.get_or_insert(injected.unwrap_or_default());
                }
                self.last_injected = injected;
                if injected.is_some() {
                    return VIRTUAL;
                }
            }
            Buttons::NONE
        }

        /// A report with the edges of this pass is armed.
        pub fn armed(&mut self, now_us: u64) {
            self.key_in_flight = self.key_edge.take().map(|edge| (edge, now_us));
            self.inject_in_flight = self.inject_edge.take().map(|edge| (edge, now_us));
        }

        /// The armed report has gone to the host.
        pub fn taken(&mut self, now_us: u64) {
            let (key, inject) = (self.key_in_flight.take(), self.inject_in_flight.take());
            STATS.lock(|s| {
                let mut s = s.borrow_mut();
                s.reports = s.reports.wrapping_add(1);
                if let Some((edge, armed)) = key {
                    s.keys.record(edge, armed, now_us);
                }
                if let Some((edge, armed)) = inject {
                    s.injected.record(edge, armed, now_us);
                }
            });
        }

        /// The end of an input pass.
        pub fn pass_end(&mut self) {
            let us = now_us().saturating_sub(self.pass_start).min(u32::MAX as u64) as u32;
            STATS.lock(|s| s.borrow_mut().pass.record(us));
        }
    }

    /// `wValue` of the stats reset request (control OUT, no data).
    pub const RESET: u16 = 1;

    /// Answers the measure stats request: `bmRequestType` 0xC0,
    /// `bRequest` [`REQUEST`], `wValue` 0, `wIndex` the page. And the
    /// reset: `bmRequestType` 0x40, `bRequest` [`REQUEST`], `wValue`
    /// [`RESET`], `wIndex` 0, no data.
    pub struct StatsRequest;

    impl embassy_usb::Handler for StatsRequest {
        fn control_out(&mut self, req: Setup, data: &[u8]) -> Option<OutResponse> {
            if req.request_type != RequestType::Vendor || req.recipient != Recipient::Device || req.request != REQUEST {
                return None;
            }
            if req.value != RESET || req.index != 0 || !data.is_empty() {
                return Some(OutResponse::Rejected);
            }
            STATS.lock(|s| s.borrow_mut().reset());
            Some(OutResponse::Accepted)
        }

        fn control_in<'a>(&'a mut self, req: Setup, buf: &'a mut [u8]) -> Option<InResponse<'a>> {
            if req.request_type != RequestType::Vendor || req.recipient != Recipient::Device || req.request != REQUEST {
                return None;
            }
            let stats = STATS.lock(|s| *s.borrow());
            let page = (req.value == 0).then(|| stats.page(req.index, Instant::now().as_millis() as u32)).flatten();
            match page {
                Some(p) if buf.len() >= p.len() => {
                    buf[..p.len()].copy_from_slice(&p);
                    Some(InResponse::Accepted(&buf[..p.len()]))
                }
                _ => Some(InResponse::Rejected),
            }
        }
    }

    /// The virtual button of the injected presses: the top bit of
    /// [`Buttons`], which no identity encodes (XInput, the HID gamepad and
    /// the Switch have 14 buttons, the keyboard's keymap has no key for
    /// it), so the host and the games see nothing in any mode. The report
    /// still goes out: the input loop sends when the frame changes, not
    /// only when the report bytes do. (M0 used MISC1, which has no XInput
    /// bit but is Capture on the Switch and a button or a key in the HID
    /// modes.)
    #[cfg(feature = "inject")]
    pub const VIRTUAL: Buttons = Buttons(1 << 31);

    /// The time of the current injected press, while it is held.
    #[cfg(feature = "inject")]
    static INJECTED: Mutex<CriticalSectionRawMutex, core::cell::Cell<Option<u64>>> =
        Mutex::new(core::cell::Cell::new(None));

    /// Presses [`VIRTUAL`] for 10 ms, every 20 ms plus a random 0–999 µs,
    /// so the presses fall evenly over the host's 1 ms frame.
    #[cfg(feature = "inject")]
    #[embassy_executor::task]
    pub async fn inject_task() -> ! {
        use embassy_time::{Duration, Timer};
        let mut rng = (now_us() as u32) | 1;
        let mut next = Instant::now() + Duration::from_secs(1);
        loop {
            Timer::at(next).await;
            INJECTED.lock(|i| i.set(Some(now_us())));
            Timer::after_millis(10).await;
            INJECTED.lock(|i| i.set(None));
            // xorshift32
            rng ^= rng << 13;
            rng ^= rng >> 17;
            rng ^= rng << 5;
            next += Duration::from_millis(20) + Duration::from_micros((rng % 1000) as u64);
        }
    }
}

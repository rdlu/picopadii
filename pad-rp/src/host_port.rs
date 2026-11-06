//! The host port (M6, 2026-11-06; hard parts §9.1, the Rust stack
//! §10.3): a USB host on PIO0, D+ on GPIO 23 and D- on GPIO 24 (the
//! S16's board file). In the `host-port` build only.
//!
//! One task on core 1 owns the port ([`run`]): the PIO driver
//! (`rp-pio-usb-host`), the keep-alive frames and the enumeration
//! (`embassy-usb-host`). It enumerates each device that is plugged in,
//! and keeps a [`Record`] that the channel answers (`HostPort`, `padctl
//! host`). It does not talk to the device after the enumeration.
//!
//! **Why core 1.** The driver does a transfer as a busy loop in RAM:
//! it waits for each reply of the device, and retries a NAK at once. A
//! control transfer takes the core for about 0.1–1 ms, and up to about
//! 10 ms when a device NAKs a stage to its retry limit. On core 0 that
//! would stop the input loop (CLAUDE.md: nothing blocks the 1 ms input
//! path). On core 1 it delays only the lights, the OLED and the config
//! service. The keep-alive frames run on core 1's executor too: a late
//! frame shows in the record (`longest_gap_us`).
//!
//! **The clock.** The driver runs its PIO programs at 48 MHz (send) and
//! 96 MHz (receive). It needs a system clock of 96 MHz or more, ideally
//! one with a short PIO divider: [`hal_config`] sets 120 MHz (dividers
//! 2.5 and 1.25) in place of the default 125 MHz.

use crate::host_record::{Device, Record};
use core::cell::RefCell;
use defmt::{info, warn};
use embassy_futures::join::join3;
use embassy_rp::Peri;
use embassy_rp::bind_interrupts;
use embassy_rp::clocks::{ClockConfig, PllConfig};
use embassy_rp::peripherals::{PIN_23, PIN_24, PIO0};
use embassy_sync::blocking_mutex::Mutex;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_time::{Instant, Timer};
use embassy_usb::driver::Speed;
use embassy_usb::driver::host::{DeviceEvent, PipeError};
use embassy_usb_host::{BusRoute, BusState, EnumerationError};
use pad_proto::host::{HostFailure, HostPortReply, HostSpeed};
use rp_pio_usb_host::{Bus, Pulldown};
use static_cell::StaticCell;

bind_interrupts!(struct Irqs {
    PIO0_IRQ_0 => embassy_rp::pio::InterruptHandler<PIO0>;
});

/// The longest configuration descriptor that the record reads. A wired
/// Xbox 360 pad has 153 bytes; USB 2.0 allows 65535.
const CONFIG_LEN: usize = 512;

/// The record. The host task writes it, the config service reads it
/// (both on core 1).
static RECORD: Mutex<CriticalSectionRawMutex, RefCell<Record>> = Mutex::new(RefCell::new(Record::new()));

/// The record as the channel's reply, for the config service.
pub fn reply() -> HostPortReply {
    RECORD.lock(|r| r.borrow().reply().clone())
}

fn record(f: impl FnOnce(&mut Record)) {
    RECORD.lock(|r| f(&mut r.borrow_mut()));
}

/// The HAL's config: the system PLL at 120 MHz from the 12 MHz crystal
/// (VCO 12 MHz × 120 = 1440 MHz, then ÷ 6 ÷ 2), on both chips. The USB
/// PLL (48 MHz), the ADC and the timer do not change. The WS2812 PIO
/// program and the I2C take their dividers from the clock at init.
pub fn hal_config() -> embassy_rp::config::Config {
    let mut config = embassy_rp::config::Config::default();
    config.clocks = ClockConfig::crystal(12_000_000);
    if let Some(xosc) = config.clocks.xosc.as_mut() {
        xosc.sys_pll = Some(PllConfig { refdiv: 1, fbdiv: 120, post_div1: 6, post_div2: 2 });
    }
    config
}

/// Owns the host port: the keep-alive frames, the attach and detach
/// events and the enumeration, as one task on core 1. Never returns.
#[embassy_executor::task]
pub async fn run(pio: Peri<'static, PIO0>, dp: Peri<'static, PIN_23>, dm: Peri<'static, PIN_24>) -> ! {
    // On core 1: `Pio::new` enables the PIO interrupt on the core that
    // calls it. The internal pull-downs (about 50 kΩ): the S16's
    // pull-downs on the port are not checked.
    static BUS: StaticCell<Bus<'static, PIO0>> = StaticCell::new();
    let bus: &'static Bus<'static, PIO0> = BUS.init(Bus::new(pio, dp, dm, Irqs, Pulldown::Internal));
    info!("host port: PIO0, D+ GPIO 23, D- GPIO 24");
    join3(bus.idle_task(), watch_frames(), events(bus)).await;
    // All three loop for ever.
    loop {
        Timer::after_secs(3600).await;
    }
}

/// Measures the time between two 1 ms ticks of core 1's executor: the
/// keep-alive task waits in the same way, so a late tick here is a late
/// frame there.
async fn watch_frames() {
    let mut last = Instant::now();
    loop {
        Timer::after_micros(1000).await;
        let now = Instant::now();
        // At most a few seconds: fits in a u32 of µs.
        let gap = u32::try_from((now - last).as_micros()).unwrap_or(u32::MAX);
        last = now;
        record(|r| r.tick(gap));
    }
}

/// The attach and detach events, and an enumeration after each attach.
async fn events(bus: &'static Bus<'static, PIO0>) {
    static STATE: BusState = BusState::new();
    static CONFIG: StaticCell<[u8; CONFIG_LEN]> = StaticCell::new();
    let config = CONFIG.init([0; CONFIG_LEN]);
    let (mut ctrl, handle) = embassy_usb_host::bus(bus.controller(), &STATE);
    // The address of the enumerated device, freed at its detach.
    let mut address = None;
    loop {
        match ctrl.wait_for_device_event().await {
            DeviceEvent::Connected(speed) => {
                if let Some(a) = address.take() {
                    handle.free_address(a);
                }
                let Some(s) = host_speed(speed) else {
                    warn!("host port: a high-speed device");
                    record(|r| {
                        r.attach(HostSpeed::Full);
                        r.failed(HostFailure::Other);
                    });
                    continue;
                };
                record(|r| r.attach(s));
                info!("host port: attach, {} speed", s.name());
                match handle.enumerate(BusRoute::Direct(speed), config).await {
                    Ok((e, n)) => {
                        address = Some(e.device_address);
                        let d = &e.device_desc;
                        let device = Device {
                            bcd_usb: d.bcd_usb,
                            class: d.device_class,
                            subclass: d.device_subclass,
                            protocol: d.device_protocol,
                            max_packet0: d.max_packet_size0,
                            vid: d.vendor_id,
                            pid: d.product_id,
                        };
                        info!("host port: {:04x}:{:04x}, class {:02x}", device.vid, device.pid, device.class);
                        let bytes = config.get(..n).unwrap_or(&[]);
                        record(|r| {
                            let _ = r.enumerated(&device, bytes);
                        });
                    }
                    Err(e) => {
                        let f = failure(&e);
                        warn!("host port: the enumeration failed: {}", f.name());
                        record(|r| r.failed(f));
                    }
                }
            }
            DeviceEvent::Disconnected => {
                if let Some(a) = address.take() {
                    handle.free_address(a);
                }
                info!("host port: detach");
                record(Record::detach);
            }
            // Overcurrent: the S16's port has no sense line.
            _ => {}
        }
    }
}

const fn host_speed(s: Speed) -> Option<HostSpeed> {
    match s {
        Speed::Low => Some(HostSpeed::Low),
        Speed::Full => Some(HostSpeed::Full),
        Speed::High => None,
    }
}

fn failure(e: &EnumerationError) -> HostFailure {
    match e {
        EnumerationError::Transfer(p) => match p {
            PipeError::Timeout => HostFailure::Timeout,
            PipeError::Stall => HostFailure::Stall,
            PipeError::BadResponse | PipeError::Babble | PipeError::DataToggleError => HostFailure::BadPacket,
            PipeError::Disconnected => HostFailure::Disconnected,
            PipeError::BufferOverflow => HostFailure::TooLarge,
            // Canceled, and the codes of a later embassy-usb-driver.
            _ => HostFailure::Other,
        },
        EnumerationError::InvalidDescriptor => HostFailure::BadDescriptor,
        EnumerationError::ConfigBufferTooSmall(_) => HostFailure::TooLarge,
        EnumerationError::NoPipe => HostFailure::NoPipe,
        EnumerationError::RequestFailed => HostFailure::Timeout,
    }
}

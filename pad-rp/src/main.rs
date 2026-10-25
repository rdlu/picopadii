//! picopadii firmware, M0 spike: XInput at the host's poll rate on core 0,
//! the WS2812 chain and the OLED on core 1 (roadmap M0).

#![no_std]
#![no_main]

mod board;
mod crash;
mod lights;
mod measure;
mod screen;
mod snapshot;
mod xinput;

use defmt::info;
use defmt_rtt as _;
use embassy_executor::{Executor, Spawner};
use embassy_rp::gpio::{Input, Level, Output, Pull};
use embassy_rp::multicore::{Stack, spawn_core1};
use embassy_rp::peripherals::{DMA_CH0, PIO1, USB};
use embassy_rp::pio::Pio;
use embassy_rp::pio_programs::ws2812::{PioWs2812, PioWs2812Program};
use embassy_rp::{bind_interrupts, dma, pio, usb};
use embassy_usb::driver::Endpoint as _;
use embassy_usb::driver::EndpointIn as _;
use embassy_usb::driver::EndpointOut as _;
use embassy_usb::{Builder, UsbDevice};
use pad_core::{Debouncer, Frame, PinSample, map};
#[cfg(feature = "probe")]
use panic_probe as _;
use static_cell::StaticCell;

#[cfg(feature = "rp235x")]
#[unsafe(link_section = ".start_block")]
#[used]
pub static IMAGE_DEF: embassy_rp::block::ImageDef = embassy_rp::block::ImageDef::secure_exe();

bind_interrupts!(struct Irqs {
    USBCTRL_IRQ => usb::InterruptHandler<USB>;
    PIO1_IRQ_0 => pio::InterruptHandler<PIO1>;
    DMA_IRQ_0 => dma::InterruptHandler<DMA_CH0>;
});

static CORE1_STACK: StaticCell<Stack<8192>> = StaticCell::new();
static EXECUTOR1: StaticCell<Executor> = StaticCell::new();

#[embassy_executor::main]
async fn main(spawner: Spawner) {
    let p = embassy_rp::init(Default::default());
    info!("picopadii M0");

    // Core 1: the lights and the screen.
    let Pio { mut common, sm0, .. } = Pio::new(p.PIO1, Irqs);
    let program = PioWs2812Program::new(&mut common);
    let ws = PioWs2812::new(&mut common, sm0, p.DMA_CH0, Irqs, p.PIN_28, &program);
    spawn_core1(p.CORE1, CORE1_STACK.init(Stack::new()), move || {
        let executor = EXECUTOR1.init(Executor::new());
        executor.run(|spawner| {
            spawner.spawn(lights::run(ws).unwrap());
            spawner.spawn(screen::run(p.I2C0, p.PIN_1, p.PIN_0).unwrap());
        });
    });

    // Core 0: the inputs. The keys pull the pins low.
    let pins = [
        Input::new(p.PIN_2, Pull::Up),
        Input::new(p.PIN_3, Pull::Up),
        Input::new(p.PIN_4, Pull::Up),
        Input::new(p.PIN_5, Pull::Up),
        Input::new(p.PIN_6, Pull::Up),
        Input::new(p.PIN_7, Pull::Up),
        Input::new(p.PIN_8, Pull::Up),
        Input::new(p.PIN_9, Pull::Up),
        Input::new(p.PIN_10, Pull::Up),
        Input::new(p.PIN_11, Pull::Up),
        Input::new(p.PIN_12, Pull::Up),
        Input::new(p.PIN_13, Pull::Up),
        Input::new(p.PIN_16, Pull::Up),
        Input::new(p.PIN_17, Pull::Up),
        Input::new(p.PIN_18, Pull::Up),
        Input::new(p.PIN_19, Pull::Up),
        Input::new(p.PIN_20, Pull::Up),
        Input::new(p.PIN_21, Pull::Up),
        Input::new(p.PIN_26, Pull::Up),
        Input::new(p.PIN_27, Pull::Up),
    ];
    // The way back to BOOTSEL: the spike has no other one on the S16. Not
    // after a crash: the keys may still be held from before the reset (a
    // crash loop goes to BOOTSEL by itself, `crash::BOOTSEL_AFTER`).
    embassy_time::Timer::after_millis(1).await;
    if !crash::pending() && read_pins(&pins, &board::INPUT_PINS).0 & board::BOOTSEL_AT_BOOT == board::BOOTSEL_AT_BOOT {
        info!("BOOTSEL keys held at boot");
        bootsel();
    }

    // A free pin on the S16 and on the Pico, for the latency method of
    // roadmap §2. It toggles only with the `measure` feature.
    let measure_pin = Output::new(p.PIN_22, Level::Low);

    // Core 0: USB.
    static CONFIG_DESC: StaticCell<[u8; 256]> = StaticCell::new();
    static BOS_DESC: StaticCell<[u8; 64]> = StaticCell::new();
    static MSOS_DESC: StaticCell<[u8; 0]> = StaticCell::new();
    // EP0 replies are built in this buffer, string descriptors too. A
    // string descriptor can be 255 bytes (the XInput security string is
    // 178), and embassy-usb panics on a smaller buffer.
    static CONTROL_BUF: StaticCell<[u8; 256]> = StaticCell::new();
    static REQUESTS: StaticCell<xinput::Requests> = StaticCell::new();

    let driver = usb::Driver::new(p.USB, Irqs);
    let mut builder = Builder::new(
        driver,
        xinput::config(xinput::DESCRIPTORS),
        CONFIG_DESC.init([0; 256]),
        BOS_DESC.init([0; 64]),
        MSOS_DESC.init([]),
        CONTROL_BUF.init([0; 256]),
    );
    builder.handler(REQUESTS.init(xinput::Requests));
    // Before the stats handler: both answer bRequest 0x4D.
    static CRASH_REQUEST: StaticCell<crash::CrashRequest> = StaticCell::new();
    builder.handler(CRASH_REQUEST.init(crash::CrashRequest));
    #[cfg(feature = "measure")]
    {
        static STATS_REQUEST: StaticCell<measure::StatsRequest> = StaticCell::new();
        builder.handler(STATS_REQUEST.init(measure::StatsRequest));
    }
    let (ep_in, ep_out) = xinput::build(&mut builder);
    let usb = builder.build();

    spawner.spawn(usb_task(usb).unwrap());
    spawner.spawn(feedback_task(ep_out).unwrap());
    spawner.spawn(input_task(pins, board::INPUT_PINS, ep_in, measure_pin).unwrap());
    #[cfg(feature = "inject")]
    spawner.spawn(measure::inject_task().unwrap());
}

/// The pressed keys: the keys pull the pins low.
fn read_pins(pins: &[Input<'static>], gpios: &[u8]) -> PinSample {
    let mut sample = 0u64;
    for (pin, gpio) in pins.iter().zip(gpios) {
        if pin.is_low() {
            sample |= 1 << gpio;
        }
    }
    PinSample(sample)
}

/// Restarts into the ROM's USB bootloader (BOOTSEL), both interfaces on.
fn bootsel() -> ! {
    #[allow(unused_unsafe)]
    unsafe {
        embassy_rp::rom_data::reset_to_usb_boot(0, 0);
    }
    // The ROM call does not return.
    cortex_m::asm::udf()
}

#[embassy_executor::task]
async fn usb_task(mut usb: UsbDevice<'static, xinput::UsbDriver>) -> ! {
    usb.run().await
}

/// Reads and debounces the keys each [`board::SCAN_US`], and sends a
/// report when the state changes (design §9.6). The IN endpoint stays
/// empty between changes, so the host gets a NAK; a change is armed at
/// once and goes out at the next poll. While a report waits for the host,
/// newer changes wait and the newest state goes out next. The loop never
/// blocks on the host, so the lights and the hotkeys work without polls.
#[embassy_executor::task]
async fn input_task(
    pins: [Input<'static>; 20],
    gpios: [u8; 20],
    mut ep_in: xinput::EpIn,
    mut measure_pin: Output<'static>,
) {
    let mut frame = Frame::default();
    let mut debounce = Debouncer::new(board::DEBOUNCE_US);
    let mut timing = measure::Timing::new();
    let mut ticker = embassy_time::Ticker::every(embassy_time::Duration::from_micros(board::SCAN_US));
    // The frame of the report sent last, without its counter.
    let mut sent: Option<Frame> = None;
    let mut in_flight = false;
    let mut reports: u32 = 0;
    let mut since = embassy_time::Instant::now();
    let mut bootsel_since = None;
    #[cfg(feature = "panic-test")]
    let mut panic_since = None;
    loop {
        ticker.next().await;
        let now = embassy_time::Instant::now().as_micros();
        timing.start(now);
        let sample = debounce.update(read_pins(&pins, &gpios), now);
        if sample.0 & board::BOOTSEL_HOTKEY == board::BOOTSEL_HOTKEY {
            let held = *bootsel_since.get_or_insert_with(embassy_time::Instant::now);
            if held.elapsed().as_millis() >= board::BOOTSEL_HOLD_MS {
                info!("BOOTSEL hotkey");
                bootsel();
            }
        } else {
            bootsel_since = None;
        }
        #[cfg(feature = "panic-test")]
        if sample.0 & board::PANIC_TEST_KEYS == board::PANIC_TEST_KEYS {
            let held = *panic_since.get_or_insert_with(embassy_time::Instant::now);
            if held.elapsed().as_millis() >= board::PANIC_TEST_HOLD_MS {
                panic!("panic-test");
            }
        } else {
            panic_since = None;
        }
        map(sample, &board::PIN_MAP, &mut frame);
        frame.buttons |= timing.sampled(sample);
        snapshot::publish(|s| s.pins = sample);

        if !xinput::in_enabled() {
            // Not configured, or a bus reset: send the state again later.
            sent = None;
            in_flight = false;
            timing.pass_end();
            continue;
        }
        if in_flight && xinput::in_free() {
            in_flight = false;
            timing.taken(now);
            reports += 1;
        }
        let state = Frame { counter: 0, ..frame };
        if !in_flight && sent != Some(state) {
            frame.counter = frame.counter.wrapping_add(1);
            let report = pad_identity::xinput::encode(&frame);
            // The buffer is free, so the write arms the report and returns.
            if ep_in.write(&report).await.is_ok() {
                timing.armed(embassy_time::Instant::now().as_micros());
                if cfg!(feature = "measure") {
                    measure_pin.toggle();
                }
                sent = Some(state);
                in_flight = true;
            }
        }
        timing.pass_end();

        if since.elapsed().as_secs() >= 5 {
            info!("{} reports/s", reports / 5);
            reports = 0;
            since = embassy_time::Instant::now();
        }
    }
}

/// Rumble and the player LED from the host.
#[embassy_executor::task]
async fn feedback_task(mut ep_out: xinput::EpOut) {
    let mut buf = [0u8; 32];
    loop {
        ep_out.wait_enabled().await;
        let Ok(n) = ep_out.read(&mut buf).await else { continue };
        if let Some(fb) = pad_identity::xinput::feedback(&buf[..n]) {
            if let Some(r) = fb.rumble {
                snapshot::publish(|s| s.rumble = r);
            }
            if let Some(led) = fb.led {
                info!("player LED pattern {}", led);
            }
        }
    }
}

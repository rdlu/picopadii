//! picopadii firmware: the input loop, USB and the flash on core 0; the
//! WS2812 chain, the OLED and the config service on core 1 (and, in
//! the `host-port` build, the USB host port).
//!
//! At boot the config comes from the settings storage (`config::boot`;
//! the factory default for a missing or broken section). The input mode
//! (XInput, HID, keyboard, Switch, learn, Switch Pro, XInput++, Switch 2
//! Pro) is chosen at plug-in: a held
//! boot key, else the starting profile's mode, else the global default
//! (`config::plug_in_mode`), and the USB device is built for that mode
//! only. A profile switch at run time changes the pin map and the
//! settings between two passes, never the USB device.
//!
//! A change of input mode from the system layer restarts the pad
//! (`restart.rs`): the boot after it takes the mode, the active profile
//! and the unsaved changes from the hand-off in RAM, and skips the keys
//! held at plug-in (they are the layer's keys).

#![no_std]
#![warn(clippy::unwrap_used)]
#![no_main]

// The 144 MHz test build has the RP2040's PLL settings and boot2 only.
#[cfg(all(feature = "clk-144", feature = "rp235x"))]
compile_error!("clk-144 is for the RP2040 only (design §10.3.1)");

mod about;
mod adc;
mod board;
#[cfg(all(feature = "clk-144", feature = "rp2040"))]
mod boot2;
mod build_info;
mod capture;
#[cfg(feature = "host-port")]
mod carry;
mod channel;
mod config;
mod config_service;
mod core1_lock;
mod crash;
mod front;
mod game_view;
mod handoff;
#[cfg(feature = "host-port")]
mod host_enum;
#[cfg(feature = "host-port")]
mod host_port;
#[cfg(feature = "host-port")]
mod host_record;
#[cfg(feature = "host-port")]
mod host_switch;
#[cfg(feature = "host-port")]
mod host_trace;
mod host_view;
mod image_sector;
mod images;
mod layer;
mod lights;
mod lights_input;
mod link;
mod measure;
mod memory;
mod menu;
mod merge;
mod mode;
mod oled_flush;
mod pace;
mod profile;
mod proxy;
mod ram_text;
mod relay;
mod relay_delay;
mod report_in;
mod restart;
mod screen;
mod snapshot;
mod stack_mark;
mod stall;
mod sticks;
mod storage;
mod suspend;
mod switch2_pro;
mod switch_pro;
mod usb;
mod wake;
#[cfg(feature = "core1-watch")]
mod watch;
#[cfg(feature = "xsm3")]
mod xsm3;
mod zen;

use defmt::{info, warn};
use defmt_rtt as _;
use embassy_executor::{Executor, Spawner};
use embassy_rp::gpio::{Input, Level, Output, Pull};
use embassy_rp::multicore::{Stack, spawn_core1};
use embassy_rp::peripherals::{ADC, DMA_CH0, PIO1, USB};
use embassy_rp::pio::Pio;
use embassy_rp::pio_programs::ws2812::{PioWs2812, PioWs2812Program};
use embassy_rp::{bind_interrupts, dma, pio};
use embassy_usb::driver::Endpoint as _;
use embassy_usb::driver::EndpointIn as _;
use embassy_usb::driver::EndpointOut as _;
use embassy_usb::{Builder, UsbDevice};
use mode::{MAX_REPORT, Mode};
use padii_core::{Frame, PinSample, Pipeline, SystemKeys};
#[cfg(feature = "probe")]
use panic_probe as _;
use restart::bootsel;
use static_cell::StaticCell;

#[cfg(feature = "rp235x")]
#[unsafe(link_section = ".start_block")]
#[used]
pub static IMAGE_DEF: embassy_rp::block::ImageDef = embassy_rp::block::ImageDef::secure_exe();

bind_interrupts!(struct Irqs {
    USBCTRL_IRQ => embassy_rp::usb::InterruptHandler<USB>;
    PIO1_IRQ_0 => pio::InterruptHandler<PIO1>;
    DMA_IRQ_0 => dma::InterruptHandler<DMA_CH0>;
});

/// Core 1's stack. Spawning the config service builds its task (about
/// 21 KB with the channel's state) in a 16 KB frame on this stack before
/// the move into its pool, and the screen and channel polls take up to
/// about 5 KB each; 8 KB overflowed into `.data` (round 8: the pad went
/// to BOOTSEL right after boot, no crash record).
static CORE1_STACK: StaticCell<Stack<32768>> = StaticCell::new();
static EXECUTOR1: StaticCell<Executor> = StaticCell::new();
static EXECUTOR0: StaticCell<Executor> = StaticCell::new();

/// The entry, as `embassy_executor::main` makes it, with two steps first:
/// the copy of the code in RAM (`ram_text.rs`), then the paint of core
/// 0's free stack for the Stats page (`memory.rs`). Core 0's executor
/// runs from RAM, so the copy goes before it.
#[cortex_m_rt::entry]
fn main() -> ! {
    ram_text::load();
    memory::paint_core0();
    EXECUTOR0.init(Executor::new()).run(|spawner| spawner.spawn(start(spawner).expect("each task is spawned once")))
}

/// The boot on core 0: the config, core 1, the USB device, core 0's tasks.
#[embassy_executor::task]
async fn start(spawner: Spawner) {
    // The host port's build runs the system clock at 132 MHz on the
    // RP2040 and 150 MHz on the RP2350 (`host_port.rs`, owner
    // 2026-11-08), the `clk-144` test build at 144 MHz on the RP2040;
    // the default build at the HAL's default.
    #[cfg(feature = "host-port")]
    let p = embassy_rp::init(host_port::hal_config());
    #[cfg(not(feature = "host-port"))]
    let p = embassy_rp::init(Default::default());
    info!("picopadii M2");

    // The settings storage and the config, before core 1 starts: the
    // first boot over another firmware formats the region (16 erases),
    // with nothing else running yet. Empty or broken sections are the
    // factory default (the M1 compiled profile).
    let mut store = storage::open(p.FLASH).await;
    // The image region's valid bits (configuration §7.2.1): XIP reads only.
    images::scan();
    // A restart from the system layer or the channel: its mode, profile,
    // unsaved changes and game slot.
    let handoff = restart::pending();
    let boot = config::boot(&mut store, &board::MODEL, handoff.map(|h| h.handoff.slot)).await;
    for issue in &boot.issues {
        config_service::log_issue(issue);
    }
    let mut cfg = boot.config;
    if let Some(h) = &handoff {
        handoff::restore(&mut cfg, h, &board::MODEL);
    }
    // The pad's effective name of this boot (2026-11-02): the splash and
    // the USB product string. Core 1's Hello follows a rename at once;
    // these two at the next plug-in.
    static PAD_NAME: StaticCell<heapless::String<{ padii_config::EFFECTIVE_NAME_LEN }>> = StaticCell::new();
    let pad_name: &'static str =
        PAD_NAME.init(padii_config::effective_name(&cfg.global.name, &board::MODEL, &storage::unique_id())).as_str();
    // The game slot runs again (decision 2026-10-29); the config service
    // checks its LED presets once the slot index is built.
    let game = handoff.as_ref().and_then(|h| handoff::game(h, &board::MODEL));
    if handoff.as_ref().is_some_and(|h| h.game.is_some()) && game.is_none() {
        warn!("config: the restart's game slot does not resolve: dropped");
    }
    let handoff = handoff.map(|h| h.handoff);
    restart::clear();

    // The last crash, for the crash page (design §6.8.7): read here,
    // before the USB starts and a host can read and clear it.
    static CRASH_SHOWN: StaticCell<padii_core::crash::Record> = StaticCell::new();
    let crash_shown = crash::peek().map(|r| &*CRASH_SHOWN.init(r));

    // Core 0: the inputs, from the board data. The keys pull the pins
    // low. The loop reads them all at once from the GPIO bank
    // (`read_pins`); the `Input`s keep the pins configured.
    let pins = board::INPUT_GPIOS.map(|gpio| {
        // SAFETY: each input GPIO is taken once, here, and no other code
        // uses it: `board` checks at build time that no input is one of
        // the typed pins that `main` and the core 1 tasks take.
        unsafe { input_pin(gpio) }
    });
    // The keys held at plug-in: the way back to BOOTSEL, and the input
    // mode. Not after a crash: the keys may still be held from before the
    // reset (a crash loop goes to BOOTSEL by itself, `crash::BOOTSEL_AFTER`),
    // so the pad comes back in the default mode.
    embassy_time::Timer::after_millis(1).await;
    let held = read_pins();
    // After a restart the keys are the system layer's: no boot key.
    let after_reset = crash::pending() || handoff.is_some();
    if !after_reset && held.0 & board::BOOTSEL_AT_BOOT == board::BOOTSEL_AT_BOOT {
        info!("BOOTSEL keys held at boot");
        bootsel();
    }
    let boot_key = if after_reset { None } else { config::boot_key(&cfg.global, &board::MODEL, held) };
    // The relay (2026-11-08, `relay.rs`): with `added` at relay and no
    // boot key, a Switch Pro for this boot.
    relay::set_added(cfg.global.added);
    // The host port runs from the boot unless `added` is off (gate 4,
    // 2026-11-12, `host_port/power.rs`).
    #[cfg(feature = "host-port")]
    host_port::power::boot(cfg.global.added);
    let (mode, relay_back) = match handoff {
        Some(h) => (h.mode, h.back),
        None => relay::plug_in(
            cfg.global.added,
            boot_key,
            cfg.profile.mode.map(config::mode_of),
            config::mode_of(cfg.global.default_mode),
        ),
    };
    mode::set_active(mode);
    // The capture proxy (2026-11-11, `capture/mod.rs`): L3 at plug-in
    // (with a boot key or alone), or the arm marker on the flash. The
    // erase (the marker too) runs before core 1 and the USB start.
    let marker = capture::marker_at_boot();
    let arming = profile::capture_armed(held, mode, after_reset, marker);
    let capturing = arming != profile::CaptureArm::Off;
    if capturing {
        // A capture boot does not merge (owner, 2026-11-12).
        merge::set_capture_boot();
        info!("capture: armed by {}", if arming == profile::CaptureArm::Key { "the key" } else { "the marker" });
        capture::erase_at_boot(store.flash()).await;
        // Stage 2 (2026-11-11, `proxy/`): with relay saved, the Switch
        // Pro passes the reports between the Switch and the host port.
        let proxy = proxy::queue::runs(capturing, cfg!(feature = "host-port"), mode, relay::added());
        if proxy {
            proxy::start();
        }
        capture::arm(mode, proxy);
    }
    switch_pro::init(storage::unique_id());
    let [r0, r1, r2, r3] = embassy_rp::clocks::RoscRng.next_u32().to_le_bytes();
    let [r4, r5, _, _] = embassy_rp::clocks::RoscRng.next_u32().to_le_bytes();
    switch2_pro::init([r0, r1, r2, r3, r4, r5]);
    info!("profile {}, input mode: {}", cfg.slot + 1, mode.name());
    // The XSM3 responder (M6): the key material from the store, in
    // XInput only; core 1 runs the signer.
    #[cfg(feature = "xsm3")]
    let signer = xsm3::boot(&mut store, mode, storage::unique_id()).await;
    // The game slot's runtime from the first pass, when it is set.
    let runtime = config::Runtime::of(&cfg.global, game.as_ref().unwrap_or(&cfg.profile), &board::MODEL, mode);

    // Core 1: the lights, the screen and the config service, after the
    // mode is set (the screen reads it). The pins are typed here;
    // `board` checks at build time that the board data agrees.
    let Pio { mut common, sm0, .. } = Pio::new(p.PIO1, Irqs);
    let program = PioWs2812Program::new(&mut common);
    let ws = PioWs2812::new(&mut common, sm0, p.PIN_28, p.DMA_CH0, Irqs, &program);
    // The config and the game slot go to core 1 in a static: core 1's
    // closure is on its stack three times while core 1 runs (round M,
    // design §10.9.1). The closure holds only small values.
    static CORE1_BOOT: StaticCell<config_service::Boot> = StaticCell::new();
    let boot = CORE1_BOOT.init(config_service::Boot { cfg, game, variant_pick: handoff.and_then(|h| h.variant_pick) });
    let core1_stack = CORE1_STACK.init(Stack::new());
    // The stall watch counts the stack that core 1 never used; the Stats
    // page shows the most it used (`memory.rs`).
    memory::paint_core1(&mut core1_stack.mem);
    spawn_core1(p.CORE1, core1_stack, move || {
        let executor = EXECUTOR1.init(Executor::new());
        executor.run(|spawner| {
            spawner.spawn(lights::run(ws, mode).expect("each task is spawned once"));
            spawner.spawn(
                screen::run(p.I2C0, p.PIN_1, p.PIN_0, pad_name, crash_shown).expect("each task is spawned once"),
            );
            spawner.spawn(config_service::run(boot, mode, relay_back).expect("each task is spawned once"));
            spawner.spawn(link::events().expect("each task is spawned once"));
            // The capture's stop and save: it ends at once with no capture.
            spawner.spawn(capture::run().expect("each task is spawned once"));
            #[cfg(feature = "core1-watch")]
            spawner.spawn(watch::beat().expect("each task is spawned once"));
            #[cfg(feature = "xsm3")]
            if let Some(signer) = signer {
                spawner.spawn(xsm3::run(signer).expect("each task is spawned once"));
            }
            // The host port (M6): one task owns it, on core 1, never on
            // the input core (`host_port.rs`).
            #[cfg(feature = "host-port")]
            spawner.spawn(host_port::run(p.PIO0, p.PIN_23, p.PIN_24).expect("each task is spawned once"));
        });
    });

    // A free pin on the S16 and on the Pico, for the latency method of
    // roadmap §2. It toggles only with the `measure` feature.
    let measure_pin = Output::new(p.PIN_22, Level::Low);

    // Core 0: USB, for the mode of this boot only.
    static CONFIG_DESC: StaticCell<[u8; mode::CONFIG_DESC_LEN]> = StaticCell::new();
    static BOS_DESC: StaticCell<[u8; 64]> = StaticCell::new();
    static MSOS_DESC: StaticCell<[u8; 0]> = StaticCell::new();
    // EP0 replies are built in this buffer, string descriptors too. Every
    // mode's longest reply fits (a host test checks it); embassy-usb
    // panics on a smaller buffer.
    static CONTROL_BUF: StaticCell<[u8; mode::CONTROL_BUF_LEN]> = StaticCell::new();
    static REQUESTS: StaticCell<usb::Requests> = StaticCell::new();

    let descriptors = mode.descriptors();
    // The capture's wrapper: one atomic load per call with no capture.
    let driver = capture::driver::Driver(embassy_rp::usb::Driver::new(p.USB, Irqs));
    let mut builder = Builder::new(
        driver,
        usb::config(mode, pad_name),
        CONFIG_DESC.init([0; mode::CONFIG_DESC_LEN]),
        BOS_DESC.init([0; 64]),
        MSOS_DESC.init([]),
        CONTROL_BUF.init([0; mode::CONTROL_BUF_LEN]),
    );
    builder.handler(REQUESTS.init(usb::Requests::new(mode, storage::unique_id())));
    // Before the stats handler: both answer bRequest 0x4D. Both are vendor
    // requests to the device, which no identity uses, so they answer in
    // every mode.
    static CRASH_REQUEST: StaticCell<crash::CrashRequest> = StaticCell::new();
    builder.handler(CRASH_REQUEST.init(crash::CrashRequest));
    #[cfg(feature = "measure")]
    {
        static STATS_REQUEST: StaticCell<measure::StatsRequest> = StaticCell::new();
        builder.handler(STATS_REQUEST.init(measure::StatsRequest));
    }
    measure::set_interfaces(descriptors.interfaces.len() as u8);
    let usb::Endpoints { ep_in, ep_out, vendor, commands } = usb::build(&mut builder, descriptors);
    let usb = builder.build();

    spawner.spawn(usb_task(usb).expect("each task is spawned once"));
    // The control channel's vendor interface (M2 part C).
    if let Some((v_in, v_out)) = vendor {
        spawner.spawn(link::vendor_in(v_in).expect("each task is spawned once"));
        spawner.spawn(link::vendor_out(v_out).expect("each task is spawned once"));
    }
    // The Switch 2 Pro's command interface (bulk).
    if let Some((c_in, c_out)) = commands {
        spawner.spawn(switch2_pro::commands(c_in, c_out).expect("each task is spawned once"));
    }
    if let Some(ep_out) = ep_out {
        spawner.spawn(feedback_task(ep_out, mode).expect("each task is spawned once"));
    }
    // The keys held through a restart wait for release, as at a close of
    // the layer; so do the capture's keys (L3 and a boot key), so that the host's
    // first requests see no press.
    let held_back = if handoff.is_some() || capturing { held } else { PinSample(0) };
    spawner.spawn(
        input_task(pins, mode, runtime, held_back, ep_in, measure_pin, p.ADC).expect("each task is spawned once"),
    );
    // Core 0: the flash reads and saves run when the input task waits for
    // its next tick, at the end of a pass (design §9.4).
    spawner.spawn(storage::run(store).expect("each task is spawned once"));
    #[cfg(feature = "inject")]
    spawner.spawn(measure::inject_task().expect("each task is spawned once"));
    // The core 1 stall watch (design §6.5.1): its own task, not the input
    // pass.
    #[cfg(feature = "core1-watch")]
    spawner.spawn(watch::check().expect("each task is spawned once"));
}

/// Every input GPIO is one of GPIO 0 to 29, which [`input_pin`] names.
const _: () = {
    let mut i = 0;
    while i < board::INPUT_GPIOS.len() {
        assert!(board::INPUT_GPIOS[i] < 30, "an input GPIO above 29");
        i += 1;
    }
};

/// The input on GPIO `gpio`, with the pull-up. embassy-rp has no pin type
/// for any GPIO since its git main of 2026-12 (no `AnyPin`): each number
/// names its typed pin. The pad as before: SIO, the input buffer on, the
/// pull-up, no output.
///
/// # Safety
///
/// No other code takes GPIO `gpio`.
unsafe fn input_pin(gpio: u8) -> Input<'static> {
    use embassy_rp::peripherals as p;
    macro_rules! pins {
        ($($n:literal => $pin:ident),* $(,)?) => {
            match gpio {
                // SAFETY: the caller's.
                $($n => Input::new(unsafe { p::$pin::steal() }, Pull::Up),)*
                _ => unreachable!("the input GPIOs are below 30 (the const check above)"),
            }
        };
    }
    pins!(
        0 => PIN_0, 1 => PIN_1, 2 => PIN_2, 3 => PIN_3, 4 => PIN_4, 5 => PIN_5, 6 => PIN_6, 7 => PIN_7,
        8 => PIN_8, 9 => PIN_9, 10 => PIN_10, 11 => PIN_11, 12 => PIN_12, 13 => PIN_13, 14 => PIN_14,
        15 => PIN_15, 16 => PIN_16, 17 => PIN_17, 18 => PIN_18, 19 => PIN_19, 20 => PIN_20, 21 => PIN_21,
        22 => PIN_22, 23 => PIN_23, 24 => PIN_24, 25 => PIN_25, 26 => PIN_26, 27 => PIN_27, 28 => PIN_28,
        29 => PIN_29,
    )
}

/// The pressed keys, from GPIO bank 0 in one read: the keys pull the pins
/// low. Only the board's inputs count (all below GPIO 32, `board` checks).
fn read_pins() -> PinSample {
    let bank = embassy_rp::pac::SIO.gpio_in(0).read();
    PinSample(!u64::from(bank) & board::INPUT_MASK)
}

/// Runs the USB device, as embassy-usb's `run`, and sends the resume
/// signal while the bus is suspended when the input task asks
/// (`wake.rs`, design §5). A resume from the host ends the wait too.
/// In a capture proxy boot, a detach on the host port takes the device
/// side off the bus until the host port has a device again (2026-11-12,
/// `proxy::leave_bus`).
#[embassy_executor::task]
async fn usb_task(mut usb: UsbDevice<'static, usb::UsbDriver>) -> ! {
    use embassy_futures::select::{Either, select};
    // The capture proxy: the device side waits for the host port's device.
    proxy::wait_ready().await;
    let mut on_bus = proxy::detaches();
    loop {
        if let Either::Second(()) = select(usb.run_until_suspend(), proxy::wait_gone(on_bus)).await {
            // embassy-usb: after a dropped run, `disable` before any other
            // call.
            usb.disable().await;
            on_bus = proxy::leave_bus().await;
            continue;
        }
        let suspended_at = embassy_time::Instant::now();
        // A press from before this suspend asks for nothing.
        usb::WAKE.reset();
        loop {
            if let Either::First(()) = select(usb.wait_resume(), usb::WAKE.wait()).await {
                wake::count_resume();
                break;
            }
            // USB 2.0 §7.1.7.7 (`wake::IDLE_MS`).
            let ready = suspended_at + embassy_time::Duration::from_millis(wake::IDLE_MS);
            if let Either::First(()) = select(usb.wait_resume(), embassy_time::Timer::at(ready)).await {
                wake::count_resume();
                break;
            }
            let sent = usb.remote_wakeup().await.is_ok();
            wake::count_signal(sent);
            if sent {
                info!("usb: remote wakeup sent");
                break;
            }
            warn!("usb: remote wakeup refused");
        }
    }
}

/// Reads the keys each [`profile::SCAN_US`], runs the pipeline (debounce,
/// map, the direction stages), and sends a report when the state changes
/// (design §9.6). The IN endpoint stays empty between changes, so the
/// host gets a NAK; a change is armed at once and goes out at the next
/// poll. While a report waits for the host, newer changes wait and the
/// newest state goes out next. The loop never blocks on the host, so the
/// lights and the hotkeys work without polls.
///
/// "Changed" is the frame or the debounced pins, not the report bytes: an
/// edge that the report does not show (a second key on the same button,
/// a direction that SOCD cancels, the injected virtual button) still
/// sends a report, so each timed edge has its own report.
///
/// The Switch Pro and the Switch 2 Pro are the exception
/// ([`Mode::is_stateful`]): their reports come from the identity's state
/// machine (`switch_pro.rs`, `switch2_pro.rs`). A waiting handshake reply
/// goes first (the Switch Pro); while the host streams, a report also
/// goes at each poll, as a real controller does, armed late so that it is
/// fresh ([`switch_pro::REFRESH_US`], [`switch2_pro::REFRESH_US`]).
///
/// The active profile's pin map and settings change between two passes
/// (`config_service::take_runtime`); the pipeline keeps its debounce and
/// direction state across the switch.
///
/// The Fn key and the system layer ([`SystemKeys`], configuration §7.4):
/// the Fn key never reaches the host; keys pressed while it is held take
/// the shift layer (most of them toggle their turbo there: core 1 does
/// it); while the layer is open the report is neutral and the presses go
/// to core 1 (`config_service::layer_pass`). A Fn tap alone cycles the
/// zen mode ([`zen`]). Turbo runs in the pipeline, after SOCD.
///
/// The macros (M7, design §6.4) play in the pipeline, after the map
/// (`padii_core::macros`): the macro keys come with the runtime, the
/// macros on their own route (`config_service::take_macros`). The relay
/// turns them off: the host gets the added controller's reports, never
/// the pad's frame, so a macro there would show only on the pad's
/// screen. The history gets the frame after the macro, so it shows the
/// macro's inputs; turbo never drops them, so they get no turbo count.
///
/// The merge (2026-11-13, `merge.rs`): while it runs, each pass reads
/// the added controller's newest record (a seqlock: no wait) and gives it
/// to the pipeline. Its buttons and D-pad join in `map_keys`; its sticks
/// go in after the analog sticks. In the Switch Pro mode its IMU goes into
/// the full reports. No macro plays while the merge runs.
#[embassy_executor::task]
async fn input_task(
    // Held to keep the pins configured; `read_pins` reads the bank.
    _pins: [Input<'static>; board::INPUT_GPIOS.len()],
    mode: Mode,
    runtime: config::Runtime,
    held_back: PinSample,
    mut ep_in: usb::EpIn,
    mut measure_pin: Output<'static>,
    // The analog sticks' ADC: used only on a board with sticks.
    adc_block: embassy_rp::Peri<'static, ADC>,
) {
    let mut frame = Frame::default();
    // The analog sticks (`adc.rs`): none on the COSMOX, so this is empty.
    let mut adc_block = Some(adc_block);
    let mut stick_passes: [adc::StickPass; adc::PASSES] =
        core::array::from_fn(|_| adc::StickPass::new(adc_block.take().expect("one stick pass: PASSES is at most 1")));
    let mut pipeline = Pipeline::new(runtime.settings, profile::DEBOUNCE_US);
    // Learn mode: no map, the report is the debounced pins.
    let mut pin_map = runtime.pin_map;
    let mut shift_map = runtime.shift_map;
    // The control channel (M2 part C): the shift keys with a system
    // action, and what the last pass was, for the input events.
    let mut shift_system = runtime.shift_system | runtime.shift_turbo;
    let mut zen_tap = runtime.zen_tap;
    pipeline.turbo.set(runtime.turbo_pins, runtime.turbo_rate);
    pipeline.macros.set_keys(runtime.macro_keys);
    pipeline.macros.set_enabled(macros_play(mode));
    pipeline.merge.setup = runtime.merge;
    let mut merge_gyro = runtime.merge_gyro;
    merge::set_rumble_back(runtime.merge_rumble);
    let mut merge_reader = merge::Reader::new();
    snapshot::publish(|s| s.turbo = runtime.turbo_pins);
    let mut layer_open = false;
    let mut last = (PinSample(0), PinSample(0), PinSample(0));
    let mut keys = SystemKeys::new(runtime.fn_setup);
    keys.hold_back(held_back);
    let mut flash_steps = storage::steps();
    let mut wake = wake::Wake::new(mode.descriptors().device.remote_wakeup);
    let mut sticky_home = wake::StickyHome::new();
    let mut report = [0u8; MAX_REPORT];
    let len = mode.encode(&frame, PinSample(0), &mut report);
    usb::set_last_report(&report, len);
    let mut timing = measure::Timing::new();
    // A new timer at each pass, not a `Ticker`: a late ticker never
    // waits, and the USB task then stops (`pace.rs`, 2026-11-09).
    let mut pace = pace::Pace::new(embassy_time::Instant::now().as_micros(), profile::SCAN_US);
    // What the report sent last was made from: the frame without its
    // counter, and the debounced pins.
    let mut sent: Option<(Frame, PinSample)> = None;
    let mut in_flight = false;
    // When the host took the last report (µs): the Switch Pro's refresh.
    let mut taken_at = 0u64;
    let mut reports: u32 = 0;
    let mut since = embassy_time::Instant::now();
    let mut bootsel_since = None;
    #[cfg(feature = "panic-test")]
    let mut panic_since = None;
    // `storage-test`: since when the save combo is held.
    #[cfg(feature = "storage-test")]
    let mut save_since: Option<embassy_time::Instant> = None;
    loop {
        // Always one wait, also when the pass was late: the other core 0
        // tasks (USB, the OUT endpoint, the storage) run here.
        let start = pace.next(embassy_time::Instant::now().as_micros());
        embassy_time::Timer::at(embassy_time::Instant::from_micros(start)).await;
        // A flash step stopped both cores (an erase: about 45 ms): the
        // next pass starts one period from now.
        let steps = storage::steps();
        if steps != flash_steps {
            flash_steps = steps;
            pace.restart(embassy_time::Instant::now().as_micros());
        }
        // A profile switch, between two passes.
        if let Some(rt) = config_service::take_runtime() {
            rt.apply(&mut pipeline, &mut pin_map, &mut shift_map, &mut keys);
            shift_system = rt.shift_system | rt.shift_turbo;
            zen_tap = rt.zen_tap;
            snapshot::publish(|s| s.turbo = rt.turbo_pins);
            merge_gyro = rt.merge_gyro;
            merge::set_rumble_back(rt.merge_rumble);
        }
        // The running profile's macros, between two passes.
        config_service::take_macros(&mut pipeline.macros);
        // The relay and the merge turn them off (`added` changes with no
        // restart from off to merge and back). The default build has
        // neither: none of this is in its pass.
        let host_port = cfg!(feature = "host-port");
        if host_port {
            let macros_on = macros_play(mode);
            if pipeline.macros.enabled() != macros_on {
                pipeline.macros.set_enabled(macros_on);
            }
        }
        let now = embassy_time::Instant::now().as_micros();
        // The merge: the controller's newest record, if it is fresh. The
        // timer's low word: no division in the pass.
        let merged = if host_port && mode != Mode::Learn && merge::runs() {
            merge_reader.poll(&merge::RECORD, now as u32).copied()
        } else {
            None
        };
        if host_port {
            pipeline.merge.set(merged.map(|r| r.added));
        }
        timing.start(now);
        for s in &mut stick_passes {
            s.read();
        }
        let sample = pipeline.debounce(PinSample(read_pins().0 | measure::injected_pins(now)), now);
        let close = keys.is_open() && config_service::layer_close();
        let pass = keys.update(sample, now, close);
        pipeline.map_keys(&pass, now, &pin_map, &shift_map, &mut frame);
        for s in &mut stick_passes {
            s.apply(&mut frame, pipeline.settings.dpad_mode, pass.neutral);
        }
        // The added controller's sticks win out of their dead zone.
        if host_port {
            pipeline.merge.sticks(&mut frame, pass.neutral);
        }
        config_service::layer_pass(&pass);
        if pass.tapped && zen_tap {
            zen::tap();
        }
        // The menu's Zen page, the ZEN key (core 1, round 15).
        zen::take_request();
        if keys.is_open() != layer_open {
            layer_open = keys.is_open();
            zen::set_layer_open(layer_open);
        }
        // The channel: a press of a shift key with a system action or a
        // turbo toggle, and an input event on a pass whose pins changed (a
        // compare otherwise).
        let (before, game_before, shifted_before) = last;
        if sample != before {
            let (down, up) = (sample.0 & !before.0, before.0 & !sample.0);
            let system = pass.shifted.0 & down & shift_system;
            if system != 0 {
                config_service::shift_pass(system);
            }
            link::edge(channel::RawEdge {
                time_us: now as u32,
                before: before.0 as u32,
                after: sample.0 as u32,
                game: ((pass.game.0 & down) | (game_before.0 & up)) as u32,
                shifted: ((pass.shifted.0 & down) | (shifted_before.0 & up)) as u32,
            });
        }
        last = (sample, pass.game, pass.shifted);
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
        if sample.0 & profile::PANIC_TEST_KEYS == profile::PANIC_TEST_KEYS {
            let held = *panic_since.get_or_insert_with(embassy_time::Instant::now);
            if held.elapsed().as_millis() >= profile::PANIC_TEST_HOLD_MS {
                panic!("panic-test");
            }
        } else {
            panic_since = None;
        }
        #[cfg(feature = "storage-test")]
        if sample.0 & profile::STORAGE_TEST_KEYS == profile::STORAGE_TEST_KEYS {
            // Held: a save after each other, for the power-cut loop (pull
            // the cable while it runs; M2 exit test 3). The slot refuses a
            // save while one is pending, so this queues the next one as
            // soon as the last is done.
            let held = save_since.get_or_insert_with(embassy_time::Instant::now);
            if held.elapsed().as_millis() >= profile::STORAGE_TEST_HOLD_MS {
                let n = storage::TEST_READBACK.load(core::sync::atomic::Ordering::Relaxed);
                let next = if n == u32::MAX { 1 } else { n + 1 };
                if storage::request_save(storage::TEST_KEY, &next.to_le_bytes()).is_ok() {
                    info!("storage-test: save {}", next);
                }
            }
        } else {
            save_since = None;
        }
        // The screen gets the buttons before the `measure` build's
        // virtual button: no history entry for it; and with what turbo's
        // off half took, so a turbo key is one held entry, and what the
        // host gets, so the snapshot counts the pulses (round 13); and
        // what only the macro gave, for the macro mark (design §6.8.1).
        let (tb, td) = pipeline.turbo_dropped();
        let td = if pipeline.settings.dpad_mode == padii_core::DpadMode::Digital { td } else { padii_core::Dpad::NONE };
        let (held, out) = ((frame.buttons | tb, frame.dpad | td), (frame.buttons, frame.dpad));
        let from_macro = pipeline.macro_only();
        snapshot::publish(|s| s.input(sample, held, out, from_macro, now));
        frame.buttons |= timing.sampled(sample);
        // Home (Guide) wakes a suspended host, and it stays in the
        // reports until the host has taken one with it (`wake.rs`).
        let home = frame.buttons.contains(padii_core::Buttons::MODE);
        sticky_home.pass(home, pass.neutral);
        let ask = wake.pass(wake::bus(), home);
        match ask {
            wake::Ask::Nothing => {}
            wake::Ask::Wake => {
                info!("usb: Home asks for a remote wakeup");
                usb::WAKE.signal(());
            }
            wake::Ask::Off => info!("usb: Home in a suspend, remote wakeup not enabled"),
        }
        wake::count_ask(ask);

        // What became of the report in flight (`report_in.rs`): a halt
        // change or a new enable drops it with no read, so a free buffer
        // alone is not a take.
        match report_in::judge(in_flight, usb::report_in()) {
            report_in::Verdict::Closed => {
                // Not configured, a bus reset, or the host halted the
                // endpoint (a write would wait for the end of the halt):
                // send the state again later.
                sent = None;
                in_flight = false;
                sticky_home.dropped();
                timing.pass_end();
                continue;
            }
            report_in::Verdict::Dropped => {
                // A CLEAR_FEATURE(ENDPOINT_HALT), a SET_INTERFACE or a
                // SET_CONFIGURATION: send the state again now.
                sent = None;
                in_flight = false;
                sticky_home.dropped();
            }
            report_in::Verdict::Taken => {
                in_flight = false;
                sticky_home.taken();
                taken_at = now;
                timing.taken(now);
                // The relay's copy reached the host (`relay_delay.rs`).
                if mode == Mode::SwitchPro {
                    switch_pro::taken();
                }
                reports += 1;
            }
            report_in::Verdict::Waiting | report_in::Verdict::Idle => {}
        }
        // Latest wins (2026-11-12, the relay; design §10.3.3): a newer copy
        // of the controller's report takes the place of the full report
        // that waits on the IN endpoint, so that the host reads the newest.
        if in_flight
            && mode == Mode::SwitchPro
            && usb::can_revoke()
            && let Some(r) = switch_pro::replacement(&mut report)
        {
            match usb::revoke_in() {
                usb::Revoke::Revoked => {
                    // The buffer is free under the abort: the write arms at once.
                    let armed = ep_in.write_transfer(&report, false).await.is_ok();
                    usb::end_revoke();
                    if armed {
                        switch_pro::replaced(r);
                        usb::set_last_report(&report, report.len());
                    } else {
                        in_flight = false;
                    }
                }
                // Taken: the next pass sees the take.
                usb::Revoke::Taken | usb::Revoke::Busy | usb::Revoke::NotSupported => {}
            }
        }
        // After the take: the pass that sees the Home report taken sends
        // the real state at once.
        if sticky_home.holds() {
            frame.buttons |= padii_core::Buttons::MODE;
        }
        let state = (Frame { counter: 0, ..frame }, sample);
        let changed = sent != Some(state);
        // The Switch Pro: a waiting reply, or a report at each poll while
        // the host streams (`switch_pro::REFRESH_US`).
        let since_taken = now.wrapping_sub(taken_at);
        let want = !in_flight
            && match mode {
                Mode::SwitchPro => switch_pro::wants_report(changed, since_taken >= switch_pro::REFRESH_US),
                Mode::Switch2Pro => switch2_pro::wants_report(changed, since_taken >= switch2_pro::REFRESH_US),
                Mode::XInput
                | Mode::Hid
                | Mode::Keyboard
                | Mode::Switch
                | Mode::Learn
                | Mode::XInputPlus
                | Mode::Ps3 => changed,
            };
        if want {
            frame.counter = frame.counter.wrapping_add(1);
            let next = match mode {
                Mode::SwitchPro => {
                    // The merge's IMU: with the profile's gyro on, not while a
                    // layer is open (a neutral report).
                    let imu = merged.filter(|_| merge_gyro && !pass.neutral).map(|r| r.imu);
                    Some(switch_pro::next_report(&frame, imu.as_ref(), &mut report))
                }
                Mode::Switch2Pro => Some(switch2_pro::next_report(&frame, &mut report)),
                Mode::XInput
                | Mode::Hid
                | Mode::Keyboard
                | Mode::Switch
                | Mode::Learn
                | Mode::XInputPlus
                | Mode::Ps3 => None,
            };
            let len = match next {
                Some(true) => report.len(),
                Some(false) => 0,
                None => mode.encode(&frame, sample, &mut report),
            };
            // The buffer is free, so the write arms the report and returns:
            // one packet, and no zero-length packet after it (`false`; with
            // `true` a full packet waits for the host, design §10.2). An
            // empty write would send a zero-length packet.
            if len > 0 && ep_in.write_transfer(&report[..len], false).await.is_ok() {
                timing.armed(embassy_time::Instant::now().as_micros());
                if cfg!(feature = "measure") {
                    measure_pin.toggle();
                }
                usb::set_last_report(&report, len);
                sent = Some(state);
                in_flight = true;
                // The Switch Pro's `81` reply has no state in it.
                let has_state = mode != Mode::SwitchPro || switch_pro::has_state(&report);
                sticky_home.armed(has_state && frame.buttons.contains(padii_core::Buttons::MODE));
            }
        }
        timing.pass_end();

        // A compare of ticks: no 64-bit division in each pass.
        if since.elapsed() >= embassy_time::Duration::from_secs(5) {
            info!("{} reports/s", reports / 5);
            reports = 0;
            since = embassy_time::Instant::now();
        }
    }
}

/// The macros play in this boot of `mode` now: not in the relay, and not
/// while the merge runs (decision of 2026-11-10).
fn macros_play(mode: Mode) -> bool {
    !switch_pro::relay_runs(mode) && !merge::runs()
}

/// The identity's OUT endpoint. XInput and XInput++: rumble and the
/// player LED. The
/// Switch Pro: the handshake, the rumble and the player lights
/// ([`switch_pro::output`]); its reply goes out before the next state
/// report. The Switch 2 Pro: the rumble ([`switch2_pro::output`]; its
/// commands come on the bulk interface). The Switch (HORI): the 8-byte output report, read and dropped
/// (nothing is known to need an answer; `padii_identity::hori`). The PS3:
/// read and dropped; its rumble comes as SET_REPORT on EP0 (`usb.rs`).
/// No source shows whether the console uses this endpoint (design §5.4). The HID
/// gamepad and the keyboard have no OUT endpoint (the keyboard LEDs come
/// on EP0).
#[embassy_executor::task]
async fn feedback_task(mut ep_out: usb::EpOut, mode: Mode) {
    let mut buf = [0u8; 64];
    // One packet for each read, as before embassy-usb-driver 0.3: a read
    // of more than one packet waits for the next packet after a full one
    // (XInput's packets are 32 bytes).
    let mps = usize::from(ep_out.info().max_packet_size).min(buf.len());
    loop {
        ep_out.wait_enabled().await;
        let Ok(n) = ep_out.read_transfer(&mut buf[..mps]).await else { continue };
        if mode == Mode::SwitchPro {
            switch_pro::output(&buf[..n]);
            continue;
        }
        if mode == Mode::Switch2Pro {
            switch2_pro::output(&buf[..n]);
            continue;
        }
        if !matches!(mode, Mode::XInput | Mode::XInputPlus) {
            continue;
        }
        if let Some(fb) = padii_identity::xinput::feedback(&buf[..n]) {
            if let Some(r) = fb.rumble {
                snapshot::publish(|s| s.rumble = r);
                // The merge: to the added controller (`merge.rs`).
                merge::host_rumble(r);
            }
            if let Some(led) = fb.led {
                info!("player LED pattern {}", led);
            }
        }
    }
}

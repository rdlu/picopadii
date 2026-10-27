//! Core 1: the WS2812 chain, driven from the newest snapshot: blue when
//! idle, white under a pressed key, red for rumble (XInput), green idle
//! while the host has Caps Lock on (keyboard mode). The global LED
//! brightness scales them (the factory 37 % is the M1 colours; 0 is
//! off). The zen mode shows a tenth of it, its off state none
//! ([`crate::zen`]).

use crate::board::{LED_COUNT, LED_PINS};
use crate::{snapshot, zen};
use embassy_rp::peripherals::PIO1;
use embassy_rp::pio_programs::ws2812::{Grb, PioWs2812};
use embassy_time::{Duration, Ticker};
use smart_leds::RGB8;

const IDLE: RGB8 = RGB8::new(0, 0, 24);
const PRESSED: RGB8 = RGB8::new(96, 96, 96);
/// The idle colour while the host has Caps Lock on (keyboard mode).
const IDLE_CAPS: RGB8 = RGB8::new(0, 24, 0);
const CAPS_LOCK: u8 = 1 << 1;

/// One frame each 25 ms, as in design §6.5.
#[embassy_executor::task]
pub async fn run(mut ws: PioWs2812<'static, PIO1, 0, LED_COUNT, Grb>) {
    let mut ticker = Ticker::every(Duration::from_millis(25));
    let mut frame = [IDLE; LED_COUNT];
    loop {
        let s = snapshot::read();
        let level = zen::shown().led_level(s.config.led_brightness.min(pad_config::MAX_LED_BRIGHTNESS));
        let level = u16::from(level);
        let scale = |c: RGB8| {
            let f = |v: u8| (u16::from(v) * level / u16::from(pad_config::DEFAULT_LED_BRIGHTNESS)).min(255) as u8;
            RGB8::new(f(c.r), f(c.g), f(c.b))
        };
        let idle = scale(if s.host_leds & CAPS_LOCK != 0 { IDLE_CAPS } else { IDLE });
        let pressed = scale(PRESSED);
        for (led, pin) in frame.iter_mut().zip(LED_PINS) {
            *led = if s.pins.is_pressed(pin as usize) { pressed } else { idle };
        }
        if s.rumble != (0, 0) {
            let r = s.rumble.0.max(s.rumble.1);
            frame.iter_mut().for_each(|led| *led = RGB8::new(r, 0, 0));
        }
        ws.write(&frame).await;
        ticker.next().await;
    }
}

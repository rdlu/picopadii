//! Core 1: the WS2812 chain, driven from the newest snapshot.

use crate::board::{LED_COUNT, LED_PINS};
use crate::snapshot;
use embassy_rp::peripherals::PIO1;
use embassy_rp::pio_programs::ws2812::{Grb, PioWs2812};
use embassy_time::{Duration, Ticker};
use smart_leds::RGB8;

const IDLE: RGB8 = RGB8::new(0, 0, 24);
const PRESSED: RGB8 = RGB8::new(96, 96, 96);

/// One frame each 25 ms, as in design §6.5.
#[embassy_executor::task]
pub async fn run(mut ws: PioWs2812<'static, PIO1, 0, LED_COUNT, Grb>) {
    let mut ticker = Ticker::every(Duration::from_millis(25));
    let mut frame = [IDLE; LED_COUNT];
    loop {
        let s = snapshot::read();
        for (led, pin) in frame.iter_mut().zip(LED_PINS) {
            *led = if s.pins.is_pressed(pin as usize) { PRESSED } else { IDLE };
        }
        if s.rumble != (0, 0) {
            let r = s.rumble.0.max(s.rumble.1);
            frame.iter_mut().for_each(|led| *led = RGB8::new(r, 0, 0));
        }
        ws.write(&frame).await;
        ticker.next().await;
    }
}

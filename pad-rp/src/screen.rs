//! Core 1: the OLED smoke test (roadmap M0), drawn from the snapshot.
//!
//! It finds the display, tells an SSD1306 from an SH1106, and draws the
//! controller, the USB state and one circle per key, with a spinner so a
//! frozen screen shows. With no display it logs that and ends; the rest
//! of the firmware does not wait for it.
//!
//! The driver is ours and covers both controllers: they take the same
//! page writes, and differ in the init bytes and the column offset (the
//! SH1106 has 132 columns and the panel sits at column 2).
//!
//! The I2C is async: the driver refills the 16-byte FIFO from its
//! interrupt, so the lights run between the refills. Only the changed
//! pages go out, each in one transfer (about 3 ms at 400 kHz).

use crate::{board, mode, snapshot, usb};
use core::convert::Infallible;
use core::sync::atomic::{AtomicU32, Ordering};
use defmt::{info, warn};
use embassy_rp::i2c::{self, I2c};
use embassy_rp::peripherals::{I2C0, PIN_0, PIN_1};
use embassy_rp::{Peri, bind_interrupts};
use embassy_time::{Duration, Ticker, Timer, with_timeout};
use embedded_graphics::mono_font::{MonoTextStyle, ascii::FONT_5X7};
use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{Circle, Line, PrimitiveStyle};
use embedded_graphics::text::{Baseline, Text};

bind_interrupts!(struct Irqs {
    I2C0_IRQ => i2c::InterruptHandler<I2C0>;
});

/// The display found at boot, for the stats (not surfaced yet). Byte 0:
/// 0 not probed yet, 1 no display, 2 SSD1306, 3 SH1106. Byte 1: the I2C
/// address. Byte 2: the status byte read at detection. Byte 3: bit 0 set
/// when the status byte was read, bit 1 set when the screen stopped after
/// [`MAX_ERRORS`] failed frames in a row.
pub static DETECTED: AtomicU32 = AtomicU32::new(0);

/// One frame each 50 ms (design §6.5: 33–50 ms).
const FRAME_MS: u64 = 50;
/// Any one transfer; a page takes about 3 ms.
const TIMEOUT: Duration = Duration::from_millis(20);
const MAX_ERRORS: u32 = 20;

const WIDTH: usize = 128;
const PAGES: usize = 8;
/// [`board::SCREEN_KEYS`] moves down by this much, under the text lines.
const KEYS_DY: i32 = 8;

/// The I2C control bytes: one command, a run of commands, a run of data.
const ONE_CMD: u8 = 0x80;
const CMDS: u8 = 0x00;
const DATA: u8 = 0x40;
const ONE_DATA: u8 = 0xC0;

type Bus = I2c<'static, I2C0, i2c::Async>;

#[derive(Clone, Copy, PartialEq, defmt::Format)]
enum Controller {
    Ssd1306,
    Sh1106,
}

impl Controller {
    fn name(self) -> &'static str {
        match self {
            Controller::Ssd1306 => "SSD1306",
            Controller::Sh1106 => "SH1106",
        }
    }

    /// The first RAM column of the panel.
    fn column(self) -> u8 {
        match self {
            Controller::Ssd1306 => 0,
            Controller::Sh1106 => 2,
        }
    }

    /// The init transfer for a 128x64 panel: page addressing, the panel
    /// turned 180° as in GP2040-CE's default (segment remap, COM scan
    /// down), then display on. The SSD1306 needs its charge pump on; the
    /// SH1106 has a DC-DC converter instead.
    fn init(self) -> &'static [u8] {
        match self {
            Controller::Ssd1306 => &[
                CMDS, 0xAE, 0xD5, 0x80, 0xA8, 0x3F, 0xD3, 0x00, 0x40, 0x8D, 0x14, 0x20, 0x02, 0xA1, 0xC8, 0xDA, 0x12,
                0x81, 0xCF, 0xD9, 0xF1, 0xDB, 0x40, 0x2E, 0xA4, 0xA6, 0xAF,
            ],
            Controller::Sh1106 => &[
                CMDS, 0xAE, 0xD5, 0x80, 0xA8, 0x3F, 0xD3, 0x00, 0x40, 0xAD, 0x8B, 0xA1, 0xC8, 0xDA, 0x12, 0x81, 0x80,
                0xD9, 0x22, 0xDB, 0x35, 0xA4, 0xA6, 0xAF,
            ],
        }
    }
}

#[derive(Clone, Copy)]
struct Found {
    address: u8,
    controller: Controller,
    status: Option<u8>,
}

impl Found {
    fn packed(&self) -> u32 {
        let kind = match self.controller {
            Controller::Ssd1306 => 2,
            Controller::Sh1106 => 3,
        };
        let flags = u32::from(self.status.is_some());
        kind | u32::from(self.address) << 8 | u32::from(self.status.unwrap_or(0)) << 16 | flags << 24
    }
}

enum Error {
    Timeout,
    I2c(i2c::Error),
}

// By hand: `i2c::Error` is `defmt::Format` only with embassy-rp's `defmt`
// feature, which only the `probe` build turns on.
impl defmt::Format for Error {
    fn format(&self, f: defmt::Formatter) {
        match self {
            Error::Timeout => defmt::write!(f, "timeout"),
            Error::I2c(e) => defmt::write!(f, "{}", defmt::Debug2Format(e)),
        }
    }
}

/// Slices only, so the driver's transfer code is built once.
async fn write(bus: &mut Bus, address: u8, bytes: &[u8]) -> Result<(), Error> {
    match with_timeout(TIMEOUT, bus.write_async(address, bytes.iter().copied())).await {
        Ok(r) => r.map_err(Error::I2c),
        Err(_) => Err(Error::Timeout),
    }
}

async fn read(bus: &mut Bus, address: u8, buf: &mut [u8]) -> Result<(), Error> {
    match with_timeout(TIMEOUT, bus.read_async(address, buf)).await {
        Ok(r) => r.map_err(Error::I2c),
        Err(_) => Err(Error::Timeout),
    }
}

async fn write_read(bus: &mut Bus, address: u8, bytes: &[u8], buf: &mut [u8]) -> Result<(), Error> {
    match with_timeout(TIMEOUT, bus.write_read_async(address, bytes.iter().copied(), buf)).await {
        Ok(r) => r.map_err(Error::I2c),
        Err(_) => Err(Error::Timeout),
    }
}

/// The first address that acknowledges a NOP command (0xE3 on both
/// controllers), and which controller answers there.
async fn detect(bus: &mut Bus) -> Option<Found> {
    for address in board::SCREEN_ADDRESSES {
        if write(bus, address, &[ONE_CMD, 0xE3]).await.is_err() {
            continue;
        }
        // Not used to decide: kept as a hardware fact (D6 is display off
        // on the SSD1306; the low bits differ between parts and clones).
        let mut status = [0u8];
        let status = write_read(bus, address, &[CMDS], &mut status).await.ok().map(|()| status[0]);
        let controller = if echoes(bus, address).await { Controller::Sh1106 } else { Controller::Ssd1306 };
        return Some(Found { address, controller, status });
    }
    None
}

/// Whether the display RAM reads back what was written: true on an SH1106.
///
/// The SH1106 reads its RAM over I2C, and its read-modify-write mode
/// (0xE0 … 0xEE) keeps the column for the read and restores it at the
/// end. The SSD1306 has no such mode (0xE0 and 0xEE are not commands)
/// and answers a read with its status byte, which cannot match four
/// different bytes. Each byte is written and read back at the same
/// column, before the init, so the frame hides it. The first byte read
/// after the address is a dummy on the SH1106; either byte may match.
async fn echoes(bus: &mut Bus, address: u8) -> bool {
    for b in [0xA5, 0x3C, 0x0F, 0xD2] {
        let mut got = [0u8; 2];
        let ok = write(bus, address, &[ONE_CMD, 0xE0, ONE_DATA, b, ONE_CMD, 0xEE]).await.is_ok()
            && write(bus, address, &[ONE_CMD, 0xE0, ONE_DATA]).await.is_ok()
            && read(bus, address, &mut got).await.is_ok()
            && write(bus, address, &[ONE_CMD, 0xEE]).await.is_ok();
        if !ok || !got.contains(&b) {
            return false;
        }
    }
    true
}

/// The 1 KB frame, in the controllers' page layout: one byte holds eight
/// rows of one column, the lowest bit on top.
struct Canvas([[u8; WIDTH]; PAGES]);

impl OriginDimensions for Canvas {
    fn size(&self) -> Size {
        Size::new(WIDTH as u32, PAGES as u32 * 8)
    }
}

impl DrawTarget for Canvas {
    type Color = BinaryColor;
    type Error = Infallible;

    fn draw_iter<I: IntoIterator<Item = Pixel<BinaryColor>>>(&mut self, pixels: I) -> Result<(), Infallible> {
        for Pixel(p, color) in pixels {
            let (Ok(x), Ok(y)) = (usize::try_from(p.x), usize::try_from(p.y)) else { continue };
            if x >= WIDTH || y >= PAGES * 8 {
                continue;
            }
            let byte = &mut self.0[y / 8][x];
            let bit = 1 << (y % 8);
            if color.is_on() {
                *byte |= bit;
            } else {
                *byte &= !bit;
            }
        }
        Ok(())
    }

    fn clear(&mut self, color: BinaryColor) -> Result<(), Infallible> {
        let fill = if color.is_on() { 0xFF } else { 0 };
        self.0 = [[fill; WIDTH]; PAGES];
        Ok(())
    }
}

/// FNV-1a over one page: a page goes out when this changes.
fn page_hash(page: &[u8; WIDTH]) -> u32 {
    page.iter().fold(0x811C_9DC5, |h, &b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193))
}

/// Writes one page in one transfer: the page and column commands, then
/// the 128 data bytes.
async fn send_page(bus: &mut Bus, found: &Found, page: usize, data: &[u8; WIDTH]) -> Result<(), Error> {
    let col = found.controller.column();
    let mut buf = [0u8; 7 + WIDTH];
    buf[..7].copy_from_slice(&[ONE_CMD, 0xB0 | page as u8, ONE_CMD, col & 0x0F, ONE_CMD, 0x10 | col >> 4, DATA]);
    buf[7..].copy_from_slice(data);
    write(bus, found.address, &buf).await
}

/// A line of text for the 5x7 font: 25 characters fill the 128 pixels.
struct TextLine {
    buf: [u8; 25],
    len: usize,
}

impl TextLine {
    fn new() -> Self {
        Self { buf: [b' '; 25], len: 0 }
    }

    fn push(&mut self, s: &str) -> &mut Self {
        for &b in s.as_bytes() {
            if self.len < self.buf.len() {
                self.buf[self.len] = b;
                self.len += 1;
            }
        }
        self
    }

    fn hex(&mut self, v: u8) -> &mut Self {
        const DIGITS: &[u8; 16] = b"0123456789ABCDEF";
        let s = [DIGITS[usize::from(v >> 4)], DIGITS[usize::from(v & 0xF)]];
        self.push(core::str::from_utf8(&s).unwrap_or("??"))
    }

    /// `v` in four decimal digits (mod 10000).
    fn dec4(&mut self, v: u32) -> &mut Self {
        let s = [3, 2, 1, 0].map(|i| b'0' + (v / 10u32.pow(i) % 10) as u8);
        self.push(core::str::from_utf8(&s).unwrap_or("????"))
    }

    fn as_str(&self) -> &str {
        core::str::from_utf8(&self.buf[..self.len]).unwrap_or("")
    }
}

/// Line 1: the build and the display. Line 2: the input mode, the USB
/// state, the status byte and the frame number, then the spinner. Below,
/// one circle per key, filled while pressed.
fn draw(canvas: &mut Canvas, found: &Found, frame: u32) {
    let s = snapshot::read();
    let style = MonoTextStyle::new(&FONT_5X7, BinaryColor::On);
    let _ = canvas.clear(BinaryColor::Off);

    let mut line = TextLine::new();
    line.push("picopadii M0 ").push(found.controller.name()).push(" 0x").hex(found.address);
    let _ = Text::with_baseline(line.as_str(), Point::zero(), style, Baseline::Top).draw(canvas);

    let mut line = TextLine::new();
    line.push(mode::active().name()).push(" USB ").push(if usb::in_enabled() { "on " } else { "-- " });
    match found.status {
        Some(st) => line.push("s").hex(st),
        None => line.push("s--"),
    };
    line.push(" ").dec4(frame);
    let _ = Text::with_baseline(line.as_str(), Point::new(0, 8), style, Baseline::Top).draw(canvas);

    // One step of eight each frame: a full turn each 400 ms.
    const SPOKES: [(i32, i32); 8] = [(0, -4), (3, -3), (4, 0), (3, 3), (0, 4), (-3, 3), (-4, 0), (-3, -3)];
    let centre = Point::new(122, 11);
    let (dx, dy) = SPOKES[frame as usize % SPOKES.len()];
    let _ = Line::new(centre, centre + Point::new(dx, dy))
        .into_styled(PrimitiveStyle::with_stroke(BinaryColor::On, 1))
        .draw(canvas);

    for (gpio, x, y, r) in board::SCREEN_KEYS {
        let style = if s.pins.is_pressed(usize::from(gpio)) {
            PrimitiveStyle::with_fill(BinaryColor::On)
        } else {
            PrimitiveStyle::with_stroke(BinaryColor::On, 1)
        };
        let _ = Circle::with_center(Point::new(x, y + KEYS_DY), 2 * r + 1).into_styled(style).draw(canvas);
    }
}

/// Finds the display, then draws a frame each [`FRAME_MS`] and sends the
/// pages that changed. The lights share this core: a frame's drawing
/// takes well under a millisecond, and the transfers wait on interrupts.
#[embassy_executor::task]
pub async fn run(i2c: Peri<'static, I2C0>, scl: Peri<'static, PIN_1>, sda: Peri<'static, PIN_0>) {
    // Made here, on core 1: embassy-rp enables the I2C0 interrupt in the
    // NVIC of the core that makes the driver, so the FIFO refills of a
    // frame interrupt core 1 and never the scan loop of core 0.
    let mut config = i2c::Config::default();
    config.frequency = 400_000;
    let mut bus = I2c::new_async(i2c, scl, sda, Irqs, config);

    // The display's own power-up.
    Timer::after_millis(100).await;
    let Some(found) = detect(&mut bus).await else {
        DETECTED.store(1, Ordering::Relaxed);
        info!("screen: no display at {=[u8]:#04x}", board::SCREEN_ADDRESSES);
        return;
    };
    DETECTED.store(found.packed(), Ordering::Relaxed);
    info!("screen: {} at {=u8:#04x}, status byte {=?}", found.controller, found.address, found.status);

    let mut canvas = Canvas([[0; WIDTH]; PAGES]);
    // The hash of each page as the display has it; None: send it.
    let mut sent: [Option<u32>; PAGES] = [None; PAGES];
    let mut init = true;
    let mut errors = 0u32;
    let mut frame = 0u32;
    let mut ticker = Ticker::every(Duration::from_millis(FRAME_MS));
    loop {
        let result = async {
            if init {
                write(&mut bus, found.address, found.controller.init()).await?;
                init = false;
            }
            draw(&mut canvas, &found, frame);
            for (page, data) in canvas.0.iter().enumerate() {
                let hash = page_hash(data);
                if sent[page] != Some(hash) {
                    sent[page] = None;
                    send_page(&mut bus, &found, page, data).await?;
                    sent[page] = Some(hash);
                }
            }
            Ok::<(), Error>(())
        }
        .await;
        match result {
            Ok(()) => errors = 0,
            Err(e) => {
                warn!("screen: frame {}: {}", frame, e);
                errors += 1;
                if errors >= MAX_ERRORS {
                    DETECTED.store(found.packed() | 2 << 24, Ordering::Relaxed);
                    warn!("screen: stopped after {} failed frames", errors);
                    return;
                }
            }
        }
        frame = frame.wrapping_add(1);
        ticker.next().await;
    }
}

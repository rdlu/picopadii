//! Core 1: the OLED main screen (design §6.8.1, padii-screen), drawn from
//! the snapshot.
//!
//! It finds the display and tells an SSD1306 from an SH1106, shows a
//! splash with the result for a second, then draws padii-screen's
//! [`MainScreen`] each [`FRAME_MS`]: the profile, the pressed keys over
//! the model's layout, the mode and the settings, and the input history.
//! With no display it logs that and ends; the rest of the firmware does
//! not wait for it.
//!
//! After a crash the crash page ([`padii_screen::crash`], design §6.8.7)
//! shows for [`CRASH_MS`] in place of the splash, over a bus suspend's
//! dark state too: the last crash record, read at boot with no clear.
//!
//! The history runs here, at the screen's rate, from the snapshot. It
//! shows what the host gets: the buttons after the map, named for the
//! mode's platform ([`Mode::platform`]), and the directions after SOCD.
//! Learn mode has no map: there it names the keys. A held turbo key is
//! one entry with its pulses counted (`A×12`; core 0 counts them in the
//! snapshot, round 13). A press shorter than
//! a frame still counts: core 0 keeps the buttons, keys and directions
//! pressed since the last frame ([`snapshot::take`]). The history's
//! timing (the 50 ms combine window, the fades) has the resolution of a
//! frame. A macro's steps are the exception: core 0 logs the time that
//! each step starts (`Snapshot::macro_steps`), so each step is an entry
//! of its own, also when it is shorter than a frame (round K4).
//!
//! The driver is ours and covers both controllers: they take the same
//! page writes, and differ in the init bytes and the column offset (the
//! SH1106 has 132 columns and the panel sits at column 2).
//!
//! The theme, the inverted bar and the sidebar style are global settings
//! (every shipping theme is in the build); the screen builds its
//! `MainScreen` again when they change. While a layer of the Fn key is
//! open the screen shows its page instead ([`config_service::layer_view`]):
//! the which-key view under a bar with the layer's name, the menu (part
//! G), or a text page (the unsaved-changes prompt); a message (an adjust
//! key's new value, a save, a host's change over the control channel)
//! shows as a banner for [`layer::MESSAGE_MS`] ([`layer::Banner`]).
//!
//! The menu ([`crate::menu`]): the list, then each entry as a full-screen
//! page in the list's style (owner, round 8): the Theme page's three
//! rows, drawn in the chosen theme with the chosen bar and sidebar
//! (round 11); the default mode list; the LEDs page (the lights show its
//! brightness); the BOOTSEL hold; the Stats and Credits pages (owner,
//! 2026-11-03; split 2026-11-10: [`crate::about`] and the values read
//! here, each frame, so the uptime moves).
//!
//! Zen off (round 13) turns the panel off with its display-off command
//! and sends no frames; the next lit frame goes out first, then
//! display-on ([`Panel`]). A banner wakes it for as long as it shows,
//! over a blank frame, then the panel goes off again (2026-10-27: so a
//! host's change shows in zen off; the LEDs stay off). In zen the banner
//! is drawn over the zen screen. The zen state itself never changes here.
//!
//! A bus suspend (`suspend.rs`, 2026-11-04) turns the panel off in the
//! same way after the grace time; the wake sign's banner ("Wake / sent")
//! lights it for as long as it shows, over any other message.
//!
//! A game profile (labels or an icon, design §6.8.8) gets the game
//! screen in place of the main screen, its zen logo on the zen screen,
//! and its splash at a profile switch ([`game`], step 4).
//!
//! The I2C is async: the driver refills the 16-byte FIFO from its
//! interrupt, so the lights run between the refills. Only the changed
//! columns of each page go out, a page in one transfer (a whole page
//! takes about 3 ms at 400 kHz; a key press changes a few columns).

mod controller;
pub mod game;

use crate::config_service::{self, LayerView, VariantNames};
use crate::game_view::{self, Source};
use crate::layer::{self, Labels, Page, Which};
use crate::menu::{self, Entry, Look, MenuPage};
use crate::mode::Mode;
use crate::oled_flush::{self, ONE_CMD, PAGES, Pages, TRANSFER_MAX};
use crate::pace::Pace;
use crate::snapshot::ScreenStyle;
use crate::stall::{OLED, oled};
use crate::suspend::{Sign, SuspendView};
use crate::zen::{self, Calm, Panel};
use crate::{about, board, build_info, capture, host_view, images, memory, mode, snapshot, storage, usb, wake};
use core::fmt::Write as _;
use core::sync::atomic::{AtomicU32, Ordering};
use defmt::{info, warn};
use embassy_rp::i2c::{self, I2c};
use embassy_rp::peripherals::{I2C0, PIN_0, PIN_1};
use embassy_rp::{Peri, bind_interrupts};
use embassy_time::{Duration, Instant, Timer, with_timeout};
use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::prelude::*;
use padii_core::crash::Record;
use padii_core::{Buttons, Dpad};
use padii_screen::icons::{
    BOLT, BOLT_BAR, BarIcon, CHIP, CHIP_BAR, DISPLAY, DISPLAY_BAR, DPAD, DPAD_BAR, INFO, INFO_BAR, Icon, MOON,
    MOON_BAR, PAD, PAD_BAR, PAD_LINK, PROFILES, PROFILES_BAR, QUICK, QUICK_BAR, RUMBLE, RUMBLE_BAR, SAVE, SOCD,
    SOCD_BAR, SUN, SUN_BAR, USER, USER_BAR, WARN, WARN_BAR, WRENCH, WRENCH_BAR,
};
use padii_screen::{
    AboutPage, Credits, FrameBuffer, History, Item, Led, Level, MacroInputs, MainScreen, Names, Part, Row,
    SidebarStyle, Stats, StrBuf, Theme, Title, ValueRow, VariantRow, View, WhichKey, key_mask, themes,
};

bind_interrupts!(struct Irqs {
    I2C0_IRQ => i2c::InterruptHandler<I2C0>;
});

/// The display found at boot, for the stats (not surfaced yet). Byte 0:
/// 0 not probed yet, 1 no display, 2 SSD1306, 3 SH1106. Byte 1: the I2C
/// address. Byte 2: the status byte read at detection. Byte 3: bit 0 set
/// when the status byte was read, bit 1 set when the screen stopped after
/// [`MAX_ERRORS`] failed frames in a row.
pub static DETECTED: AtomicU32 = AtomicU32::new(0);

/// The OLED frames of the last whole second (the `lights-time` build,
/// 2026-11-12, host-port gate 2): 50 at [`FRAME_MS`].
#[cfg(feature = "lights-time")]
static OLED_RATE: AtomicU32 = AtomicU32::new(0);

/// One frame each 20 ms, 50 Hz (design §6.5 asks 33–50 ms; the history
/// samples at this rate, so faster is better while core 1 keeps up).
const FRAME_MS: u64 = 20;
/// The splash with the detection result, at boot.
const SPLASH_MS: u64 = 1000;
/// The crash page at boot, in place of the splash, when the last reset
/// was a crash (design §6.8.7).
pub const CRASH_MS: u64 = 8000;
/// Any one transfer; a page takes about 3 ms. 50 ms (was 20, 2026-11-09):
/// the refills of the FIFO wait for core 1's executor, which the host
/// port's transfers keep busy for up to about 1 ms at a time. A cut
/// transfer costs a full resend (`oled_flush`).
const TIMEOUT: Duration = Duration::from_millis(50);
/// The longest wait for an abort of a cut transfer (a STOP at 400 kHz
/// takes about 25 µs; a byte in flight about 23 µs more).
const ABORT_WAIT_US: u64 = 2000;
const MAX_ERRORS: u32 = 20;

// The flush's panel is padii-screen's frame buffer.
const _: () = assert!(
    oled_flush::WIDTH == padii_screen::WIDTH as usize && oled_flush::PAGES * 8 == padii_screen::HEIGHT as usize
);

/// The chip of this build, for the Stats page.
const CHIP_NAME: &str = if cfg!(feature = "rp235x") { "RP2350" } else { "RP2040" };

/// Every mode name the Stats page can show (the menu's modes and learn
/// mode): its font fits them all, so it does not change with the mode.
const ABOUT_MODES: [&str; menu::MODES.len() + 1] = {
    let mut out = [menu::mode_label(Mode::Learn); menu::MODES.len() + 1];
    let mut i = 0;
    while i < menu::MODES.len() {
        out[i] = menu::mode_label(menu::MODES[i]);
        i += 1;
    }
    out
};

/// The theme of a style: the theme, with the settings' bar and sidebar
/// over its own choices.
fn theme_of(style: ScreenStyle) -> Theme {
    let base = themes::THEMES.get(style.theme as usize).copied().or_else(themes::default_theme);
    let base = *base.expect("the build has a theme");
    Theme {
        inverted_bar: style.inverted_bar.unwrap_or(base.inverted_bar),
        sidebar: match style.icons {
            Some(true) => SidebarStyle::Icons,
            Some(false) => SidebarStyle::Text,
            None => base.sidebar,
        },
        ..base
    }
}

/// The screen style of a menu page's look (the Theme page's preview).
fn style_of(l: Look) -> ScreenStyle {
    ScreenStyle {
        theme: l.theme,
        inverted_bar: l.inverted_bar,
        icons: l.sidebar.map(|s| s == padii_config::Sidebar::Icons),
    }
}

/// The I2C control bytes: a run of commands, one data byte (one command
/// and a run of data: `oled_flush`).
const CMDS: u8 = 0x00;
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

/// The display: the bus, what was found, and what its RAM holds.
struct Display {
    bus: Bus,
    found: Found,
    /// The frame as the display has it, and which pages of it are known
    /// (none at boot, and none after a failed transfer: `oled_flush`).
    shown: FrameBuffer,
    pages: Pages,
}

impl Display {
    /// Sends what differs between `frame` and the display: per page, the
    /// columns from the first changed one to the last, in one transfer
    /// (the page and column commands, then the data).
    async fn flush(&mut self, frame: &FrameBuffer) -> Result<(), Error> {
        for page in 0..PAGES {
            // PAGES is 8: the page fits the marker's byte.
            OLED.at(oled::FLUSH, page as u8);
            let (new, old) = (&frame.pages()[page], &self.shown.pages()[page]);
            let Some((first, last)) = self.pages.span(page, new, old) else { continue };
            let mut buf = [0u8; TRANSFER_MAX];
            let n = oled_flush::transfer(self.found.controller.column(), page, first, &new[first..=last], &mut buf);
            write(&mut self.bus, self.found.address, &buf[..n]).await?;
            self.shown.0[page][first..=last].copy_from_slice(&new[first..=last]);
            self.pages.sent(page);
        }
        Ok(())
    }

    /// After a failed frame (2026-11-09, `oled_flush`): ends a transfer
    /// that a timeout cut with an abort (a STOP, and the TX FIFO flushed),
    /// clears the abort's flags, and forgets every page, so the next
    /// flush sends each page in full in a new transaction.
    async fn recover(&mut self) {
        self.pages.lost();
        let p = embassy_rp::pac::I2C0;
        if p.ic_enable().read().enable() {
            p.ic_enable().modify(|w| w.set_abort(true));
            // ABORT clears itself when the abort is done.
            let start = Instant::now();
            while p.ic_enable().read().abort() && start.elapsed().as_micros() < ABORT_WAIT_US {
                Timer::after_micros(50).await;
            }
        }
        // Reads clear the flags: the next write must not see this abort.
        let _ = p.ic_clr_tx_abrt().read();
        let _ = p.ic_clr_stop_det().read();
    }
}

/// The boot splash: the pad's effective name of this boot (2026-11-02;
/// the config is read before core 1 starts), and the display found.
/// The name's font comes from the longest name the model can show
/// (`padii_screen::splash`), so it is the same for every name.
fn draw_splash(fb: &mut FrameBuffer, found: &Found, theme: &Theme, name: &str) {
    let mut line = StrBuf::<24>::new();
    let _ = write!(line, "{} 0x{:02X}", found.controller.name(), found.address);
    let longest = padii_config::pad_name::longest_effective_name(&board::MODEL);
    let _ = padii_screen::splash::draw_splash(fb, theme, name, longest, line.as_str());
}

/// The which-key layout of the last labels, kept until they or the
/// theme change.
struct Placed {
    labels: Labels,
    style: ScreenStyle,
    page: Option<Page>,
    which_key: Option<WhichKey>,
}

/// The main screen of this boot's mode, and its history.
struct Main {
    screen: MainScreen,
    style: ScreenStyle,
    history: History,
    mode: Mode,
    placed: Option<Placed>,
    /// The game screen, the zen logo and the splash (design §6.8.8).
    game: game::Game,
    /// A message that came during the splash: it shows after it.
    banner_hold: game_view::BannerHold<controller::Shown>,
    /// The bar's two names: the profile's and the active variant's
    /// (2026-11-11).
    name_turns: game_view::NameTurns,
    /// The host port's banners (design §6.8.9).
    host_banners: host_view::Banners,
}

impl Main {
    fn new(mode: Mode, style: ScreenStyle, slot: u8) -> Self {
        Self {
            screen: MainScreen::new(&board::BOARD, &board::MODEL, theme_of(style), names(mode)),
            style,
            history: History::default(),
            mode,
            placed: None,
            game: game::Game::new(game::Game::source(slot)),
            banner_hold: game_view::BannerHold::new(u64::from(layer::MESSAGE_MS)),
            name_turns: game_view::NameTurns::new(),
            host_banners: host_view::Banners::new(u64::from(layer::MESSAGE_MS)),
        }
    }

    /// Takes the snapshot, feeds the history and draws the frame: the
    /// main screen, or the open layer's page; a message over either.
    /// Returns true for a dark frame (zen off, nothing over it): nothing
    /// is drawn, and the panel goes off ([`Panel`]).
    ///
    /// The main screen takes about 2 ms of core 1. Core 1's other tasks
    /// (the input events, the config service) run between its parts: no
    /// part is longer than about 1 ms (design §6.8.6).
    async fn draw(&mut self, fb: &mut FrameBuffer, sign: Option<Sign>) -> bool {
        OLED.at(oled::SNAPSHOT, 0);
        let s = snapshot::take();
        let lv = config_service::layer_view();
        let vnames = config_service::variant_names();
        let style = s.config.style;
        if style != self.style {
            self.style = style;
            self.screen = MainScreen::new(&board::BOARD, &board::MODEL, theme_of(self.style), names(self.mode));
            self.game.restyle();
        }
        // What was pressed during the frame, so that a short tap shows.
        let pins = s.pins.0 | u64::from(s.pins_seen);
        let dpad = seen_dpad(s.dpad, s.dpad | s.dpad_seen);
        let model = &board::MODEL;
        let now_ms = Instant::now().as_millis() as u32;
        match self.mode.platform() {
            // With turbo's pulses, for the count (round 13), and the macro's
            // step events and what only the macro gave, for the macro mark
            // (design §6.8.1, round K4).
            Some(_) => {
                let from_macro = MacroInputs { buttons: s.macro_seen.0, dpad: s.macro_seen.1 };
                let buttons = Buttons(s.buttons.0 | s.buttons_seen.0);
                let steps = s.macro_steps.steps();
                self.history.update_with_steps(now_ms, dpad, buttons, &s.presses, from_macro, steps);
            }
            None => self.history.update_keys(now_ms, dpad, key_mask(model, pins)),
        }
        // The game screen's inputs: what the history takes (design
        // §6.8.8). The splash's timing runs in every frame.
        let pressed = game_view::pressed(Buttons(s.buttons.0 | s.buttons_seen.0), dpad);
        let source = game::Game::source(s.config.slot);
        // The splash's and the scroll's time base: in u64, as the u32
        // milliseconds of the history wrap after 49 days.
        let game_ms = Instant::now().as_millis();
        let splash = self.game.splash_frame(game_ms, source, pins);
        // The pad measured 0.7 ms up to here (round 6 of M6).
        embassy_futures::yield_now().await;
        OLED.at(oled::VIEW, 0);

        // The active profile, from core 1's config service.
        let settings = s.config.settings;
        // `storage-test`: the counter read back from the flash and the
        // last save's time in the profile name; the unsaved mark while a
        // save waits or runs.
        #[cfg(feature = "storage-test")]
        let storage_line = {
            use core::sync::atomic::Ordering::Relaxed;
            let mut line = StrBuf::<24>::new();
            match crate::storage::TEST_READBACK.load(Relaxed) {
                u32::MAX => {
                    let _ = write!(line, "#? ");
                }
                n => {
                    let _ = write!(line, "#{} ", n);
                }
            }
            let _ = write!(line, "{}ms", crate::storage::LAST_SAVE_MS.load(Relaxed));
            line
        };
        #[cfg(feature = "storage-test")]
        let (profile_name, unsaved) = (storage_line.as_str(), crate::storage::busy());
        // `lights-time` (M3 part C): the lights' frame time in place of
        // the profile name, the most µs in the last second / since boot;
        // since 2026-11-12 (host-port gate 2) the frames of the last
        // second, the lights' / the OLED's.
        #[cfg(all(feature = "lights-time", not(feature = "storage-test")))]
        let lights_line = {
            let (window, boot) = crate::lights::frame_time();
            let mut line = StrBuf::<24>::new();
            let leds = crate::lights::frame_rate();
            let oled = OLED_RATE.load(Ordering::Relaxed);
            let _ = write!(line, "{}/{} {}/{}", window, boot, leds, oled);
            // The unsaved changes as a `*` at the end (2026-11-12): the
            // floppy icon took the room of the numbers, and the owner
            // read the bar with unsaved changes in a gates round.
            if s.config.unsaved {
                line.push('*');
            }
            line
        };
        #[cfg(all(feature = "lights-time", not(feature = "storage-test")))]
        let (profile_name, unsaved) = (lights_line.as_str(), s.config.unsaved);
        #[cfg(not(any(feature = "storage-test", feature = "lights-time")))]
        let (profile_name, unsaved) = (s.config.name.as_str(), s.config.unsaved);
        // The profile bar's unsaved icon: none in the lights-time build (its
        // `*` above); the menu and the relay screen keep theirs.
        let bar_unsaved = unsaved && !cfg!(all(feature = "lights-time", not(feature = "storage-test")));
        // The capture (2026-11-11): its state in place of the profile
        // name, while a capture runs in this boot (`capture::line`).
        let capture_line = crate::capture::line();
        let profile_name = capture_line.as_deref().unwrap_or(profile_name);
        let theme = self.screen.theme;
        // The wake sign goes over any other message. A banner waits while
        // the splash shows (below).
        // The host port's banner (design §6.8.9) after a layer's message.
        let host_banner = self.host_banners.frame(&s.host, game_ms);
        let banner = lv.banner.at(game_ms).map(controller::Shown::Layer).or(host_banner.map(controller::Shown::Host));
        if Panel::dark(zen::shown(), lv.page.is_some(), sign.is_some() || banner.is_some()) {
            return true;
        }
        let led = match s.config.led_brightness {
            0 => Led::Off,
            p => Led::Level(p),
        };
        // The USB state, at the right end of the profile bar: the main
        // screen has no slot for it, and the rounds check it.
        OLED.at(oled::USB, 0);
        let usb = if usb::in_enabled() { "USB" } else { "no USB" };
        // The profile's name and the active variant's take turns in the
        // bar (2026-11-11, configuration §7.1.2).
        let profile = s.config.slot + 1;
        let screen = &self.screen;
        let turn = |n: &str| screen.bar_name_ms(profile, n, bar_unsaved, usb);
        let (bar_name, name_ms) = self.name_turns.frame(game_ms, profile_name, vnames.active.as_str(), turn);
        let view = View {
            profile,
            profile_name: bar_name,
            unsaved: bar_unsaved,
            mode: self.mode.name(),
            pending: s.config.pending_mode.is_some(),
            socd: settings.socd,
            dpad_mode: settings.dpad_mode,
            led,
            pressed: key_mask(model, pins),
            turbo: key_mask(model, s.turbo),
            history: &self.history,
            host: host_view::mark(&s.host, game_ms),
            name_ms,
            bar_right: usb,
        };
        // The relay screen replaces the main and the game screens while
        // the relay runs (design §6.8.9).
        let relay = s.host.relay;
        // The game slot has no name (control channel §8.10).
        let game_name = match source {
            Source::Game => game::GAME_NAME,
            Source::Slot(_) => profile_name,
        };
        // The splash at a profile switch, then a game profile's game
        // screen (design §6.8.8), with no layer page and no zen. In three
        // parts, with the other tasks between them; each part reads the
        // image region again, as its slices must not live across an
        // await. If the data changed between them, the whole screen.
        let mut game_shown = false;
        let mut splash_shown = false;
        let game_drawn = lv.page.is_none() && zen::shown() == Calm::Normal && !relay && {
            if splash && self.game.draw(fb, source, &game::Look::Splash, &theme, self.mode) {
                splash_shown = true;
                true
            } else {
                let name_ms = self.game.name_ms(game_ms, source, game_name);
                let mode_name = self.mode.name();
                let history = &self.history;
                let look = |part| game::Look::Screen {
                    name: game_name,
                    mode: mode_name,
                    pressed: &pressed,
                    history,
                    name_ms,
                    part,
                };
                game_shown = self.game.draw(fb, source, &look(game::Part::Top), &theme, self.mode);
                for part in [game::Part::Labels, game::Part::History] {
                    if !game_shown {
                        break;
                    }
                    embassy_futures::yield_now().await;
                    if !self.game.draw(fb, source, &look(part), &theme, self.mode) {
                        game_shown = self.game.draw(fb, source, &look(game::Part::Whole), &theme, self.mode);
                        break;
                    }
                }
                game_shown
            }
        };
        match lv.page {
            // The zen mode (round 12): only the name and the mode, or
            // nothing; a layer shows as usual. A game profile's zen logo
            // over the name and the mode (design §6.8.8).
            None if zen::shown() == Calm::Zen => {
                OLED.at(oled::ZEN, 0);
                let zen_view = View { profile_name: game_name, bar_right: "", ..view };
                if !self.game.draw(fb, source, &game::Look::Zen(&zen_view), &theme, self.mode) {
                    let _ = padii_screen::draw_zen(fb, &theme, &view);
                }
            }
            // Off with a banner over it: the banner on a blank screen.
            None if zen::shown() == Calm::Off => {
                OLED.at(oled::ZEN, 1);
                let _ = fb.clear(BinaryColor::Off);
            }
            // The splash at a profile switch, or a game profile's game
            // screen: drawn above.
            None if game_drawn => {}
            None if relay => {
                OLED.at(oled::BODY, 1);
                controller::draw_relay(&self.screen, fb, &s.host, unsaved, capture_line.as_deref());
            }
            None => {
                // In two parts, with the other tasks between them.
                OLED.at(oled::BODY, 0);
                let _ = self.screen.draw_body(fb, &view);
                embassy_futures::yield_now().await;
                OLED.at(oled::HISTORY, 0);
                let _ = self.screen.draw_history(fb, view.history, theme.held, padii_screen::HEIGHT);
            }
            Some(Page::Menu) => {
                OLED.at(oled::MENU, 0);
                self.draw_menu(fb, (&lv, &vnames), &s.host, unsaved, s.config.led_brightness)
            }
            Some(Page::Prompt { slot, from_menu }) => {
                OLED.at(oled::PROMPT, 0);
                let lines = layer::prompt_lines(slot, from_menu);
                let _ = padii_screen::draw_text_page(fb, &theme, &[&lines[0], &lines[1], &lines[2]]);
            }
            Some(Page::Keys(_)) | Some(Page::Picker) => {
                OLED.at(oled::KEYS, 0);
                Self::draw_which_key(&mut self.placed, self.style, fb, (&lv, &vnames), &theme, unsaved)
            }
        }
        if !game_shown {
            // The name scrolls from its start when the game screen shows again.
            self.game.name_reset();
        }
        // No banner over the splash: one that comes during it shows after it.
        let held = self.banner_hold.frame(game_ms, splash_shown, banner);
        if let Some(m) = sign.map(|w| controller::Shown::Layer(layer::Message::Wake(w))).or(held) {
            OLED.at(oled::BANNER, 0);
            m.draw(fb, &theme, &s.host, zen::shown(), (lv.variants.active, vnames.active.as_str()));
        }
        false
    }

    /// The menu's page: the list, or an entry's page.
    fn draw_menu(
        &self,
        fb: &mut FrameBuffer,
        (lv, vnames): (&LayerView, &VariantNames),
        host: &host_view::HostView,
        unsaved: bool,
        brightness: u8,
    ) {
        let theme = &self.screen.theme;
        let theme_name = |at: u8| themes::THEMES.get(usize::from(at)).map_or("", |t| t.short);
        let keep = [Part::Text("Start keep "), Part::Dot, Part::Text(" Back")];
        // Each page's icon left of its title, as the layers (round 13).
        let title = |icon: &'static BarIcon, text: &'static str| Title::new(Some(icon), text, unsaved);
        // Only the Theme page draws in another look (N15).
        let preview = menu::preview_look(lv.menu.page).map(|l| theme_of(style_of(l)));
        // An open value list (owner, 2026-10-28) covers its page.
        if let Some(pick) = lv.menu.pick
            && let Some((of, at, _)) = lv.menu.page.pick_list(themes::THEMES.len())
        {
            // The theme list's lines are the preview (each name in its
            // theme's bar font), so the list around them stays in the
            // theme from before: the lines do not move with the cursor.
            let before = menu::preview_look(lv.menu.page).map(|l| Look { theme: pick.before, ..l });
            let shown = before.map_or(*theme, |l| theme_of(style_of(l)));
            let _ = Self::draw_value_list(fb, &shown, lv.menu.page, of, at, pick, unsaved);
            return;
        }
        // A line of the list or of the Maintenance submenu: the entry's
        // icon, its label, its value now.
        let (led, rate) = (menu::brightness_text(brightness), menu::rate_text(lv.turbo_rate));
        let item = |e: Entry| -> Item {
            let (icon, value): (&'static Icon, &str) = match e {
                Entry::Layer(Which::Quick) => (&QUICK, ""),
                Entry::Layer(Which::Variants) | Entry::Variants => (&USER, ""),
                Entry::Layer(Which::Profiles) | Entry::Profiles => (&PROFILES, layer::slot_label(lv.slot)),
                Entry::InputMode => (&PAD, self.mode.name()),
                Entry::Socd => (&SOCD, menu::socd_label(lv.settings.socd)),
                Entry::Dpad => (&DPAD, menu::dpad_label(lv.settings.dpad_mode)),
                Entry::Turbo => (&BOLT, rate.as_str()),
                Entry::Theme => (&DISPLAY, theme_name(self.style.theme)),
                Entry::DefaultMode => (&PAD, lv.default_mode.name()),
                Entry::Leds => (&SUN, led.as_str()),
                Entry::Rumble => (&RUMBLE, menu::rumble_value(lv.rumble)),
                Entry::Controller => (&PAD_LINK, host_view::mode_label(host.added)),
                Entry::Zen => (&MOON, menu::zen_label(zen::wanted())),
                Entry::Save => (&SAVE, ""),
                Entry::FactoryReset => (&WARN, ""),
                Entry::Bootsel => (&CHIP, ""),
                // The arm marker (2026-11-11): the next plug-in records.
                Entry::Capture => (&PAD, if crate::capture::armed_next() { "Armed" } else { "" }),
                Entry::Stats | Entry::Credits => (&INFO, ""),
                Entry::Maintenance => (&WRENCH, ""),
            };
            Item { icon, label: e.label(), value }
        };
        let ok = match lv.menu.page {
            MenuPage::List => {
                let items: heapless::Vec<Item, 16> = menu::entries(&board::MODEL).iter().map(|e| item(*e)).collect();
                let (cursor, top) = (usize::from(lv.menu.cursor), usize::from(lv.menu.top));
                padii_screen::draw_menu_list(fb, theme, "Menu", unsaved, &items, cursor, top)
            }
            // The submenu (owner, 2026-11-05; 2026-11-10: Stats and
            // Credits first; 2026-11-11: Capture): five lines, no scroll.
            MenuPage::Maintenance { at } => {
                let items = menu::MAINTENANCE.map(item);
                let title = title(&WRENCH_BAR, "Maintenance");
                padii_screen::draw_titled_menu_list(fb, theme, title, &items, usize::from(at), 0)
            }
            MenuPage::Profiles { at, top } => {
                // "P3 Tekken"; an empty slot "P5" tagged "empty".
                let mut texts: [StrBuf<24>; padii_config::MAX_PROFILES] = core::array::from_fn(|_| StrBuf::new());
                for (slot, t) in texts.iter_mut().enumerate() {
                    let _ = write!(t, "{} {}", layer::slot_label(slot as u8), lv.names[slot].as_str());
                }
                let rows: heapless::Vec<Row, { padii_config::MAX_PROFILES }> = texts
                    .iter()
                    .enumerate()
                    .map(|(slot, t)| {
                        let has = lv.present >> slot & 1 == 1;
                        Row {
                            text: t.as_str().trim_end(),
                            font: None,
                            tag: if has { "" } else { "empty" },
                            checked: slot == usize::from(lv.slot),
                        }
                    })
                    .collect();
                padii_screen::draw_list_page(
                    fb,
                    theme,
                    title(&PROFILES_BAR, "Profiles"),
                    &rows,
                    usize::from(at),
                    usize::from(top),
                    &[],
                )
            }
            MenuPage::InputMode { at } => {
                let rows = menu::MODES.map(|m| Row {
                    text: menu::mode_label(m),
                    font: None,
                    tag: if m == self.mode { "now" } else { "" },
                    checked: false,
                });
                let note = [Part::Text("restarts the pad")];
                // More modes than lines: the list scrolls (VISIBLE lines).
                let top = usize::from(menu::scroll(0, at, rows.len()));
                padii_screen::draw_list_page(
                    fb,
                    theme,
                    title(&PAD_BAR, "Input mode"),
                    &rows,
                    usize::from(at),
                    top,
                    &note,
                )
            }
            MenuPage::Socd { at } => {
                let rows = menu::SOCD_MODES.map(|m| Row {
                    text: menu::socd_label(m),
                    font: None,
                    tag: "",
                    checked: m == lv.settings.socd,
                });
                let top = usize::from(menu::scroll(0, at, rows.len()));
                padii_screen::draw_list_page(fb, theme, title(&SOCD_BAR, "SOCD"), &rows, usize::from(at), top, &[])
            }
            MenuPage::Dpad { at } => {
                let rows = menu::DPAD_MODES.map(|m| Row {
                    text: menu::dpad_label(m),
                    font: None,
                    tag: "",
                    checked: m == lv.settings.dpad_mode,
                });
                padii_screen::draw_list_page(fb, theme, title(&DPAD_BAR, "D-pad"), &rows, usize::from(at), 0, &[])
            }
            MenuPage::Turbo { row, rate, hold } => {
                // The font fits every value, so it stays (N15).
                let (rate, hold) = (menu::rate_text(rate), menu::hold_text(hold));
                let rows = [
                    ValueRow { label: padii_screen::menu::RATE, value: &rate, choices: &menu::RATE_TEXTS },
                    ValueRow { label: padii_screen::menu::HOLD, value: &hold, choices: &menu::HOLD_TEXTS },
                ];
                padii_screen::draw_value_page(fb, theme, title(&BOLT_BAR, "Turbo"), &rows, row.index(), &keep)
            }
            MenuPage::Theme { row, bar, sidebar, .. } => {
                // The whole page in the chosen theme, bar and sidebar.
                let shown = preview.unwrap_or(*theme);
                let bar = menu::BAR_CHOICES.iter().position(|b| *b == bar).unwrap_or(0);
                let sidebar = menu::SIDEBAR_CHOICES.iter().position(|s| *s == sidebar).unwrap_or(0);
                padii_screen::draw_theme_page(
                    fb,
                    &shown,
                    title(&DISPLAY_BAR, "Theme"),
                    row.index(),
                    bar,
                    sidebar,
                    &keep,
                )
            }
            MenuPage::Zen { row, now, tap } => {
                let rows = [
                    ValueRow {
                        label: padii_screen::menu::NOW,
                        value: menu::zen_label(now),
                        choices: &padii_screen::menu::ZEN_VALUES,
                    },
                    ValueRow {
                        label: padii_screen::menu::TAP,
                        value: menu::on_off(tap),
                        choices: &padii_screen::menu::TAP_VALUES,
                    },
                ];
                padii_screen::draw_value_page(fb, theme, title(&MOON_BAR, "Zen"), &rows, row.index(), &keep)
            }
            MenuPage::DefaultMode { at } => {
                let rows = menu::MODES.map(|m| Row {
                    text: menu::mode_label(m),
                    font: None,
                    tag: if m == self.mode { "now" } else { "" },
                    checked: m == lv.default_mode,
                });
                let note = [Part::Text("applies at next plug-in")];
                let top = usize::from(menu::scroll(0, at, rows.len()));
                padii_screen::draw_list_page(
                    fb,
                    theme,
                    title(&PAD_BAR, "Default mode"),
                    &rows,
                    usize::from(at),
                    top,
                    &note,
                )
            }
            MenuPage::Leds { row, effect_from, effect, colours_from, colours, brightness } => {
                // Every choice's name: the page's font fits them all, so it
                // does not change with Left/Right (N15).
                let effects: heapless::Vec<heapless::String<16>, { menu::EFFECT_CHOICES }> =
                    menu::effect_choices(effect_from).iter().map(|c| menu::effect_name(*c)).collect();
                let effects: heapless::Vec<&str, { menu::EFFECT_CHOICES }> =
                    effects.iter().map(heapless::string::StringInner::as_str).collect();
                let sets: heapless::Vec<heapless::String<16>, { menu::COLOUR_CHOICES }> =
                    menu::colour_choices(colours_from).iter().map(|c| menu::colours_name(*c)).collect();
                let sets: heapless::Vec<&str, { menu::COLOUR_CHOICES }> =
                    sets.iter().map(heapless::string::StringInner::as_str).collect();
                let rows = [
                    ValueRow {
                        label: padii_screen::menu::EFFECT,
                        value: effects.get(usize::from(effect)).copied().unwrap_or(""),
                        choices: &effects,
                    },
                    ValueRow {
                        label: padii_screen::menu::COLOURS,
                        value: sets.get(usize::from(colours)).copied().unwrap_or(""),
                        choices: &sets,
                    },
                ];
                let text = menu::brightness_text(brightness);
                let cells = (brightness.min(100) + 5) / 10;
                // The dim warning (owner, 2026-10-29): the menu is open,
                // so the zen state shows normal.
                let level = Level::brightness(&text, cells, layer::dim_warning(brightness, zen::shown()));
                padii_screen::draw_level_page(fb, theme, title(&SUN_BAR, "LEDs"), row.index(), &rows, &level, &keep)
            }
            MenuPage::Rumble { row, from, effect, colour, speed } => {
                // Every name of both lists: the font fits them all (N15).
                let plays = menu::rumble_at(from, effect, colour).plays();
                let effects = menu::effect_names(from);
                let names = menu::colour_names(from, plays);
                let shown = if plays.uses_colour() {
                    names.get(usize::from(colour)).copied().unwrap_or("")
                } else {
                    menu::NOT_USED
                };
                let mut colours: heapless::Vec<&str, { menu::RUMBLE_COLOURS + menu::COLOUR_TEXTS.len() }> =
                    names.iter().copied().collect();
                for t in menu::COLOUR_TEXTS {
                    if !colours.contains(&t) {
                        let _ = colours.push(t);
                    }
                }
                let rows = [
                    ValueRow {
                        label: padii_screen::menu::EFFECT,
                        value: effects.get(usize::from(effect)).copied().unwrap_or(""),
                        choices: &effects,
                    },
                    ValueRow { label: padii_screen::menu::COLOUR, value: shown, choices: &colours },
                ];
                let text = menu::speed_text(speed);
                let level = Level::speed(&text, (speed.min(100) + 5) / 10);
                // A mode with no host rumble says so: the page still edits
                // the profile.
                let no_rumble = [Part::Text("Mode has no rumble")];
                let footer: &[Part] = match self.mode {
                    Mode::XInput | Mode::XInputPlus | Mode::SwitchPro | Mode::Switch2Pro | Mode::Ps3 => &keep,
                    Mode::Hid | Mode::Keyboard | Mode::Switch | Mode::Learn => &no_rumble,
                };
                padii_screen::draw_level_page(
                    fb,
                    theme,
                    title(&RUMBLE_BAR, "Rumble"),
                    row.index(),
                    &rows,
                    &level,
                    footer,
                )
            }
            MenuPage::FactoryReset { hold } => {
                let progress = menu::hold_progress(hold, menu::FACTORY_RESET_HOLD_MS, Instant::now().as_millis());
                let footer = [Part::Text(menu::FACTORY_RESET_HOLD_TEXT), Part::Dot, Part::Text(" Back")];
                let lines = &padii_screen::menu::RESET_LINES;
                let title = title(&WARN_BAR, "Factory reset");
                padii_screen::draw_warning_hold_page(fb, theme, title, lines, progress, &footer)
            }
            MenuPage::Bootsel { hold } => {
                let progress = menu::hold_progress(hold, menu::BOOTSEL_HOLD_MS, Instant::now().as_millis());
                let back = [Part::Text("Back to leave")];
                padii_screen::draw_hold_page(fb, theme, title(&CHIP_BAR, "BOOTSEL"), "Hold Start 2 s", progress, &back)
            }
            // The capture's page (2026-11-11): the hold page's look with no
            // hold, its bar full while the marker is on the flash. The
            // texts are in padii-screen's test of every theme.
            MenuPage::Capture => {
                let (line, progress) =
                    if crate::capture::armed_next() { ("Armed", Some(100)) } else { ("Start: arm", None) };
                let footer = [Part::Text("For the next plug-in")];
                padii_screen::draw_hold_page(fb, theme, title(&PAD_BAR, "Capture"), line, progress, &footer)
            }
            MenuPage::Variants { at, top } => {
                // The names of the lines shown (the config service reads
                // them); `#7` for a name it has not read yet.
                let v = &lv.variants;
                let mut ids: [StrBuf<8>; menu::VISIBLE as usize] = core::array::from_fn(|_| StrBuf::new());
                let shown = v.list().iter().skip(usize::from(top)).take(ids.len());
                let mut rows: heapless::Vec<VariantRow, { menu::VISIBLE as usize }> = heapless::Vec::new();
                for ((t, &id), name) in ids.iter_mut().zip(shown).zip(vnames.rows.iter()) {
                    let _ = write!(t, "#{id}");
                    let name = if name.as_str().is_empty() { t.as_str() } else { name.as_str() };
                    let row = VariantRow { name, favourite: v.is_favourite(id), active: v.active == Some(id) };
                    // At most VISIBLE lines: they fit.
                    let _ = rows.push(row);
                }
                let (total, title) = (v.list().len(), title(&USER_BAR, "Variants"));
                padii_screen::draw_variant_page(fb, theme, title, &rows, total, usize::from(at), usize::from(top))
            }
            MenuPage::Controller { .. }
            | MenuPage::ControllerMode { .. }
            | MenuPage::ControllerDevice
            | MenuPage::ControllerTest => controller::draw_page(fb, theme, lv.menu.page, host, &lv.added, unsaved),
            MenuPage::Stats { top } => Self::draw_stats(fb, theme, title(&INFO_BAR, "Stats"), lv, self.mode, top),
            MenuPage::Credits { top } => {
                let page = AboutPage::Credits(&Credits { code: &about::CODE, thanks: &about::THANKS });
                Self::draw_about(fb, theme, title(&INFO_BAR, "Credits"), &page, top)
            }
        };
        // padii-screen's tests check that every page fits in every theme.
        let _ = ok;
    }

    /// The Stats page (owner, 2026-11-03 as the About page's top; split
    /// 2026-11-10), from row `top`, with the values now.
    fn draw_stats(
        fb: &mut FrameBuffer,
        theme: &Theme,
        title: Title,
        lv: &LayerView,
        running: Mode,
        top: u8,
    ) -> Result<bool, core::convert::Infallible> {
        let uptime = about::uptime_text(Instant::now().as_millis());
        let uid = about::uid_text(&storage::unique_id());
        let store = about::storage_text(storage::usage().map(|u| (u.used, u.capacity)));
        // The memory rows (2026-11-13, `memory.rs`): one step of each
        // stack's scan in each frame of the page.
        let (program, ram) = (memory::program(), memory::ram());
        let program = about::kb_text(program.0, program.1);
        let ram = about::kb_text(ram.0, ram.1);
        let variants = about::kb_or_unknown(storage::variant_usage().map(|u| (u.used, u.capacity)));
        let (image_bytes, image_area) = images::usage();
        let image_row = about::kb_text(image_bytes, image_area);
        let recording = matches!(capture::state(), capture::State::Recording | capture::State::Saving);
        // The log's length is below 32 KB.
        let saved = capture::saved().len() as u32;
        let capture_row = about::capture_text(recording, saved, capture::armed_next(), capture::LOG_LEN as u32);
        let [s0, s1] = memory::step();
        let stack0 = about::kb_or_unknown(s0.0.map(|u| (u, s0.1)));
        let stack1 = about::kb_or_unknown(s1.0.map(|u| (u, s1.1)));
        let mut channel = StrBuf::<12>::new();
        let _ = write!(channel, "{}.{}", padii_proto::MAJOR, padii_proto::MINOR);
        let w = wake::counts();
        let sleep = about::pair_text(w.suspends, w.resumes);
        let wakeup = about::wakeup_text(w.enabled, w.enables);
        let home = about::pair_text(w.asked, w.off);
        let signal = about::pair_text(w.sent, w.refused);
        let reset = about::count_text(w.resets);
        let config = about::pair_text(w.configs, w.deconfigs);
        let init = about::count_text(w.inits);
        let stats = Stats {
            firmware: "picopadii",
            version: env!("CARGO_PKG_VERSION"),
            build: build_info::BUILD_ID,
            name: lv.pad_name.as_str(),
            model: board::MODEL.name,
            chip: CHIP_NAME,
            uid: &uid,
            program: &program,
            variants: &variants,
            capture: &capture_row,
            images: &image_row,
            storage: &store,
            ram: &ram,
            stack0: &stack0,
            stack1: &stack1,
            mode: menu::mode_label(running),
            modes: &ABOUT_MODES,
            usb: usb::in_enabled(),
            channel: channel.as_str(),
            uptime: &uptime,
            sleep: &sleep,
            wakeup: &wakeup,
            home: &home,
            signal: &signal,
            reset: &reset,
            config: &config,
            init: &init,
        };
        Self::draw_about(fb, theme, title, &AboutPage::Stats(&stats), top)
    }

    /// The Stats or the Credits page, from row `top`. It tells the config
    /// service how far the rows go ([`config_service::ABOUT_LAST`]): only
    /// the screen knows the font, so only it can count the rows.
    fn draw_about(
        fb: &mut FrameBuffer,
        theme: &Theme,
        title: Title,
        page: &AboutPage,
        top: u8,
    ) -> Result<bool, core::convert::Infallible> {
        let shown = padii_screen::draw_about_page(fb, theme, title, page, usize::from(top))?;
        let last = u8::try_from(shown.last_top).unwrap_or(u8::MAX);
        config_service::ABOUT_LAST.store(last, Ordering::Relaxed);
        Ok(shown.fits)
    }

    /// A row's value list (owner, 2026-10-28): every value of the row,
    /// the one from before checked, the cursor (`at`, the row's value)
    /// framed, a scroll mark at the right. The theme list has each name
    /// in its theme's bar font, a font picker (owner, 2026-10-28), in
    /// `theme`: the theme from before, with the page's bar and sidebar.
    fn draw_value_list(
        fb: &mut FrameBuffer,
        theme: &Theme,
        page: MenuPage,
        of: menu::ListOf,
        at: u8,
        pick: menu::Pick,
        unsaved: bool,
    ) -> Result<bool, core::convert::Infallible> {
        let names = menu::led_list_names(page, of);
        let checked = |i: usize| i == usize::from(pick.before);
        let plain = || {
            names.iter().enumerate().map(|(i, n)| Row { text: n.as_str(), font: None, tag: "", checked: checked(i) })
        };
        let (icon, title, rows): (&'static BarIcon, &'static str, heapless::Vec<Row, { menu::LIST_MAX }>) = match of {
            menu::ListOf::Effects => (&SUN_BAR, padii_screen::menu::EFFECT, plain().collect()),
            menu::ListOf::Colours => (&SUN_BAR, padii_screen::menu::COLOURS, plain().collect()),
            menu::ListOf::RumbleEffects | menu::ListOf::RumbleColours => {
                let MenuPage::Rumble { from, effect, colour, .. } = page else { return Ok(false) };
                let effects = menu::effect_names(from);
                let colours = menu::colour_names(from, menu::rumble_at(from, effect, colour).plays());
                let (label, names) = if of == menu::ListOf::RumbleEffects {
                    (padii_screen::menu::EFFECT, &effects[..])
                } else {
                    (padii_screen::menu::COLOUR, &colours[..])
                };
                let rows = names.iter().enumerate();
                let rows = rows.map(|(i, n)| Row { text: n, font: None, tag: "", checked: checked(i) });
                (&RUMBLE_BAR, label, rows.collect())
            }
            // Each name in its theme's bar font: a font picker.
            menu::ListOf::Themes => {
                let rows = themes::THEMES.iter().enumerate();
                let rows = rows.map(|(i, t)| Row { text: t.short, font: Some(t.bar), tag: "", checked: checked(i) });
                (&DISPLAY_BAR, "Theme", rows.collect())
            }
        };
        let title = Title::new(Some(icon), title, unsaved);
        padii_screen::draw_list_page(fb, theme, title, &rows, usize::from(at), usize::from(pick.top), &[])
    }

    /// The which-key view (a field, not `&mut self`: the frame's view
    /// borrows the history meanwhile).
    fn draw_which_key(
        placed: &mut Option<Placed>,
        style: ScreenStyle,
        fb: &mut FrameBuffer,
        (lv, vnames): (&LayerView, &VariantNames),
        theme: &Theme,
        unsaved: bool,
    ) {
        let which = match lv.page {
            Some(Page::Keys(w)) => w,
            _ => Which::Quick,
        };
        let title = if lv.page == Some(Page::Picker) { "Input mode" } else { which.title() };
        // The layer's icon left of the title (owner, round 9).
        let lead: &BarIcon = match which {
            Which::Quick => &QUICK_BAR,
            Which::Variants => &USER_BAR,
            Which::Profiles => &PROFILES_BAR,
        };
        // The variant layer (2026-11-11): the variants' short names on
        // their keys, in boxes placed for the longest name, so the
        // layout does not change with the names.
        let variant_keys = lv.page == Some(Page::Keys(Which::Variants));
        let mut text = lv.labels.text;
        let mut probe_keys = 0u32;
        if variant_keys {
            let keys = layer::FAVOURITE_KEYS.iter().chain(layer::RECENT_KEYS.iter());
            for (key, name) in keys.zip(vnames.keys.iter()) {
                let Some(i) = board::MODEL.keys.iter().position(|k| k.id == *key) else { continue };
                if text[i].is_empty() {
                    continue;
                }
                probe_keys |= 1 << i;
                if !name.as_str().is_empty() {
                    text[i] = name.as_str();
                }
            }
        }
        let stale = placed.as_ref().is_none_or(|p| p.labels != lv.labels || p.style != style || p.page != lv.page);
        if stale {
            let which_key = if variant_keys {
                padii_screen::variant_layer(&board::MODEL, theme, &lv.labels.text, probe_keys, Some(lead), title)
            } else {
                WhichKey::new(&board::MODEL, theme, &lv.labels.text, Some(lead), title)
            };
            if which_key.is_none() {
                warn!("screen: the layer's labels do not fit");
            }
            *placed = Some(Placed { labels: lv.labels, style, page: lv.page, which_key });
        }
        match placed.as_ref().and_then(|p| p.which_key.as_ref()) {
            Some(wk) => {
                let l = &lv.labels;
                let _ = wk.draw(fb, theme, Some(lead), title, unsaved, &text, l.marked, l.dim);
                if which == Which::Variants && lv.page == Some(Page::Keys(Which::Variants)) && lv.variants.count == 0 {
                    let _ = wk.draw_note(fb, "no variants");
                }
            }
            None => {
                let _ = padii_screen::draw_text_page(fb, theme, &["Fn layer", "Home: exit"]);
            }
        }
    }
}

/// What the history calls its inputs in `mode`: the actions for its
/// platform, or in learn mode the keys.
fn names(mode: Mode) -> Names {
    match mode.platform() {
        Some(p) => Names::Platform(p),
        None => Names::Keys,
    }
}

/// The directions of a frame: all those pressed during it, but on an
/// axis where both were (two taps within one frame, or the one SOCD
/// let through after the other), the current one, if any.
fn seen_dpad(now: Dpad, seen: Dpad) -> Dpad {
    let mut d = seen;
    for axis in [Dpad::VERTICAL, Dpad::HORIZONTAL] {
        if d.contains(axis) {
            d = (d & !axis) | (now & axis);
        }
    }
    d
}

/// The draw and flush times, logged each 5 s in `probe` builds.
#[cfg(feature = "probe")]
#[derive(Default)]
struct FrameTimes {
    frames: u32,
    draw_max: u64,
    draw_sum: u64,
    flush_max: u64,
    flush_sum: u64,
}

#[cfg(feature = "probe")]
impl FrameTimes {
    fn record(&mut self, draw_us: u64, flush_us: u64) {
        self.frames += 1;
        self.draw_max = self.draw_max.max(draw_us);
        self.draw_sum += draw_us;
        self.flush_max = self.flush_max.max(flush_us);
        self.flush_sum += flush_us;
        if self.frames == (5000 / FRAME_MS) as u32 {
            let n = u64::from(self.frames);
            info!(
                "screen: draw mean {} max {} us, flush mean {} max {} us",
                self.draw_sum / n,
                self.draw_max,
                self.flush_sum / n,
                self.flush_max
            );
            *self = Self::default();
        }
    }
}

/// Finds the display, shows the splash (`name`: the pad's effective
/// name of this boot), or after a crash the crash page of `crash` for
/// [`CRASH_MS`], then draws a frame each
/// [`FRAME_MS`] and sends what changed. The lights share this core: a
/// frame's drawing takes well under a millisecond, and the transfers
/// wait on interrupts.
#[embassy_executor::task]
pub async fn run(
    i2c: Peri<'static, I2C0>,
    scl: Peri<'static, PIN_1>,
    sda: Peri<'static, PIN_0>,
    name: &'static str,
    crash: Option<&'static Record>,
) {
    // Made here, on core 1: embassy-rp enables the I2C0 interrupt in the
    // NVIC of the core that makes the driver, so the FIFO refills of a
    // frame interrupt core 1 and never the scan loop of core 0.
    let mut config = i2c::Config::default();
    config.frequency = 400_000;
    let mut bus = I2c::new_async(i2c, scl, sda, Irqs, config);

    // The display's own power-up.
    Timer::after_millis(100).await;
    let Some(found) = detect(&mut bus).await else {
        OLED.at(oled::STOPPED, 0);
        DETECTED.store(1, Ordering::Relaxed);
        info!("screen: no display at {=[u8]:#04x}", board::SCREEN_ADDRESSES);
        return;
    };
    DETECTED.store(found.packed(), Ordering::Relaxed);
    info!("screen: {} at {=u8:#04x}, status byte {=?}", found.controller, found.address, found.status);

    let mut display = Display { bus, found, shown: FrameBuffer::new(), pages: Pages::new() };
    // Zen off turns the panel off (round 13); the init turns it on.
    let mut panel = Panel::new();
    let mut suspended = SuspendView::new();
    let mut fb = FrameBuffer::new();
    let config = snapshot::read().config;
    let mut main = Main::new(mode::active(), config.style, config.slot);
    let splash_until = Instant::now() + Duration::from_millis(if crash.is_some() { CRASH_MS } else { SPLASH_MS });
    let mut init = true;
    let mut errors = 0u32;
    let mut frame = 0u32;
    #[cfg(feature = "probe")]
    let mut times = FrameTimes::default();
    // A new timer at each frame, not a `Ticker` (2026-11-09, as core 0's
    // input loop: `pace.rs`): a late `Ticker` returns at once, so frames
    // that take longer than FRAME_MS (a menu page sends all 8 pages) ran
    // back to back. A late frame now drops the ticks it missed and waits
    // once, so the host port's task and the lights get core 1.
    let mut pace = Pace::new(Instant::now().as_micros(), FRAME_MS * 1000);
    // The frames of this second, for the rate (`lights-time`).
    #[cfg(feature = "lights-time")]
    let mut rate = (Instant::now(), 0u32);
    loop {
        OLED.next(oled::FRAME);
        let result = async {
            if init {
                write(&mut display.bus, found.address, found.controller.init()).await?;
                init = false;
            }
            let start = Instant::now();
            // A bus suspend: dark after the grace time, the wake sign
            // over it (`suspend.rs`).
            let shown = suspended.update(start.as_millis(), wake::bus().suspended, wake::marks());
            // The crash page shows in a suspend too: the console that
            // made the crash may sleep again before it is read.
            let crash_page = crash.filter(|_| start < splash_until);
            let dark = if let Some(record) = crash_page {
                OLED.at(oled::SPLASH, 1);
                let _ = padii_screen::draw_crash_page(&mut fb, &main.screen.theme, record);
                false
            } else if shown.dark {
                true
            } else if start < splash_until {
                OLED.at(oled::SPLASH, 0);
                draw_splash(&mut fb, &found, &main.screen.theme, name);
                false
            } else {
                main.draw(&mut fb, shown.sign).await
            };
            let drawn = Instant::now();
            // Dark: no frames, the panel off; back: the frame, then on.
            let (flush, command) = panel.plan(dark);
            if flush {
                display.flush(&fb).await?;
            }
            if let Some(c) = command {
                OLED.at(oled::PANEL, 0);
                write(&mut display.bus, found.address, &[ONE_CMD, c]).await?;
                panel.sent(c);
            }
            #[cfg(feature = "probe")]
            times.record((drawn - start).as_micros(), drawn.elapsed().as_micros());
            let _ = drawn;
            Ok::<(), Error>(())
        }
        .await;
        match result {
            Ok(()) => errors = 0,
            Err(e) => {
                warn!("screen: frame {}: {}", frame, e);
                display.recover().await;
                errors += 1;
                if errors >= MAX_ERRORS {
                    DETECTED.store(found.packed() | 2 << 24, Ordering::Relaxed);
                    warn!("screen: stopped after {} failed frames", errors);
                    OLED.at(oled::STOPPED, 1);
                    return;
                }
            }
        }
        frame = frame.wrapping_add(1);
        #[cfg(feature = "lights-time")]
        {
            rate.1 += 1;
            if rate.0.elapsed() >= Duration::from_secs(1) {
                OLED_RATE.store(rate.1, Ordering::Relaxed);
                rate = (Instant::now(), 0);
            }
        }
        OLED.at(oled::WAIT, 0);
        Timer::at(Instant::from_micros(pace.next(Instant::now().as_micros()))).await;
    }
}

//! The zen mode (round 12, owner 2026-10-26): a Fn tap alone (down and
//! up within about 300 ms, no other key) cycles
//!
//! | State | OLED | LEDs |
//! |---|---|---|
//! | normal | the main screen | the brightness setting |
//! | zen | the profile name and the mode icon only, centred | [`ZEN_LED_LEVEL`] (10 %) |
//! | off | display off (0xAE) | off |
//!
//! then normal again. The state is not saved: a plug-in starts normal.
//! The Fn key's layers and the menu still open from zen and off (Fn +
//! a special key, Fn held), and while one is open the OLED and the LEDs
//! are as in normal (the menu's LED preview shows); when it closes, the
//! zen state is back.
//!
//! Core 0 owns the state (the input loop sees the tap and the layer
//! open); core 1's screen and lights read it each frame. One byte: the
//! state in bits 0–1, a layer open in bit 2; core 0 is the only writer,
//! so a load and a store do (no read-modify-write across cores).
//!
//! The OLED in off (round 13, owner): the panel's own display-off
//! command (0xAE, the same on the SSD1306 and the SH1106) instead of a
//! blank frame, so the panel draws no current at all; display-on (0xAF)
//! when it shows something again: off left, a layer or the menu opened,
//! or a message banner (a key's, or since 2026-10-27 a change from the
//! PC: the panel is lit for the banner's [`crate::layer::MESSAGE_MS`],
//! then off again; the LEDs and the state stay off). [`Panel`] keeps what the panel is and says what
//! to send; the screen sends it.
//!
//! Round 15 (owner): the menu's Zen page and the quick settings' ZEN
//! key set the state too ([`request`]: core 1 asks, core 0 applies it
//! between two passes); a global setting, `zen_tap`, turns the tap's
//! cycle off (`config::Runtime::zen_tap`).
//!
//! The rules are pure ([`Calm`], [`Panel`]); the host tests include this
//! file.

use core::sync::atomic::{AtomicU8, Ordering};

/// The LED brightness in zen, in percent (perceived), when the setting
/// is not off (owner, round 18: a fixed low level, not a tenth; 10 %
/// after the owner's look at 7350c82: at 1 % a key shows one channel
/// only, and the colours look right from about 10–15 %). A setting below
/// it shows the setting.
pub const ZEN_LED_LEVEL: u8 = 10;

/// The zen state (`Calm::Zen` is the zen mode itself).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Calm {
    Normal,
    Zen,
    Off,
}

impl Calm {
    /// The state after a Fn tap: zen, off, normal, around.
    pub const fn next(self) -> Self {
        match self {
            Self::Normal => Self::Zen,
            Self::Zen => Self::Off,
            Self::Off => Self::Normal,
        }
    }

    /// The LED brightness (percent) that the lights show for the
    /// setting `level`: all of it, [`ZEN_LED_LEVEL`] (never more than
    /// the setting, so off stays off), or none.
    pub const fn led_level(self, level: u8) -> u8 {
        match self {
            Self::Normal => level,
            Self::Zen if level < ZEN_LED_LEVEL => level,
            Self::Zen => ZEN_LED_LEVEL,
            Self::Off => 0,
        }
    }

    /// What shows: normal while a layer is open.
    pub const fn shown(self, layer_open: bool) -> Self {
        if layer_open { Self::Normal } else { self }
    }

    const fn code(self) -> u8 {
        match self {
            Self::Normal => 0,
            Self::Zen => 1,
            Self::Off => 2,
        }
    }

    const fn from_code(c: u8) -> Self {
        match c & 3 {
            1 => Self::Zen,
            2 => Self::Off,
            _ => Self::Normal,
        }
    }
}

/// The panel's commands, the same on both controllers.
pub const DISPLAY_OFF: u8 = 0xAE;
pub const DISPLAY_ON: u8 = 0xAF;

/// The panel's power, on the screen's side: lit after the init (which
/// ends with display-on).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Panel {
    lit: bool,
}

impl Default for Panel {
    fn default() -> Self {
        Self::new()
    }
}

impl Panel {
    pub const fn new() -> Self {
        Self { lit: true }
    }

    #[allow(dead_code, reason = "only the host tests use it")]
    pub const fn lit(&self) -> bool {
        self.lit
    }

    /// A frame that should be `dark` (zen off, nothing over it) or not:
    /// whether to send the frame, and the command to send after it. Going
    /// dark sends no frame, only display-off (the panel keeps its RAM);
    /// coming back sends the frame first, then display-on, so the old
    /// frame never flashes.
    pub const fn plan(&self, dark: bool) -> (bool, Option<u8>) {
        match (self.lit, dark) {
            (true, false) => (true, None),
            (true, true) => (false, Some(DISPLAY_OFF)),
            (false, true) => (false, None),
            (false, false) => (true, Some(DISPLAY_ON)),
        }
    }

    /// Whether a frame is dark: zen off shows, no layer page is up (the
    /// layer view can trail core 0's flag by a frame) and no message
    /// banner is over it.
    pub const fn dark(shown: Calm, page_open: bool, banner: bool) -> bool {
        matches!(shown, Calm::Off) && !page_open && !banner
    }

    /// `cmd` went out (a failed transfer is planned again next frame).
    pub fn sent(&mut self, cmd: u8) {
        match cmd {
            DISPLAY_OFF => self.lit = false,
            DISPLAY_ON => self.lit = true,
            _ => {}
        }
    }
}

const LAYER_OPEN: u8 = 1 << 2;

static STATE: AtomicU8 = AtomicU8::new(0);

/// Core 0: a Fn tap alone (with the profile's tap the zen cycle).
pub fn tap() {
    let s = STATE.load(Ordering::Relaxed);
    let next = Calm::from_code(s).next().code() | (s & LAYER_OPEN);
    STATE.store(next, Ordering::Relaxed);
}

/// Core 0: a layer opened or closed (only on a change).
pub fn set_layer_open(open: bool) {
    let s = STATE.load(Ordering::Relaxed) & !LAYER_OPEN;
    STATE.store(if open { s | LAYER_OPEN } else { s }, Ordering::Relaxed);
}

/// A layer is open (the menu, the shift layer): any core.
pub fn layer_open() -> bool {
    STATE.load(Ordering::Relaxed) & LAYER_OPEN != 0
}

/// The state as the screen and the lights show it now.
pub fn shown() -> Calm {
    let s = STATE.load(Ordering::Relaxed);
    Calm::from_code(s).shown(s & LAYER_OPEN != 0)
}

/// The state set by the taps, a layer open or not.
pub fn state() -> Calm {
    Calm::from_code(STATE.load(Ordering::Relaxed))
}

// --- a state asked for by core 1 (round 15) ------------------------------
//
// The menu's Zen page and the quick settings' ZEN key run on core 1, but
// core 0 owns the state. Core 1 writes a request (the state in bits 0–1,
// a count in bits 2–7, so the same state asked twice is two requests);
// core 0 takes it between two passes and writes the request it took to
// `TAKEN`. One writer per byte, so a load and a store do here too.

static REQUEST: AtomicU8 = AtomicU8::new(0);
static TAKEN: AtomicU8 = AtomicU8::new(0);

/// The request byte after `prev` that asks for `c`.
pub const fn next_request(prev: u8, c: Calm) -> u8 {
    ((prev >> 2).wrapping_add(1) << 2) | c.code()
}

/// Core 1: set the state to `c` (core 0 applies it before its next
/// pass; while a layer is open the screen and the lights stay normal,
/// so it shows when the layer closes).
pub fn request(c: Calm) {
    REQUEST.store(next_request(REQUEST.load(Ordering::Relaxed), c), Ordering::Release);
}

/// Core 0, each pass: a new request, applied to the state (the layer bit
/// kept).
pub fn take_request() {
    let r = REQUEST.load(Ordering::Acquire);
    if r != TAKEN.load(Ordering::Relaxed) {
        TAKEN.store(r, Ordering::Relaxed);
        let s = STATE.load(Ordering::Relaxed);
        STATE.store(Calm::from_code(r).code() | (s & LAYER_OPEN), Ordering::Relaxed);
    }
}

/// Core 1: the state as asked: a request core 0 has not taken yet, else
/// the state. The Zen page opens on it, the ZEN key cycles from it.
pub fn wanted() -> Calm {
    let r = REQUEST.load(Ordering::Relaxed);
    if r != TAKEN.load(Ordering::Acquire) { Calm::from_code(r) } else { state() }
}

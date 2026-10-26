//! The input modes: which USB identity the pad is for this boot.
//!
//! The mode is chosen once, at plug-in ([`crate::config::plug_in_mode`]), and
//! the USB device is built for that identity only. A change needs a new
//! plug-in (configuration §7.4).
//!
//! Pure: no hardware types. The host tests in `pad-rp/host-tests` include
//! this file.

use core::sync::atomic::{AtomicU8, Ordering};
use pad_boards::Platform;
use pad_core::{Frame, PinSample};
use pad_identity::{Descriptors, hid_gamepad, hori, keyboard, learn, xinput};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Mode {
    /// The Xbox 360 pad: Windows (xusb22), Linux (xpad), Steam.
    XInput,
    /// The HID gamepad ("DInput"), `1209:0001`.
    Hid,
    /// The boot keyboard, `1209:0002`.
    Keyboard,
    /// The HORI Pokkén pad for the Switch, `0F0D:0092`.
    Switch,
    /// The learn identity, `1209:0003`: button *n* is GPIO *n*, the
    /// debounced pins with no map (design §6.7). For the learn wizard.
    Learn,
}

/// The longest input report of any mode.
pub const MAX_REPORT: usize = 20;

/// The EP0 buffers that `main` gives embassy-usb. Every mode's longest
/// EP0 reply must fit the control buffer: embassy-usb builds the string
/// descriptors in it (and asserts, which halts the pad, when one does not
/// fit: the M0 EP0 hang), and the identity handler copies its replies
/// there (the HID report descriptor, the XInput capabilities). The
/// configuration descriptor is written into its own buffer at build time.
/// The control channel's frames are up to 512 bytes each way on EP0
/// (`pad_proto::MAX_FRAME_LEN`: a Submit's data, a Collect's reply).
/// Host test: `pad-rp/host-tests`.
pub const CONTROL_BUF_LEN: usize = 512;
pub const CONFIG_DESC_LEN: usize = 256;

impl Mode {
    /// Every mode (the host tests).
    #[allow(dead_code)]
    pub const ALL: [Mode; 5] = [Mode::XInput, Mode::Hid, Mode::Keyboard, Mode::Switch, Mode::Learn];

    /// The name on the OLED (the sidebar's first line, design §6.8.1)
    /// and in the logs: at most 6 characters, so the sidebar keeps its
    /// width.
    pub const fn name(self) -> &'static str {
        match self {
            Mode::XInput => "XInput",
            Mode::Hid => "HID",
            Mode::Keyboard => "Kbd",
            Mode::Switch => "Switch",
            Mode::Learn => "Learn",
        }
    }

    /// Whose action names the screen's history shows (design §6.8.1):
    /// the Xbox ones on the PC modes (the keyboard too, for now: not the
    /// keys it types), the Switch ones for the HORI pad. `None` in learn
    /// mode: no map, so no action; the history names the keys.
    pub const fn platform(self) -> Option<Platform> {
        match self {
            Mode::XInput | Mode::Hid | Mode::Keyboard => Some(Platform::Xbox),
            Mode::Switch => Some(Platform::Switch),
            Mode::Learn => None,
        }
    }

    /// The identity's device and interfaces. XInput: the set of this
    /// build (the descriptor test features of `docs/spike-m0.md`).
    pub const fn descriptors(self) -> &'static Descriptors {
        match self {
            Mode::XInput => XINPUT_DESCRIPTORS,
            Mode::Hid => HID_DESCRIPTORS,
            Mode::Keyboard => KEYBOARD_DESCRIPTORS,
            Mode::Switch => &hori::DESCRIPTORS,
            Mode::Learn => &learn::DESCRIPTORS,
        }
    }

    /// The HID report descriptor, for the HID modes.
    pub const fn report_descriptor(self) -> Option<&'static [u8]> {
        match self {
            Mode::XInput => None,
            Mode::Hid => Some(hid_gamepad::REPORT_DESCRIPTOR),
            Mode::Keyboard => Some(keyboard::REPORT_DESCRIPTOR),
            Mode::Switch => Some(hori::REPORT_DESCRIPTOR),
            Mode::Learn => Some(learn::REPORT_DESCRIPTOR),
        }
    }

    /// The host may not take opposing directions, so SOCD "off" becomes
    /// neutral ([`pad_core::SocdMode::for_host`]). The Switch: GP2040-CE
    /// does the same for it (`resolveSOCDMode`), and Switch games are
    /// not known to cope with left + right. The PC modes pass "off" on.
    pub const fn host_needs_clean_socd(self) -> bool {
        matches!(self, Mode::Switch)
    }

    /// Encodes a frame into `out` and returns the report length. `pins`
    /// is the debounced sample of the same pass: learn mode sends it, and
    /// ignores the frame.
    pub fn encode(self, f: &Frame, pins: PinSample, out: &mut [u8; MAX_REPORT]) -> usize {
        fn put<const N: usize>(r: [u8; N], out: &mut [u8; MAX_REPORT]) -> usize {
            out[..N].copy_from_slice(&r);
            N
        }
        match self {
            Mode::XInput => put(xinput::encode(f), out),
            Mode::Hid => put(hid_gamepad::encode(f), out),
            Mode::Keyboard => put(keyboard::encode(f), out),
            Mode::Switch => put(hori::encode(f), out),
            Mode::Learn => put(learn::encode(pins), out),
        }
    }

    /// The mode of a code (`mode as u8`), `None` for an unknown one: for
    /// the restart hand-off ([`crate::handoff`]).
    pub const fn from_code(v: u8) -> Option<Mode> {
        match v {
            0 => Some(Mode::XInput),
            1 => Some(Mode::Hid),
            2 => Some(Mode::Keyboard),
            3 => Some(Mode::Switch),
            4 => Some(Mode::Learn),
            _ => None,
        }
    }

    /// The control channel answers on EP0 (every mode but learn mode,
    /// whose identity is a tool's: design §8.11).
    pub const fn has_channel(self) -> bool {
        !matches!(self, Mode::Learn)
    }

    const fn from_u8(v: u8) -> Mode {
        match v {
            1 => Mode::Hid,
            2 => Mode::Keyboard,
            3 => Mode::Switch,
            4 => Mode::Learn,
            _ => Mode::XInput,
        }
    }
}

/// The XInput set of interfaces of this build: the capture's four and the
/// control channel's vendor interface (M2 part C); without it with the
/// `no-channel-interface` feature (the fallback, if a host refuses the
/// fifth interface: the channel is then EP0 only).
#[cfg(not(any(feature = "xinput-if0", feature = "xinput-if01", feature = "no-channel-interface")))]
pub const XINPUT_DESCRIPTORS: &Descriptors = &xinput::DESCRIPTORS;
#[cfg(all(feature = "no-channel-interface", not(any(feature = "xinput-if0", feature = "xinput-if01"))))]
pub const XINPUT_DESCRIPTORS: &Descriptors = &xinput::DESCRIPTORS_NO_CHANNEL;
/// The HID gamepad and the keyboard: their interface and the vendor
/// interface, or theirs alone with `no-channel-interface`.
#[cfg(not(feature = "no-channel-interface"))]
pub const HID_DESCRIPTORS: &Descriptors = &hid_gamepad::DESCRIPTORS;
#[cfg(feature = "no-channel-interface")]
pub const HID_DESCRIPTORS: &Descriptors = &hid_gamepad::DESCRIPTORS_NO_CHANNEL;
#[cfg(not(feature = "no-channel-interface"))]
pub const KEYBOARD_DESCRIPTORS: &Descriptors = &keyboard::DESCRIPTORS;
#[cfg(feature = "no-channel-interface")]
pub const KEYBOARD_DESCRIPTORS: &Descriptors = &keyboard::DESCRIPTORS_NO_CHANNEL;
#[cfg(feature = "xinput-if0")]
pub const XINPUT_DESCRIPTORS: &Descriptors = &xinput::DESCRIPTORS_IF0;
#[cfg(all(feature = "xinput-if01", not(feature = "xinput-if0")))]
pub const XINPUT_DESCRIPTORS: &Descriptors = &xinput::DESCRIPTORS_IF01;
#[cfg(all(feature = "xinput-if0", feature = "xinput-if01"))]
compile_error!("choose one of the features xinput-if0 and xinput-if01");

static ACTIVE: AtomicU8 = AtomicU8::new(Mode::XInput as u8);

/// Sets the mode of this boot, before the USB device is built.
pub fn set_active(mode: Mode) {
    ACTIVE.store(mode as u8, Ordering::Relaxed);
}

/// The mode of this boot (for the screen).
pub fn active() -> Mode {
    Mode::from_u8(ACTIVE.load(Ordering::Relaxed))
}

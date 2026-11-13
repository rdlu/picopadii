//! The input modes: which USB identity the pad is for this boot.
//!
//! The mode is chosen once, at plug-in ([`crate::config::plug_in_mode`]), and
//! the USB device is built for that identity only. A change needs a new
//! plug-in (configuration §7.4).
//!
//! Pure: no hardware types. The host tests in `pad-rp/host-tests` include
//! this file.

use core::sync::atomic::{AtomicU8, Ordering};
use padii_boards::Platform;
use padii_core::{Frame, PinSample};
use padii_identity::{
    Descriptors, hid_gamepad, hori, keyboard, learn, ps3, switch_pro, switch2_pro, xinput, xinput_plus,
};
use padii_proto::capture::Stream;

/// The endpoint of the input reports: IN 1 in every identity (a host
/// test checks it; `usb::REPORT_IN`).
pub const REPORT_EP: u8 = 0x81;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Mode {
    /// The Xbox 360 pad, `045E:028E`: Windows (xusb22), Linux (xpad),
    /// Steam. The OLED and the menu call it Xbox (decision 2026-10-27).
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
    /// The Nintendo Switch Pro Controller, `057E:2009` (M4 part A). A
    /// stateful identity: the console's handshake on the OUT endpoint,
    /// the replies before the state on IN (`crate::switch_pro`).
    SwitchPro,
    /// XInput++, `1209:0005` (M4 part C): the Xbox 360 gamepad interface
    /// and the channel's vendor interface, a composite device for
    /// Windows. The reports, the rumble and the capabilities are
    /// XInput's.
    XInputPlus,
    /// The Nintendo Switch 2 Pro Controller, `057E:2069` (M4 part B,
    /// unverified: design §5.2). A stateful identity: the console's
    /// commands on the bulk interface, the reports after `03 0D`
    /// (`crate::switch2_pro`).
    Switch2Pro,
    /// A wired DualShock 3 for the PlayStation 3, `054C:0268` (M6 part 1,
    /// unverified: design §5.4). Stateless reports; the feature reports
    /// on EP0 keep a small state (`crate::usb`).
    Ps3,
}

/// The longest input report of any mode: the Switch Pro's and the
/// Switch 2 Pro's 64 bytes.
pub const MAX_REPORT: usize = switch_pro::REPORT_LEN;
const _: () = assert!(switch2_pro::REPORT_LEN <= MAX_REPORT);
const _: () = assert!(ps3::REPORT_LEN <= MAX_REPORT);

/// The EP0 buffers that `main` gives embassy-usb. Every mode's longest
/// EP0 reply must fit the control buffer: embassy-usb builds the string
/// descriptors in it (and asserts, which halts the pad, when one does not
/// fit: the M0 EP0 hang), and the identity handler copies its replies
/// there (the HID report descriptor, the XInput capabilities). The
/// configuration descriptor is written into its own buffer at build time.
/// The control channel's frames are up to 512 bytes each way on EP0
/// (`padii_proto::MAX_FRAME_LEN`: a Submit's data, a Collect's reply).
/// Host test: `pad-rp/host-tests`.
pub const CONTROL_BUF_LEN: usize = 512;
pub const CONFIG_DESC_LEN: usize = 256;

impl Mode {
    /// Every mode (the host tests).
    #[allow(dead_code, reason = "only the host tests use it")]
    pub const ALL: [Mode; 9] = [
        Mode::XInput,
        Mode::Hid,
        Mode::Keyboard,
        Mode::Switch,
        Mode::Learn,
        Mode::SwitchPro,
        Mode::XInputPlus,
        Mode::Switch2Pro,
        Mode::Ps3,
    ];

    /// The short name: the OLED's sidebar (its first line, design
    /// §6.8.1) and the logs. From the shared table
    /// (`InputMode::short_name`): at most 6 characters, so the sidebar
    /// keeps its width.
    pub const fn name(self) -> &'static str {
        crate::config::input_mode_of(self).short_name()
    }

    /// Whose action names the screen's history shows (design §6.8.1),
    /// from the shared table (`InputMode::button_names`): the Xbox ones
    /// on the PC modes, the Switch ones on the Switch modes, `None` in
    /// learn mode (no map; the history names the keys).
    pub const fn platform(self) -> Option<Platform> {
        crate::config::input_mode_of(self).button_names()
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
            Mode::SwitchPro => &switch_pro::DESCRIPTORS,
            Mode::XInputPlus => &xinput_plus::DESCRIPTORS,
            Mode::Switch2Pro => &switch2_pro::DESCRIPTORS,
            Mode::Ps3 => &ps3::DESCRIPTORS,
        }
    }

    /// The HID report descriptor, for the HID modes.
    pub const fn report_descriptor(self) -> Option<&'static [u8]> {
        match self {
            Mode::XInput | Mode::XInputPlus => None,
            Mode::Hid => Some(hid_gamepad::REPORT_DESCRIPTOR),
            Mode::Keyboard => Some(keyboard::REPORT_DESCRIPTOR),
            Mode::Switch => Some(hori::REPORT_DESCRIPTOR),
            Mode::Learn => Some(learn::REPORT_DESCRIPTOR),
            Mode::SwitchPro => Some(switch_pro::REPORT_DESCRIPTOR),
            Mode::Switch2Pro => Some(switch2_pro::REPORT_DESCRIPTOR),
            Mode::Ps3 => Some(ps3::REPORT_DESCRIPTOR),
        }
    }

    /// The host may not take opposing directions, so SOCD "off" becomes
    /// neutral ([`padii_core::SocdMode::for_host`]). The Switch (both
    /// identities): GP2040-CE does the same for it (`resolveSOCDMode`),
    /// and Switch games are not known to cope with left + right. The PS3:
    /// design §6, the `socd` stage (off becomes neutral on the PS3). The PC
    /// modes pass "off" on.
    pub const fn host_needs_clean_socd(self) -> bool {
        matches!(self, Mode::Switch | Mode::SwitchPro | Mode::Switch2Pro | Mode::Ps3)
    }

    /// The identity keeps a state across reports (the Switch Pro's
    /// handshake, the Switch 2 Pro's init): the input loop asks
    /// `crate::switch_pro` or `crate::switch2_pro` for each report, not
    /// [`Self::encode`].
    #[allow(dead_code, reason = "the host tests use it; the input loop matches the mode")]
    pub const fn is_stateful(self) -> bool {
        matches!(self, Mode::SwitchPro | Mode::Switch2Pro)
    }

    /// Encodes a frame into `out` and returns the report length. `pins`
    /// is the debounced sample of the same pass: learn mode sends it, and
    /// ignores the frame. The Switch 2 Pro: a report `0x09` with counter
    /// 0. The Switch Pro: a full report (`0x30`) with
    /// timer 0, for GET_REPORT before the first report; the input loop
    /// sends the identity's own reports ([`Self::is_stateful`]).
    pub fn encode(self, f: &Frame, pins: PinSample, out: &mut [u8; MAX_REPORT]) -> usize {
        fn put<const N: usize>(r: [u8; N], out: &mut [u8; MAX_REPORT]) -> usize {
            out[..N].copy_from_slice(&r);
            N
        }
        match self {
            Mode::XInput | Mode::XInputPlus => put(xinput::encode(f), out),
            Mode::Hid => put(hid_gamepad::encode(f), out),
            Mode::Keyboard => put(keyboard::encode(f), out),
            Mode::Switch => put(hori::encode(f), out),
            Mode::Learn => put(learn::encode(pins), out),
            Mode::SwitchPro => put(switch_pro_full(f), out),
            Mode::Switch2Pro => put(switch2_pro_report(f), out),
            Mode::Ps3 => put(ps3::encode(f), out),
        }
    }

    /// The stream reports of the identity (the capture log, 2026-11-11):
    /// the input report that it sends at each poll, on the report
    /// endpoint (IN 1). The log keeps the first few after each bus reset
    /// and counts the rest. The other IN packets stay in full: the Switch
    /// Pro's `0x21` and `0x81` replies, XInput's LED report (`0x01`), the
    /// Switch 2 Pro's command replies (bulk IN 2), the channel's vendor IN.
    pub const fn streams(self) -> &'static [Stream] {
        match self {
            Mode::XInput | Mode::XInputPlus => &[Stream { ep: REPORT_EP, id: Some(xinput::INPUT_REPORT) }],
            // No report ID: every report on the endpoint.
            Mode::Hid | Mode::Keyboard | Mode::Switch | Mode::Learn => &[Stream { ep: REPORT_EP, id: None }],
            Mode::SwitchPro => &[Stream { ep: REPORT_EP, id: Some(switch_pro::input::FULL) }],
            Mode::Switch2Pro => &[Stream { ep: REPORT_EP, id: Some(switch2_pro::INPUT_REPORT) }],
            Mode::Ps3 => &[Stream { ep: REPORT_EP, id: Some(ps3::REPORT_ID) }],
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
            5 => Some(Mode::SwitchPro),
            6 => Some(Mode::XInputPlus),
            7 => Some(Mode::Switch2Pro),
            8 => Some(Mode::Ps3),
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
            5 => Mode::SwitchPro,
            6 => Mode::XInputPlus,
            7 => Mode::Switch2Pro,
            8 => Mode::Ps3,
            _ => Mode::XInput,
        }
    }
}

/// A Switch Pro full report (`0x30`) without the identity's state: timer
/// 0, the IMU zeros (`padii_identity::switch_pro`, module comment).
fn switch_pro_full(f: &Frame) -> [u8; switch_pro::REPORT_LEN] {
    let mut r = [0u8; switch_pro::REPORT_LEN];
    r[0] = switch_pro::input::FULL;
    r[2] = switch_pro::BATTERY_CONNECTION;
    r[3..12].copy_from_slice(&switch_pro::encode_state(f));
    r[12] = switch_pro::VIBRATOR_REPORT;
    r
}

/// A Switch 2 Pro report (`0x09`) without the identity's state: counter
/// 0, features off (`padii_identity::switch2_pro`).
fn switch2_pro_report(f: &Frame) -> [u8; switch2_pro::REPORT_LEN] {
    let mut r = [0u8; switch2_pro::REPORT_LEN];
    r[0] = switch2_pro::INPUT_REPORT;
    r[2] = switch2_pro::POWER;
    r[3..12].copy_from_slice(&switch2_pro::encode_state(f));
    r[12] = 0x30;
    r
}

/// The XInput set of interfaces of this build: the capture's four
/// (`xinput::DESCRIPTORS`), the channel on EP0 (as in Switch mode; the
/// reason is in `padii_identity::channel`).
#[cfg(not(any(feature = "xinput-if0", feature = "xinput-if01")))]
pub const XINPUT_DESCRIPTORS: &Descriptors = &xinput::DESCRIPTORS;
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

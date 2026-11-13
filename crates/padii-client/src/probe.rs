//! The probe policy (design §8.11): which device gets a `Hello`, from
//! what the host reads before any request.
//!
//! VID:PID never proves the pad: XInput (`045E:028E`) and the console
//! identities (`0F0D:0092`, `057E:2009`, `057E:2069`, `054C:0268`) borrow real products' IDs, and
//! the GP2040-CE fork uses some of them too. In HID, keyboard and
//! XInput++ the pad has the vendor interface (class `FF`, subclass `70`, the string
//! "pad-proto control channel"); in XInput, Switch Pro and Switch 2 Pro it
//! has the serial number mark (the serial starts with `PADP`, padii-proto's
//! `SERIAL_MARK`), as these have no vendor interface (Windows refused it
//! in XInput; a real Pro Controller has one interface, a Pro Controller 2
//! has its own two). A device with
//! those IDs and neither gets no request at all. The other identities have no passive
//! signature; there the channel's `Hello` decides (a device that does not
//! know it stalls it).
//!
//! The host reads the inputs its own way (sysfs, a USB library's
//! descriptors); [`verdict`] is the same for every host.

use padii_proto::usb::{IDENTITIES, SERIAL_MARK};
use std::fmt;

/// A USB identity of the pad: one row of padii-proto's `usb::IDENTITIES`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Identity {
    XInput,
    Hid,
    Keyboard,
    /// The console identity.
    Switch,
    /// The learn identity: it has no channel.
    Learn,
    /// The config identity (§8.6).
    Config,
    /// The Switch Pro Controller identity (M4).
    SwitchPro,
    /// XInput++: the Xbox 360 gamepad interface and the vendor interface
    /// under our own ID, for Windows (M4).
    XInputPlus,
    /// The Switch 2 Pro Controller identity (M4, unverified).
    Switch2Pro,
    /// The PS3 identity, a DualShock 3 (M6, unverified): no vendor
    /// interface and no serial, so `Hello` decides.
    Ps3,
}

impl Identity {
    /// Every identity.
    pub const ALL: [Self; 10] = [
        Self::XInput,
        Self::Hid,
        Self::Keyboard,
        Self::Switch,
        Self::Learn,
        Self::Config,
        Self::SwitchPro,
        Self::XInputPlus,
        Self::Switch2Pro,
        Self::Ps3,
    ];

    /// The name in `usb::IDENTITIES` (the input mode's CDDL name).
    pub fn name(self) -> &'static str {
        match self {
            Self::XInput => "xinput",
            Self::Hid => "hid",
            Self::Keyboard => "keyboard",
            Self::Switch => "switch",
            Self::Learn => "learn",
            Self::Config => "config",
            Self::SwitchPro => "switch-pro",
            Self::XInputPlus => "xinput-plus",
            Self::Switch2Pro => "switch2-pro",
            Self::Ps3 => "ps3",
        }
    }

    /// The identity with this VID:PID, if it is one of ours.
    pub fn from_ids(vid: u16, pid: u16) -> Option<Self> {
        let &(_, _, name, _) = IDENTITIES.iter().find(|i| i.0 == vid && i.1 == pid)?;
        Self::ALL.into_iter().find(|i| i.name() == name)
    }

    /// The VID:PID of this identity.
    pub fn ids(self) -> Option<(u16, u16)> {
        IDENTITIES.iter().find(|i| i.2 == self.name()).map(|i| (i.0, i.1))
    }

    /// This identity has the vendor interface (when the firmware is
    /// this one): HID, keyboard and XInput++.
    pub fn has_vendor_interface(self) -> bool {
        IDENTITIES.iter().any(|i| i.2 == self.name() && i.3)
    }
}

impl fmt::Display for Identity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Why a candidate gets no request.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LeaveAlone {
    /// The learn identity has no channel.
    Learn,
    /// XInput or Switch Pro with no vendor interface and no serial number
    /// mark.
    NoSerialMark,
    /// An identity that has the vendor interface, and the device shows
    /// none.
    NoVendorInterface,
}

impl LeaveAlone {
    /// A stable name for each kind.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Learn => "learn",
            Self::NoSerialMark => "no_serial_mark",
            Self::NoVendorInterface => "no_vendor_interface",
        }
    }
}

impl fmt::Display for LeaveAlone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Learn => {
                f.write_str("the learn identity has no channel: restart the pad without holding R3 at plug-in")
            }
            Self::NoSerialMark => write!(
                f,
                "no padii-proto vendor interface and no serial number mark ({SERIAL_MARK}): a real pad, the \
                 GP2040-CE fork, or an old build of this firmware; no request sent"
            ),
            Self::NoVendorInterface => f.write_str(
                "no padii-proto vendor interface: a real pad, the GP2040-CE fork, or a build of this firmware \
                 before M2 part C; no request sent",
            ),
        }
    }
}

/// What to do with a candidate before any request.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Verdict {
    /// The vendor interface is there (HID, keyboard, XInput++, or an XInput build
    /// from before 2026-10-27): send `Hello` to confirm.
    Signature,
    /// XInput, Switch Pro or Switch 2 Pro: the serial number starts with the mark. Send
    /// `Hello` to confirm.
    SerialMark,
    /// No vendor interface in this identity (the console identities
    /// `switch` and `ps3`, the config identity): `Hello` decides.
    Probe,
    /// Send nothing.
    LeaveAlone(LeaveAlone),
}

/// What to do with a device of `identity` before any request.
///
/// - `has_vendor_interface`: the device shows the vendor interface: class
///   `usb::INTERFACE_CLASS`, subclass `usb::INTERFACE_SUBCLASS` and the
///   string `usb::INTERFACE_STRING`, all three.
/// - `serial`: the device's serial number string, if it has one.
///
/// The rules, in order: the learn identity, never; the vendor interface
/// shown, [`Verdict::Signature`]; XInput with the serial mark,
/// [`Verdict::SerialMark`] (XInput, Switch Pro and Switch 2 Pro); without it, leave
/// it alone; an
/// identity that has the vendor interface but shows none, leave it
/// alone; anything else, [`Verdict::Probe`].
pub fn verdict(identity: Identity, has_vendor_interface: bool, serial: Option<&str>) -> Verdict {
    match identity {
        Identity::Learn => return Verdict::LeaveAlone(LeaveAlone::Learn),
        Identity::XInput
        | Identity::Hid
        | Identity::Keyboard
        | Identity::Switch
        | Identity::Config
        | Identity::SwitchPro
        | Identity::XInputPlus
        | Identity::Switch2Pro
        | Identity::Ps3 => {}
    }
    if has_vendor_interface {
        return Verdict::Signature;
    }
    if matches!(identity, Identity::XInput | Identity::SwitchPro | Identity::Switch2Pro) {
        return if serial.is_some_and(|s| s.starts_with(SERIAL_MARK)) {
            Verdict::SerialMark
        } else {
            Verdict::LeaveAlone(LeaveAlone::NoSerialMark)
        };
    }
    if identity.has_vendor_interface() {
        return Verdict::LeaveAlone(LeaveAlone::NoVendorInterface);
    }
    Verdict::Probe
}

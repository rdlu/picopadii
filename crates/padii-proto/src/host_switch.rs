//! The Switch host (2026-11-07, M6 part 3): a Switch Pro controller on
//! the host port. After the enumeration of a Switch Pro device, a build
//! with the host port runs the Switch handshake by itself and decodes the
//! controller's full reports. [`HostSwitch`] reads that record, sets the
//! rumble that the pad sends to the controller, and turns the automatic
//! handshake on or off. A build with the host port lists the capability
//! `HostSwitch`.
//!
//! The record is apart from [`crate::host::HostPortReply`]: that reply is
//! near the frame's limit.

use crate::host::HostReport;
use crate::host_trace::HostTrace;
use crate::list::List;
use minicbor::{Decode, Encode};
use padii_config::Added;
use padii_config::codes::lenient;

/// The rumble bytes of a Switch Pro report `0x10`: four for the left
/// actuator, four for the right.
pub const RUMBLE_LEN: usize = 8;

/// The neutral rumble: no amplitude on either actuator.
pub const NEUTRAL_RUMBLE: [u8; RUMBLE_LEN] = [0x00, 0x01, 0x40, 0x40, 0x00, 0x01, 0x40, 0x40];

/// Reads the Switch host's record; with a field set, changes it first.
/// No field: a read only.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct HostSwitch {
    /// The rumble that the pad sends to the controller: the 8 bytes of a
    /// report `0x10`. While it is not [`NEUTRAL_RUMBLE`], the pad sends it
    /// each 50 ms; a neutral one goes once. It waits for the stream.
    #[n(0)]
    #[cbor(with = "minicbor::bytes")]
    pub rumble: Option<[u8; RUMBLE_LEN]>,
    /// The automatic handshake: on (the default at the boot) or off. Off
    /// stops a handshake that runs; the polls go on (for `HostSend` and
    /// `HostControl` by hand). On starts it for a Switch Pro device that
    /// is attached.
    #[n(1)]
    pub auto: Option<bool>,
}

/// Where the Switch host is: an open code. A code is never used again.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(index_only)]
pub enum SwitchState {
    /// No Switch Pro device since the attach (or no device).
    #[n(0)]
    Idle,
    /// A Switch Pro device, and the automatic handshake is off.
    #[n(1)]
    Off,
    /// The string reads (the 8BitDo receivers wait for the serial read).
    #[n(2)]
    Strings,
    /// The wait for the status reply `81 01`. Not sent since 2026-11-11
    /// (the order of a Switch 1 has no such wait).
    #[n(3)]
    Status,
    /// The pause after the string reads and the USB commands `80 xx`.
    #[n(4)]
    Usb,
    /// The subcommands.
    #[n(5)]
    Subcommands,
    /// The wait for the first full report `0x30`.
    #[n(6)]
    WaitStream,
    /// Full reports come.
    #[n(7)]
    Streaming,
    /// The handshake stopped: `stop` tells why, `step` where.
    #[n(8)]
    Stopped,
    /// The first second after the enumeration: the host sent nothing and
    /// listened (2026-11-08, the USB Adapter 2's placeholder rule). Not
    /// sent since 2026-11-09: the rule is gone, and the handshake starts at
    /// the enumeration. The code stays for older firmware.
    #[n(9)]
    Listen,
    /// The device sent the status reply `81 01` in that second: a
    /// placeholder of the USB Adapter 2. Not sent since 2026-11-09 (a
    /// genuine Pro Controller sends that reply too); the code stays for
    /// older firmware.
    #[n(10)]
    Placeholder,
    /// The device took no OUT report of the first commands (up to
    /// `80 02`), or gave no reply to one (2026-11-12): the host waits for
    /// the device and sends the step (`step`) again each 1 s, with no
    /// attempt limit. The 8BitDo USB Adapter 2 with no linked controller.
    #[n(11)]
    Waiting,
}

impl SwitchState {
    pub const ALL: [SwitchState; 12] = [
        Self::Idle,
        Self::Off,
        Self::Strings,
        Self::Status,
        Self::Usb,
        Self::Subcommands,
        Self::WaitStream,
        Self::Streaming,
        Self::Stopped,
        Self::Listen,
        Self::Placeholder,
        Self::Waiting,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Off => "off",
            Self::Strings => "strings",
            Self::Status => "status",
            Self::Usb => "usb",
            Self::Subcommands => "subcommands",
            Self::WaitStream => "wait-stream",
            Self::Streaming => "streaming",
            Self::Stopped => "stopped",
            Self::Listen => "listen",
            Self::Placeholder => "placeholder",
            Self::Waiting => "waiting",
        }
    }
}

/// Why the handshake stopped: an open code. A code is never used again.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Encode, Decode)]
#[cbor(index_only)]
pub enum SwitchStop {
    /// A needed step got no reply after its tries.
    #[n(0)]
    NoReply,
    /// Every step was answered, but no full report came in 1 s.
    #[n(1)]
    NoStream,
    /// The device went away.
    #[n(2)]
    Detached,
}

impl SwitchStop {
    pub const ALL: [SwitchStop; 3] = [Self::NoReply, Self::NoStream, Self::Detached];

    pub const fn name(self) -> &'static str {
        match self {
            Self::NoReply => "no-reply",
            Self::NoStream => "no-stream",
            Self::Detached => "detached",
        }
    }
}

/// The reply to [`HostSwitch`]: the Switch host's record for the last
/// Switch Pro device. The counts are since its attach.
#[derive(Clone, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct HostSwitchReply {
    /// Not set after decoding: a state that this host does not know.
    #[n(0)]
    #[cbor(decode_with = "lenient")]
    pub state: Option<SwitchState>,
    /// Why the handshake stopped (`stopped` only).
    #[n(1)]
    #[cbor(decode_with = "lenient")]
    pub stop: Option<SwitchStop>,
    /// The step that the handshake is at, or where it stopped: `03 nn` the
    /// read of string `nn`, `00 00` the empty report, `80 cc` a USB
    /// command, `01 ii` a subcommand, `10 00` the rumble report, `30 00`
    /// the wait for the first full report; `81 01` the wait for the status
    /// reply (not sent since 2026-11-11). Not set: streaming, or no
    /// handshake.
    #[n(2)]
    pub step: Option<u16>,
    /// The handshakes that started since the attach (a stopped one starts
    /// again after 1 s, 3 at most). A wait (`waiting`) is not a new
    /// handshake.
    #[n(3)]
    #[cbor(default)]
    pub attempts: u8,
    /// The automatic handshake is on.
    #[n(4)]
    #[cbor(default)]
    pub auto: bool,
    /// The MAC address of the status reply `81 01`, in the order of its
    /// bytes.
    #[n(5)]
    #[cbor(with = "minicbor::bytes")]
    pub mac: Option<[u8; 6]>,
    /// The firmware version of the device info: major, minor.
    #[n(6)]
    #[cbor(with = "minicbor::bytes")]
    pub firmware: Option<[u8; 2]>,
    /// The controller type of the device info: 3 is a Pro Controller.
    #[n(7)]
    pub kind: Option<u8>,
    /// String 2 (the product), one byte for each UTF-16 unit (ASCII), at
    /// most 32 bytes.
    #[n(8)]
    pub product: Option<HostReport>,
    /// The full reports since the attach.
    #[n(9)]
    #[cbor(default)]
    pub reports: u32,
    /// The full reports in the last whole second; 0 when none came for a
    /// second.
    #[n(10)]
    #[cbor(default)]
    pub rate: u16,
    /// The times between two full reports over 50 ms while streaming.
    #[n(11)]
    #[cbor(default)]
    pub gaps: u32,
    /// The `0x30` reports too short to decode.
    #[n(12)]
    #[cbor(default)]
    pub bad: u32,
    /// When the last full report came, in ms since the boot.
    #[n(13)]
    pub last_ms: Option<u32>,
    /// The buttons of the last full report: bytes 3 to 5 as one
    /// little-endian value.
    #[n(14)]
    pub buttons: Option<u32>,
    /// The sticks of the last full report, calibrated: left X, Y, right X,
    /// Y, each -32767 to 32767, up and right positive. Empty: no report.
    #[n(15)]
    #[cbor(default)]
    pub sticks: List<i16, 4>,
    /// The same, raw 12-bit.
    #[n(16)]
    #[cbor(default)]
    pub raw_sticks: List<u16, 4>,
    /// The accelerometer of the latest IMU sample of the last full report,
    /// raw: X, Y, Z.
    #[n(17)]
    #[cbor(default)]
    pub accel: List<i16, 3>,
    /// The gyro of the same sample, raw: X, Y, Z.
    #[n(18)]
    #[cbor(default)]
    pub gyro: List<i16, 3>,
    /// Byte 2 of the last full report: the battery (high nibble) and the
    /// connection (low nibble).
    #[n(19)]
    pub battery: Option<u8>,
    /// Byte 1 of the last full report: its timer.
    #[n(20)]
    pub timer: Option<u8>,
    /// The controller's SPI stick calibration is valid and in use; else
    /// the centre default (0x800, 0x600 to each end).
    #[n(21)]
    #[cbor(default)]
    pub stick_cal: bool,
    /// The IMU factory calibration (SPI `0x6020`, 24 bytes), as read. The
    /// pad does not apply it.
    #[n(22)]
    #[cbor(with = "minicbor::bytes")]
    pub imu_cal: Option<[u8; 24]>,
    /// The rumble that the PC set last. Not set: neutral.
    #[n(23)]
    #[cbor(with = "minicbor::bytes")]
    pub rumble: Option<[u8; RUMBLE_LEN]>,
    /// The rumble reports (`0x10`) sent since the attach.
    #[n(24)]
    #[cbor(default)]
    pub rumbles: u32,
    /// The steps sent again after a timeout, since the attach.
    #[n(25)]
    #[cbor(default)]
    pub resends: u32,
    /// The OUT reports that the device did not take, since the attach.
    #[n(26)]
    #[cbor(default)]
    pub send_failures: u32,
    /// The relay (2026-11-08, M6 part 3 step 2a). Not set: a pad with no
    /// relay.
    #[n(27)]
    pub relay: Option<HostRelay>,
    /// The host port's attach trace since the boot (2026-11-09; the warm
    /// attach). Not set: a pad with no trace. Here, as `HostPortReply` is
    /// near the frame's limit.
    #[n(28)]
    pub trace: Option<HostTrace>,
}

/// The relay's part of [`HostSwitchReply`]: the setting, what core 0
/// sends, and the rumble that goes back to the controller.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Encode, Decode)]
#[cbor(map)]
pub struct HostRelay {
    /// The global `added`. Not set after decoding: a value that this host
    /// does not know.
    #[n(0)]
    #[cbor(decode_with = "lenient")]
    pub added: Option<Added>,
    /// The relay runs: `added` is relay and the pad is a Switch Pro
    /// Controller in this boot.
    #[n(1)]
    #[cbor(default)]
    pub active: bool,
    /// The last full report is younger than 100 ms: the pad sends copies.
    /// Else it sends neutral reports.
    #[n(2)]
    #[cbor(default)]
    pub fresh: bool,
    /// The age of the last full report given to the relay, in ms. Not
    /// set: none since the boot.
    #[n(3)]
    pub age_ms: Option<u32>,
    /// The copies of the controller's report that the pad sent.
    #[n(4)]
    #[cbor(default)]
    pub relayed: u32,
    /// The neutral reports that the pad sent in place of a copy.
    #[n(5)]
    #[cbor(default)]
    pub neutral: u32,
    /// The rumble changes that came from the PC and went to the
    /// controller.
    #[n(6)]
    #[cbor(default)]
    pub rumbles: u32,
    /// The PC's last rumble (8 bytes, as in a report `0x10`). Not set:
    /// neutral.
    #[n(7)]
    #[cbor(with = "minicbor::bytes")]
    pub rumble: Option<[u8; RUMBLE_LEN]>,
}

impl HostSwitchReply {
    /// No Switch Pro device: [`Default`] as a `const`, with the automatic
    /// handshake `auto`.
    pub const fn new(auto: bool) -> Self {
        Self {
            state: Some(SwitchState::Idle),
            stop: None,
            step: None,
            attempts: 0,
            auto,
            mac: None,
            firmware: None,
            kind: None,
            product: None,
            reports: 0,
            rate: 0,
            gaps: 0,
            bad: 0,
            last_ms: None,
            buttons: None,
            sticks: List::new(),
            raw_sticks: List::new(),
            accel: List::new(),
            gyro: List::new(),
            battery: None,
            timer: None,
            stick_cal: false,
            imu_cal: None,
            rumble: None,
            rumbles: 0,
            resends: 0,
            send_failures: 0,
            relay: None,
            trace: None,
        }
    }
}

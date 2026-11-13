//! The carried session (2026-11-09; design §10.3.4): the relay's restart
//! keeps the USB session of the device on the host port. No reset and no
//! enumeration after the restart. Since 2026-11-13 (finding M10a of the
//! merge round) each restart into the firmware does this: the relay's,
//! the menu's and the channel's. The Switch host's state does not depend
//! on the pad's mode, so the next boot's mode can be another. A BOOTSEL,
//! a flash, a factory reset, a crash and a power-up carry nothing.
//!
//! **Why.** A USB reset in a Switch session puts the 8BitDo Pro 3 receiver
//! into a state where it NAKs each data stage for about 8 s, until it
//! detaches by itself (the session end round). With no reset, the device
//! keeps its address and its configuration through the restart: the
//! restart's idle bus suspends it (USB 2.0 §7.1.7.6), and a resume wakes
//! it in the same state (§7.1.7.7).
//!
//! **Before the restart** the host task stops its polls, reads the data
//! toggles of its pipes, and writes the carry record into the hand-off
//! region (`restart.rs`), which the watchdog reset keeps. The frames go on
//! until the restart.
//!
//! **At the next boot** the host task reads the record once and clears it.
//! A warm attach then gets its resume and no reset. The task reads the
//! device descriptor on the old address ([`decide`]); with the carried
//! descriptor it uses the device at once, with the carried endpoints and
//! toggles, and the Switch host goes on with what it learned. Else the
//! task resets the port and enumerates as before.
//!
//! **Not valid:** after a power-up (any bytes: the magic, the version and
//! the CRC tell), after a boot with no hand-off record (a crash, a
//! power-up: `restart::take_carry`), and a second time (it is cleared once
//! read).
//!
//! Pure: no hardware types. The host tests include this file.

use crate::host_record::{Device, input_endpoint};
use padii_config::crc::Crc32;
use padii_identity::switch_pro::decode::DeviceInfo;
use padii_identity::switch_pro::host::Learned;
use padii_proto::HostAdoptFailure;
use padii_proto::host::{HostFailure, HostSpeed};
use padii_proto::host_trace::HostAnswer;

pub const MAGIC: u32 = u32::from_le_bytes(*b"PCCS");
/// The layout's version.
pub const VERSION: u8 = 1;
/// The room for the configuration descriptor. A Pro Controller's is 41
/// bytes (one HID interface, two endpoints); a longer one is not carried.
pub const CONFIG_ROOM: usize = 64;
/// The whole record, the CRC last.
pub const LEN: usize = 184;

/// The time limit of the check on the old address, for each stage. A
/// device that kept its address answers in a few frames.
pub const CHECK_MS: u64 = 200;
/// After a check with NAKs (the device holds the address, but is busy),
/// an input report must come in this time.
pub const DATA_MS: u32 = 300;

/// What the Switch host carries: what it learned, and its report counter.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SwitchCarry {
    pub learned: Learned,
    pub counter: u8,
}

/// The carry record.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Carry {
    /// When it was saved, in ms of the boot before.
    pub saved_ms: u32,
    /// The device address (1 to 127).
    pub address: u8,
    pub speed: HostSpeed,
    /// The device descriptor's fields: the check compares them.
    pub device: Device,
    /// The configuration descriptor (all `wTotalLength` bytes): the
    /// endpoints and the record's interfaces come from it, as after an
    /// enumeration.
    config: [u8; CONFIG_ROOM],
    config_len: u8,
    /// The data toggle of the next IN and OUT transaction (`true`: DATA1).
    pub in_data1: bool,
    pub out_data1: bool,
    pub switch: SwitchCarry,
}

impl Carry {
    /// The record of a session; `None` when the configuration descriptor
    /// does not fit [`CONFIG_ROOM`] or has no input endpoint, or the
    /// address is not a device's.
    #[allow(clippy::too_many_arguments, reason = "the record's fields, from the host task's state")]
    pub fn new(
        saved_ms: u32,
        address: u8,
        speed: HostSpeed,
        device: Device,
        config: &[u8],
        toggles: (bool, bool),
        switch: SwitchCarry,
    ) -> Option<Self> {
        let config_len = u8::try_from(config.len()).ok().filter(|&n| usize::from(n) <= CONFIG_ROOM)?;
        let mut room = [0u8; CONFIG_ROOM];
        room[..config.len()].copy_from_slice(config);
        let c = Self {
            saved_ms,
            address,
            speed,
            device,
            config: room,
            config_len,
            in_data1: toggles.0,
            out_data1: toggles.1,
            switch,
        };
        c.plausible().then_some(c)
    }

    /// The configuration descriptor.
    pub fn config(&self) -> &[u8] {
        self.config.get(..usize::from(self.config_len)).unwrap_or(&[])
    }

    /// The checks that the CRC cannot make: a record that a bug wrote, or
    /// a layout that a later build reads in another way.
    fn plausible(&self) -> bool {
        (1..=127).contains(&self.address)
            && matches!(self.device.max_packet0, 8 | 16 | 32 | 64)
            && usize::from(self.config_len) <= CONFIG_ROOM
            && usize::from(self.switch.learned.product_len) <= self.switch.learned.product.len()
            && input_endpoint(self.config()).is_some()
    }
}

// The layout, little-endian.
const ADDRESS: usize = 5;
const SPEED: usize = 6;
const TOGGLES: usize = 7;
const SAVED: usize = 8;
const DEVICE: usize = 12;
const CONFIG_LEN: usize = 22;
const CONFIG: usize = 23;
const FLAGS: usize = CONFIG + CONFIG_ROOM;
const COUNTER: usize = FLAGS + 1;
const MAC: usize = COUNTER + 1;
const INFO: usize = MAC + 6;
const IMU: usize = INFO + 9;
const STICK: usize = IMU + 24;
const PRODUCT_LEN: usize = STICK + 18;
const PRODUCT: usize = PRODUCT_LEN + 1;
const CRC: usize = LEN - 4;
const _: () = assert!(PRODUCT + 32 <= CRC, "the record does not fit LEN");

const HAS_MAC: u8 = 1;
const HAS_INFO: u8 = 2;
const HAS_IMU: u8 = 4;
const HAS_STICK: u8 = 8;
const IN_DATA1: u8 = 1;
const OUT_DATA1: u8 = 2;

/// Writes `c` into `out`.
pub fn write(c: &Carry, out: &mut [u8; LEN]) {
    out.fill(0);
    out[0..4].copy_from_slice(&MAGIC.to_le_bytes());
    out[4] = VERSION;
    out[ADDRESS] = c.address;
    out[SPEED] = match c.speed {
        HostSpeed::Full => 0,
        HostSpeed::Low => 1,
    };
    out[TOGGLES] = if c.in_data1 { IN_DATA1 } else { 0 } | if c.out_data1 { OUT_DATA1 } else { 0 };
    out[SAVED..SAVED + 4].copy_from_slice(&c.saved_ms.to_le_bytes());
    let d = &c.device;
    out[DEVICE..DEVICE + 2].copy_from_slice(&d.bcd_usb.to_le_bytes());
    out[DEVICE + 2] = d.class;
    out[DEVICE + 3] = d.subclass;
    out[DEVICE + 4] = d.protocol;
    out[DEVICE + 5] = d.max_packet0;
    out[DEVICE + 6..DEVICE + 8].copy_from_slice(&d.vid.to_le_bytes());
    out[DEVICE + 8..DEVICE + 10].copy_from_slice(&d.pid.to_le_bytes());
    out[CONFIG_LEN] = c.config_len;
    out[CONFIG..CONFIG + CONFIG_ROOM].copy_from_slice(&c.config);
    let l = &c.switch.learned;
    let mut flags = 0;
    if let Some(mac) = l.mac {
        flags |= HAS_MAC;
        out[MAC..MAC + 6].copy_from_slice(&mac);
    }
    if let Some(i) = l.info {
        flags |= HAS_INFO;
        out[INFO..INFO + 2].copy_from_slice(&i.firmware);
        out[INFO + 2] = i.kind;
        out[INFO + 3..INFO + 9].copy_from_slice(&i.mac);
    }
    if let Some(imu) = l.imu_cal {
        flags |= HAS_IMU;
        out[IMU..IMU + 24].copy_from_slice(&imu);
    }
    if let Some(s) = l.stick_cal_raw {
        flags |= HAS_STICK;
        out[STICK..STICK + 18].copy_from_slice(&s);
    }
    out[FLAGS] = flags;
    out[COUNTER] = c.switch.counter;
    out[PRODUCT_LEN] = l.product_len;
    out[PRODUCT..PRODUCT + 32].copy_from_slice(&l.product);
    let crc = crc(&out[..CRC]);
    out[CRC..].copy_from_slice(&crc.to_le_bytes());
}

/// The record in `rec`, if it checks (magic, version, CRC, and the
/// fields): after a power-up the RAM holds any bytes.
pub fn read(rec: &[u8; LEN]) -> Option<Carry> {
    if u32::from_le_bytes([rec[0], rec[1], rec[2], rec[3]]) != MAGIC || rec[4] != VERSION {
        return None;
    }
    if u32::from_le_bytes([rec[CRC], rec[CRC + 1], rec[CRC + 2], rec[CRC + 3]]) != crc(&rec[..CRC]) {
        return None;
    }
    let speed = match rec[SPEED] {
        0 => HostSpeed::Full,
        1 => HostSpeed::Low,
        _ => return None,
    };
    let u16_at = |at: usize| u16::from_le_bytes([rec[at], rec[at + 1]]);
    let device = Device {
        bcd_usb: u16_at(DEVICE),
        class: rec[DEVICE + 2],
        subclass: rec[DEVICE + 3],
        protocol: rec[DEVICE + 4],
        max_packet0: rec[DEVICE + 5],
        vid: u16_at(DEVICE + 6),
        pid: u16_at(DEVICE + 8),
    };
    let bytes = |at: usize, n: usize| rec.get(at..at + n);
    let flags = rec[FLAGS];
    let has = |bit: u8| flags & bit != 0;
    let info = match bytes(INFO, 9) {
        Some(b) if has(HAS_INFO) => {
            Some(DeviceInfo { firmware: [b[0], b[1]], kind: b[2], mac: b[3..9].try_into().ok()? })
        }
        _ => None,
    };
    let mut product = [0u8; 32];
    product.copy_from_slice(bytes(PRODUCT, 32)?);
    let learned = Learned {
        mac: if has(HAS_MAC) { bytes(MAC, 6)?.try_into().ok() } else { None },
        info,
        imu_cal: if has(HAS_IMU) { bytes(IMU, 24)?.try_into().ok() } else { None },
        stick_cal: None,
        stick_cal_raw: if has(HAS_STICK) { bytes(STICK, 18)?.try_into().ok() } else { None },
        product,
        product_len: rec[PRODUCT_LEN],
    };
    let mut config = [0u8; CONFIG_ROOM];
    config.copy_from_slice(bytes(CONFIG, CONFIG_ROOM)?);
    let c = Carry {
        saved_ms: u32::from_le_bytes([rec[SAVED], rec[SAVED + 1], rec[SAVED + 2], rec[SAVED + 3]]),
        address: rec[ADDRESS],
        speed,
        device,
        config,
        config_len: rec[CONFIG_LEN],
        in_data1: rec[TOGGLES] & IN_DATA1 != 0,
        out_data1: rec[TOGGLES] & OUT_DATA1 != 0,
        switch: SwitchCarry { learned, counter: rec[COUNTER] },
    };
    c.plausible().then_some(c)
}

fn crc(bytes: &[u8]) -> u32 {
    let mut c = Crc32::new();
    c.update(bytes);
    c.finish()
}

/// Can the attach of `speed` carry the session on? `kept`: the driver
/// resumed the device and did not reset it (a warm attach). `None`: yes;
/// else why not (the driver reset the port, or the caller does).
pub fn attach_check(c: &Carry, kept: bool, speed: HostSpeed) -> Option<HostAdoptFailure> {
    if !kept {
        Some(HostAdoptFailure::Cold)
    } else if speed != c.speed {
        Some(HostAdoptFailure::Speed)
    } else {
        None
    }
}

/// What the check on the old address decides.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Adopt {
    /// The device answered with the carried descriptor: use it.
    Yes,
    /// The device NAKed the check until its limit: it holds the address
    /// (a device at address 0 does not answer there), but is busy. Use
    /// it if an input report comes in [`DATA_MS`].
    OnTrial,
    /// Reset the port and enumerate.
    No(HostAdoptFailure),
}

/// The decision after the check, a read of the device descriptor (18
/// bytes) on the carried address: what came, or the failure and the last
/// answer.
pub fn decide(c: &Carry, check: Result<&[u8], (HostFailure, Option<HostAnswer>)>) -> Adopt {
    match check {
        Ok(bytes) => match Device::parse(bytes) {
            Some(d) if d == c.device => Adopt::Yes,
            Some(_) | None => Adopt::No(HostAdoptFailure::OtherDevice),
        },
        Err((HostFailure::Timeout, Some(HostAnswer::Nak))) => Adopt::OnTrial,
        Err(_) => Adopt::No(HostAdoptFailure::Check),
    }
}

/// What the polls of an adopted session show.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Watched {
    /// The first input report came.
    FirstReport,
    /// On trial, no input report came in time.
    NoData,
}

/// The watch of an adopted session's first polls.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Watch {
    /// On trial: the time (ms) by which an input report must come.
    deadline: Option<u32>,
    reported: bool,
}

impl Watch {
    /// The watch from `now` (ms); `on_trial`: [`Adopt::OnTrial`].
    pub const fn new(now: u32, on_trial: bool) -> Self {
        Self { deadline: if on_trial { Some(now.wrapping_add(DATA_MS)) } else { None }, reported: false }
    }

    /// A poll at `now`: `data`, it gave an input report.
    pub fn poll(&mut self, data: bool, now: u32) -> Option<Watched> {
        if data && !self.reported {
            self.reported = true;
            self.deadline = None;
            return Some(Watched::FirstReport);
        }
        let d = self.deadline?;
        // Wrapping "now is at or after d".
        if (now.wrapping_sub(d) as i32) >= 0 {
            self.deadline = None;
            return Some(Watched::NoData);
        }
        None
    }
}

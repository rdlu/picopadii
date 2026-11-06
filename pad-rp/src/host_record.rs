//! The host port's record (M6, 2026-11-06; hard parts §9.1): what the
//! pad saw on its USB host port since the boot, as the channel's
//! `HostPortReply` (`padctl host`).
//!
//! Pure: no hardware types, so the host tests check the descriptor parse
//! and the counts. The host task (`host_port.rs`, core 1) calls
//! [`Record::attach`], then [`Record::enumerated`] or [`Record::failed`],
//! then [`Record::detach`]; and [`Record::tick`] each keep-alive frame.

use pad_proto::host::{HostFailure, HostInterface, HostPortReply, HostSpeed, MAX_HOST_INTERFACES};
use pad_proto::list::List;

/// `bDescriptorType` of a configuration descriptor (USB 2.0 §9.4, table
/// 9-5).
pub const CONFIGURATION: u8 = 2;
/// `bDescriptorType` of an interface descriptor.
pub const INTERFACE: u8 = 4;
/// The length of a configuration and of an interface descriptor
/// (USB 2.0 §9.6.3, §9.6.5).
const DESCRIPTOR_LEN: usize = 9;

/// The fields of a device descriptor that the record keeps (USB 2.0
/// §9.6.1). The host stack parses the 18 bytes; the host tests make one
/// from a capture with [`Device::parse`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Device {
    pub bcd_usb: u16,
    pub class: u8,
    pub subclass: u8,
    pub protocol: u8,
    pub max_packet0: u8,
    pub vid: u16,
    pub pid: u16,
}

impl Device {
    /// The fields of a device descriptor's 18 bytes; `None` when the
    /// bytes are not one (a short length or another type).
    #[allow(dead_code, reason = "the host tests read captures with it; the firmware has the host stack's parse")]
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let d: &[u8; 18] = bytes.get(..18)?.try_into().ok()?;
        if usize::from(d[0]) < 18 || d[1] != 1 {
            return None;
        }
        Some(Self {
            bcd_usb: u16::from_le_bytes([d[2], d[3]]),
            class: d[4],
            subclass: d[5],
            protocol: d[6],
            max_packet0: d[7],
            vid: u16::from_le_bytes([d[8], d[9]]),
            pid: u16::from_le_bytes([d[10], d[11]]),
        })
    }
}

/// What a configuration descriptor says: `wTotalLength` and the
/// interfaces of alternate setting 0, the first [`MAX_HOST_INTERFACES`].
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Config {
    pub total_len: u16,
    pub interfaces: List<HostInterface, MAX_HOST_INTERFACES>,
}

/// Reads a whole configuration descriptor and the descriptors after it
/// (USB 2.0 §9.4.3): `bytes` is what the device sent, `wTotalLength`
/// bytes. Each descriptor's `bLength` must be 2 or more and end inside
/// `wTotalLength`; the first must be a configuration descriptor.
pub fn parse_config(bytes: &[u8]) -> Result<Config, HostFailure> {
    let head = bytes.get(..DESCRIPTOR_LEN).ok_or(HostFailure::BadDescriptor)?;
    if usize::from(head[0]) < DESCRIPTOR_LEN || head[1] != CONFIGURATION {
        return Err(HostFailure::BadDescriptor);
    }
    let total_len = u16::from_le_bytes([head[2], head[3]]);
    let all = bytes.get(..usize::from(total_len)).ok_or(HostFailure::BadDescriptor)?;
    let mut interfaces = List::new();
    let mut at = 0;
    while at < all.len() {
        let rest = &all[at..];
        let len = usize::from(rest[0]);
        if len < 2 || len > rest.len() {
            return Err(HostFailure::BadDescriptor);
        }
        let d = &rest[..len];
        if d[1] == INTERFACE {
            if len < DESCRIPTOR_LEN {
                return Err(HostFailure::BadDescriptor);
            }
            // Alternate setting 0 only: the others repeat the number.
            if d[3] == 0 && !interfaces.is_full() {
                let i = HostInterface { number: d[2], class: d[5], subclass: d[6], protocol: d[7] };
                // Not full: checked above.
                let _ = interfaces.push(i);
            }
        }
        at += len;
    }
    Ok(Config { total_len, interfaces })
}

/// The record: the reply, kept up to date.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Record {
    reply: HostPortReply,
}

impl Default for Record {
    fn default() -> Self {
        Self::new()
    }
}

impl Record {
    /// No device since the boot.
    pub const fn new() -> Self {
        Self { reply: HostPortReply::new() }
    }

    /// A device came: a new last device, with its speed only so far.
    pub fn attach(&mut self, speed: HostSpeed) {
        let r = &mut self.reply;
        r.attaches = r.attaches.saturating_add(1);
        *r = HostPortReply {
            attached: true,
            speed: Some(speed),
            interfaces: List::new(),
            vid: None,
            pid: None,
            class: None,
            subclass: None,
            protocol: None,
            bcd_usb: None,
            max_packet0: None,
            config_len: None,
            ..r.clone()
        };
    }

    /// The enumeration of the attached device worked: its device
    /// descriptor's fields and its configuration descriptor (all
    /// `wTotalLength` bytes). A configuration descriptor that does not
    /// parse counts as a failure, with the device's fields kept.
    pub fn enumerated(&mut self, device: &Device, config: &[u8]) -> Result<(), HostFailure> {
        let r = &mut self.reply;
        r.vid = Some(device.vid);
        r.pid = Some(device.pid);
        r.class = Some(device.class);
        r.subclass = Some(device.subclass);
        r.protocol = Some(device.protocol);
        r.bcd_usb = Some(device.bcd_usb);
        r.max_packet0 = Some(device.max_packet0);
        match parse_config(config) {
            Ok(c) => {
                r.config_len = Some(c.total_len);
                r.interfaces = c.interfaces;
                r.enumerated = r.enumerated.saturating_add(1);
                Ok(())
            }
            Err(f) => {
                self.failed(f);
                Err(f)
            }
        }
    }

    /// The enumeration of the attached device failed.
    pub fn failed(&mut self, failure: HostFailure) {
        let r = &mut self.reply;
        r.failures = r.failures.saturating_add(1);
        r.last_failure = Some(failure);
    }

    /// The device went away. Its fields stay until the next attach.
    pub fn detach(&mut self) {
        let r = &mut self.reply;
        if r.attached {
            r.attached = false;
            r.detaches = r.detaches.saturating_add(1);
        }
    }

    /// The time in µs between two keep-alive ticks of the host task.
    pub fn tick(&mut self, gap_us: u32) {
        let r = &mut self.reply;
        r.longest_gap_us = Some(r.longest_gap_us.map_or(gap_us, |m| m.max(gap_us)));
    }

    pub fn reply(&self) -> &HostPortReply {
        &self.reply
    }
}

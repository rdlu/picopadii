//! A USB device and its interfaces, as data.
//!
//! String indexes follow the order in which the glue allocates them:
//! 1 manufacturer, 2 product, 3 serial, then one per interface string in
//! interface order. An empty serial means none: `iSerialNumber` is 0, and
//! index 3 stays unused.

/// The device descriptor fields that an identity chooses.
#[derive(Clone, Copy, Debug)]
pub struct Device {
    /// `bcdUSB`.
    pub usb_version: u16,
    pub class: u8,
    pub subclass: u8,
    pub protocol: u8,
    pub max_packet_size_0: u8,
    pub vendor_id: u16,
    pub product_id: u16,
    /// `bcdDevice`.
    pub release: u16,
    pub manufacturer: &'static str,
    pub product: &'static str,
    /// Empty for no serial number.
    pub serial: &'static str,
    pub max_power_ma: u16,
    pub self_powered: bool,
    pub remote_wakeup: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EndpointKind {
    Interrupt,
    Bulk,
}

#[derive(Clone, Copy, Debug)]
pub struct Endpoint {
    /// The address with the direction bit: `0x81` is IN 1, `0x02` is OUT 2.
    pub address: u8,
    pub kind: EndpointKind,
    pub max_packet_size: u16,
    /// `bInterval`, in frames (ms at full speed).
    pub interval: u8,
}

impl Endpoint {
    pub const fn is_in(&self) -> bool {
        self.address & 0x80 != 0
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Interface {
    pub class: u8,
    pub subclass: u8,
    pub protocol: u8,
    pub string: Option<&'static str>,
    /// Class-specific descriptors that come after the interface
    /// descriptor: `(bDescriptorType, the bytes after the type)`.
    pub class_descriptors: &'static [(u8, &'static [u8])],
    pub endpoints: &'static [Endpoint],
}

/// One identity's device and interfaces.
#[derive(Clone, Copy, Debug)]
pub struct Descriptors {
    pub device: Device,
    pub interfaces: &'static [Interface],
    /// The Microsoft OS 2.0 descriptor set, in the identities with the
    /// channel's vendor interface ([`crate::channel`]); the BOS then has
    /// its platform capability ([`Self::write_bos`]).
    pub ms_os_20: Option<&'static [u8]>,
    /// The BOS has the WebUSB platform capability
    /// ([`crate::config::webusb_platform_capability`]): the config
    /// identity only.
    pub webusb: bool,
    /// Each interface comes after its own interface association
    /// descriptor (IAD), a function of one interface with the
    /// interface's class: the Switch 2 Pro identity. The device class is
    /// then `EF/02/01` (the IAD ECN; embassy-usb asserts it).
    pub iads: bool,
}

impl Descriptors {
    /// The 18-byte device descriptor.
    pub fn device_descriptor(&self) -> [u8; 18] {
        let d = &self.device;
        let [usb_lo, usb_hi] = d.usb_version.to_le_bytes();
        let [vid_lo, vid_hi] = d.vendor_id.to_le_bytes();
        let [pid_lo, pid_hi] = d.product_id.to_le_bytes();
        let [rel_lo, rel_hi] = d.release.to_le_bytes();
        [
            18,
            0x01,
            usb_lo,
            usb_hi,
            d.class,
            d.subclass,
            d.protocol,
            d.max_packet_size_0,
            vid_lo,
            vid_hi,
            pid_lo,
            pid_hi,
            rel_lo,
            rel_hi,
            1,
            2,
            if d.serial.is_empty() { 0 } else { 3 },
            1,
        ]
    }

    /// The string of the interface that has string index `index`, in the
    /// numbering of the module comment.
    pub fn interface_string(&self, index: u8) -> Option<&'static str> {
        let n = index.checked_sub(4)? as usize;
        self.interfaces.iter().filter_map(|i| i.string).nth(n)
    }

    /// Writes the full configuration descriptor into `out` and returns its
    /// length, or `None` if `out` is too small.
    pub fn write_config(&self, out: &mut [u8]) -> Option<usize> {
        let mut w = Writer { out, len: 0 };
        let d = &self.device;
        let attributes = 0x80 | if d.self_powered { 0x40 } else { 0 } | if d.remote_wakeup { 0x20 } else { 0 };
        // wTotalLength is patched at the end.
        w.put(&[9, 0x02, 0, 0, self.interfaces.len() as u8, 1, 0, attributes, (d.max_power_ma / 2) as u8])?;
        let mut next_string = 4u8;
        for (n, i) in self.interfaces.iter().enumerate() {
            let string = match i.string {
                Some(_) => {
                    next_string += 1;
                    next_string - 1
                }
                None => 0,
            };
            if self.iads {
                w.put(&[8, 0x0B, n as u8, 1, i.class, i.subclass, i.protocol, 0])?;
            }
            w.put(&[9, 0x04, n as u8, 0, i.endpoints.len() as u8, i.class, i.subclass, i.protocol, string])?;
            for (kind, body) in i.class_descriptors {
                w.put(&[body.len() as u8 + 2, *kind])?;
                w.put(body)?;
            }
            for e in i.endpoints {
                let kind = match e.kind {
                    EndpointKind::Bulk => 0x02,
                    EndpointKind::Interrupt => 0x03,
                };
                let [mps_lo, mps_hi] = e.max_packet_size.to_le_bytes();
                w.put(&[7, 0x05, e.address, kind, mps_lo, mps_hi, e.interval])?;
            }
        }
        let len = w.len;
        let [lo, hi] = (len as u16).to_le_bytes();
        w.out[2] = lo;
        w.out[3] = hi;
        Some(len)
    }
}

impl Descriptors {
    /// The BOS descriptor as the firmware serves it (embassy-usb writes
    /// the same bytes): the header, the USB 2.0 extension (no LPM), with
    /// an MS OS 2.0 set its platform capability, and then the WebUSB
    /// platform capability if [`Self::webusb`]. `None` if `out` is too
    /// small.
    pub fn write_bos(&self, out: &mut [u8]) -> Option<usize> {
        let mut w = Writer { out, len: 0 };
        let caps = 1 + u8::from(self.ms_os_20.is_some()) + u8::from(self.webusb);
        w.put(&[5, 0x0F, 0, 0, caps])?;
        w.put(&[7, 0x10, 0x02, 0, 0, 0, 0])?;
        if let Some(set) = self.ms_os_20 {
            let body = crate::channel::bos_platform_capability(set.len());
            w.put(&[3 + body.len() as u8, 0x10, crate::channel::CAPABILITY_PLATFORM])?;
            w.put(&body)?;
        }
        if self.webusb {
            let body = crate::config::webusb_platform_capability();
            w.put(&[3 + body.len() as u8, 0x10, crate::channel::CAPABILITY_PLATFORM])?;
            w.put(&body)?;
        }
        let len = w.len;
        let [lo, hi] = (len as u16).to_le_bytes();
        w.out[2] = lo;
        w.out[3] = hi;
        Some(len)
    }

    /// The index of the channel's vendor interface, if this identity has
    /// it.
    pub fn channel_interface(&self) -> Option<usize> {
        self.interfaces.iter().position(|i| {
            (i.class, i.subclass, i.protocol)
                == (crate::channel::CLASS, crate::channel::SUBCLASS, crate::channel::PROTOCOL)
        })
    }
}

struct Writer<'a> {
    out: &'a mut [u8],
    len: usize,
}

impl Writer<'_> {
    fn put(&mut self, bytes: &[u8]) -> Option<()> {
        let end = self.len + bytes.len();
        self.out.get_mut(self.len..end)?.copy_from_slice(bytes);
        self.len = end;
        Some(())
    }
}

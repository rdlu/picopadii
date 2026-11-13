//! The EP0 dispatcher: a setup packet in, a reply out. No kernel.
//!
//! `dummy_hcd` answers SET_ADDRESS, and the feature and status requests
//! that it knows, by itself; the rest come here.

use padii_identity::{Descriptors, hid};

/// A setup packet (`struct usb_ctrlrequest`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Setup {
    pub request_type: u8,
    pub request: u8,
    pub value: u16,
    pub index: u16,
    pub length: u16,
}

impl Setup {
    pub fn parse(b: &[u8]) -> Option<Self> {
        let b: &[u8; 8] = b.get(..8)?.try_into().ok()?;
        Some(Self {
            request_type: b[0],
            request: b[1],
            value: u16::from_le_bytes([b[2], b[3]]),
            index: u16::from_le_bytes([b[4], b[5]]),
            length: u16::from_le_bytes([b[6], b[7]]),
        })
    }

    /// True if the reply is a data stage to the host (EP0 write). An IN
    /// request with no data is acked like an OUT one, as `raw_gadget`
    /// expects.
    pub fn is_in(&self) -> bool {
        self.request_type & 0x80 != 0 && self.length > 0
    }
}

/// What to do with a setup packet.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Reply {
    /// Send these bytes (already cut to `wLength`).
    Data(Vec<u8>),
    /// Ack the status stage (or read and drop an OUT data stage).
    Ack,
    Stall,
    /// SET_CONFIGURATION: enable the endpoints for this value (0 is
    /// unconfigured), then ack.
    Configure(u8),
}

// Standard requests.
const GET_STATUS: u8 = 0x00;
const GET_DESCRIPTOR: u8 = 0x06;
const GET_CONFIGURATION: u8 = 0x08;
const SET_CONFIGURATION: u8 = 0x09;
const GET_INTERFACE: u8 = 0x0A;
const SET_INTERFACE: u8 = 0x0B;

// Descriptor types.
const DT_DEVICE: u8 = 0x01;
const DT_CONFIG: u8 = 0x02;
const DT_STRING: u8 = 0x03;
const DT_BOS: u8 = 0x0F;

/// US English, the only language.
const LANG_EN_US: u16 = 0x0409;

/// The EP0 view of one identity.
pub struct Ep0 {
    descriptors: Descriptors,
    /// The configuration descriptor as served, endpoint addresses patched.
    config: Vec<u8>,
    /// The replies to vendor IN requests to an interface, by `bRequest`,
    /// `wValue` and `wIndex`; `None` stalls them.
    vendor_in: Option<VendorIn>,
    /// The report descriptor of interface 0, for a HID identity.
    hid_report: Option<&'static [u8]>,
    /// The replies to GET_REPORT of a feature report, by report ID.
    feature_in: Option<FeatureIn>,
}

/// An identity's vendor IN requests to an interface: `bRequest`, `wValue`,
/// `wIndex` to the reply, or `None` to stall.
pub type VendorIn = fn(u8, u16, u16) -> Option<&'static [u8]>;

/// An identity's feature reports (HID 1.11 §7.2.1, report type 3): the
/// report ID to the reply, or `None` to stall.
pub type FeatureIn = fn(u8) -> Option<Vec<u8>>;

impl Ep0 {
    pub fn new(descriptors: Descriptors, config: Vec<u8>) -> Self {
        Self { descriptors, config, vendor_in: None, hid_report: None, feature_in: None }
    }

    /// Makes interface 0 a HID interface with this report descriptor: it
    /// answers GET_DESCRIPTOR for the HID and report descriptors (HID 1.11
    /// §7.1) and the class requests that usbhid sends (§7.2): SET_IDLE,
    /// SET_PROTOCOL and SET_REPORT are acked, GET_IDLE gives 0 (report on
    /// change only), GET_PROTOCOL 1 (report protocol), GET_REPORT stalls.
    pub fn with_hid_report(mut self, report_descriptor: &'static [u8]) -> Self {
        self.hid_report = Some(report_descriptor);
        self
    }

    /// Answers GET_REPORT of a feature report (the PS3's 0xF2 and 0xF5,
    /// which hid-sony reads before it takes the pad).
    pub fn with_feature_in(mut self, feature_in: FeatureIn) -> Self {
        self.feature_in = Some(feature_in);
        self
    }

    /// Answers vendor IN requests to an interface, such as the XInput
    /// capabilities request that xpad sends when the pad opens
    /// (`0xC1 0x01 0x0100`, 20 bytes; see [`Self::handle`]).
    pub fn with_vendor_in(mut self, vendor_in: VendorIn) -> Self {
        self.vendor_in = Some(vendor_in);
        self
    }

    /// The configuration descriptor as served.
    pub fn config(&self) -> &[u8] {
        &self.config
    }

    /// The string for a string index, in the order of
    /// [`padii_identity::descriptors`]: 1 manufacturer, 2 product, 3 serial,
    /// then one per interface string.
    pub fn string(&self, index: u8) -> Option<&'static str> {
        let d = &self.descriptors.device;
        match index {
            1 => Some(d.manufacturer),
            2 => Some(d.product),
            3 => Some(d.serial).filter(|s| !s.is_empty()),
            n => self.descriptors.interfaces.iter().filter_map(|i| i.string).nth(n.checked_sub(4)? as usize),
        }
    }

    /// The reply to `s` while the device is in `configuration`.
    pub fn handle(&self, s: &Setup, configuration: u8) -> Reply {
        let kind = s.request_type & 0x60;
        let recipient = s.request_type & 0x1F;
        let reply = match (kind, s.request) {
            (0x00, GET_DESCRIPTOR) if s.request_type == 0x81 && self.hid_report.is_some() && s.index == 0 => {
                self.hid_descriptor(s.value)
            }
            (0x00, GET_DESCRIPTOR) if s.request_type & 0x80 != 0 => self.descriptor(s.value),
            (0x00, GET_CONFIGURATION) => Reply::Data(vec![configuration]),
            (0x00, SET_CONFIGURATION) if s.value <= 1 => Reply::Configure(s.value as u8),
            (0x00, GET_INTERFACE) if self.has_interface(s.index) => Reply::Data(vec![0]),
            (0x00, SET_INTERFACE) if self.has_interface(s.index) && s.value == 0 => Reply::Ack,
            (0x00, GET_STATUS) => match recipient {
                0 => {
                    let d = &self.descriptors.device;
                    Reply::Data(vec![d.self_powered as u8, 0])
                }
                1 | 2 => Reply::Data(vec![0, 0]),
                _ => Reply::Stall,
            },
            // MS OS 2.0 (HID and keyboard, with the vendor interface): the
            // descriptor set that binds WinUSB to the vendor interface.
            (0x40, code)
                if s.request_type == 0xC0
                    && code == padii_identity::channel::MS_OS_20_VENDOR_CODE
                    && s.index == padii_identity::channel::MS_OS_20_DESCRIPTOR_INDEX
                    && self.descriptors.ms_os_20.is_some() =>
            {
                Reply::Data(self.descriptors.ms_os_20.unwrap_or_default().to_vec())
            }
            // The identity's own requests: for XInput, the capabilities
            // (xpad asks for the input ones on open), as the firmware
            // answers them.
            (0x40, _) if s.request_type == 0xC1 => match self.vendor_in.and_then(|f| f(s.request, s.value, s.index)) {
                Some(reply) => Reply::Data(reply.to_vec()),
                None => Reply::Stall,
            },
            (0x20, _) if recipient == 1 && s.index == 0 && self.hid_report.is_some() => {
                match (s.request_type & 0x80 != 0, s.request) {
                    (false, hid::SET_IDLE | hid::SET_PROTOCOL | hid::SET_REPORT) => Reply::Ack,
                    (true, hid::GET_IDLE) => Reply::Data(vec![0]),
                    (true, hid::GET_PROTOCOL) => Reply::Data(vec![1]),
                    (true, hid::GET_REPORT) if s.value >> 8 == 3 => {
                        match self.feature_in.and_then(|f| f(s.value as u8)) {
                            Some(reply) => Reply::Data(reply),
                            None => Reply::Stall,
                        }
                    }
                    _ => Reply::Stall,
                }
            }
            _ => Reply::Stall,
        };
        match reply {
            Reply::Data(mut d) => {
                d.truncate(s.length as usize);
                Reply::Data(d)
            }
            r => r,
        }
    }

    fn has_interface(&self, index: u16) -> bool {
        (index as usize) < self.descriptors.interfaces.len()
    }

    /// GET_DESCRIPTOR to interface 0 of a HID identity: the report
    /// descriptor, or the HID descriptor as it is in the configuration.
    fn hid_descriptor(&self, value: u16) -> Reply {
        let [_, kind] = value.to_le_bytes();
        match kind {
            hid::DT_REPORT => Reply::Data(self.hid_report.unwrap_or_default().to_vec()),
            hid::DT_HID => {
                let mut at = 0;
                while at + 1 < self.config.len() && self.config[at] != 0 {
                    let len = self.config[at] as usize;
                    if self.config[at + 1] == hid::DT_HID {
                        return Reply::Data(self.config[at..at + len].to_vec());
                    }
                    at += len;
                }
                Reply::Stall
            }
            _ => Reply::Stall,
        }
    }

    fn descriptor(&self, value: u16) -> Reply {
        let [index, kind] = value.to_le_bytes();
        match (kind, index) {
            (DT_DEVICE, 0) => Reply::Data(self.descriptors.device_descriptor().to_vec()),
            (DT_CONFIG, 0) => Reply::Data(self.config.clone()),
            // USB 2.1 (bcdUSB 0x0210, the identities with MS OS 2.0).
            (DT_BOS, 0) => {
                let mut b = [0u8; 64];
                match self.descriptors.write_bos(&mut b) {
                    Some(n) => Reply::Data(b[..n].to_vec()),
                    None => Reply::Stall,
                }
            }
            (DT_STRING, 0) => Reply::Data(vec![4, DT_STRING, LANG_EN_US as u8, (LANG_EN_US >> 8) as u8]),
            (DT_STRING, n) => match self.string(n) {
                Some(s) => Reply::Data(string_descriptor(s)),
                None => Reply::Stall,
            },
            // Device qualifier and the rest: a full-speed-only device stalls.
            _ => Reply::Stall,
        }
    }
}

/// A string descriptor: UTF-16LE, cut at 126 code units to fit `bLength`.
pub fn string_descriptor(s: &str) -> Vec<u8> {
    let units: Vec<u16> = s.encode_utf16().take(126).collect();
    let mut out = vec![(2 + 2 * units.len()) as u8, DT_STRING];
    for u in units {
        out.extend_from_slice(&u.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use padii_identity::xinput::DESCRIPTORS;

    fn ep0() -> Ep0 {
        let mut config = [0u8; 512];
        let n = DESCRIPTORS.write_config(&mut config).unwrap();
        Ep0::new(DESCRIPTORS, config[..n].to_vec()).with_vendor_in(padii_identity::xinput::capabilities)
    }

    fn setup(bytes: [u8; 8]) -> Setup {
        Setup::parse(&bytes).unwrap()
    }

    fn data(r: Reply) -> Vec<u8> {
        match r {
            Reply::Data(d) => d,
            other => panic!("expected data, got {other:?}"),
        }
    }

    #[test]
    fn parse_setup() {
        let s = setup([0x80, 0x06, 0x00, 0x01, 0x00, 0x00, 0x40, 0x00]);
        assert_eq!(s, Setup { request_type: 0x80, request: 0x06, value: 0x0100, index: 0, length: 64 });
        assert!(s.is_in());
        assert!(!setup([0x00, 0x09, 1, 0, 0, 0, 0, 0]).is_in());
        assert_eq!(Setup::parse(&[0; 7]), None);
    }

    #[test]
    fn device_descriptor_whole_and_first_8() {
        let e = ep0();
        let d = data(e.handle(&setup([0x80, 0x06, 0x00, 0x01, 0, 0, 0x40, 0]), 0));
        assert_eq!(d, DESCRIPTORS.device_descriptor());
        assert_eq!(&d[8..12], &[0x5E, 0x04, 0x8E, 0x02]);
        let d = data(e.handle(&setup([0x80, 0x06, 0x00, 0x01, 0, 0, 0x08, 0]), 0));
        assert_eq!(d.len(), 8);
    }

    #[test]
    fn config_descriptor_header_then_whole() {
        let e = ep0();
        let head = data(e.handle(&setup([0x80, 0x06, 0x00, 0x02, 0, 0, 9, 0]), 0));
        assert_eq!(head.len(), 9);
        let total = u16::from_le_bytes([head[2], head[3]]);
        assert_eq!(total as usize, e.config().len());
        let whole = data(e.handle(&setup([0x80, 0x06, 0x00, 0x02, 0, 0, 0xFF, 0xFF]), 0));
        assert_eq!(whole, e.config());
        assert_eq!(whole[4], 4, "the capture's four, no vendor interface");
    }

    #[test]
    fn strings() {
        let e = ep0();
        let langs = data(e.handle(&setup([0x80, 0x06, 0x00, 0x03, 0, 0, 0xFF, 0]), 0));
        assert_eq!(langs, [4, 3, 0x09, 0x04]);
        let product = data(e.handle(&setup([0x80, 0x06, 0x02, 0x03, 0x09, 0x04, 0xFF, 0]), 0));
        assert_eq!(product, string_descriptor("Controller"));
        assert_eq!(product[..4], [22, 3, b'C', 0]);
        let maker = data(e.handle(&setup([0x80, 0x06, 0x01, 0x03, 0x09, 0x04, 0xFF, 0]), 0));
        assert_eq!(maker[2..4], [0xA9, 0x00], "the copyright sign is one UTF-16 unit");
        // Index 4 is the XSM3 interface string.
        let xsm3 = data(e.handle(&setup([0x80, 0x06, 0x04, 0x03, 0x09, 0x04, 0xFF, 0]), 0));
        assert_eq!(xsm3, string_descriptor(DESCRIPTORS.interfaces[3].string.unwrap()));
        // Index 3 is the serial number: the passive mark.
        let serial = data(e.handle(&setup([0x80, 0x06, 0x03, 0x03, 0x09, 0x04, 0xFF, 0]), 0));
        assert_eq!(serial, string_descriptor(padii_proto::usb::SERIAL_MARK));
        // No vendor interface, so no string 5.
        assert_eq!(e.handle(&setup([0x80, 0x06, 0x05, 0x03, 0x09, 0x04, 0xFF, 0]), 0), Reply::Stall);
        // The Microsoft OS string descriptor is not part of this identity.
        assert_eq!(e.handle(&setup([0x80, 0x06, 0xEE, 0x03, 0, 0, 0x12, 0]), 0), Reply::Stall);
    }

    #[test]
    fn the_config_string_index_matches_the_strings() {
        // The interface descriptor of the XSM3 interface points at 4.
        let e = ep0();
        let c = e.config();
        let mut at = 0;
        let mut found = None;
        while at < c.len() {
            if c[at + 1] == 0x04 && c[at + 2] == 3 {
                found = Some(c[at + 8]);
            }
            at += c[at] as usize;
        }
        assert_eq!(found, Some(4));
        assert!(e.string(4).unwrap().starts_with("Xbox Security Method 3"));
    }

    #[test]
    fn qualifier_and_unknown_stall() {
        let e = ep0();
        assert_eq!(e.handle(&setup([0x80, 0x06, 0x00, 0x06, 0, 0, 10, 0]), 0), Reply::Stall);
        assert_eq!(e.handle(&setup([0x21, 0x0A, 0, 0, 0, 0, 0, 0]), 0), Reply::Stall);
        assert_eq!(e.handle(&setup([0x80, 0x06, 0x01, 0x01, 0, 0, 18, 0]), 0), Reply::Stall);
    }

    #[test]
    fn configuration_and_interface() {
        let e = ep0();
        assert_eq!(e.handle(&setup([0x00, 0x09, 1, 0, 0, 0, 0, 0]), 0), Reply::Configure(1));
        assert_eq!(e.handle(&setup([0x00, 0x09, 0, 0, 0, 0, 0, 0]), 1), Reply::Configure(0));
        assert_eq!(e.handle(&setup([0x00, 0x09, 2, 0, 0, 0, 0, 0]), 0), Reply::Stall);
        assert_eq!(data(e.handle(&setup([0x80, 0x08, 0, 0, 0, 0, 1, 0]), 1)), [1]);
        assert_eq!(e.handle(&setup([0x01, 0x0B, 0, 0, 2, 0, 0, 0]), 1), Reply::Ack);
        assert_eq!(e.handle(&setup([0x01, 0x0B, 1, 0, 0, 0, 0, 0]), 1), Reply::Stall);
        assert_eq!(e.handle(&setup([0x01, 0x0B, 0, 0, 3, 0, 0, 0]), 1), Reply::Ack);
        assert_eq!(e.handle(&setup([0x01, 0x0B, 0, 0, 4, 0, 0, 0]), 1), Reply::Stall);
        assert_eq!(data(e.handle(&setup([0x81, 0x0A, 0, 0, 1, 0, 1, 0]), 1)), [0]);
    }

    /// USB 2.1: the BOS with the MS OS 2.0 platform capability, and the
    /// descriptor set on its vendor code (the firmware's bytes), on the
    /// HID gamepad (an identity with the vendor interface).
    #[test]
    fn bos_and_ms_os_20() {
        use padii_identity::channel::{MS_OS_20_DESCRIPTOR_INDEX, MS_OS_20_VENDOR_CODE};
        let hid = padii_identity::hid_gamepad::DESCRIPTORS;
        let e = Ep0::new(hid, Vec::new());
        let bos = data(e.handle(&setup([0x80, 0x06, 0x00, 0x0F, 0, 0, 0xFF, 0]), 0));
        let mut want = [0u8; 64];
        let n = hid.write_bos(&mut want).unwrap();
        assert_eq!(bos, want[..n]);
        let [idx, _] = MS_OS_20_DESCRIPTOR_INDEX.to_le_bytes();
        let set = data(e.handle(&setup([0xC0, MS_OS_20_VENDOR_CODE, 0, 0, idx, 0, 0xFF, 0]), 0));
        assert_eq!(set, hid.ms_os_20.unwrap());
        // XInput has no MS OS 2.0 set: the request stalls.
        let set = ep0().handle(&setup([0xC0, MS_OS_20_VENDOR_CODE, 0, 0, idx, 0, 0xFF, 0]), 0);
        assert_eq!(set, Reply::Stall);
    }

    #[test]
    fn get_status() {
        let e = ep0();
        assert_eq!(data(e.handle(&setup([0x80, 0x00, 0, 0, 0, 0, 2, 0]), 1)), [0, 0]);
        assert_eq!(data(e.handle(&setup([0x82, 0x00, 0, 0, 0x81, 0, 2, 0]), 1)), [0, 0]);
    }

    fn hid_ep0() -> Ep0 {
        use padii_identity::keyboard::{DESCRIPTORS, REPORT_DESCRIPTOR};
        let mut config = [0u8; 512];
        let n = DESCRIPTORS.write_config(&mut config).unwrap();
        Ep0::new(DESCRIPTORS, config[..n].to_vec()).with_hid_report(REPORT_DESCRIPTOR)
    }

    #[test]
    fn hid_descriptors() {
        let e = hid_ep0();
        // usbhid: the report descriptor, wLength = wDescriptorLength.
        let r = data(e.handle(&setup([0x81, 0x06, 0x00, 0x22, 0, 0, 0xFF, 0]), 1));
        assert_eq!(r, padii_identity::keyboard::REPORT_DESCRIPTOR);
        let h = data(e.handle(&setup([0x81, 0x06, 0x00, 0x21, 0, 0, 9, 0]), 1));
        assert_eq!(h[..2], [9, 0x21]);
        assert_eq!(u16::from_le_bytes([h[7], h[8]]) as usize, r.len());
        assert_eq!(e.handle(&setup([0x81, 0x06, 0x00, 0x22, 1, 0, 0xFF, 0]), 1), Reply::Stall);
        // No serial number.
        assert_eq!(e.handle(&setup([0x80, 0x06, 0x03, 0x03, 0x09, 0x04, 0xFF, 0]), 0), Reply::Stall);
    }

    #[test]
    fn hid_class_requests() {
        let e = hid_ep0();
        assert_eq!(e.handle(&setup([0x21, 0x0A, 0, 0, 0, 0, 0, 0]), 1), Reply::Ack);
        assert_eq!(e.handle(&setup([0x21, 0x0B, 1, 0, 0, 0, 0, 0]), 1), Reply::Ack);
        assert_eq!(e.handle(&setup([0x21, 0x09, 0, 2, 0, 0, 1, 0]), 1), Reply::Ack);
        assert_eq!(data(e.handle(&setup([0xA1, 0x02, 0, 0, 0, 0, 1, 0]), 1)), [0]);
        assert_eq!(data(e.handle(&setup([0xA1, 0x03, 0, 0, 0, 0, 1, 0]), 1)), [1]);
        assert_eq!(e.handle(&setup([0xA1, 0x01, 0, 1, 0, 0, 8, 0]), 1), Reply::Stall);
        assert_eq!(e.handle(&setup([0x21, 0x0A, 0, 0, 1, 0, 0, 0]), 1), Reply::Stall);
    }

    #[test]
    fn xpad_vendor_request() {
        let e = ep0();
        let r = data(e.handle(&setup([0xC1, 0x01, 0x00, 0x01, 0, 0, 20, 0]), 1));
        assert_eq!(r, padii_identity::xinput::CAPS_INPUT);
        // The rumble capabilities, and a short wLength.
        let r = data(e.handle(&setup([0xC1, 0x01, 0x00, 0x00, 0, 0, 8, 0]), 1));
        assert_eq!(r, padii_identity::xinput::CAPS_RUMBLE);
        assert_eq!(data(e.handle(&setup([0xC1, 0x01, 0x00, 0x01, 0, 0, 4, 0]), 1)).len(), 4);
        assert_eq!(e.handle(&setup([0xC1, 0x01, 0x00, 0x01, 1, 0, 20, 0]), 1), Reply::Stall);
        let bare = Ep0::new(DESCRIPTORS, e.config().to_vec());
        assert_eq!(bare.handle(&setup([0xC1, 0x01, 0x00, 0x01, 0, 0, 20, 0]), 1), Reply::Stall);
    }
}

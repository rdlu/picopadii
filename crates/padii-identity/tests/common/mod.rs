//! What the descriptor tests share: a configuration descriptor walker and
//! a HID report descriptor parser, both written from the specs (USB 2.0
//! §9.6, HID 1.11 §6.2.2), not from the code under test.

#![allow(dead_code, reason = "each test file uses only part of it")]

use padii_identity::Descriptors;

/// What a host learns from a configuration descriptor: for each
/// interface, `(bInterfaceSubClass, bInterfaceProtocol, iInterface, the
/// endpoint addresses)`, and the class descriptors `(type, the whole
/// descriptor)`.
#[derive(Debug, PartialEq)]
pub struct Parsed {
    pub interfaces: Vec<(u8, u8, u8, Vec<u8>)>,
    pub classes: Vec<u8>,
    pub class_descriptors: Vec<(u8, Vec<u8>)>,
}

/// Walks a configuration descriptor as a host does, and checks its
/// framing: the lengths, wTotalLength, bNumInterfaces, the interface
/// numbers in order, bNumEndpoints, and no endpoint address twice.
pub fn parse(config: &[u8]) -> Parsed {
    assert_eq!(config[..2], [9, 0x02]);
    assert_eq!(u16::from_le_bytes([config[2], config[3]]) as usize, config.len(), "wTotalLength");
    let mut interfaces: Vec<(u8, u8, u8, Vec<u8>)> = Vec::new();
    let mut classes = Vec::new();
    let mut class_descriptors = Vec::new();
    let mut endpoint_counts = Vec::new();
    let mut at = config[0] as usize;
    while at < config.len() {
        let (len, kind) = (config[at] as usize, config[at + 1]);
        assert!(len >= 2 && at + len <= config.len(), "descriptor at {at}");
        let d = &config[at..at + len];
        match kind {
            0x04 => {
                assert_eq!(len, 9);
                assert_eq!(d[2] as usize, interfaces.len(), "bInterfaceNumber");
                assert_eq!(d[3], 0, "bAlternateSetting");
                interfaces.push((d[6], d[7], d[8], Vec::new()));
                classes.push(d[5]);
                endpoint_counts.push(d[4] as usize);
            }
            // An interface association descriptor (the IAD ECN): before
            // the interface it names.
            0x0B => {
                assert_eq!(len, 8);
                assert_eq!(d[2] as usize, interfaces.len(), "bFirstInterface");
            }
            0x05 => {
                assert_eq!(len, 7);
                interfaces.last_mut().expect("an endpoint before any interface").3.push(d[2]);
            }
            _ => {
                assert!(!interfaces.is_empty(), "a class descriptor before any interface");
                class_descriptors.push((kind, d.to_vec()));
            }
        }
        at += len;
    }
    assert_eq!(config[4] as usize, interfaces.len(), "bNumInterfaces");
    let counts: Vec<usize> = interfaces.iter().map(|i| i.3.len()).collect();
    assert_eq!(counts, endpoint_counts, "bNumEndpoints");
    let mut addresses: Vec<u8> = interfaces.iter().flat_map(|i| i.3.iter().copied()).collect();
    let n = addresses.len();
    addresses.sort();
    addresses.dedup();
    assert_eq!(addresses.len(), n, "an endpoint address twice");
    Parsed { interfaces, classes, class_descriptors }
}

pub fn config(d: &Descriptors) -> Vec<u8> {
    let mut buf = [0u8; 256];
    let n = d.write_config(&mut buf).unwrap();
    buf[..n].to_vec()
}

/// Each iInterface leads to the interface's own string (the lookup that
/// the firmware's string handler uses), and only interfaces with a string
/// have one.
pub fn check_strings(d: &Descriptors, p: &Parsed) {
    for (i, parsed) in d.interfaces.iter().zip(&p.interfaces) {
        match i.string {
            Some(s) => assert_eq!(d.interface_string(parsed.2), Some(s)),
            None => assert_eq!(parsed.2, 0),
        }
    }
    let strings = d.interfaces.iter().filter(|i| i.string.is_some()).count() as u8;
    for index in [0, 1, 2, 3, 4 + strings] {
        assert_eq!(d.interface_string(index), None, "string {index}");
    }
}

/// Checks the HID descriptor of a HID identity's interface 0 against its
/// report descriptor (HID 1.11 §6.2.1): 9 bytes, bcdHID 1.11, one report
/// descriptor of the right length.
pub fn check_hid_descriptor(p: &Parsed, report_descriptor: &[u8]) {
    // One HID interface, then the control channel's vendor interface in
    // the firmware's set (M2 part C), which has no class descriptor.
    assert_eq!(p.classes[0], 0x03, "the HID interface first");
    assert!(p.classes[1..].iter().all(|c| *c == 0xFF), "only the vendor interface after it: {:02x?}", p.classes);
    let [(0x21, hid)] = &p.class_descriptors[..] else { panic!("one HID descriptor: {:02x?}", p.class_descriptors) };
    assert_eq!(hid.len(), 9);
    assert_eq!(hid[2..4], [0x11, 0x01], "bcdHID");
    assert_eq!(hid[5], 1, "bNumDescriptors");
    assert_eq!(hid[6], 0x22, "report descriptor");
    assert_eq!(u16::from_le_bytes([hid[7], hid[8]]) as usize, report_descriptor.len(), "wDescriptorLength");
}

/// One Main item of a report descriptor: Input, Output or Feature.
#[derive(Clone, Debug)]
pub struct Field {
    /// 8 Input, 9 Output, 0xB Feature.
    pub tag: u8,
    pub flags: u32,
    /// Bit offset in its report.
    pub offset: usize,
    pub size: usize,
    pub count: usize,
    pub logical: (i32, i32),
    /// One `page << 16 | id` per element (for a Variable field), or the
    /// range of an Array field.
    pub usages: Vec<u32>,
}

impl Field {
    pub fn constant(&self) -> bool {
        self.flags & 0x01 != 0
    }
    pub fn variable(&self) -> bool {
        self.flags & 0x02 != 0
    }
}

#[derive(Debug)]
pub struct Report {
    pub fields: Vec<Field>,
    pub input_bits: usize,
    pub output_bits: usize,
    pub feature_bits: usize,
    /// The usage of the top application collection.
    pub application: u32,
}

impl Report {
    /// The value of element `n` of `field` in an input report.
    pub fn value(&self, report: &[u8], field: &Field, n: usize) -> u32 {
        let start = field.offset + n * field.size;
        (0..field.size).fold(0, |acc, bit| {
            let at = start + bit;
            acc | (((report[at / 8] >> (at % 8)) & 1) as u32) << bit
        })
    }

    /// Every Data element of the input report as `(usage, value)`. For an
    /// Array field, the usages it holds (non-zero values) as `(page << 16
    /// | value, 1)`.
    pub fn decode(&self, report: &[u8]) -> Vec<(u32, u32)> {
        assert_eq!(report.len() * 8, self.input_bits, "report length");
        let mut out = Vec::new();
        for f in self.fields.iter().filter(|f| f.tag == 8 && !f.constant()) {
            for n in 0..f.count {
                let v = self.value(report, f, n);
                if f.variable() {
                    out.push((f.usages[n.min(f.usages.len() - 1)], v));
                } else if v != 0 {
                    out.push((f.usages[0] & 0xFFFF_0000 | v, 1));
                }
            }
        }
        out
    }

    /// The value of the Data input element with this usage.
    pub fn get(&self, report: &[u8], usage: u32) -> u32 {
        self.decode(report).iter().find(|(u, _)| *u == usage).unwrap_or_else(|| panic!("no usage {usage:#x}")).1
    }
}

pub const fn usage(page: u16, id: u16) -> u32 {
    (page as u32) << 16 | id as u32
}

/// Parses a report descriptor with no report IDs (HID 1.11 §6.2.2):
/// short items only, globals and locals, collections balanced, Data
/// fields whose logical range fits their size, and one usage for each
/// element of a Variable field.
pub fn parse_report_descriptor(d: &[u8]) -> Report {
    let mut at = 0;
    let (mut page, mut size, mut count) = (0u32, 0usize, 0usize);
    let (mut lmin, mut lmax) = (0i32, 0i32);
    let mut usages: Vec<u32> = Vec::new();
    let mut range: (Option<u32>, Option<u32>) = (None, None);
    let mut depth = 0;
    let mut application = None;
    let mut bits = [0usize; 3];
    let mut fields = Vec::new();
    while at < d.len() {
        let prefix = d[at];
        assert_ne!(prefix, 0xFE, "long item at {at}");
        let n = [0, 1, 2, 4][(prefix & 3) as usize];
        assert!(at + 1 + n <= d.len(), "item at {at} runs past the end");
        let data = &d[at + 1..at + 1 + n];
        let unsigned = data.iter().rev().fold(0u32, |acc, b| acc << 8 | *b as u32);
        let signed = match n {
            0 => 0,
            1 => data[0] as i8 as i32,
            2 => i16::from_le_bytes([data[0], data[1]]) as i32,
            _ => unsigned as i32,
        };
        // A usage of 1 or 2 bytes takes the Usage Page; of 4, it is whole.
        let full_usage = |u: u32| if n == 4 { u } else { page << 16 | u };
        match (prefix >> 2) & 3 {
            0 => {
                // Main.
                match prefix >> 4 {
                    0x8 | 0x9 | 0xB => {
                        let tag = prefix >> 4;
                        let which = match tag {
                            0x8 => 0,
                            0x9 => 1,
                            _ => 2,
                        };
                        assert!(depth > 0, "a main item outside any collection at {at}");
                        assert!(size > 0 && count > 0, "Report Size and Count at {at}");
                        let constant = unsigned & 1 != 0;
                        let variable = unsigned & 2 != 0;
                        let mut list = usages.clone();
                        if let (Some(lo), Some(hi)) = range {
                            list.extend(lo..=hi);
                        }
                        if !constant {
                            assert!(lmin <= lmax, "logical range at {at}");
                            if lmin >= 0 {
                                assert!(
                                    (lmax as u64) < 1 << size,
                                    "logical max {lmax} needs more than {size} bits at {at}"
                                );
                            }
                            assert!(!list.is_empty(), "a Data field with no usage at {at}");
                            if variable {
                                // HID 1.11 §6.2.2.8: the last usage repeats
                                // if there are fewer; more is an error here.
                                assert!(list.len() <= count, "more usages than elements at {at}");
                            }
                        }
                        fields.push(Field {
                            tag,
                            flags: unsigned,
                            offset: bits[which],
                            size,
                            count,
                            logical: (lmin, lmax),
                            usages: list,
                        });
                        bits[which] += size * count;
                    }
                    0xA => {
                        if depth == 0 {
                            assert_eq!(unsigned, 1, "the top collection is an application");
                            application = Some(usages.first().copied().expect("an application usage"));
                        }
                        depth += 1;
                    }
                    0xC => {
                        assert!(depth > 0, "End Collection without a collection at {at}");
                        depth -= 1;
                    }
                    t => panic!("unknown main item {t:#x} at {at}"),
                }
                usages.clear();
                range = (None, None);
            }
            1 => match prefix >> 4 {
                // Global.
                0x0 => page = unsigned,
                0x1 => lmin = signed,
                0x2 => lmax = signed,
                0x3..=0x6 => {} // physical, unit exponent, unit
                0x7 => size = unsigned as usize,
                0x8 => panic!("report ID at {at}: not expected"),
                0x9 => count = unsigned as usize,
                t => panic!("unknown global item {t:#x} at {at}"),
            },
            2 => match prefix >> 4 {
                // Local.
                0x0 => usages.push(full_usage(unsigned)),
                0x1 => range.0 = Some(full_usage(unsigned)),
                0x2 => range.1 = Some(full_usage(unsigned)),
                t => panic!("unexpected local item {t:#x} at {at}"),
            },
            _ => panic!("reserved item type at {at}"),
        }
        at += 1 + n;
    }
    assert_eq!(depth, 0, "collections not closed");
    for b in bits {
        assert_eq!(b % 8, 0, "a report that is not whole bytes");
    }
    Report {
        fields,
        input_bits: bits[0],
        output_bits: bits[1],
        feature_bits: bits[2],
        application: application.expect("an application collection"),
    }
}

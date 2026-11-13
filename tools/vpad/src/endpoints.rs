//! Fitting the identity's endpoints on the UDC's endpoints.
//!
//! `raw_gadget` enables an endpoint on the first free UDC endpoint whose
//! number is the same (or is free to choose) and whose type and direction
//! match. `dummy_hcd` has fixed endpoints like `ep1in-bulk` and free ones
//! like `ep-bin` (bulk or interrupt). The XInput endpoints all fit on the
//! free ones, so their addresses stay as on the real pad. If an endpoint
//! does not fit at its address, [`plan`] moves it to a fixed endpoint
//! that matches, and [`patch_config`] writes the new address into the
//! configuration descriptor.

use padii_identity::{Endpoint, EndpointKind};

/// `USB_RAW_EP_ADDR_ANY`: the UDC endpoint takes any number.
pub const ADDR_ANY: u8 = 0xFF;

/// One non-control endpoint of the UDC, from `USB_RAW_IOCTL_EPS_INFO`.
#[derive(Clone, Debug)]
pub struct UdcEp {
    pub name: String,
    /// The endpoint number, or [`ADDR_ANY`].
    pub addr: u8,
    pub bulk: bool,
    pub interrupt: bool,
    pub dir_in: bool,
    pub dir_out: bool,
    pub max_packet: u16,
}

impl UdcEp {
    fn fits(&self, e: &Endpoint) -> bool {
        let kind = match e.kind {
            EndpointKind::Bulk => self.bulk,
            EndpointKind::Interrupt => self.interrupt,
        };
        let dir = if e.is_in() { self.dir_in } else { self.dir_out };
        kind && dir && e.max_packet_size <= self.max_packet
    }
}

/// The address that each of `wanted` gets, in order, if they are enabled
/// in that order. Same greedy choice as the kernel's `raw_ioctl_ep_enable`.
pub fn plan(udc: &[UdcEp], wanted: &[Endpoint]) -> Result<Vec<u8>, String> {
    let mut used = vec![false; udc.len()];
    let mut out: Vec<u8> = Vec::with_capacity(wanted.len());
    for e in wanted {
        let number = e.address & 0x0F;
        let dir = e.address & 0x80;
        let at_address =
            udc.iter().enumerate().position(|(i, u)| !used[i] && (u.addr == number || u.addr == ADDR_ANY) && u.fits(e));
        if let Some(i) = at_address {
            used[i] = true;
            out.push(e.address);
            continue;
        }
        // Move it to a fixed endpoint whose address is still free.
        let moved = udc.iter().enumerate().position(|(i, u)| {
            !used[i]
                && u.addr != ADDR_ANY
                && u.fits(e)
                && !out.contains(&(dir | u.addr))
                && !taken_later(wanted, dir | u.addr)
        });
        match moved {
            Some(i) => {
                used[i] = true;
                out.push(dir | udc[i].addr);
            }
            None => return Err(format!("no UDC endpoint for endpoint {:#04x}", e.address)),
        }
    }
    Ok(out)
}

/// True if an endpoint of the identity already uses `address`, so a moved
/// endpoint must not take it.
fn taken_later(wanted: &[Endpoint], address: u8) -> bool {
    wanted.iter().any(|w| w.address == address)
}

/// Writes `addresses` into the endpoint descriptors of `config`, in order.
pub fn patch_config(config: &mut [u8], addresses: &[u8]) {
    let mut next = addresses.iter();
    let mut at = 0;
    while at + 1 < config.len() {
        let len = config[at] as usize;
        if len == 0 {
            break;
        }
        if config[at + 1] == 0x05
            && len >= 7
            && let Some(&a) = next.next()
        {
            config[at + 2] = a;
        }
        at += len;
    }
}

/// The endpoint descriptors of `config`, as 7-byte arrays, in order.
pub fn endpoint_descriptors(config: &[u8]) -> Vec<[u8; 7]> {
    let mut out = Vec::new();
    let mut at = 0;
    while at + 1 < config.len() {
        let len = config[at] as usize;
        if len == 0 {
            break;
        }
        if config[at + 1] == 0x05
            && let Some(d) = config.get(at..at + 7)
        {
            out.push(d.try_into().unwrap());
        }
        at += len;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use padii_identity::xinput::DESCRIPTORS;

    /// The `dummy_hcd` endpoint list (drivers/usb/gadget/udc/dummy_hcd.c,
    /// `ep_info[]`), as `raw_gadget` reports it.
    pub fn dummy_hcd() -> Vec<UdcEp> {
        let fixed = |name: &str, addr: u8, int: bool, dir_in: bool| UdcEp {
            name: name.into(),
            addr,
            bulk: !int,
            interrupt: int,
            dir_in,
            dir_out: !dir_in,
            max_packet: 0xFFFF,
        };
        let free = |name: &str, dir_in: bool| UdcEp {
            name: name.into(),
            addr: ADDR_ANY,
            bulk: true,
            interrupt: true,
            dir_in,
            dir_out: !dir_in,
            max_packet: 0xFFFF,
        };
        vec![
            fixed("ep1in-bulk", 1, false, true),
            fixed("ep2out-bulk", 2, false, false),
            fixed("ep5in-int", 5, true, true),
            fixed("ep6in-bulk", 6, false, true),
            fixed("ep7out-bulk", 7, false, false),
            fixed("ep10in-int", 10, true, true),
            fixed("ep11in-bulk", 11, false, true),
            fixed("ep12out-bulk", 12, false, false),
            fixed("ep15in-int", 15, true, true),
            fixed("ep1out-bulk", 1, false, false),
            fixed("ep2in-bulk", 2, false, true),
            free("ep-aout", false),
            free("ep-bin", true),
            free("ep-cout", false),
            free("ep-dout", false),
            free("ep-ein", true),
            free("ep-fout", false),
            free("ep-gin", true),
            free("ep-hout", false),
            free("ep-iout", false),
            free("ep-jin", true),
            free("ep-kout", false),
            free("ep-lin", true),
            free("ep-mout", false),
        ]
    }

    fn xinput_endpoints() -> Vec<Endpoint> {
        DESCRIPTORS.interfaces.iter().flat_map(|i| i.endpoints.iter().copied()).collect()
    }

    #[test]
    fn xinput_keeps_its_addresses_on_dummy_hcd() {
        let wanted = xinput_endpoints();
        let addrs = plan(&dummy_hcd(), &wanted).unwrap();
        let original: Vec<u8> = wanted.iter().map(|e| e.address).collect();
        assert_eq!(addrs, original);
    }

    /// XInput++ (IN 1, OUT 2, the vendor interface's IN 7 and OUT 7): every
    /// endpoint gets an address on dummy_hcd.
    #[test]
    fn xinput_plus_fits_dummy_hcd() {
        let d = padii_identity::xinput_plus::DESCRIPTORS;
        let wanted: Vec<Endpoint> = d.interfaces.iter().flat_map(|i| i.endpoints.iter().copied()).collect();
        let addrs = plan(&dummy_hcd(), &wanted).unwrap();
        assert_eq!(addrs.len(), 4);
    }

    #[test]
    fn an_endpoint_without_a_free_slot_moves() {
        // Only fixed endpoints: 0x81 interrupt cannot use ep1in-bulk.
        let udc: Vec<UdcEp> = dummy_hcd().into_iter().filter(|u| u.addr != ADDR_ANY).collect();
        let report_in = DESCRIPTORS.interfaces[0].endpoints[0];
        assert_eq!(plan(&udc, &[report_in]).unwrap(), [0x85], "0x81 moves to ep5in-int");
        // With more endpoints, a moved one skips 0x85: it is an XInput
        // address already.
        let ins: Vec<Endpoint> = xinput_endpoints().into_iter().filter(padii_identity::Endpoint::is_in).collect();
        assert_eq!(plan(&udc, &ins[..3]).unwrap(), [0x8A, 0x8F, 0x85]);
        // Three fixed interrupt IN endpoints for four.
        assert!(plan(&udc, &ins).is_err());
    }

    #[test]
    fn no_fit_is_an_error() {
        let udc: Vec<UdcEp> = dummy_hcd().into_iter().filter(|u| u.dir_in).collect();
        assert!(plan(&udc, DESCRIPTORS.interfaces[0].endpoints).is_err());
    }

    #[test]
    fn patch_and_read_back() {
        let mut config = [0u8; 512];
        let n = DESCRIPTORS.write_config(&mut config).unwrap();
        let config = &mut config[..n];
        let before = endpoint_descriptors(config);
        // The capture's seven.
        assert_eq!(before.len(), 7);
        assert_eq!(before[0], [7, 0x05, 0x81, 0x03, 32, 0, 1]);
        let mut addrs: Vec<u8> = before.iter().map(|d| d[2]).collect();
        addrs[0] = 0x8A;
        patch_config(config, &addrs);
        let after = endpoint_descriptors(config);
        assert_eq!(after[0][2], 0x8A);
        assert_eq!(after[1..], before[1..]);
    }
}

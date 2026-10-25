//! The glue between `pad_identity::xinput` and embassy-usb.

use embassy_rp::peripherals::USB;
use embassy_rp::usb::Driver;
use embassy_usb::control::{InResponse, Recipient, Request, RequestType};
use embassy_usb::driver::{Direction, EndpointAddress};
use embassy_usb::{Builder, Config, UsbVersion};
use pad_identity::descriptors::{Descriptors, EndpointKind};

/// The set of interfaces of this build (the descriptor test of
/// `docs/spike-m0.md`).
#[cfg(not(any(feature = "xinput-if0", feature = "xinput-if01")))]
pub const DESCRIPTORS: &Descriptors = &pad_identity::xinput::DESCRIPTORS;
#[cfg(feature = "xinput-if0")]
pub const DESCRIPTORS: &Descriptors = &pad_identity::xinput::DESCRIPTORS_IF0;
#[cfg(all(feature = "xinput-if01", not(feature = "xinput-if0")))]
pub const DESCRIPTORS: &Descriptors = &pad_identity::xinput::DESCRIPTORS_IF01;
#[cfg(all(feature = "xinput-if0", feature = "xinput-if01"))]
compile_error!("choose one of the features xinput-if0 and xinput-if01");

pub type UsbDriver = Driver<'static, USB>;
pub type EpIn = <UsbDriver as embassy_usb::driver::Driver<'static>>::EndpointIn;
pub type EpOut = <UsbDriver as embassy_usb::driver::Driver<'static>>::EndpointOut;

/// The embassy-usb config for an identity's device descriptor.
pub fn config(d: &Descriptors) -> Config<'static> {
    let dev = &d.device;
    let mut c = Config::new(dev.vendor_id, dev.product_id);
    c.bcd_usb = if dev.usb_version == 0x0210 { UsbVersion::TwoOne } else { UsbVersion::Two };
    c.device_class = dev.class;
    c.device_sub_class = dev.subclass;
    c.device_protocol = dev.protocol;
    c.device_release = dev.release;
    c.max_packet_size_0 = dev.max_packet_size_0;
    c.manufacturer = Some(dev.manufacturer);
    c.product = Some(dev.product);
    c.serial_number = Some(dev.serial);
    c.max_power = dev.max_power_ma;
    c.self_powered = dev.self_powered;
    c.supports_remote_wakeup = dev.remote_wakeup;
    c.composite_with_iads = false;
    c
}

/// Adds the XInput interfaces. Returns the gamepad's IN and OUT endpoints;
/// the other endpoints are allocated for the descriptors and stay unused.
pub fn build(builder: &mut Builder<'static, UsbDriver>) -> (EpIn, EpOut) {
    let mut gamepad = None;
    let mut func = builder.function(0xFF, 0xFF, 0xFF);
    for (n, i) in DESCRIPTORS.interfaces.iter().enumerate() {
        let mut iface = func.interface();
        let string = i.string.map(|_| iface.string());
        let mut alt = iface.alt_setting(i.class, i.subclass, i.protocol, string);
        for (kind, body) in i.class_descriptors {
            alt.descriptor(*kind, body);
        }
        let (mut ep_in, mut ep_out) = (None, None);
        for e in i.endpoints {
            debug_assert_eq!(e.kind, EndpointKind::Interrupt);
            let index = (e.address & 0x0F) as usize;
            if e.is_in() {
                let addr = EndpointAddress::from_parts(index, Direction::In);
                ep_in.get_or_insert(alt.endpoint_interrupt_in(Some(addr), e.max_packet_size, e.interval));
            } else {
                let addr = EndpointAddress::from_parts(index, Direction::Out);
                ep_out.get_or_insert(alt.endpoint_interrupt_out(Some(addr), e.max_packet_size, e.interval));
            }
        }
        if n == 0 {
            gamepad = ep_in.zip(ep_out);
        }
    }
    gamepad.expect("XInput interface 0 has an IN and an OUT endpoint")
}

/// The XInput answers on EP0: the string of each interface that has one,
/// and the capabilities requests, xpad's probe request among them
/// (`pad_identity::xinput::capabilities`). One handler: embassy-usb takes
/// four.
pub struct Requests;

impl embassy_usb::Handler for Requests {
    fn get_string(&mut self, index: embassy_usb::types::StringIndex, _lang_id: u16) -> Option<&str> {
        DESCRIPTORS.interface_string(index.into())
    }

    fn control_in<'a>(&'a mut self, req: Request, buf: &'a mut [u8]) -> Option<InResponse<'a>> {
        if req.request_type != RequestType::Vendor || req.recipient != Recipient::Interface {
            return None;
        }
        let reply = pad_identity::xinput::capabilities(req.request, req.value, req.index)?;
        let out = buf.get_mut(..reply.len())?;
        out.copy_from_slice(reply);
        Some(InResponse::Accepted(out))
    }
}

/// The endpoint number of the gamepad's IN endpoint (0x81 in every set).
const GAMEPAD_IN: usize = (DESCRIPTORS.interfaces[0].endpoints[0].address & 0x0F) as usize;
const _: () = assert!(DESCRIPTORS.interfaces[0].endpoints[0].address & 0x80 != 0);

/// The gamepad's IN endpoint is enabled (the host has configured the pad).
pub fn in_enabled() -> bool {
    embassy_rp::pac::USB_DPRAM.ep_in_control(GAMEPAD_IN - 1).read().enable()
}

/// The report armed last on the gamepad's IN endpoint has gone to the
/// host, or none is armed. Then a `write` arms at once and does not wait.
/// The driver has no call for this; the bit is the one its `write` waits on.
pub fn in_free() -> bool {
    !embassy_rp::pac::USB_DPRAM.ep_in_buffer_control(GAMEPAD_IN).read().available(0)
}

//! The glue between `padii_identity` and embassy-usb: the device of the
//! mode of this boot, built from the identity's data, and its EP0
//! answers.
//!
//! **The HID descriptors come from padii-identity, not from embassy-usb's
//! HID class.** That class writes its own HID descriptor (`bcdHID` 1.10;
//! padii-identity writes 1.11, the version of the spec the identities
//! follow) and answers the class requests its own way. With our own
//! interfaces and handler, the configuration descriptor on the wire is
//! `Descriptors::write_config` byte for byte, the same bytes the host
//! tests check and the virtual pad serves, and one handler answers what
//! the virtual pad answers (plus GET_REPORT). The cost is this small
//! handler.

use crate::mode::{MAX_REPORT, Mode};
use crate::snapshot;
use core::cell::Cell;
use embassy_rp::peripherals::USB;
use embassy_rp::usb::Driver;
use embassy_sync::blocking_mutex::{Mutex, raw::CriticalSectionRawMutex};
use embassy_sync::signal::Signal;
use embassy_usb::control::{InResponse, OutResponse, Recipient, Request, RequestType};
use embassy_usb::driver::{Direction, EndpointAddress};
use embassy_usb::{Builder, Config, FunctionBuilder, UsbVersion};
use padii_identity::descriptors::{Descriptors, EndpointKind, Interface};
use padii_identity::hid::{DT_HID, DT_REPORT, GET_IDLE, GET_PROTOCOL, GET_REPORT, SET_IDLE, SET_PROTOCOL, SET_REPORT};

/// The embassy-rp driver in the capture's wrapper (`capture::driver`).
pub type UsbDriver = crate::capture::driver::Driver<Driver<'static, USB>>;

/// The input task asks the USB task for a remote wakeup (`wake.rs`).
pub static WAKE: Signal<CriticalSectionRawMutex, ()> = Signal::new();
pub type EpIn = <UsbDriver as embassy_usb::driver::Driver<'static>>::EndpointIn;
pub type EpOut = <UsbDriver as embassy_usb::driver::Driver<'static>>::EndpointOut;

/// The product string of `mode` (owner, 2026-11-02; design §8.6): the
/// pad's effective name (`name`, read at boot) in our own gamepad
/// identities, HID and XInput++; the name and ` Keyboard` in the
/// keyboard identity, so the host's list of keyboards says what it is.
/// The learn identity keeps the model after the firmware's name
/// (2026-10-27: `picopadii (S16) Learn`): it is a tool's identity, not
/// the user's pad. The borrowed identities keep their own strings. A
/// rename shows here at the next plug-in. Once per boot.
fn product(mode: Mode, p: &'static str, name: &'static str) -> &'static str {
    use core::fmt::Write;
    static PRODUCT: static_cell::StaticCell<heapless::String<64>> = static_cell::StaticCell::new();
    let s = PRODUCT.init(heapless::String::new());
    let written = match mode {
        Mode::Hid | Mode::XInputPlus => return name,
        // At most 40 + 9 bytes: in the buffer, and far below the 126
        // UTF-16 units of a string descriptor.
        Mode::Keyboard => write!(s, "{name} Keyboard"),
        Mode::Learn => {
            let Some(rest) = p.strip_prefix("picopadii") else { return p };
            let model = crate::board::MODEL.name.rsplit(' ').next().unwrap_or("");
            write!(s, "picopadii ({model}){rest}")
        }
        Mode::XInput | Mode::Switch | Mode::SwitchPro | Mode::Switch2Pro | Mode::Ps3 => return p,
    };
    if written.is_err() {
        return p;
    }
    s.as_str()
}

/// The embassy-usb config for the device descriptor of `mode`'s
/// identity. `name`: the pad's effective name (the product string).
pub fn config(mode: Mode, name: &'static str) -> Config<'static> {
    let d = mode.descriptors();
    let dev = &d.device;
    let mut c = Config::new(dev.vendor_id, dev.product_id);
    c.bcd_usb = if dev.usb_version == 0x0210 { UsbVersion::TwoOne } else { UsbVersion::Two };
    c.device_class = dev.class;
    c.device_sub_class = dev.subclass;
    c.device_protocol = dev.protocol;
    c.device_release = dev.release;
    c.max_packet_size_0 = dev.max_packet_size_0;
    c.manufacturer = Some(dev.manufacturer);
    c.product = Some(product(mode, dev.product, name));
    // An empty serial is none: iSerialNumber 0 (descriptors.rs).
    c.serial_number = (!dev.serial.is_empty()).then_some(dev.serial);
    c.max_power = dev.max_power_ma;
    c.self_powered = dev.self_powered;
    c.supports_remote_wakeup = dev.remote_wakeup;
    // The Switch 2 Pro: an IAD before each interface (its device class
    // is `EF/02/01`, as embassy-usb asserts).
    c.composite_with_iads = d.iads;
    c
}

/// The endpoints that tasks use: the first interface's (the reports and
/// the feedback), the control channel's vendor interface's, and the
/// Switch 2 Pro's command interface's (bulk).
pub struct Endpoints {
    pub ep_in: EpIn,
    pub ep_out: Option<EpOut>,
    pub vendor: Option<(EpIn, EpOut)>,
    pub commands: Option<(EpIn, EpOut)>,
}

/// Adds the identity's interfaces, as its data gives them, and with an
/// MS OS 2.0 set its BOS platform capability (the bytes of
/// `Descriptors::write_bos`). One function for all the interfaces, or
/// one for each with `Descriptors::iads`. The endpoints of the other
/// interfaces are allocated for the descriptors and stay unused.
pub fn build(builder: &mut Builder<'static, UsbDriver>, d: &Descriptors) -> Endpoints {
    let mut first = None;
    let mut vendor = None;
    let mut commands = None;
    let channel = d.channel_interface();
    let mut place = |n: usize, i: &Interface, (ep_in, ep_out): (Option<EpIn>, Option<EpOut>)| {
        if n == 0 {
            first = ep_in.map(|ep_in| (ep_in, ep_out));
        } else if Some(n) == channel {
            vendor = ep_in.zip(ep_out);
        } else if i.endpoints.iter().any(|e| e.kind == EndpointKind::Bulk) {
            commands = ep_in.zip(ep_out);
        }
    };
    if d.iads {
        for (n, i) in d.interfaces.iter().enumerate() {
            let mut func = builder.function(i.class, i.subclass, i.protocol);
            place(n, i, add_interface(&mut func, d, n, i));
        }
    } else {
        let mut func = builder.function(d.device.class, d.device.subclass, d.device.protocol);
        for (n, i) in d.interfaces.iter().enumerate() {
            place(n, i, add_interface(&mut func, d, n, i));
        }
    }
    let (ep_in, ep_out) = first.expect("interface 0 has an IN endpoint");
    Endpoints { ep_in, ep_out, vendor, commands }
}

/// Adds interface `n` to `func`, with its endpoints in the data's order.
fn add_interface(
    func: &mut FunctionBuilder<'_, 'static, UsbDriver>,
    d: &Descriptors,
    n: usize,
    i: &Interface,
) -> (Option<EpIn>, Option<EpOut>) {
    let mut iface = func.interface();
    let string = i.string.map(|_| iface.string());
    let mut alt = iface.alt_setting(i.class, i.subclass, i.protocol, string);
    for (kind, body) in i.class_descriptors {
        alt.descriptor(*kind, body);
    }
    if n == 0
        && let Some(set) = d.ms_os_20
    {
        let cap = padii_identity::channel::bos_platform_capability(set.len());
        alt.bos_capability(padii_identity::channel::CAPABILITY_PLATFORM, &cap);
    }
    // The config identity's (no input mode uses it yet). After the
    // MS OS 2.0 capability, as `Descriptors::write_bos` writes it.
    if n == 0 && d.webusb {
        let cap = padii_identity::config::webusb_platform_capability();
        alt.bos_capability(padii_identity::channel::CAPABILITY_PLATFORM, &cap);
    }
    let (mut ep_in, mut ep_out) = (None, None);
    for e in i.endpoints {
        let index = (e.address & 0x0F) as usize;
        let (mps, interval) = (e.max_packet_size, e.interval);
        if e.is_in() {
            let addr = Some(EndpointAddress::from_parts(index, Direction::In));
            ep_in.get_or_insert(match e.kind {
                EndpointKind::Interrupt => alt.endpoint_interrupt_in(addr, mps, interval),
                EndpointKind::Bulk => alt.endpoint_bulk_in(addr, bulk(mps)),
            });
        } else {
            let addr = Some(EndpointAddress::from_parts(index, Direction::Out));
            ep_out.get_or_insert(match e.kind {
                EndpointKind::Interrupt => alt.endpoint_interrupt_out(addr, mps, interval),
                EndpointKind::Bulk => alt.endpoint_bulk_out(addr, bulk(mps)),
            });
        }
    }
    (ep_in, ep_out)
}

/// The options of a bulk endpoint of `mps` bytes (embassy-usb 0.7): one
/// buffer, as the interrupt endpoints. embassy-usb panics at the build
/// for a full-speed size that is not 8, 16, 32 or 64; every bulk
/// endpoint of the identities is 64 bytes.
fn bulk(mps: u16) -> embassy_usb::EndpointOptions {
    let mut options = embassy_usb::EndpointOptions::new();
    options.max_packet_size = Some(mps);
    options
}

/// The endpoint number of the reports: IN 1 (0x81) in every identity
/// (host test in `pad-rp/host-tests`).
const REPORT_IN: usize = 1;

/// The report IN endpoint is enabled (the host has configured the pad).
pub fn in_enabled() -> bool {
    embassy_rp::pac::USB_DPRAM.ep_in_control(REPORT_IN - 1).read().enable()
}

/// The report armed last on the IN endpoint has gone to the host, or none
/// is armed. Then a `write` arms at once and does not wait. The driver
/// has no call for this; the bit is the one its `write` waits on.
pub fn in_free() -> bool {
    !embassy_rp::pac::USB_DPRAM.ep_in_buffer_control(REPORT_IN).read().available(0)
}

/// The host halted the report IN endpoint (`SET_FEATURE(ENDPOINT_HALT)`).
/// The driver's `write_transfer` waits while the endpoint is halted
/// (embassy-rp git main, 2026-12), so the input loop does not write then:
/// nothing blocks the 1 ms pass. The bit is the one that the write waits
/// on.
pub fn in_halted() -> bool {
    embassy_rp::pac::USB_DPRAM.ep_in_buffer_control(REPORT_IN).read().stall()
}

/// What [`revoke_in`] found.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Revoke {
    /// The armed report is back: the endpoint NAKs until [`end_revoke`]. A
    /// `write` now arms a new report with the same data PID.
    Revoked,
    /// The host took the armed report in the meantime: nothing to revoke.
    Taken,
    /// A transaction on the endpoint did not end in time: nothing changed.
    Busy,
    /// The chip cannot revoke a buffer (an RP2040 before B2).
    NotSupported,
}

/// The chip can revoke an armed IN buffer: `EP_ABORT` works on the RP2040
/// from B2 on (erratum RP2040-E2) and on the RP2350.
pub fn can_revoke() -> bool {
    #[cfg(feature = "rp2040")]
    return embassy_rp::pac::SYSINFO.chip_id().read().revision() >= 2;
    #[cfg(feature = "rp235x")]
    return true;
}

/// The bit of the report IN endpoint in `EP_ABORT` and `EP_ABORT_DONE`.
const ABORT_BIT: u32 = 1 << (2 * REPORT_IN);
/// The most register reads that [`revoke_in`] waits for `EP_ABORT_DONE`:
/// some 100 µs at 132 MHz, longer than one transaction of 64 bytes at full
/// speed (about 50 µs). An idle endpoint is done at once.
const ABORT_WAIT_READS: u32 = 2000;

/// Writes `bits` to the register at `reg` through its atomic set (`0x2000`)
/// or clear (`0x3000`) alias (RP2040 datasheet §2.1.2).
fn write_alias(reg: *mut u32, alias: usize, bits: u32) {
    // SAFETY: `reg` is a USB register; its atomic aliases are at these
    // offsets, and a write there changes only `bits`.
    unsafe { reg.byte_add(alias).write_volatile(bits) };
}

/// Latest wins (2026-11-12, the relay; design §10.3.3): takes back the
/// report armed on the IN endpoint, so that a newer one goes in its place.
/// The core 0 input loop only, between two passes' writes; no wait but for
/// a transaction that runs on the endpoint now (at most some 100 µs, rare).
///
/// The way of the RP2040 datasheet (the USB register `EP_ABORT`): set the abort
/// bit, so the endpoint NAKs, and wait for `EP_ABORT_DONE`. Then the buffer
/// control register is safe to change. If the host took the report in the
/// meantime, `AVAILABLE` is off: [`Revoke::Taken`]. Else the buffer is
/// given back with the PID before the armed one, so that the next `write`
/// arms with the armed report's PID (the driver toggles the register's
/// PID). After [`Revoke::Revoked`], arm the new report, then call
/// [`end_revoke`]; after the other results, nothing is left to undo.
pub fn revoke_in() -> Revoke {
    if !can_revoke() {
        return Revoke::NotSupported;
    }
    let usb = embassy_rp::pac::USB;
    let abort = usb.ep_abort().as_ptr().cast::<u32>();
    let done = usb.ep_abort_done().as_ptr().cast::<u32>();
    write_alias(done, 0x3000, ABORT_BIT);
    write_alias(abort, 0x2000, ABORT_BIT);
    let idle = (0..ABORT_WAIT_READS).any(|_| usb.ep_abort_done().read().ep_in(REPORT_IN));
    if !idle {
        end_revoke();
        return Revoke::Busy;
    }
    let ctrl = embassy_rp::pac::USB_DPRAM.ep_in_buffer_control(REPORT_IN);
    let armed = ctrl.read();
    if !armed.available(0) {
        end_revoke();
        return Revoke::Taken;
    }
    let pid = armed.pid(0);
    ctrl.write(|w| w.set_pid(0, !pid));
    Revoke::Revoked
}

/// Ends a [`revoke_in`]: the endpoint answers the host again.
pub fn end_revoke() {
    let usb = embassy_rp::pac::USB;
    write_alias(usb.ep_abort_done().as_ptr().cast::<u32>(), 0x3000, ABORT_BIT);
    write_alias(usb.ep_abort().as_ptr().cast::<u32>(), 0x3000, ABORT_BIT);
}

/// The input report sent last, for the HID GET_REPORT request: the bytes
/// and the length.
static LAST_REPORT: Mutex<CriticalSectionRawMutex, Cell<([u8; MAX_REPORT], usize)>> =
    Mutex::new(Cell::new(([0; MAX_REPORT], 0)));

/// Notes the report the input loop sent (or will send first).
pub fn set_last_report(report: &[u8; MAX_REPORT], len: usize) {
    LAST_REPORT.lock(|r| r.set((*report, len)));
}

/// The HID report types in the high byte of `wValue` (HID 1.11 §7.2.1).
const REPORT_INPUT: u8 = 1;
const REPORT_OUTPUT: u8 = 2;
const REPORT_FEATURE: u8 = 3;

/// The identity's answers on EP0, for the mode of this boot:
///
/// - every mode: the interface strings (the XInput security string);
/// - the Switch 2 Pro: its vendor requests to the device (`C0 02`,
///   `C0 03`, `40 04`; `crate::switch2_pro`), before the channel's;
/// - XInput and XInput++: the capabilities requests, xpad's probe
///   request among them (`padii_identity::xinput::capabilities`);
/// - the HID modes, on interface 0: GET_DESCRIPTOR of the report
///   descriptor and of the HID descriptor (HID 1.11 §7.1), and the class
///   requests (§7.2). GET_REPORT gives the input report sent last;
///   SET_REPORT of an output report goes to the identity's feedback (the
///   keyboard LEDs; the Switch Pro's report, as on its OUT endpoint),
///   others are taken and dropped; SET_IDLE and
///   SET_PROTOCOL are kept for GET_IDLE and GET_PROTOCOL, and change
///   nothing: the pad sends on change (idle 0) and the keyboard's report
///   is the boot report in both protocols;
/// - the PS3: GET_REPORT and SET_REPORT of its feature reports
///   (`padii_identity::ps3::Features`; design §5.4), and its output report
///   as feedback (the rumble).
///
/// One handler: embassy-usb takes four.
pub struct Requests {
    mode: Mode,
    /// The HID idle rate, in 4 ms units (HID 1.11 §7.2.4).
    idle: u8,
    /// The HID protocol: 0 boot, 1 report (the default after reset).
    protocol: u8,
    /// The PS3's feature reports. A bus reset keeps them, as a pad that
    /// stays powered does.
    ps3: padii_identity::ps3::Features,
}

impl Requests {
    /// `uid`: the flash's unique ID, for the PS3's Bluetooth address
    /// (the same as the Switch Pro's).
    pub const fn new(mode: Mode, uid: [u8; 8]) -> Self {
        let ps3 = padii_identity::ps3::Features::new(padii_identity::switch_pro::address_from_uid(uid));
        Self { mode, idle: 0, protocol: 1, ps3 }
    }

    /// The HID descriptor as it is in the configuration: length, type,
    /// body.
    fn hid_descriptor(&self, buf: &mut [u8]) -> Option<usize> {
        let iface = self.mode.descriptors().interfaces.first()?;
        let (_, body) = iface.class_descriptors.iter().find(|(kind, _)| *kind == DT_HID)?;
        let len = body.len() + 2;
        let out = buf.get_mut(..len)?;
        out[0] = len as u8;
        out[1] = DT_HID;
        out[2..].copy_from_slice(body);
        Some(len)
    }
}

/// A request of the Xbox 360's controller check: a vendor request to
/// the security interface of the XInput identity (console
/// authentication §4.1). XInput++ is not a 360 identity.
#[cfg(feature = "xsm3")]
fn is_xsm3(mode: Mode, req: &Request) -> bool {
    mode == Mode::XInput
        && req.request_type == RequestType::Vendor
        && req.recipient == Recipient::Interface
        && req.index == crate::xsm3::exchange::WINDEX
}

/// A HID request to interface 0 of a HID identity.
fn is_hid(mode: Mode, req: &Request) -> bool {
    mode.report_descriptor().is_some() && req.recipient == Recipient::Interface && req.index == 0
}

/// A vendor request to the device: the control channel's (every mode
/// but learn mode), and the MS OS 2.0 descriptor set's (the identities
/// with the vendor interface).
fn setup(req: &Request, dir_in: bool, length: u16) -> Option<padii_proto::ep0::Setup> {
    if req.request_type != RequestType::Vendor || req.recipient != Recipient::Device {
        return None;
    }
    let request_type = if dir_in { padii_proto::usb::REQUEST_TYPE_IN } else { padii_proto::usb::REQUEST_TYPE_OUT };
    Some(padii_proto::ep0::Setup { request_type, request: req.request, value: req.value, index: req.index, length })
}

impl Requests {
    /// A bus reset or a lost configuration. A stateful identity keeps
    /// its state, as a controller that stays powered does: the pad
    /// streams again as soon as the host polls (design §5, "The Switch
    /// identities across a sleep"). Only a reply that waits goes. A host
    /// that starts over sends its handshake or init again, and the state
    /// machine takes it.
    fn bus_reset_identity(&self) {
        match self.mode {
            Mode::SwitchPro => crate::switch_pro::bus_reset(),
            Mode::Switch2Pro
            | Mode::XInput
            | Mode::Hid
            | Mode::Keyboard
            | Mode::Switch
            | Mode::Learn
            | Mode::XInputPlus
            | Mode::Ps3 => {}
        }
    }

    /// The channel's and the MS OS 2.0 answers on EP0. Copies only: the
    /// replies come from what core 1 published (`front.rs`).
    fn vendor_in<'a>(&mut self, req: &Request, buf: &'a mut [u8]) -> Option<InResponse<'a>> {
        let s = setup(req, true, req.length)?;
        if self.mode == Mode::Switch2Pro
            && let Some(n) = crate::switch2_pro::control_in(s.request, buf)
        {
            return Some(InResponse::Accepted(&buf[..n.min(usize::from(s.length))]));
        }
        let d = self.mode.descriptors();
        if s.request == padii_identity::channel::MS_OS_20_VENDOR_CODE
            && s.index == padii_identity::channel::MS_OS_20_DESCRIPTOR_INDEX
            && let Some(set) = d.ms_os_20
        {
            let out = buf.get_mut(..set.len())?;
            out.copy_from_slice(set);
            return Some(InResponse::Accepted(&out[..set.len().min(s.length as usize)]));
        }
        if !self.mode.has_channel() {
            return None;
        }
        let snap = snapshot::read();
        let now = crate::front::Now {
            uptime_ms: embassy_time::Instant::now().as_millis(),
            pins: snap.pins.0 as u32,
            buttons: snap.buttons.0,
            dpad: snap.dpad.0,
        };
        let random = || embassy_rp::clocks::RoscRng.next_u32();
        let n = crate::link::FRONT.lock(|f| f.borrow_mut().control_in(&s, &now, random, buf))?;
        Some(InResponse::Accepted(&buf[..n]))
    }
}

impl embassy_usb::Handler for Requests {
    fn reset(&mut self) {
        crate::link::FRONT.lock(|f| f.borrow_mut().reset());
        #[cfg(feature = "xsm3")]
        crate::xsm3::bus_reset();
        self.bus_reset_identity();
        crate::wake::bus_reset();
    }

    fn suspended(&mut self, suspended: bool) {
        crate::wake::set_suspended(suspended);
    }

    fn remote_wakeup_enabled(&mut self, enabled: bool) {
        crate::wake::set_enabled(enabled);
    }

    fn configured(&mut self, configured: bool) {
        crate::wake::count_configured(configured);
        crate::capture::event(if configured {
            padii_proto::capture::Event::Configured
        } else {
            padii_proto::capture::Event::Deconfigured
        });
        if !configured {
            crate::link::FRONT.lock(|f| f.borrow_mut().reset());
            self.bus_reset_identity();
        }
    }

    fn get_string(&mut self, index: embassy_usb::types::StringIndex, _lang_id: u16) -> Option<&str> {
        self.mode.descriptors().interface_string(index.into())
    }

    fn control_in<'a>(&'a mut self, req: Request, buf: &'a mut [u8]) -> Option<InResponse<'a>> {
        if setup(&req, true, req.length).is_some() {
            return self.vendor_in(&req, buf);
        }
        if matches!(self.mode, Mode::XInput | Mode::XInputPlus) {
            if req.request_type != RequestType::Vendor || req.recipient != Recipient::Interface {
                return None;
            }
            #[cfg(feature = "xsm3")]
            if is_xsm3(self.mode, &req) {
                let buf = buf.get_mut(..usize::from(req.length))?;
                return Some(match crate::xsm3::control_in(req.request, buf) {
                    Some(n) => InResponse::Accepted(&buf[..n]),
                    None => InResponse::Rejected,
                });
            }
            let reply = padii_identity::xinput::capabilities(req.request, req.value, req.index)?;
            let out = buf.get_mut(..reply.len())?;
            out.copy_from_slice(reply);
            return Some(InResponse::Accepted(out));
        }
        if !is_hid(self.mode, &req) {
            return None;
        }
        let [_, high] = req.value.to_le_bytes();
        let len = match (req.request_type, req.request) {
            (RequestType::Standard, Request::GET_DESCRIPTOR) => match high {
                DT_REPORT => {
                    let rd = self.mode.report_descriptor()?;
                    buf.get_mut(..rd.len())?.copy_from_slice(rd);
                    Some(rd.len())
                }
                DT_HID => self.hid_descriptor(buf),
                _ => None,
            },
            (RequestType::Class, GET_REPORT) if high == REPORT_INPUT => {
                let (report, len) = LAST_REPORT.lock(|r| r.get());
                buf.get_mut(..len)?.copy_from_slice(&report[..len]);
                Some(len)
            }
            (RequestType::Class, GET_REPORT) if high == REPORT_FEATURE && self.mode == Mode::Ps3 => {
                let [id, _] = req.value.to_le_bytes();
                let mut reply = [0u8; padii_identity::ps3::FEATURE_MAX];
                self.ps3.get(id, &mut reply).and_then(|n| {
                    // Cut to wLength (GIMX answers wLength bytes).
                    let n = n.min(usize::from(req.length));
                    buf.get_mut(..n)?.copy_from_slice(&reply[..n]);
                    Some(n)
                })
            }
            (RequestType::Class, GET_IDLE) => {
                *buf.first_mut()? = self.idle;
                Some(1)
            }
            (RequestType::Class, GET_PROTOCOL) => {
                *buf.first_mut()? = self.protocol;
                Some(1)
            }
            _ => None,
        };
        Some(match len {
            Some(len) => InResponse::Accepted(&buf[..len]),
            None => InResponse::Rejected,
        })
    }

    fn control_out(&mut self, req: Request, data: &[u8]) -> Option<OutResponse> {
        #[cfg(feature = "xsm3")]
        if is_xsm3(self.mode, &req) {
            let taken = crate::xsm3::control_out(req.request, data);
            return Some(if taken { OutResponse::Accepted } else { OutResponse::Rejected });
        }
        if self.mode == Mode::Switch2Pro
            && setup(&req, false, req.length).is_some()
            && crate::switch2_pro::control_out(req.request)
        {
            return Some(OutResponse::Accepted);
        }
        if self.mode.has_channel()
            && let Some(s) = setup(&req, false, req.length)
        {
            let taken = crate::link::FRONT.lock(|f| f.borrow_mut().control_out(&s, data))?;
            if taken {
                crate::config_service::wake();
            }
            return Some(if taken { OutResponse::Accepted } else { OutResponse::Rejected });
        }
        if req.request_type != RequestType::Class || !is_hid(self.mode, &req) {
            return None;
        }
        let [low, high] = req.value.to_le_bytes();
        Some(match req.request {
            SET_IDLE => {
                self.idle = high;
                OutResponse::Accepted
            }
            SET_PROTOCOL if low <= 1 => {
                self.protocol = low;
                OutResponse::Accepted
            }
            SET_REPORT => {
                if self.mode == Mode::Keyboard
                    && high == REPORT_OUTPUT
                    && let Some(fb) = padii_identity::keyboard::feedback(data)
                {
                    snapshot::publish(|s| s.host_leds = fb.led.unwrap_or(0));
                }
                // The data starts with the report ID (HID 1.11 §7.2.2), as
                // on the OUT endpoint.
                if self.mode == Mode::SwitchPro && high == REPORT_OUTPUT {
                    crate::switch_pro::output(data);
                }
                if self.mode == Mode::Switch2Pro && high == REPORT_OUTPUT {
                    crate::switch2_pro::output(data);
                }
                // The PS3: the data has no report ID (design §5.4).
                if self.mode == Mode::Ps3 && high == REPORT_FEATURE {
                    self.ps3.set(low, data);
                }
                if self.mode == Mode::Ps3
                    && high == REPORT_OUTPUT
                    && let Some(fb) = padii_identity::ps3::feedback(data)
                    && let Some(r) = fb.rumble
                {
                    snapshot::publish(|s| s.rumble = r);
                    // The merge: to the added controller (`merge.rs`).
                    crate::merge::host_rumble(r);
                }
                OutResponse::Accepted
            }
            _ => OutResponse::Rejected,
        })
    }
}

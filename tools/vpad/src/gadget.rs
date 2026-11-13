//! The gadget loop: events from `raw_gadget`, EP0 replies, and one thread
//! each for the report endpoint (IN) and the feedback endpoint (OUT); for
//! an identity with the control channel's vendor interface, one thread
//! each for its two endpoints too.

use crate::channel::{self, Channel};
use crate::endpoints::{endpoint_descriptors, patch_config, plan};
use crate::ep0::{Ep0, FeatureIn, Reply, Setup, VendorIn};
use crate::raw::{self, RawGadget, event};
use pad_rp_host_tests::mode::Mode;
use padii_core::{Frame, PinSample};
use padii_identity::switch_pro::{self, SwitchPro};
use padii_identity::{
    Descriptors, Endpoint, Feedback, hid, hid_gamepad, hori, keyboard, learn, ps3, xinput, xinput_plus,
};
use padii_proto::frame::{Assembled, Packets, Reassembler};
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

/// An identity as the virtual pad needs it.
#[derive(Clone, Copy)]
pub struct Identity {
    pub name: &'static str,
    pub descriptors: Descriptors,
    /// The report from the held frame and pins.
    pub encode: fn(&Frame, PinSample) -> Vec<u8>,
    pub feedback: fn(&[u8]) -> Option<Feedback>,
    /// The replies to vendor IN requests to an interface (the firmware
    /// gives the same); `None` stalls them.
    pub vendor_in: Option<VendorIn>,
    /// The report descriptor of interface 0, for a HID identity.
    pub hid_report: Option<&'static [u8]>,
    /// The replies to GET_REPORT of a feature report (the PS3).
    pub feature_in: Option<FeatureIn>,
    /// The firmware mode, for the control channel on EP0 (every mode but
    /// learn) and on the vendor interface (HID, keyboard, XInput++).
    pub mode: Option<Mode>,
    /// The Switch Pro: the reports come from its state machine, which the
    /// OUT endpoint feeds (the handshake), not from `encode` and
    /// `feedback`.
    pub switch_pro: bool,
}

pub const XINPUT: Identity = Identity {
    name: "xinput",
    descriptors: xinput::DESCRIPTORS,
    encode: |f, _| xinput::encode(f).to_vec(),
    feedback: xinput::feedback,
    vendor_in: Some(xinput::capabilities),
    hid_report: None,
    feature_in: None,
    mode: Some(Mode::XInput),
    switch_pro: false,
};

/// XInput++, `1209:0005`: XInput's gamepad interface and reports, and the
/// control channel's vendor interface as interface 1.
pub const XINPUT_PLUS: Identity = Identity {
    name: "xinput-plus",
    descriptors: xinput_plus::DESCRIPTORS,
    encode: |f, _| xinput::encode(f).to_vec(),
    feedback: xinput::feedback,
    vendor_in: Some(xinput::capabilities),
    hid_report: None,
    feature_in: None,
    mode: Some(Mode::XInputPlus),
    switch_pro: false,
};

pub const HID_GAMEPAD: Identity = Identity {
    name: "hid",
    descriptors: hid_gamepad::DESCRIPTORS,
    encode: |f, _| hid_gamepad::encode(f).to_vec(),
    feedback: |_| None,
    vendor_in: None,
    hid_report: Some(hid_gamepad::REPORT_DESCRIPTOR),
    feature_in: None,
    mode: Some(Mode::Hid),
    switch_pro: false,
};

pub const KEYBOARD: Identity = Identity {
    name: "keyboard",
    descriptors: keyboard::DESCRIPTORS,
    encode: |f, _| keyboard::encode(f).to_vec(),
    feedback: keyboard::feedback,
    vendor_in: None,
    hid_report: Some(keyboard::REPORT_DESCRIPTOR),
    feature_in: None,
    mode: Some(Mode::Keyboard),
    switch_pro: false,
};

pub const HORI: Identity = Identity {
    name: "hori",
    descriptors: hori::DESCRIPTORS,
    encode: |f, _| hori::encode(f).to_vec(),
    feedback: |_| None,
    vendor_in: None,
    hid_report: Some(hori::REPORT_DESCRIPTOR),
    feature_in: None,
    mode: Some(Mode::Switch),
    switch_pro: false,
};

/// The PS3 identity, a DualShock 3, `054c:0268`. Its feature replies
/// come from a fresh `ps3::Features` with the address of [`VPAD_UID`]:
/// hid-sony only reads them (0xF2, 0xF5). The output report (the LEDs,
/// the rumble) comes as SET_REPORT and is logged.
pub const PS3: Identity = Identity {
    name: "ps3",
    descriptors: ps3::DESCRIPTORS,
    encode: |f, _| ps3::encode(f).to_vec(),
    feedback: ps3::feedback,
    vendor_in: None,
    hid_report: Some(ps3::REPORT_DESCRIPTOR),
    feature_in: Some(|id| {
        let mut out = [0u8; ps3::FEATURE_MAX];
        let f = ps3::Features::new(switch_pro::address_from_uid(VPAD_UID));
        f.get(id, &mut out).map(|n| out[..n].to_vec())
    }),
    mode: Some(Mode::Ps3),
    switch_pro: false,
};

pub const LEARN: Identity = Identity {
    name: "learn",
    descriptors: learn::DESCRIPTORS,
    encode: |_, pins| learn::encode(pins).to_vec(),
    feedback: |_| None,
    vendor_in: None,
    hid_report: Some(learn::REPORT_DESCRIPTOR),
    feature_in: None,
    mode: None,
    switch_pro: false,
};

/// The Switch Pro Controller, `057e:2009`. Its reports and its OUT
/// endpoint go through one [`SwitchPro`], as in the firmware
/// (`pad-rp/src/switch_pro.rs`).
pub const SWITCH_PRO: Identity = Identity {
    name: "switch-pro",
    descriptors: switch_pro::DESCRIPTORS,
    // Not used: the state machine writes the reports.
    encode: |_, _| Vec::new(),
    feedback: |_| None,
    vendor_in: None,
    hid_report: Some(switch_pro::REPORT_DESCRIPTOR),
    feature_in: None,
    mode: Some(Mode::SwitchPro),
    switch_pro: true,
};

/// The board ID of the virtual Switch Pro, for its Bluetooth address,
/// without `--board-uid`.
const VPAD_UID: [u8; 8] = *b"vpad-uid";

/// The board ID in `Hello`, without `--board-uid`.
const HELLO_UID: [u8; 8] = *b"vpad\0\0\0\x01";

/// Every identity, by the name on the command line.
pub const IDENTITIES: [Identity; 8] = [XINPUT, HID_GAMEPAD, KEYBOARD, HORI, LEARN, SWITCH_PRO, XINPUT_PLUS, PS3];

pub struct Options {
    /// The UDC driver and device: `dummy_udc` and `dummy_udc.0`.
    pub driver: String,
    pub device: String,
    /// Log every setup packet.
    pub verbose: bool,
    /// `--board-uid`: the board ID in `Hello` and the Switch Pro's
    /// address. `None` keeps the defaults, so two vpads need it to differ.
    pub board_uid: Option<[u8; 8]>,
}

impl Default for Options {
    fn default() -> Self {
        Self { driver: "dummy_udc".into(), device: "dummy_udc.0".into(), verbose: false, board_uid: None }
    }
}

/// What the input source and the gadget share.
#[derive(Clone, Default)]
pub struct Shared {
    /// The USB buttons held by name (`south`, `dpad-up`): they go to the
    /// report as they are.
    pub frame: Arc<Mutex<Frame>>,
    /// The held pins: the pad's own keys (`key-b1`, `gpio6`). The learn
    /// identity sends them; the other identities give them to the
    /// firmware's input pass ([`crate::pad`]).
    pub pins: Arc<Mutex<PinSample>>,
    /// The input pass's frame from the held pins (the pin map, SOCD, the
    /// Fn key's layers).
    pub keys: Arc<Mutex<Frame>>,
    /// Set when the host has configured the device.
    pub configured: Arc<AtomicBool>,
}

impl Shared {
    /// The frame that the report sends: the input pass's, with the USB
    /// buttons held by name added.
    pub fn report_frame(&self) -> Frame {
        merge(*self.frame.lock().unwrap(), *self.keys.lock().unwrap())
    }
}

/// `keys` (the input pass's frame) with the buttons and directions of
/// `direct` added.
pub fn merge(direct: Frame, keys: Frame) -> Frame {
    Frame { buttons: keys.buttons | direct.buttons, dpad: keys.dpad | direct.dpad, ..keys }
}

/// Runs the gadget until an error. Blocks.
pub fn run(id: Identity, opts: &Options, shared: Shared) -> io::Result<()> {
    let g = RawGadget::open(raw::DEVICE).map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", raw::DEVICE)))?;
    let g = Arc::new(g);
    g.init(&opts.driver, &opts.device, raw::SPEED_FULL)
        .and_then(|()| g.run())
        .map_err(|e| io::Error::new(e.kind(), format!("start on {}/{}: {e}", opts.driver, opts.device)))?;
    eprintln!("vpad: {} on {}, full speed", id.name, opts.device);

    let endpoints: Vec<Endpoint> = id.descriptors.interfaces.iter().flat_map(|i| i.endpoints.iter().copied()).collect();
    let mut ep0: Option<Ep0> = None;
    let mut configuration = 0u8;
    let mut started = false;
    let hello_uid = opts.board_uid.unwrap_or(HELLO_UID);
    let chan =
        id.mode.map(|m| Channel::start(m, id.descriptors.channel_interface().is_some(), hello_uid, shared.clone()));
    // The Switch Pro's state, shared by its IN and OUT threads.
    let pro = Arc::new(Mutex::new(SwitchPro::new(switch_pro::address_from_uid(opts.board_uid.unwrap_or(VPAD_UID)))));

    loop {
        let e = g.fetch_event()?;
        match e.kind {
            event::CONNECT => {
                eprintln!("vpad: connect");
                ep0 = Some(build_ep0(&g, id, &endpoints)?);
            }
            event::CONTROL => {
                let Some(setup) = Setup::parse(&e.data) else {
                    eprintln!("vpad: short setup packet {:02x?}", e.data);
                    continue;
                };
                if ep0.is_none() {
                    ep0 = Some(build_ep0(&g, id, &endpoints)?);
                }
                // The control channel's vendor requests to the device.
                if let Some(c) = &chan
                    && let Some(result) = channel_ep0(&g, c, &setup)
                {
                    if opts.verbose {
                        eprintln!("vpad: ep0 {setup:02x?} -> channel");
                    }
                    if let Err(err) = result {
                        eprintln!("vpad: ep0 {setup:02x?}: {err}");
                    }
                    continue;
                }
                let reply = ep0.as_ref().unwrap().handle(&setup, configuration);
                if opts.verbose {
                    eprintln!("vpad: ep0 {setup:02x?} -> {reply:02x?}");
                }
                let result = match reply {
                    Reply::Data(d) if setup.is_in() => g.ep0_write(&d, setup.length).map(drop),
                    Reply::Ack if setup.request_type == 0x21 && setup.request == hid::SET_REPORT => {
                        set_report(&g, &setup, id.feedback)
                    }
                    Reply::Data(_) | Reply::Ack => ack(&g, &setup),
                    Reply::Stall => g.ep0_stall(),
                    Reply::Configure(value) => {
                        if value != 0 && !started {
                            let config = ep0.as_ref().unwrap().config();
                            let handles = start_endpoints(&g, id, config, &shared, &pro, opts.verbose)?;
                            if let Some(c) = &chan {
                                start_channel(&g, id, config, &handles, c)?;
                            }
                            g.vbus_draw(u32::from(id.descriptors.device.max_power_ma / 2))?;
                            started = true;
                        }
                        if value != 0 {
                            g.configure()?;
                            eprintln!("vpad: configured");
                        }
                        configuration = value;
                        shared.configured.store(value != 0, Ordering::SeqCst);
                        ack(&g, &setup)
                    }
                };
                if let Err(err) = result {
                    eprintln!("vpad: ep0 {setup:02x?}: {err}");
                }
            }
            event::RESET => {
                // The endpoints stay enabled; the threads retry until the
                // host configures the device again.
                eprintln!("vpad: reset");
                if let Some(c) = &chan {
                    c.reset();
                }
                pro.lock().unwrap().bus_reset();
                configuration = 0;
                shared.configured.store(false, Ordering::SeqCst);
            }
            event::DISCONNECT => {
                eprintln!("vpad: disconnect");
                shared.configured.store(false, Ordering::SeqCst);
            }
            event::SUSPEND => eprintln!("vpad: suspend"),
            event::RESUME => eprintln!("vpad: resume"),
            other => eprintln!("vpad: event {other}"),
        }
    }
}

/// A vendor request to the device for the channel: `None` when it is not
/// the channel's (then the identity's EP0 answers it).
fn channel_ep0(g: &RawGadget, c: &Channel, s: &Setup) -> Option<io::Result<()>> {
    let setup = channel::Setup {
        request_type: s.request_type,
        request: s.request,
        value: s.value,
        index: s.index,
        length: s.length,
    };
    padii_proto::ep0::Ep0Op::parse(&setup)?;
    if s.request_type & 0x80 != 0 {
        let reply = c.control_in(&setup)?;
        return Some(if reply.is_empty() { ack(g, s) } else { g.ep0_write(&reply, s.length).map(drop) });
    }
    // raw_gadget acks the status stage with the data stage, so a refused
    // Submit cannot stall here as on the pad: it is logged (and Status's
    // `last_result` says why, as on the pad).
    let mut buf = vec![0; s.length as usize];
    Some(g.ep0_read(&mut buf).map(|n| {
        if c.control_out(&setup, &buf[..n]) == Some(false) {
            eprintln!("vpad: channel: Submit refused (the pad stalls it)");
        }
    }))
}

/// Starts the threads of the vendor interface's endpoints: frames from
/// the OUT endpoint into the channel, and its replies and events out on
/// the IN endpoint, in 64-byte packets.
fn start_channel(g: &Arc<RawGadget>, id: Identity, config: &[u8], handles: &[u32], c: &Channel) -> io::Result<()> {
    let Some(at) = id.descriptors.channel_interface() else { return Ok(()) };
    let first: usize = id.descriptors.interfaces[..at].iter().map(|i| i.endpoints.len()).sum();
    let count = id.descriptors.interfaces[at].endpoints.len();
    let descriptors = endpoint_descriptors(config);
    let mut ep_in = None;
    let mut ep_out = None;
    for (d, h) in descriptors.iter().zip(handles).skip(first).take(count) {
        let h = *h;
        if d[2] & 0x80 != 0 {
            ep_in = Some(h);
        } else {
            ep_out = Some(h);
        }
    }
    let (Some(ep_in), Some(ep_out)) = (ep_in, ep_out) else {
        return Err(io::Error::other("the vendor interface needs an IN and an OUT endpoint"));
    };
    let (gi, ci) = (g.clone(), c.clone());
    thread::spawn(move || {
        loop {
            let Some(frame) = ci.next_in() else {
                thread::sleep(Duration::from_millis(1));
                continue;
            };
            for p in Packets::new(&frame) {
                if let Err(e) = gi.ep_write(ep_in, p) {
                    eprintln!("vpad: channel IN: {e}");
                    break;
                }
            }
        }
    });
    let (go, co) = (g.clone(), c.clone());
    thread::spawn(move || {
        let mut r = Reassembler::new();
        let mut buf = [0u8; 64];
        loop {
            match go.ep_read(ep_out, &mut buf) {
                Ok(n) => match r.push(&buf[..n]) {
                    Assembled::Frame(f) => co.vendor_frame(f),
                    Assembled::More => {}
                    Assembled::Overflow => eprintln!("vpad: channel OUT: frame too long"),
                },
                Err(e) => {
                    eprintln!("vpad: channel OUT: {e}");
                    r.reset();
                    thread::sleep(Duration::from_millis(100));
                }
            }
        }
    });
    eprintln!("vpad: control channel on interface {at}");
    Ok(())
}

/// Acks a request with no data stage, or reads and drops an OUT data stage.
fn ack(g: &RawGadget, s: &Setup) -> io::Result<()> {
    let mut buf = vec![0; if s.request_type & 0x80 == 0 { s.length as usize } else { 0 }];
    g.ep0_read(&mut buf).map(drop)
}

/// Reads the data stage of a HID SET_REPORT (the keyboard LEDs come this
/// way) and logs it.
fn set_report(g: &RawGadget, s: &Setup, feedback: fn(&[u8]) -> Option<Feedback>) -> io::Result<()> {
    let mut buf = vec![0; s.length as usize];
    let n = g.ep0_read(&mut buf)?;
    match feedback(&buf[..n]) {
        Some(Feedback { led: Some(p), .. }) => eprintln!("vpad: set_report: led {p:#04x}"),
        _ => eprintln!("vpad: set_report {:#06x}: {:02x?}", s.value, &buf[..n]),
    }
    Ok(())
}

/// Fits the endpoints on the UDC and builds the EP0 view.
fn build_ep0(g: &RawGadget, id: Identity, endpoints: &[Endpoint]) -> io::Result<Ep0> {
    let udc = g.eps_info()?;
    let addresses = plan(&udc, endpoints).map_err(io::Error::other)?;
    let mut config = vec![0u8; 1024];
    let n = id.descriptors.write_config(&mut config).ok_or_else(|| io::Error::other("config too long"))?;
    config.truncate(n);
    patch_config(&mut config, &addresses);
    for (e, a) in endpoints.iter().zip(&addresses) {
        if e.address != *a {
            eprintln!("vpad: endpoint {:#04x} moved to {a:#04x} (no free UDC endpoint at its address)", e.address);
        }
    }
    let mut ep0 = Ep0::new(id.descriptors, config);
    if let Some(f) = id.vendor_in {
        ep0 = ep0.with_vendor_in(f);
    }
    if let Some(r) = id.hid_report {
        ep0 = ep0.with_hid_report(r);
    }
    if let Some(f) = id.feature_in {
        ep0 = ep0.with_feature_in(f);
    }
    Ok(ep0)
}

/// Enables every endpoint of the configuration, then starts the report
/// writer and the feedback reader on the first interface's endpoints.
/// Returns the endpoint handles, in the configuration's order.
fn start_endpoints(
    g: &Arc<RawGadget>,
    id: Identity,
    config: &[u8],
    shared: &Shared,
    pro: &Arc<Mutex<SwitchPro>>,
    verbose: bool,
) -> io::Result<Vec<u32>> {
    let descriptors = endpoint_descriptors(config);
    let mut handles = Vec::with_capacity(descriptors.len());
    for d in &descriptors {
        let h = g.ep_enable(d).map_err(|e| io::Error::new(e.kind(), format!("enable endpoint {:#04x}: {e}", d[2])))?;
        handles.push(h);
    }
    let first = id.descriptors.interfaces.first().map_or(0, |i| i.endpoints.len());
    let report_in = (0..first).find(|&i| descriptors[i][2] & 0x80 != 0);
    let feedback_out = (0..first).find(|&i| descriptors[i][2] & 0x80 == 0);

    if id.switch_pro {
        if let Some(i) = report_in {
            start_switch_pro_in(g.clone(), handles[i], shared.clone(), pro.clone());
        }
        if let Some(i) = feedback_out {
            start_switch_pro_out(g.clone(), handles[i], pro.clone());
        }
        return Ok(handles);
    }
    if let Some(i) = report_in {
        let (g, h, shared, encode) = (g.clone(), handles[i], shared.clone(), id.encode);
        thread::spawn(move || {
            let mut failing = false;
            let mut sent = 0u64;
            loop {
                let pins = *shared.pins.lock().unwrap();
                let report = encode(&shared.report_frame(), pins);
                match g.ep_write(h, &report) {
                    Ok(_) => {
                        if failing || (verbose && sent == 0) {
                            eprintln!("vpad: reports flow");
                        }
                        failing = false;
                        sent += 1;
                    }
                    Err(e) => {
                        if !failing {
                            eprintln!("vpad: report write: {e}");
                        }
                        failing = true;
                        thread::sleep(Duration::from_millis(50));
                    }
                }
            }
        });
    }
    if let Some(i) = feedback_out {
        let (g, h, feedback) = (g.clone(), handles[i], id.feedback);
        thread::spawn(move || {
            let mut buf = [0u8; 64];
            loop {
                match g.ep_read(h, &mut buf) {
                    Ok(n) => match feedback(&buf[..n]) {
                        Some(Feedback { rumble: Some((l, r)), .. }) => eprintln!("vpad: out: rumble {l} {r}"),
                        Some(Feedback { led: Some(p), .. }) => eprintln!("vpad: out: led {p}"),
                        _ => eprintln!("vpad: out: {:02x?}", &buf[..n]),
                    },
                    Err(e) => {
                        eprintln!("vpad: feedback read: {e}");
                        thread::sleep(Duration::from_millis(500));
                    }
                }
            }
        });
    }
    Ok(handles)
}

/// The Switch Pro's report writer: the waiting reply, else a full report
/// while the host streams, at each poll (the write waits for the host).
/// With nothing to send, it looks again 1 ms later.
fn start_switch_pro_in(g: Arc<RawGadget>, h: u32, shared: Shared, pro: Arc<Mutex<SwitchPro>>) {
    thread::spawn(move || {
        let mut failing = false;
        loop {
            let f = shared.report_frame();
            let mut out = [0u8; switch_pro::REPORT_LEN];
            if !pro.lock().unwrap().next_report(&f, &mut out) {
                thread::sleep(Duration::from_millis(1));
                continue;
            }
            match g.ep_write(h, &out) {
                Ok(_) => {
                    if failing {
                        eprintln!("vpad: reports flow");
                    }
                    failing = false;
                }
                Err(e) => {
                    if !failing {
                        eprintln!("vpad: report write: {e}");
                    }
                    failing = true;
                    thread::sleep(Duration::from_millis(50));
                }
            }
        }
    });
}

/// The Switch Pro's OUT endpoint: each report into the state machine;
/// the player lights and a rumble are logged.
fn start_switch_pro_out(g: Arc<RawGadget>, h: u32, pro: Arc<Mutex<SwitchPro>>) {
    thread::spawn(move || {
        let mut buf = [0u8; 64];
        loop {
            match g.ep_read(h, &mut buf) {
                Ok(n) => {
                    let fb = pro.lock().unwrap().output(&buf[..n]);
                    if let Some(l) = fb.led {
                        eprintln!("vpad: out: player lights {l:#04x}");
                    }
                    if let Some((l, r)) = fb.rumble
                        && (l, r) != (0, 0)
                    {
                        eprintln!("vpad: out: rumble {l} {r}");
                    }
                }
                Err(e) => {
                    eprintln!("vpad: feedback read: {e}");
                    thread::sleep(Duration::from_millis(500));
                }
            }
        }
    });
}

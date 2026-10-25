//! The gadget loop: events from `raw_gadget`, EP0 replies, and one thread
//! each for the report endpoint (IN) and the feedback endpoint (OUT).

use crate::endpoints::{endpoint_descriptors, patch_config, plan};
use crate::ep0::{Ep0, Reply, Setup};
use crate::raw::{self, RawGadget, event};
use pad_core::Frame;
use pad_identity::{Descriptors, Endpoint, Feedback, xinput};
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
    pub encode: fn(&Frame) -> Vec<u8>,
    pub feedback: fn(&[u8]) -> Option<Feedback>,
    /// Answer the XInput vendor request with the current report.
    pub vendor_report: bool,
}

pub const XINPUT: Identity = Identity {
    name: "xinput",
    descriptors: xinput::DESCRIPTORS,
    encode: |f| xinput::encode(f).to_vec(),
    feedback: xinput::feedback,
    vendor_report: true,
};

pub struct Options {
    /// The UDC driver and device: `dummy_udc` and `dummy_udc.0`.
    pub driver: String,
    pub device: String,
    /// Log every setup packet.
    pub verbose: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self { driver: "dummy_udc".into(), device: "dummy_udc.0".into(), verbose: false }
    }
}

/// What the input source and the gadget share.
#[derive(Clone, Default)]
pub struct Shared {
    pub frame: Arc<Mutex<Frame>>,
    /// Set when the host has configured the device.
    pub configured: Arc<AtomicBool>,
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

    loop {
        let e = g.fetch_event()?;
        match e.kind {
            event::CONNECT => {
                eprintln!("vpad: connect");
                ep0 = Some(build_ep0(&g, id, &endpoints, &shared)?);
            }
            event::CONTROL => {
                let Some(setup) = Setup::parse(&e.data) else {
                    eprintln!("vpad: short setup packet {:02x?}", e.data);
                    continue;
                };
                if ep0.is_none() {
                    ep0 = Some(build_ep0(&g, id, &endpoints, &shared)?);
                }
                let reply = ep0.as_ref().unwrap().handle(&setup, configuration);
                if opts.verbose {
                    eprintln!("vpad: ep0 {setup:02x?} -> {reply:02x?}");
                }
                let result = match reply {
                    Reply::Data(d) if setup.is_in() => g.ep0_write(&d).map(drop),
                    Reply::Data(_) | Reply::Ack => ack(&g, &setup),
                    Reply::Stall => g.ep0_stall(),
                    Reply::Configure(value) => {
                        if value != 0 && !started {
                            let config = ep0.as_ref().unwrap().config();
                            start_endpoints(&g, id, config, &shared, opts.verbose)?;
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

/// Acks a request with no data stage, or reads and drops an OUT data stage.
fn ack(g: &RawGadget, s: &Setup) -> io::Result<()> {
    let mut buf = vec![0; if s.request_type & 0x80 == 0 { s.length as usize } else { 0 }];
    g.ep0_read(&mut buf).map(drop)
}

/// Fits the endpoints on the UDC and builds the EP0 view.
fn build_ep0(g: &RawGadget, id: Identity, endpoints: &[Endpoint], shared: &Shared) -> io::Result<Ep0> {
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
    let ep0 = Ep0::new(id.descriptors, config);
    Ok(if id.vendor_report {
        let frame = shared.frame.clone();
        let encode = id.encode;
        ep0.with_vendor_report(move || encode(&frame.lock().unwrap()))
    } else {
        ep0
    })
}

/// Enables every endpoint of the configuration, then starts the report
/// writer and the feedback reader on the first interface's endpoints.
fn start_endpoints(g: &Arc<RawGadget>, id: Identity, config: &[u8], shared: &Shared, verbose: bool) -> io::Result<()> {
    let descriptors = endpoint_descriptors(config);
    let mut handles = Vec::with_capacity(descriptors.len());
    for d in &descriptors {
        let h = g.ep_enable(d).map_err(|e| io::Error::new(e.kind(), format!("enable endpoint {:#04x}: {e}", d[2])))?;
        handles.push(h);
    }
    let first = id.descriptors.interfaces.first().map_or(0, |i| i.endpoints.len());
    let report_in = (0..first).find(|&i| descriptors[i][2] & 0x80 != 0);
    let feedback_out = (0..first).find(|&i| descriptors[i][2] & 0x80 == 0);

    if let Some(i) = report_in {
        let (g, h, frame, encode) = (g.clone(), handles[i], shared.frame.clone(), id.encode);
        thread::spawn(move || {
            let mut failing = false;
            let mut sent = 0u64;
            loop {
                let report = encode(&frame.lock().unwrap());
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
    Ok(())
}

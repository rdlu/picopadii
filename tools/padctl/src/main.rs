//! padctl: the control channel on EP0 from the PC (Linux usbfs).
//!
//! ```text
//! padctl hello              the pad's model, firmware build and mode
//! padctl bootsel [--wait S] restart into BOOTSEL; wait S seconds (5) for 2e8a:0003
//! padctl restart            restart the pad (its boot mode)
//! ```
//!
//! It finds the pad by our identities' VID:PID, leaves alone any device
//! without the passive signature (the PC identities' vendor interface)
//! or whose `Hello` is not `PADP`, and claims no interface: the kernel
//! driver of interface 0 stays bound (src/usbfs.rs).

use pad_proto::msg::{Cap, RestartTarget};
use pad_proto::session::Seq;
use padctl::client::{Client, ClientError, PadInfo, Restarted, mode_name, random_u16};
use padctl::find::{self, BOOTSEL_ID, BOOTSEL_ID_RP2350, Candidate, Verdict};
use padctl::usbfs::UsbDev;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

const USAGE: &str = "usage: padctl [--sys DIR] <hello | bootsel [--wait SECONDS] | restart>";

struct Found {
    candidate: Candidate,
    client: Client<UsbDev>,
    info: PadInfo,
}

/// The one pad running this firmware, with a session; every other
/// candidate is reported and left alone.
fn find_pad(sys: &Path) -> Result<Found, String> {
    let mut found = Vec::new();
    let candidates = find::candidates(sys);
    for c in candidates.iter().cloned() {
        let at = format!("{} ({}, {})", c.id(), c.identity, c.node().display());
        match find::verdict(&c) {
            Verdict::LeaveAlone(why) => {
                eprintln!("{at}: left alone: {why}");
                continue;
            }
            Verdict::Signature | Verdict::Probe => {}
        }
        let dev = match UsbDev::open(&c.node()) {
            Ok(d) => d,
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                let user = std::env::var("USER").unwrap_or_else(|_| "$USER".into());
                eprintln!(
                    "{at}: no access to {node} ({e}). For this plug-in:\n  pkexec setfacl -m u:{user}:rw {node}\n\
                     or a udev rule with TAG+=\"uaccess\" for {id} (70-gamepadii.rules covers 045e:028e only)",
                    node = c.node().display(),
                    id = c.id(),
                );
                continue;
            }
            Err(e) => {
                eprintln!("{at}: cannot open: {e}");
                continue;
            }
        };
        let mut client = Client::new(dev);
        match client.hello(random_u16()) {
            Ok(info) => found.push(Found { candidate: c, client, info }),
            Err(e @ ClientError::NotOurs(_)) => eprintln!("{at}: left alone: {e}"),
            Err(e) => eprintln!("{at}: {e}"),
        }
    }
    match found.len() {
        1 => Ok(found.pop().unwrap()),
        0 if candidates.is_empty() => Err(format!(
            "no pad found: none of {} is on the bus",
            pad_proto::usb::IDENTITIES
                .iter()
                .map(|i| format!("{:04x}:{:04x}", i.0, i.1))
                .collect::<Vec<_>>()
                .join(", ")
        )),
        0 => Err("no pad running this firmware found (see above)".into()),
        n => Err(format!("{n} pads running this firmware: unplug all but one")),
    }
}

fn hello(sys: &Path) -> Result<(), String> {
    let mut f = find_pad(sys)?;
    let i = &f.info;
    let status = f.client.status().map_err(|e| format!("Status: {e}"))?;
    println!("device:   {} at {}", f.candidate.id(), f.candidate.node().display());
    println!("model:    {} ({}, board {})", i.model_id, i.board_name, i.board);
    println!("firmware: build {}, channel {}.{}", i.build_id, i.major, i.minor);
    println!("mode:     {}", mode_name(status.mode));
    println!("uid:      {}", i.board_uid.iter().map(|b| format!("{b:02x}")).collect::<String>());
    let modes: Vec<_> = i.modes.iter().map(|m| mode_name(Some(*m))).collect();
    println!("modes:    {}", modes.join(", "));
    println!("uptime:   {:.1} s", status.uptime_ms as f64 / 1000.0);
    println!(
        "restart:  {}; bootsel: {}",
        if i.has(Cap::Restart) { "yes" } else { "no" },
        if i.has(Cap::RestartBootsel) { "yes" } else { "no" }
    );
    Ok(())
}

fn bootsel_present(sys: &Path) -> bool {
    find::present(sys, BOOTSEL_ID) || find::present(sys, BOOTSEL_ID_RP2350)
}

fn restart(sys: &Path, into: RestartTarget, wait: Duration) -> Result<(), String> {
    if into == RestartTarget::Bootsel && bootsel_present(sys) && find::candidates(sys).is_empty() {
        println!("already in BOOTSEL (2e8a:0003)");
        return Ok(());
    }
    let mut f = find_pad(sys)?;
    println!(
        "{} at {}: {}, build {}",
        f.candidate.id(),
        f.candidate.node().display(),
        f.info.model_id,
        f.info.build_id
    );
    let mut seq = Seq::new(random_u16());
    match f.client.restart(&f.info, into, &mut seq).map_err(|e| format!("Restart: {e}"))? {
        Restarted::Done(effect) => println!("the pad took Restart ({effect:?}); it leaves the bus"),
        Restarted::Unconfirmed(e) => println!("Restart submitted; the reply did not arrive ({e}): checking the bus"),
    }
    drop(f);
    if into != RestartTarget::Bootsel {
        return Ok(());
    }
    let deadline = Instant::now() + wait;
    while Instant::now() < deadline {
        if bootsel_present(sys) {
            println!("in BOOTSEL (2e8a:0003)");
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err(format!("no BOOTSEL device (2e8a:0003) within {:.1} s", wait.as_secs_f64()))
}

fn run(args: &[String]) -> Result<(), String> {
    let mut sys = PathBuf::from(find::SYS_USB);
    let mut wait = Duration::from_secs(5);
    let mut cmd = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--sys" => sys = it.next().ok_or(USAGE)?.into(),
            "--wait" => {
                let s: f64 = it.next().and_then(|s| s.parse().ok()).ok_or(USAGE)?;
                wait = Duration::from_secs_f64(s.max(0.0));
            }
            "-h" | "--help" => {
                println!("{USAGE}");
                return Ok(());
            }
            c if cmd.is_none() && !c.starts_with('-') => cmd = Some(c.to_string()),
            _ => return Err(USAGE.into()),
        }
    }
    match cmd.as_deref() {
        Some("hello") => hello(&sys),
        Some("bootsel") => restart(&sys, RestartTarget::Bootsel, wait),
        Some("restart") => restart(&sys, RestartTarget::Pad, wait),
        _ => Err(USAGE.into()),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("padctl: {e}");
            ExitCode::FAILURE
        }
    }
}

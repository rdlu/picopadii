//! padctl: the control channel on EP0 from the PC (Linux usbfs).
//!
//! ```text
//! padctl hello              the pad's model, firmware build and mode
//! padctl bootsel [--wait S] restart into BOOTSEL; wait S seconds (5) for 2e8a:0003
//! padctl restart            restart the pad (its boot mode)
//! padctl get global         the global settings, set or default
//! padctl set global F=V ... change global fields (V `default` clears one), then save;
//!                           --no-save: RAM only; --force: save over a newer firmware's record
//! padctl save [--force]     save the RAM config to the flash
//! padctl revert             drop the unsaved changes (the flash's config again)
//! ```
//!
//! It finds the pad by our identities' VID:PID, leaves alone any device
//! without the passive signature (the vendor interface in HID and
//! keyboard, the serial number mark in XInput) or whose `Hello` is not
//! `PADP`, and claims no interface: the kernel
//! driver of interface 0 stays bound (src/usbfs.rs).

use pad_proto::msg::{Cap, RestartTarget, status_flags};
use pad_proto::session::Seq;
use padctl::client::{Client, ClientError, PadInfo, Restarted, mode_name, random_u16};
use padctl::find::{self, BOOTSEL_ID, BOOTSEL_ID_RP2350, Candidate, Verdict};
use padctl::global;
use padctl::usbfs::UsbDev;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

const USAGE: &str = "usage: padctl [--sys DIR] <command>
  hello                       the pad's model, firmware build and mode
  bootsel [--wait SECONDS]    restart into BOOTSEL and wait for 2e8a:0003
  restart                     restart the pad in its boot mode
  get global                  the global settings, and which are set
  set global FIELD=VALUE ...  change global settings, then save and read back
      [--no-save] [--force]   --no-save: RAM only; --force: save over a newer firmware's record
      fields: default_profile theme inverted_bar sidebar led_brightness fn_hold_ms
              keep_layer_open default_mode turbo_rate zen_tap; VALUE `default` clears one
  save [--force]              save the RAM config to the flash
  revert                      drop every unsaved change (RAM from the flash again)";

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
            Verdict::Signature | Verdict::SerialMark | Verdict::Probe => {}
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

/// The pad, its board and model, and a fresh seq: what a config command
/// starts with.
fn open_config(sys: &Path) -> Result<(Found, Seq), String> {
    let f = find_pad(sys)?;
    println!(
        "{} at {}: {}, build {}",
        f.candidate.id(),
        f.candidate.node().display(),
        f.info.model_id,
        f.info.build_id
    );
    Ok((f, Seq::new(random_u16())))
}

fn get_global(sys: &Path) -> Result<(), String> {
    let (mut f, mut seq) = open_config(sys)?;
    let (board, model) = global::model_of(&f.info.board, &f.info.model_id)?;
    let (rec, config_gen) = global::read(&mut f.client, &f.info, &mut seq)?;
    println!("global (config_gen {config_gen}; set = differs from the default, a save keeps it):");
    print!("{}", global::show(&global::lines(&rec, board, model)?));
    unsaved_note(&mut f);
    Ok(())
}

fn unsaved_note(f: &mut Found) {
    if let Ok(s) = f.client.status()
        && s.flags & status_flags::UNSAVED != 0
    {
        println!("the pad has unsaved changes: RAM differs from the flash");
    }
}

fn set_global(sys: &Path, edits: &[String], opts: global::SetOptions) -> Result<(), String> {
    // A typo never reaches the bus.
    global::check_edits(edits)?;
    let (mut f, mut seq) = open_config(sys)?;
    let (board, model) = global::model_of(&f.info.board, &f.info.model_id)?;
    let out = global::set_global(&mut f.client, &f.info, &mut seq, edits, opts, &mut |s| println!("{s}"))?;
    let before = global::lines(&out.before, board, model)?;
    let after = global::lines(&out.after, board, model)?;
    println!("global, read back:");
    for (b, a) in before.iter().zip(&after) {
        let mark = if b != a { "*" } else { " " };
        let line = global::show(std::slice::from_ref(a));
        let was = if b.value != a.value { format!("   (was {})", b.value) } else { String::new() };
        println!("{mark} {}{was}", line.trim_end());
    }
    unsaved_note(&mut f);
    Ok(())
}

fn save(sys: &Path, force: bool) -> Result<(), String> {
    let (mut f, mut seq) = open_config(sys)?;
    match global::save(&mut f.client, &f.info, &mut seq, force, &mut |s| println!("{s}"))? {
        global::Saved::Forced => println!("saved to flash (over the newer record)"),
        _ => println!("saved to flash"),
    }
    Ok(())
}

fn revert(sys: &Path) -> Result<(), String> {
    let (mut f, mut seq) = open_config(sys)?;
    f.client.revert(&f.info, &mut seq).map_err(|e| format!("Revert: {}", global::explain(&e)))?;
    println!("reverted: the pad runs the config in its flash again (unsaved changes dropped)");
    Ok(())
}

fn run(args: &[String]) -> Result<(), String> {
    let mut sys = PathBuf::from(find::SYS_USB);
    let mut wait = Duration::from_secs(5);
    let mut opts = global::SetOptions { save: true, force: false };
    let mut words: Vec<String> = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--sys" => sys = it.next().ok_or(USAGE)?.into(),
            "--wait" => {
                let s: f64 = it.next().and_then(|s| s.parse().ok()).ok_or(USAGE)?;
                wait = Duration::from_secs_f64(s.max(0.0));
            }
            "--force" => opts.force = true,
            "--no-save" => opts.save = false,
            "-h" | "--help" => {
                println!("{USAGE}");
                return Ok(());
            }
            c if !c.starts_with('-') => words.push(c.to_string()),
            _ => return Err(USAGE.into()),
        }
    }
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["hello"] => hello(&sys),
        ["bootsel"] => restart(&sys, RestartTarget::Bootsel, wait),
        ["restart"] => restart(&sys, RestartTarget::Pad, wait),
        ["get", "global"] => get_global(&sys),
        ["set", "global", edits @ ..] => {
            let edits: Vec<String> = edits.iter().map(std::string::ToString::to_string).collect();
            set_global(&sys, &edits, opts)
        }
        ["save"] => save(&sys, opts.force),
        ["revert"] => revert(&sys),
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

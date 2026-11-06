//! `vpad`: the virtual pad. See `tools/vpad/README.md`.

use std::io::BufRead;
use std::process::ExitCode;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::Duration;
use vpad::gadget::{self, IDENTITIES, Options, Shared};
use vpad::script::{self, Held, Line, Step};

const USAGE: &str = "\
usage: vpad IDENTITY [options]

Presents an identity on dummy_hcd through /dev/raw-gadget. IDENTITY is
xinput (045e:028e), hid (the HID gamepad, 1209:0001), keyboard
(1209:0002, the default keymap), hori (the Switch pad, 0f0d:0092),
switch-pro (the Switch Pro Controller, 057e:2009), ps3 (a DualShock
3, 054c:0268), xinput-plus (XInput++, 1209:0005) or learn (button n
is GPIO n, 1209:0003).

options:
  --script STEPS     hold each state for its time, then release all.
                     STEPS is `state@time,...`, for example
                     `south@100ms,none@50ms,dpad-up+east@200ms`, or
                     with the pad's own keys (the firmware's layers run)
                     `key-fn+key-s2@100ms,none@100ms,key-left@100ms`.
                     The script starts when the host configures the pad.
  --delay TIME       wait this long after configuration before the
                     script (default 1s)
  --once             exit when the script ends
  --udc-driver NAME  default dummy_udc
  --udc-device NAME  default dummy_udc.0
  --board-uid HEX16  the board ID in Hello and the Switch Pro's address,
                     as 16 hex digits (as `padctl hello` shows it), so
                     that two vpads are two pads
  -v                 log every control request

Without --script, stdin holds one state per line (`south+dpad-up`,
`key-fn+key-b1`, `gpio5+gpio27`, `none`), until `quit` or end of input.
A name is a USB button (`south`, `l3`), a pad key (`key-b1`, `key-l3`,
`key-fn`) or a pin (`gpio6`).";

fn main() -> ExitCode {
    match run(std::env::args().skip(1).collect()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("vpad: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: Vec<String>) -> Result<(), String> {
    let mut args = args.into_iter();
    let id = match args.next().as_deref() {
        Some("-h" | "--help") | None => {
            println!("{USAGE}");
            return Ok(());
        }
        Some(name) => match IDENTITIES.iter().find(|i| i.name == name) {
            Some(id) => *id,
            None => return Err(format!("unknown identity `{name}`\n\n{USAGE}")),
        },
    };

    let mut opts = Options::default();
    let mut steps: Option<Vec<Step>> = None;
    let mut delay = Duration::from_secs(1);
    let mut once = false;
    while let Some(a) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("{a} needs a value"));
        match a.as_str() {
            "--script" => steps = Some(script::parse_script(&value()?)?),
            "--delay" => delay = script::parse_duration(&value()?)?,
            "--once" => once = true,
            "--udc-driver" => opts.driver = value()?,
            "--udc-device" => opts.device = value()?,
            "--board-uid" => opts.board_uid = Some(parse_uid(&value()?)?),
            "-v" => opts.verbose = true,
            other => return Err(format!("unknown option `{other}`\n\n{USAGE}")),
        }
    }

    let shared = Shared::default();
    let input = shared.clone();
    match steps {
        Some(steps) => thread::spawn(move || play(&input, &steps, delay, once)),
        None => thread::spawn(move || read_stdin(&input)),
    };
    gadget::run(id, &opts, shared).map_err(|e| e.to_string())
}

/// 16 hex digits into the 8 bytes of a board ID, first byte first.
fn parse_uid(s: &str) -> Result<[u8; 8], String> {
    let bad = || format!("--board-uid needs 16 hex digits, not `{s}`");
    // Not `is_ascii`: `from_str_radix` takes a leading `+`.
    if s.len() != 16 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(bad());
    }
    let mut uid = [0u8; 8];
    for (i, b) in uid.iter_mut().enumerate() {
        *b = u8::from_str_radix(&s[2 * i..2 * i + 2], 16).map_err(|_| bad())?;
    }
    Ok(uid)
}

fn hold(shared: &Shared, held: Held) {
    *shared.frame.lock().unwrap() = held.frame();
    *shared.pins.lock().unwrap() = held.pins();
}

fn play(shared: &Shared, steps: &[Step], delay: Duration, once: bool) {
    while !shared.configured.load(Ordering::SeqCst) {
        thread::sleep(Duration::from_millis(10));
    }
    thread::sleep(delay);
    for step in steps {
        eprintln!(
            "vpad: hold {:?} {:?} pins {:#x} for {:?}",
            step.held.buttons, step.held.dpad, step.held.pins, step.hold
        );
        hold(shared, step.held);
        thread::sleep(step.hold);
    }
    hold(shared, Held::default());
    eprintln!("vpad: script done");
    if once {
        // Let the release reach the host before the gadget goes away.
        thread::sleep(Duration::from_millis(100));
        std::process::exit(0);
    }
}

fn read_stdin(shared: &Shared) {
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        match script::parse_line(&line) {
            Ok(Line::Hold(held)) => hold(shared, held),
            Ok(Line::Nothing) => {}
            Ok(Line::Quit) => break,
            Err(e) => eprintln!("vpad: {e}"),
        }
    }
    std::process::exit(0);
}

#[cfg(test)]
mod tests {
    use super::parse_uid;

    #[test]
    fn board_uid_is_16_hex_digits_first_byte_first() {
        assert_eq!(parse_uid("0011aabbccddeeff"), Ok([0x00, 0x11, 0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff]));
        assert_eq!(parse_uid("7670616400000002"), Ok(*b"vpad\0\0\0\x02"));
        for bad in
            ["", "0011aabbccddeef", "0011aabbccddeeff00", "0011aabbccddeegg", "+011aabbccddeeff", "ééaabbccddeeff"]
        {
            assert!(parse_uid(bad).is_err(), "{bad}");
        }
    }
}

//! padctl: the control channel on EP0 from the PC (Linux usbfs).
//!
//! ```text
//! padctl hello              the pad's model, firmware build and mode
//! padctl status             every Status field: the unsaved sections, the next mode
//! padctl mode MODE          SetMode: the default mode in RAM; --one-boot: the next boot only
//! padctl bootsel [--wait S] restart into BOOTSEL; wait S seconds (5) for 2e8a:0003
//! padctl restart            restart the pad (its boot mode)
//! padctl get global         the global settings, set or default
//! padctl set global F=V ... change global fields (V `default` clears one), then save;
//!                           --no-save: RAM only; --force: save over a newer firmware's record
//! padctl get profile N      profile slot N's fields (0-based), set or default
//! padctl set profile N F=V  change slot N's settings and name (V `default` clears one), then save; --new: an
//!                           empty slot gets the factory profile with the changes
//! padctl choices KIND       the choices the pad has: rumble-effects, rumble-colours
//! padctl preset list        the custom LED presets: slot, name, hash
//! padctl preset get N       preset slot N's fields and colours
//! padctl preset put N F=V   write preset slot N (name pressed colours), then save
//! padctl preset clear N     empty preset slot N, then save
//! padctl game put SRC        the game slot (RAM only) from `profile N` or a CBOR file
//! padctl game get            the game slot's fields, or "not set"
//! padctl game clear          ClearGameSlot: the active profile runs again
//! padctl save [--force]     save the RAM config to the flash
//! padctl revert             drop the unsaved changes (the flash's config again)
//! padctl backup FILE        config backup: every config section into a new FILE
//! padctl restore FILE       config restore: write FILE back, check its hash, save
//! padctl factory-reset --yes  erase the config storage; the pad restarts with the factory config
//! padctl xsm3 load FILE     put the XSM3 key material of FILE on the pad (write only)
//! padctl xsm3 status [FILE] whether the pad has it (its CRC-32; FILE's to compare), the signer's counts
//! padctl xsm3 erase         remove the XSM3 key material from the pad
//! padctl host               what the pad saw on its USB host port since the boot (host-port build)
//! padctl host send BYTES     send hex BYTES to the device on the host port (one interrupt OUT transaction)
//! padctl host control T R V I L [DATA]  one control transfer to the device on the host port, on EP0
//! padctl host --watch [S]    read the record each 200 ms for S seconds; print only what changed
//! padctl capture get [--out FILE]  the capture log of the device side, one line for each entry
//! padctl capture clear       erase the capture log and the arm marker on the pad's flash
//! padctl capture arm         arm a capture for the next plug-in, in any mode
//! ```
//!
//! `backup` and `restore` are the config backup over the channel, not the
//! flash backup of `mise run pad:backup` (picotool, in BOOTSEL).
//!
//! It finds the pad by our identities' VID:PID, leaves alone any device
//! without the passive signature (the vendor interface in HID and
//! keyboard, the serial number mark in XInput) or whose `Hello` is not
//! `PADP`, and claims no interface: the kernel
//! driver of interface 0 stays bound (src/usbfs.rs).

use padctl::find::{self, BOOTSEL_ID, BOOTSEL_ID_RP2350, Candidate};
use padctl::global;
use padctl::usbfs::UsbDev;
use padctl::{
    capture, config_backup, events, game, host, host_switch, images, macros, preset, profile, secret, status, variant,
};
use padii_client::{Client, ClientError, PadInfo, Progress, Restarted, RestoreOptions, Verdict, mode_name, random_u16};
use padii_proto::InputMode;
use padii_proto::msg::{Cap, RestartTarget, status_flags};
use padii_proto::secret::SecretKind;
use padii_proto::session::Seq;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

const USAGE: &str = "usage: padctl [--sys DIR] <command>
  hello                       the pad's model, firmware build and mode
  status                      every Status field: the unsaved sections, the next restart's mode
  events [--seconds N]        read the events for N seconds (default 10), then sum up queued_us
                              for the down and the up edges (only reads)
  mode MODE [--one-boot]      SetMode (RAM only, no restart): MODE is xinput-plus, switch-pro,
                              switch2-pro, xinput, hid, keyboard, switch, ps3 or learn (one boot
                              only); --one-boot: for the next boot only
  bootsel [--wait SECONDS]    restart into BOOTSEL and wait for 2e8a:0003
  restart                     restart the pad in its boot mode
  get global                  the global settings, and which are set
  set global FIELD=VALUE ...  change global settings, then save and read back
      [--no-save] [--force]   --no-save: RAM only; --force: save over a newer firmware's record
      fields: default_profile theme inverted_bar sidebar led_brightness fn_hold_ms
              keep_layer_open default_mode turbo_rate zen_tap led_effect led_colours
              effect_fallback colours_fallback name added; VALUE `default` clears one
      added=off|merge|relay                     the host port's controller (host-port build): relay
                                                restarts the pad as a Switch Pro and copies the
                                                controller; off goes back; merge joins it to the
                                                keys (the profile's added_* fields)
      name=TEXT                                 the pad's name, at most 24 bytes; `name=` or
                                                `name=default`: the default (model + short serial)
      led_effect=EFFECT[:SPEED]|from-profile    EFFECT: pressed static rainbow chase ripple (or 0-4);
                                                SPEED: 0-100, 50 if not given
      led_colours=COLOURS|from-profile          COLOURS: default-colours, a colour set (lavender,
                                                four-colours) or its code (18), custom:PRESET
  profiles                    the slots that hold a profile: name, cycle flag, the content hash, the
                              hashes of the images and of the macros (ListProfiles; only reads)
  get profile SLOT            a profile's fields, and which are set (SLOT 0-15: the screen shows SLOT+1)
  set profile SLOT FIELD=VALUE ...  change a profile, then save and read back [--no-save] [--force]
      [--new]                 --new: an empty slot gets the factory profile with these changes
      fields: name socd dpad_mode four_way invert_x invert_y fn_tap mode turbo led_effect led_colours
              rumble_effect rumble_colour rumble_blink_by rumble_speed key_colours key shift
              variants favourites added_buttons added_sticks added_dead_zone added_gyro added_rumble;
              VALUE `default` clears one (the factory value)
      name=TEXT|default              the profile's name (quote it in the shell: \"name=Street Fighter
                                     6\"), at most the pad's limit (24 characters, 96 bytes); name=
                                     or name=default: no name
      socd=neutral|last-wins|up-priority|first-wins|off|default  (default: last-wins)
      dpad_mode=digital|left-stick|right-stick|default  the D-pad as a D-pad or a stick (default:
                                     digital)
      four_way=true|false  invert_x=true|false  invert_y=true|false   (default: false)
      fn_tap=ACTION|default          the Fn key's tap: an action key (default: turbo, the zen cycle)
      mode=MODE|default              the profile's input mode at plug-in: xinput-plus switch-pro
                                     switch2-pro xinput hid keyboard switch ps3 (default: the
                                     global default_mode)
      turbo=KEY,...|none|default     the keys with turbo on (b1 b2 ...); none: no keys
      led_effect=EFFECT[:SPEED]|default led_colours=COLOURS|default   default: the global fallback
      rumble_effect=EFFECT|default   off dim colour blink blink-dim fast-rainbow fast-chase earthquake
                                     lightning fire glacier-melt, or a code (default: blink)
      rumble_colour=COLOUR|default   own, a solid colour (teal white red orange yellow green cyan blue
                                     indigo purple pink), #RRGGBB, or a code (default: own: none for
                                     the blink, teal for colour, white for lightning)
      rumble_blink_by=both|rate|depth|default  what the strength changes in a blink (default: both)
      rumble_speed=0-100|default  how fast the rumble effects go (default: 50)
      key_colours=ENTRY;...|default  the profile's own key colours over led_colours. ENTRY:
                                     NAME:REST[,PRESSED]; NAME default or a key (b1 l3b ...); a
                                     part [#RRGGBB|off|-][/STEP], STEP -3..3 brightness steps:
                                     default:#203040/0,#FFFFFF/-1;b1:#FF2020,-/-2;b2:off
      key=KEY:ACTION                 one key of the map: ACTION is an action key (south, dpad-up,
                                     none, turbo, macro-0 ... macro-15)
      shift=KEY:ACTION|KEY:default   one key of the shift layer (Fn + KEY); default removes the entry
      variants=ID,...|none           the profile's variants (at most 128); the first is the
                                     default. With a list, the variant's macros replace the slot's
      favourites=ID,...|none         the menu's favourite variants (at most 6, from the list)
      added_buttons=true|false|default  the merge: the controller's buttons join the keys (default:
                                     true)
      added_sticks=on|off|swap|default  the merge: the controller's sticks; swap: left on right
                                     (default: on)
      added_dead_zone=0-50|default   the merge: the sticks' dead zone in percent (default: 10)
      added_gyro=true|false|default  the merge: the controller's motion to the host (default: true)
      added_rumble=true|false|default  the merge: the host's rumble to the controller (default:
                                     true)
  choices KIND                the choices the pad has, with their codes and keys: rumble-effects,
                              rumble-colours
  preset list                the custom LED presets: slot, name, hash
  preset get SLOT             a preset's fields and each key's colour (SLOT 0-15)
  preset put SLOT FIELD=VALUE ...   write a preset, then save and read back [--no-save] [--force]
      name=TEXT pressed=#RRGGBB|default (default: a tint of each key's colour)
      effect=default          drop an old effect and speed (a preset from before round 18)
      colours=KEY:#RRGGBB,... (KEY: b1, left, turbo...; all:#RRGGBB for every key; a later
              entry wins; none: all dark)
  preset clear SLOT           empty a preset slot, then save [--no-save] [--force]
  game put profile SLOT|FILE  put the game slot (RAM only, never saved) from a profile slot, or from
                              a file with a ProfileRecord's CBOR
  game get                    the game slot's fields, or \"not set\"
  game clear                  clear the game slot: the active profile runs again
  image get PART SLOT|game FILE   a game screen section into a new FILE: PART is labels or
                              screen (CBOR) or splash (1024 raw bytes)
  image put PART SLOT|game FILE   write FILE as the section; the pad checks it. A slot's go to its
                              flash at once (no save; the slot must hold a profile), the game
                              slot's stay in RAM
  image clear PART SLOT|game  remove the part
  macros get SLOT|game [FILE] the macros as text, and their CBOR into a new FILE
  macros put SLOT|game FILE   write FILE (a MacrosRecord's CBOR) as the macros; the pad checks it.
                              A slot's are unsaved until save (the slot must hold a profile), the
                              game slot's stay in RAM. A key with the action macro-N plays them
                              (set profile SLOT key=b1:macro-0)
  macros clear SLOT|game      remove the macros
  variant list                the variants on the pad (ID, length, CRC-32), the area's use and the
                              active variant
  variant get ID [FILE]       a variant as text (ID 0-255), and its CBOR into a new FILE
  variant put ID FILE         write FILE (a VariantRecord's CBOR) as the variant; the pad checks
                              it and writes it to its flash at once (no save; revert keeps it)
  variant delete ID           remove the variant from the pad's flash
  variant select ID|none      the running profile's variant, in RAM: ID must be in the profile's
                              variants list (set profile SLOT variants=7,9); none: no variant
  variant make FILE NAME [short=S] [macros=MFILE] [key=KEY:ACTION]... [shift=KEY:ACTION]...
                              a new FILE with a variant (no pad): NAME (at most 20 characters),
                              the layer's short name S (6 bytes), the macros of MFILE (macros get),
                              and a key map overlay: each key= or shift= entry replaces the
                              profile's action for that key while the variant is active
  save [--force]              save the RAM config to the flash
  revert                      drop every unsaved change (RAM from the flash again)
  backup FILE                 config backup: the global settings, every profile slot (with its
                              images) and LED preset, as the pad runs them, into a new FILE
                              (CBOR; only reads). Not the flash backup of `mise run pad:backup`
  restore FILE                config restore: write FILE back in one transaction, read it back,
      [--other-model]         check its config hash, then save. Refuses unsaved changes on the pad.
      [--batches] [--force]   --other-model: a backup of another model; --batches: a config too
                              large for one transaction, in parts (not all or nothing);
                              --force: save over a newer firmware's record
  factory-reset --yes         erase the pad's config storage (FactoryReset with its confirm token);
                              the pad restarts with the factory config. Take a config backup first.
                              It erases the XSM3 key material too
  xsm3 load FILE              put the XSM3 key material of FILE (the key file: k_1d k_1e k_root_23
                              k_root_24 sbox table, in hex) on the pad's flash. Write only: the pad
                              never sends it back. The signer takes it at the next plug-in (XInput).
                              Never share FILE, a full flash backup or a UF2 with the keys in it
  xsm3 status [FILE]          whether the pad has the key material (its CRC-32; with FILE: the same
                              as FILE's?), and the signer's answers and refusals since the boot
  xsm3 erase                  remove the XSM3 key material from the pad's flash
  host                        what the pad saw on its USB host port since the boot: the attaches, the
                              last error, the last device's ID, class and interfaces (HostPort; only
                              reads). Needs the host-port build
  host send BYTES             send BYTES (hex, at most 64: `80 02`, `8002`) to the device on the host
                              port, as one interrupt OUT transaction on the OUT endpoint of the
                              interface whose reports the pad reads (HostSend). The pad tries again
                              after a NAK for about 100 ms. Prints the result and its time
  host control TYPE REQUEST VALUE INDEX LENGTH [DATA]
                              send one control transfer to the device on the host port, on its EP0
                              (HostControl). TYPE, REQUEST, VALUE and INDEX in hex, LENGTH in decimal
                              (an IN reads at most 255), DATA in hex for an OUT. Example, string 0:
                              `host control 80 06 0300 0000 255`. Prints the result, its time and
                              the IN data in hex
  host rumble LEFT RIGHT      the rumble that the pad sends to a Switch Pro controller on its host port
      | off | raw BYTES       (HostSwitch): LEFT and RIGHT are amplitude steps 0 to 100; off is neutral;
                              raw gives the 8 bytes of a report 10. While not neutral the pad sends it
                              each 50 ms while the controller streams; off sends one neutral report
  host handshake on|off       the automatic Switch handshake after a Switch Pro device (057e:2009)
                              enumerates (HostSwitch; on at the boot). Off leaves the device to
                              host send and host control by hand
  host delay [reset]          the relay's added delay (RelayDelay): for each copy of the controller's
                              report, the time from its arrival on the host port to the pad's IN
                              endpoint, and to the host's read; copies, mean, p50, p99, max and the
                              buckets in µs. reset: the counts start again after this read. `host`
                              prints it too
  host --watch [SECONDS]      read the record each 200 ms (until Ctrl-C, or for SECONDS) and print only
                              the changes, with the pad's times: attaches, detaches, the first report,
                              sends, failures, and each new report's bytes; with a Switch Pro
                              controller, its handshake state and a line when its input moves
                              (buttons, sticks, gyro, accel)
  capture get [--out FILE]    the capture log on the pad's flash: what a USB host did to the pad's
                              device side after a plug-in with L3 (the key above X) held, or after
                              `capture arm` (GetCapture; only reads). One line for each entry: t_us
                              dir ep len hex (t_us since the pad's boot; dir setup, out, in or
                              event; h-setup, h-out, h-in, h-event: the host port, in a capture
                              of the proxy). --out: the text into a new FILE, and the log's bytes into
                              FILE.bin. Says when a capture is armed for the next plug-in, and
                              when a capture of this boot records and is not saved yet
  capture clear               erase the capture log and the arm marker on the pad's flash
                              (ClearCapture)
  capture arm                 arm a capture for the next plug-in, in the mode of that boot (ArmCapture):
                              for the modes with no boot key (Switch 2 Pro, PS3)";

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
                     For all plug-ins: `mise run host:udev` installs tools/udev/70-picopadii.rules, \
                     which gives access to {id} and every other identity of the pad",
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
            padii_proto::usb::IDENTITIES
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
    println!("name:     {}", i.name.as_deref().unwrap_or("not sent (a firmware before 2026-11-02)"));
    println!("model:    {} ({}, board {})", i.model_id, i.board_name, i.board);
    println!("firmware: build {}, channel {}.{}", i.build_id, i.major, i.minor);
    println!("mode:     {}", mode_name(status.mode));
    println!("uid:      {}", i.board_uid.iter().map(|b| format!("{b:02x}")).collect::<String>());
    let modes: Vec<_> = i.modes.iter().map(|m| mode_name(Some(*m))).collect();
    println!("modes:    {}", modes.join(", "));
    println!("uptime:   {:.1} s", status.uptime_ms as f64 / 1000.0);
    println!("profile:  slot {} (the screen's P{})", status.profile, u16::from(status.profile) + 1);
    println!("unsaved:  {}", status::unsaved(&status));
    println!("next:     {}", status::next(&status));
    println!(
        "restart:  {}; bootsel: {}",
        if i.has(Cap::Restart) { "yes" } else { "no" },
        if i.has(Cap::RestartBootsel) { "yes" } else { "no" }
    );
    Ok(())
}

fn show_status(sys: &Path) -> Result<(), String> {
    let mut f = find_pad(sys)?;
    let s = f.client.status().map_err(|e| format!("Status: {e}"))?;
    println!("{} at {}: build {}", f.candidate.id(), f.candidate.node().display(), f.info.build_id);
    print!("{}", status::show(&s));
    Ok(())
}

fn set_mode(sys: &Path, mode: &str, one_boot: bool) -> Result<(), String> {
    // Learn is sent as asked: the pad refuses learn mode as the default.
    let Some(mode) = InputMode::from_key(mode) else {
        return Err(format!("{mode:?}: {} or learn", global::mode_keys()));
    };
    let (mut f, mut seq) = open_config(sys)?;
    let d = f
        .client
        .set_mode(&f.info, &mut seq, mode, one_boot)
        .map_err(|e| format!("SetMode: {}", global::explain(&e)))?;
    if one_boot {
        println!("SetMode taken ({:?}): {} for the next boot only", d.effect, mode_name(Some(mode)));
    } else {
        println!(
            "SetMode taken ({:?}): {} is the default mode in RAM; `padctl save` keeps it",
            d.effect,
            mode_name(Some(mode))
        );
    }
    let s = f.client.status().map_err(|e| format!("Status: {e}"))?;
    println!("next:    {}; `padctl restart` starts it, `padctl revert` drops it", status::next(&s));
    println!("unsaved: {}", status::unsaved(&s));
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
    print_changes(&before, &after);
    unsaved_note(&mut f);
    Ok(())
}

/// The lines read back, with the changed ones marked.
fn print_changes(before: &[global::Line], after: &[global::Line]) {
    for (b, a) in before.iter().zip(after) {
        let mark = if b != a { "*" } else { " " };
        let line = global::show(std::slice::from_ref(a));
        let was = if b.value != a.value { format!("   (was {})", b.value) } else { String::new() };
        println!("{mark} {}{was}", line.trim_end());
    }
}

/// `ListProfiles` (direct reads, from slot 0 on, until no `next`).
fn profiles(sys: &Path) -> Result<(), String> {
    let mut f = find_pad(sys)?;
    let mut entries = Vec::new();
    let mut first = 0;
    loop {
        let l = f.client.list_profiles(&f.info, first).map_err(|e| format!("ListProfiles: {}", global::explain(&e)))?;
        entries.extend(l.entries.iter().cloned());
        match l.next {
            Some(n) if n > first => first = n,
            Some(_) | None => break,
        }
    }
    print!("{}", profile::show_list(&entries));
    Ok(())
}

fn get_profile(sys: &Path, slot: &str) -> Result<(), String> {
    let n = profile::slot(slot)?;
    let (mut f, mut seq) = open_config(sys)?;
    let (board, model) = global::model_of(&f.info.board, &f.info.model_id)?;
    let (rec, config_gen) = profile::read(&mut f.client, &f.info, &mut seq, n)?;
    let Some(rec) = rec else {
        println!("slot {n} (profile {} on the screen) holds no profile", n + 1);
        return Ok(());
    };
    println!(
        "profile slot {n} (profile {} on the screen; config_gen {config_gen}; set = differs from the factory \
         profile, a save keeps it):",
        n + 1
    );
    // The name is in the meta record (`[1, n]`), not in the profile record.
    let (meta, _) = profile::read_meta(&mut f.client, &f.info, &mut seq, n)?;
    let mut lines = vec![profile::name_line(meta.as_ref())];
    lines.extend(profile::lines(&rec, n, board, model)?);
    print!("{}", global::show(&lines));
    for l in profile::key_lines(&rec) {
        println!("  {l}");
    }
    unsaved_note(&mut f);
    Ok(())
}

fn set_profile(sys: &Path, slot: &str, edits: &[String], opts: global::SetOptions, create: bool) -> Result<(), String> {
    let n = profile::slot(slot)?;
    profile::check_edits(edits)?;
    let (mut f, mut seq) = open_config(sys)?;
    let (board, model) = global::model_of(&f.info.board, &f.info.model_id)?;
    let out = profile::set_profile(&mut f.client, &f.info, &mut seq, n, edits, opts, create, &mut |s| println!("{s}"))?;
    let mut before = profile::lines(&out.before, n, board, model)?;
    let mut after = profile::lines(&out.after, n, board, model)?;
    if let Some(name) = &out.name {
        before.insert(0, profile::name_line(name.before.as_ref()));
        after.insert(0, profile::name_line(name.after.as_ref()));
    }
    println!("profile slot {n}, read back:");
    print_changes(&before, &after);
    for (b, a) in profile::key_lines(&out.before).iter().zip(profile::key_lines(&out.after)) {
        if *b != a {
            println!("  {a}");
        }
    }
    unsaved_note(&mut f);
    Ok(())
}

fn preset_list(sys: &Path) -> Result<(), String> {
    let (mut f, _) = open_config(sys)?;
    let l = f.client.list_led_presets(&f.info, 0).map_err(|e| format!("ListLedPresets: {}", global::explain(&e)))?;
    print!("{}", preset::show_list(&l));
    Ok(())
}

/// `ListChoices` (2026-10-29): the choices of a kind that the pad has.
fn choices(sys: &Path, kind: &str) -> Result<(), String> {
    let kind = padctl::leds::choice_kind(kind)?;
    let mut f = find_pad(sys)?;
    let l = f.client.all_choices(&f.info, kind).map_err(|e| format!("ListChoices: {}", global::explain(&e)))?;
    println!("{} at {}: build {}; kind {kind}:", f.candidate.id(), f.candidate.node().display(), f.info.build_id);
    print!("{}", padctl::leds::show_choices(&l));
    Ok(())
}

fn preset_get(sys: &Path, slot: &str) -> Result<(), String> {
    let n = padctl::leds::slot(slot)?;
    let (mut f, mut seq) = open_config(sys)?;
    let (board, model) = global::model_of(&f.info.board, &f.info.model_id)?;
    let (rec, config_gen) = preset::read(&mut f.client, &f.info, &mut seq, n)?;
    let Some(rec) = rec else {
        println!("preset slot {n} is empty");
        return Ok(());
    };
    println!("preset slot {n} (config_gen {config_gen}):");
    print!("{}", preset::show(&preset::validate(&rec, n, board, model)?, board, model));
    unsaved_note(&mut f);
    Ok(())
}

fn preset_put(sys: &Path, slot: &str, edits: &[String], opts: global::SetOptions) -> Result<(), String> {
    let n = padctl::leds::slot(slot)?;
    let (mut f, mut seq) = open_config(sys)?;
    let (board, model) = global::model_of(&f.info.board, &f.info.model_id)?;
    let out = preset::put(&mut f.client, &f.info, &mut seq, n, edits, opts, &mut |s| println!("{s}"))?;
    if out.before.is_none() {
        println!("preset slot {n} was empty: a new preset");
    }
    println!("preset slot {n}, read back:");
    print!("{}", preset::show(&out.after, board, model));
    unsaved_note(&mut f);
    Ok(())
}

fn preset_clear(sys: &Path, slot: &str, opts: global::SetOptions) -> Result<(), String> {
    let n = padctl::leds::slot(slot)?;
    let (mut f, mut seq) = open_config(sys)?;
    preset::clear(&mut f.client, &f.info, &mut seq, n, opts, &mut |s| println!("{s}"))?;
    unsaved_note(&mut f);
    Ok(())
}

/// `game put`, `game get` (no source, not clear) and `game clear`.
fn game_cmd(sys: &Path, src: Option<game::Source>, clear: bool) -> Result<(), String> {
    let (mut f, mut seq) = open_config(sys)?;
    let (board, model) = global::model_of(&f.info.board, &f.info.model_id)?;
    let rec = if clear {
        game::clear(&mut f.client, &f.info, &mut seq)?;
        println!("game slot cleared: the active profile runs");
        None
    } else if let Some(src) = src {
        let start = std::time::Instant::now();
        let rec = game::put(&mut f.client, &f.info, &mut seq, &src, &mut |s| println!("{s}"))?;
        println!("put in {} ms", start.elapsed().as_millis());
        Some(rec)
    } else {
        game::read(&mut f.client, &f.info, &mut seq)?.0
    };
    match rec {
        Some(rec) => {
            println!("game slot (RAM only; a mode restart keeps it, a plug-out clears it):");
            print!("{}", global::show(&profile::lines(&rec, 0, board, model)?));
        }
        None if !clear => println!("game slot: not set"),
        None => {}
    }
    let s = f.client.status().map_err(|e| format!("Status: {e}"))?;
    println!("status: game-slot flag {}", if s.flags & status_flags::GAME_SLOT != 0 { "on" } else { "off" });
    Ok(())
}

/// `image get PART SLOT|game FILE`.
fn image_get(sys: &Path, part: &str, target: &str, file: &str) -> Result<(), String> {
    let section = images::section(part, target)?;
    let (mut f, mut seq) = open_config(sys)?;
    let bytes =
        f.client.get_image(&f.info, &mut seq, section).map_err(|e| format!("GetSection: {}", global::explain(&e)))?;
    if bytes.is_empty() {
        println!("{part} {target}: none");
        return Ok(());
    }
    let mut out = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(file)
        .map_err(|e| format!("{file}: {e} (padctl never overwrites a file: give a new name)"))?;
    std::io::Write::write_all(&mut out, &bytes).map_err(|e| format!("{file}: {e}"))?;
    println!("{part} {target}: {} bytes, CRC-32 {:#010x}, into {file}", bytes.len(), padii_proto::crc32(&bytes));
    Ok(())
}

/// `image put PART SLOT|game FILE`, or `image clear` (no file).
fn image_put(sys: &Path, part: &str, target: &str, file: Option<&str>) -> Result<(), String> {
    let section = images::section(part, target)?;
    let bytes = match file {
        Some(p) => std::fs::read(p).map_err(|e| format!("{p}: {e}"))?,
        None => Vec::new(),
    };
    let (mut f, mut seq) = open_config(sys)?;
    let start = std::time::Instant::now();
    f.client
        .put_images(&f.info, &mut seq, &[(section, &bytes)])
        .map_err(|e| format!("{part} {target}: {}", global::explain(&e)))?;
    // The transaction alone: the Apply, and a slot's flash write.
    let put_ms = start.elapsed().as_millis();
    let read =
        f.client.get_image(&f.info, &mut seq, section).map_err(|e| format!("GetSection: {}", global::explain(&e)))?;
    if read != bytes {
        return Err(format!("{part} {target} reads back otherwise ({} bytes)", read.len()));
    }
    let place = if target == "game" { "in RAM" } else { "in the flash" };
    match file {
        Some(_) => println!("{part} {target}: {} bytes {place} in {put_ms} ms, read back", bytes.len()),
        None => println!("{part} {target}: cleared in {put_ms} ms"),
    }
    Ok(())
}

/// `macros get SLOT|game [FILE]`.
fn macros_get(sys: &Path, target: &str, file: Option<&str>) -> Result<(), String> {
    let section = macros::section(target)?;
    let (mut f, mut seq) = open_config(sys)?;
    let bytes =
        f.client.get_macros(&f.info, &mut seq, section).map_err(|e| format!("GetSection: {}", global::explain(&e)))?;
    if bytes.is_empty() {
        println!("macros {target}: none");
        return Ok(());
    }
    println!("macros {target}: {} bytes, CRC-32 {:#010x}", bytes.len(), padii_proto::crc32(&bytes));
    for l in macros::lines(&bytes)? {
        println!("  {l}");
    }
    let Some(file) = file else { return Ok(()) };
    let mut out = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(file)
        .map_err(|e| format!("{file}: {e} (padctl never overwrites a file: give a new name)"))?;
    std::io::Write::write_all(&mut out, &bytes).map_err(|e| format!("{file}: {e}"))?;
    println!("into {file}");
    Ok(())
}

/// `macros put SLOT|game FILE`, or `macros clear` (no file).
fn macros_put(sys: &Path, target: &str, file: Option<&str>) -> Result<(), String> {
    let section = macros::section(target)?;
    let bytes = match file {
        Some(p) => std::fs::read(p).map_err(|e| format!("{p}: {e}"))?,
        None => Vec::new(),
    };
    let (mut f, mut seq) = open_config(sys)?;
    f.client
        .put_macros(&f.info, &mut seq, &[(section, &bytes)])
        .map_err(|e| format!("macros {target}: {}", global::explain(&e)))?;
    // The pad keeps its own encoding of the record: show what it holds.
    let read =
        f.client.get_macros(&f.info, &mut seq, section).map_err(|e| format!("GetSection: {}", global::explain(&e)))?;
    if read.is_empty() {
        println!("macros {target}: none");
    } else {
        println!("macros {target}: {} bytes, CRC-32 {:#010x}", read.len(), padii_proto::crc32(&read));
        for l in macros::lines(&read)? {
            println!("  {l}");
        }
    }
    if target != "game" {
        println!("unsaved: padctl save writes them, padctl revert drops them");
    }
    Ok(())
}

/// `variant list` (2026-11-11).
fn variant_list(sys: &Path) -> Result<(), String> {
    let (mut f, mut seq) = open_config(sys)?;
    let mut first = 0;
    loop {
        let l = f
            .client
            .list_variants(&f.info, &mut seq, first)
            .map_err(|e| format!("ListVariants: {}", global::explain(&e)))?;
        if first == 0 {
            match &l.storage {
                Some(u) => println!("{}", variant::show_use(u)),
                None => println!("the variants area is not open"),
            }
        }
        for line in variant::list_lines(&l) {
            println!("{line}");
        }
        match l.next {
            Some(n) if n > first => first = n,
            _ => break,
        }
    }
    let s = f.client.status().map_err(|e| format!("Status: {}", global::explain(&e)))?;
    println!("active variant: {}", variant::active(&s));
    Ok(())
}

/// `variant get ID [FILE]` (2026-11-11).
fn variant_get(sys: &Path, n: &str, file: Option<&str>) -> Result<(), String> {
    let id = variant::id(n)?;
    let (mut f, mut seq) = open_config(sys)?;
    let bytes =
        f.client.get_variant(&f.info, &mut seq, id).map_err(|e| format!("GetSection: {}", global::explain(&e)))?;
    if bytes.is_empty() {
        println!("variant {id}: none");
        return Ok(());
    }
    println!("variant {id}: {} bytes, CRC-32 {:#010x}", bytes.len(), padii_proto::crc32(&bytes));
    for l in variant::lines(&bytes)? {
        println!("  {l}");
    }
    let Some(file) = file else { return Ok(()) };
    let mut out = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(file)
        .map_err(|e| format!("{file}: {e} (padctl never overwrites a file: give a new name)"))?;
    std::io::Write::write_all(&mut out, &bytes).map_err(|e| format!("{file}: {e}"))?;
    println!("into {file}");
    Ok(())
}

/// `variant put ID FILE`, or `variant delete ID` (no file).
fn variant_put(sys: &Path, n: &str, file: Option<&str>) -> Result<(), String> {
    let id = variant::id(n)?;
    let bytes = match file {
        Some(p) => std::fs::read(p).map_err(|e| format!("{p}: {e}"))?,
        None => Vec::new(),
    };
    let (mut f, mut seq) = open_config(sys)?;
    let config_gen = f.client.status().map_err(|e| format!("Status: {}", global::explain(&e)))?.config_gen;
    f.client
        .put_variants(&f.info, &mut seq, config_gen, &[(id, &bytes)])
        .map_err(|e| format!("variant {id}: {}", global::explain(&e)))?;
    // The pad keeps its own encoding of the record: show what it holds.
    let read =
        f.client.get_variant(&f.info, &mut seq, id).map_err(|e| format!("GetSection: {}", global::explain(&e)))?;
    if read.is_empty() {
        println!("variant {id}: none (on the flash)");
        return Ok(());
    }
    println!("variant {id}: {} bytes, CRC-32 {:#010x} (on the flash)", read.len(), padii_proto::crc32(&read));
    for l in variant::lines(&read)? {
        println!("  {l}");
    }
    Ok(())
}

/// `variant make FILE NAME [short=S] [macros=FILE] [key=K:A]...
/// [shift=K:A]...` (2026-11-11; the overlay 2026-11-24): no pad, a new
/// file only.
fn variant_make(file: &str, name: &str, rest: &[&str]) -> Result<(), String> {
    let (short, macros, overlay) = variant::make_options(rest)?;
    let macros = macros.map(|p| std::fs::read(&p).map_err(|e| format!("{p}: {e}"))).transpose()?;
    let bytes = variant::make(name, short.as_deref(), macros.as_deref(), &overlay)?;
    let mut out = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(file)
        .map_err(|e| format!("{file}: {e} (padctl never overwrites a file: give a new name)"))?;
    std::io::Write::write_all(&mut out, &bytes).map_err(|e| format!("{file}: {e}"))?;
    for l in variant::lines(&bytes)? {
        println!("  {l}");
    }
    println!("into {file} ({} bytes): padctl variant put ID {file}", bytes.len());
    Ok(())
}

/// `variant select ID|none` (2026-11-11).
fn variant_select(sys: &Path, n: &str) -> Result<(), String> {
    let pick = variant::pick(n)?;
    let (mut f, mut seq) = open_config(sys)?;
    f.client.select_variant(&f.info, &mut seq, pick).map_err(|e| format!("SelectVariant: {}", global::explain(&e)))?;
    let s = f.client.status().map_err(|e| format!("Status: {}", global::explain(&e)))?;
    println!(
        "active variant: {} (RAM only: a profile switch or a plug-in sets the default again)",
        variant::active(&s)
    );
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

/// `events`: reads the events each 10 ms for `secs`, prints them, and
/// sums up `queued_us`.
fn events(sys: &Path, secs: f64) -> Result<(), String> {
    let mut f = find_pad(sys)?;
    let mut since = f.client.status().map_err(|e| format!("Status: {e}"))?.event_seq;
    let (mut down, mut up) = (events::Queued::default(), events::Queued::default());
    let end = std::time::Instant::now() + Duration::from_secs_f64(secs);
    while std::time::Instant::now() < end {
        let b = f.client.events(&f.info, since).map_err(|e| format!("Events: {e}"))?;
        for e in b.events.iter() {
            println!("{}", events::line(e.seq, e.time_us, e.kind.as_ref()));
            if let Some(padii_proto::msg::EventKind::Input(i)) = &e.kind {
                if i.down { down.add(i) } else { up.add(i) }
            }
        }
        since = b.next;
        if !b.more {
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    println!("queued_us, down edges: {}", down.summary());
    println!("queued_us, up edges:   {}", up.summary());
    Ok(())
}

/// `backup FILE`: the config as the pad runs it, into a new file.
fn backup(sys: &Path, file: &str) -> Result<(), String> {
    let path = Path::new(file);
    if path.exists() {
        return Err(format!("{file}: the file is there; padctl never overwrites a file: give a new name"));
    }
    let (mut f, mut seq) = open_config(sys)?;
    let s = f.client.status().map_err(|e| format!("Status: {e}"))?;
    if s.flags & status_flags::UNSAVED != 0 {
        println!("the pad has unsaved changes: the backup holds them (the RAM config, not the flash's)");
    }
    let b = f.client.backup(&f.info, &mut seq).map_err(|e| format!("the read: {}", global::explain(&e)))?;
    config_backup::write_file(path, &b)?;
    println!("config backup written to {file}:");
    print!("{}", config_backup::summary(&b));
    Ok(())
}

/// `factory-reset --yes`: `FactoryReset`, then the pad restarts.
fn factory_reset(sys: &Path, yes: bool) -> Result<(), String> {
    if !yes {
        return Err(
            "factory-reset erases every setting, profile and preset: add --yes (take a config backup first)".into()
        );
    }
    let (mut f, mut seq) = open_config(sys)?;
    match f.client.factory_reset(&f.info, &mut seq).map_err(|e| format!("FactoryReset: {}", global::explain(&e)))? {
        Restarted::Done(effect) => {
            println!("the pad took FactoryReset ({effect:?}): the config storage is erased; it restarts")
        }
        Restarted::Unconfirmed(e) => {
            println!("FactoryReset submitted; the reply did not arrive ({e}): the pad can have restarted")
        }
    }
    Ok(())
}

/// `restore FILE`: the file's config on the pad, checked, then saved.
fn restore(sys: &Path, file: &str, opts: RestoreOptions) -> Result<(), String> {
    let b = config_backup::read_file(Path::new(file))?;
    println!("config backup {file}:");
    print!("{}", config_backup::summary(&b));
    let (mut f, mut seq) = open_config(sys)?;
    let mut log = |p: Progress| match p {
        Progress::Switched { from } => println!("slot {from} is active and not in the backup: switched to slot 0"),
        Progress::Applied { batch, of } => println!("batch {batch} of {of}: live in RAM, checked"),
        Progress::Saved { batch, of } => println!("batch {batch} of {of}: saved to flash"),
        Progress::Images { slot } => println!("slot {slot}: images written to flash, read back"),
        Progress::Variants { done, of } => println!("variants: {done} of {of} written or deleted"),
    };
    let r = f
        .client
        .restore(&f.info, &mut seq, &b, opts, &mut log)
        .map_err(|e| format!("restore: {e}\n  {}", config_backup::advice(&e)))?;
    if r.other_model {
        println!("the backup is of {}/{}; the pad took every section", b.board, b.model_id);
    }
    if r.model_data_differs {
        println!("the pad's model data differs from the backup's (another firmware): the sections still fit");
    }
    let names = |v: &[u8]| v.iter().map(u8::to_string).collect::<Vec<_>>().join(" ");
    if !r.cleared_profiles.is_empty() {
        println!("cleared profile slots not in the backup: {}", names(&r.cleared_profiles));
    }
    if !r.cleared_presets.is_empty() {
        println!("cleared LED presets not in the backup: {}", names(&r.cleared_presets));
    }
    if r.forced {
        println!("saved over a newer firmware's record (--force)");
    }
    if !r.image_slots.is_empty() {
        println!("wrote the images of slots: {}", names(&r.image_slots));
    }
    if !r.macros_slots.is_empty() {
        println!("wrote the macros of slots (or removed them): {}", names(&r.macros_slots));
    }
    if r.macros_left {
        println!("note: the file has no macros (format {}): the pad's macros stay as they were", b.format());
    }
    if !r.variants_written.is_empty() {
        println!("wrote the variants: {}", names(&r.variants_written));
    }
    if !r.variants_deleted.is_empty() {
        println!("deleted the variants not in the backup: {}", names(&r.variants_deleted));
    }
    if r.variants_left {
        println!("note: the file has no variants (format {}): the pad's variants stay as they were", b.format());
    }
    println!(
        "restored and saved in {} {}: the config hash reads back as {:#010x}, the file's",
        r.batches,
        if r.batches == 1 { "transaction" } else { "batches" },
        r.config_hash
    );
    Ok(())
}

/// The pad, when its firmware has a signer (the `Secrets` capability).
fn open_secrets(sys: &Path) -> Result<(Found, Seq), String> {
    let (f, seq) = open_config(sys)?;
    if !f.info.has(Cap::Secrets) {
        return Err("this firmware has no XSM3 signer (no Secrets capability): flash the xsm3 build".into());
    }
    Ok((f, seq))
}

fn read_key_file(file: &str) -> Result<(Vec<u8>, u32), String> {
    let text = std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
    let bytes = secret::parse(SecretKind::Xsm3, &text).map_err(|e| format!("{file}: {e}"))?;
    let crc = secret::crc(&bytes);
    Ok((bytes, crc))
}

/// `xsm3 load FILE`: the key file's bytes to the pad, then its status.
fn xsm3_load(sys: &Path, file: &str) -> Result<(), String> {
    // A broken file never reaches the bus.
    let (bytes, crc) = read_key_file(file)?;
    let (mut f, mut seq) = open_secrets(sys)?;
    f.client
        .put_secret(&f.info, &mut seq, SecretKind::Xsm3, &bytes)
        .map_err(|e| format!("PutSecret: {}", global::explain(&e)))?;
    println!(
        "the XSM3 key material of {file} is in the pad's flash (CRC-32 {crc:08x}); the responder uses it from the next plug-in in XInput"
    );
    let r = f
        .client
        .secret_status(&f.info, &mut seq, SecretKind::Xsm3)
        .map_err(|e| format!("SecretStatus: {}", global::explain(&e)))?;
    print!("{}", secret::show(SecretKind::Xsm3, &r, Some(crc)));
    if r.crc != Some(crc) {
        return Err("the pad's CRC-32 is not the file's".into());
    }
    Ok(())
}

/// `xsm3 status [FILE]`.
fn xsm3_status(sys: &Path, file: Option<&str>) -> Result<(), String> {
    let file_crc = file.map(read_key_file).transpose()?.map(|(_, crc)| crc);
    let (mut f, mut seq) = open_secrets(sys)?;
    let r = f
        .client
        .secret_status(&f.info, &mut seq, SecretKind::Xsm3)
        .map_err(|e| format!("SecretStatus: {}", global::explain(&e)))?;
    print!("{}", secret::show(SecretKind::Xsm3, &r, file_crc));
    Ok(())
}

/// `xsm3 erase`.
fn xsm3_erase(sys: &Path) -> Result<(), String> {
    let (mut f, mut seq) = open_secrets(sys)?;
    f.client
        .erase_secret(&f.info, &mut seq, SecretKind::Xsm3)
        .map_err(|e| format!("EraseSecret: {}", global::explain(&e)))?;
    println!("the XSM3 key material is erased from the pad's flash; the signer stops at the next plug-in");
    Ok(())
}

/// `host send BYTES`: one send to the device on the host port (the
/// `HostSend` capability, 2026-11-07).
fn host_send(sys: &Path, words: &[&str]) -> Result<(), String> {
    let bytes = host::parse_hex(words)?;
    let (mut f, mut seq) = open_config(sys)?;
    if !f.info.has(Cap::HostSend) {
        return Err(
            "this firmware cannot send on its host port (no HostSend capability): flash the host-port build".into()
        );
    }
    let r = f.client.host_send(&f.info, &mut seq, &bytes).map_err(|e| format!("HostSend: {}", global::explain(&e)))?;
    println!("{}", host::send_line(&r));
    if r.result == Some(padii_proto::host::HostSendResult::Sent) {
        Ok(())
    } else {
        Err("the device did not get the bytes".into())
    }
}

/// `host control TYPE REQUEST VALUE INDEX LENGTH [DATA]`: one control
/// transfer to the device on the host port (the `HostControl` capability,
/// 2026-11-07).
fn host_control(sys: &Path, words: &[&str]) -> Result<(), String> {
    let c = host::parse_control(words)?;
    let (mut f, mut seq) = open_config(sys)?;
    if !f.info.has(Cap::HostControl) {
        return Err("this firmware cannot send a control transfer on its host port (no HostControl capability): \
                    flash the host-port build"
            .into());
    }
    let req = padii_proto::host::HostControl {
        request_type: c.request_type,
        request: c.request,
        value: c.value,
        index: c.index,
        length: c.length,
        data: &c.data,
    };
    let r =
        f.client.host_control(&f.info, &mut seq, &req).map_err(|e| format!("HostControl: {}", global::explain(&e)))?;
    for line in host::control_lines(&r) {
        println!("{line}");
    }
    if r.result == Some(padii_proto::host::HostControlResult::Done) {
        Ok(())
    } else {
        Err("the control transfer did not end".into())
    }
}

/// `host rumble LEFT RIGHT | off | raw BYTES`: the rumble that the pad
/// sends to a Switch Pro controller on its host port (the `HostSwitch`
/// capability, 2026-11-07).
fn host_rumble(sys: &Path, words: &[&str]) -> Result<(), String> {
    let rumble = host_switch::parse_rumble(words)?;
    let r = switch_request(sys, &padii_proto::HostSwitch { rumble: Some(rumble), auto: None })?;
    println!("rumble set: {}; the Switch host: {}", host_switch::hex(&rumble), host_switch::state_line(&r));
    Ok(())
}

/// `host handshake on|off`: the automatic Switch handshake.
fn host_handshake(sys: &Path, word: &str) -> Result<(), String> {
    let req = host_switch::parse_handshake(word)?;
    let r = switch_request(sys, &req)?;
    println!(
        "the automatic handshake is {}; the Switch host: {}",
        if r.auto { "on" } else { "off" },
        host_switch::state_line(&r)
    );
    Ok(())
}

/// One `HostSwitch` request.
fn switch_request(sys: &Path, req: &padii_proto::HostSwitch) -> Result<padii_proto::HostSwitchReply, String> {
    let (mut f, mut seq) = open_config(sys)?;
    if !f.info.has(Cap::HostSwitch) {
        return Err("this firmware has no Switch host (no HostSwitch capability): flash the host-port build".into());
    }
    f.client.host_switch(&f.info, &mut seq, req).map_err(|e| format!("HostSwitch: {}", global::explain(&e)))
}

/// `host --watch [SECONDS]`: the record each 200 ms; only the changes.
fn host_watch(sys: &Path, seconds: Option<&str>) -> Result<(), String> {
    let end = match seconds {
        Some(s) => {
            let s: f64 = s.parse().map_err(|_| format!("{s}: not a number of seconds"))?;
            Some(std::time::Instant::now() + Duration::from_secs_f64(s.max(0.0)))
        }
        None => None,
    };
    let (mut f, mut seq) = open_config(sys)?;
    if !f.info.has(Cap::HostPort) {
        return Err("this firmware has no host port (no HostPort capability): flash the host-port build".into());
    }
    let mut before: Option<padii_proto::HostPortReply> = None;
    let mut switch_before: Option<padii_proto::HostSwitchReply> = None;
    let read = padii_proto::HostSwitch::default();
    // A read can fail once while another padctl uses the channel (a send
    // in a second terminal): print it and read again; five in a row end it.
    let mut failed = 0;
    while end.is_none_or(|e| std::time::Instant::now() < e) {
        match f.client.host_port(&f.info, &mut seq) {
            Ok(r) => {
                failed = 0;
                for line in host::changes(before.as_ref(), &r) {
                    println!("{line}");
                }
                before = Some(r);
                // The Switch host (2026-11-07): its state and the decoded
                // input when it moved.
                if f.info.has(Cap::HostSwitch)
                    && let Ok(s) = f.client.host_switch(&f.info, &mut seq, &read)
                {
                    for line in host_switch::changes(switch_before.as_ref(), &s) {
                        println!("{line}");
                    }
                    switch_before = Some(s);
                }
            }
            Err(e) if failed < 4 => {
                failed += 1;
                eprintln!("padctl: HostPort: {} (reading again)", global::explain(&e));
            }
            Err(e) => return Err(format!("HostPort: {}", global::explain(&e))),
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    Ok(())
}

/// `host`: the host port's record (the `HostPort` capability).
fn host_port(sys: &Path) -> Result<(), String> {
    let (mut f, mut seq) = open_config(sys)?;
    if !f.info.has(Cap::HostPort) {
        return Err("this firmware has no host port (no HostPort capability): flash the host-port build".into());
    }
    let r = f.client.host_port(&f.info, &mut seq).map_err(|e| format!("HostPort: {}", global::explain(&e)))?;
    print!("{}", host::show(&r));
    if f.info.has(Cap::HostSwitch) {
        let s = f
            .client
            .host_switch(&f.info, &mut seq, &padii_proto::HostSwitch::default())
            .map_err(|e| format!("HostSwitch: {}", global::explain(&e)))?;
        print!("{}", host_switch::show(&s));
    }
    // The relay's delays (2026-11-12).
    if f.info.has(Cap::RelayDelay) {
        let d = f
            .client
            .relay_delay(&f.info, &mut seq, false)
            .map_err(|e| format!("RelayDelay: {}", global::explain(&e)))?;
        print!("{}", host_switch::delay_text(&d));
    }
    Ok(())
}

/// `host delay [reset]`: the relay's delays; `reset` starts them again
/// after this read (the `RelayDelay` capability, 2026-11-12).
fn host_delay(sys: &Path, reset: bool) -> Result<(), String> {
    let (mut f, mut seq) = open_config(sys)?;
    if !f.info.has(Cap::RelayDelay) {
        return Err(
            "this firmware does not time the relay (no RelayDelay capability): flash the host-port build".into()
        );
    }
    let d =
        f.client.relay_delay(&f.info, &mut seq, reset).map_err(|e| format!("RelayDelay: {}", global::explain(&e)))?;
    print!("{}", host_switch::delay_text(&d));
    if reset {
        println!("the counts start again now");
    }
    Ok(())
}

fn run(args: &[String]) -> Result<(), String> {
    let mut sys = PathBuf::from(find::SYS_USB);
    let mut wait = Duration::from_secs(5);
    let mut opts = global::SetOptions { save: true, force: false };
    let mut create = false;
    let mut one_boot = false;
    let mut restore_opts = RestoreOptions::default();
    let mut yes = false;
    let mut watch = false;
    let mut seconds = 10.0;
    let mut out: Option<PathBuf> = None;
    let mut words: Vec<String> = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--sys" => sys = it.next().ok_or(USAGE)?.into(),
            "--wait" => {
                let s: f64 = it.next().and_then(|s| s.parse().ok()).ok_or(USAGE)?;
                wait = Duration::from_secs_f64(s.max(0.0));
            }
            "--seconds" => seconds = it.next().and_then(|s| s.parse().ok()).ok_or(USAGE)?,
            "--out" => out = Some(it.next().ok_or(USAGE)?.into()),
            "--force" => {
                opts.force = true;
                restore_opts.force = true;
            }
            "--other-model" => restore_opts.other_model = true,
            "--batches" => restore_opts.batches = true,
            "--yes" => yes = true,
            "--watch" => watch = true,
            "--no-save" => opts.save = false,
            "--new" => create = true,
            "--one-boot" => one_boot = true,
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
        ["status"] => show_status(&sys),
        ["events"] => events(&sys, seconds),
        ["mode", mode] => set_mode(&sys, mode, one_boot),
        ["bootsel"] => restart(&sys, RestartTarget::Bootsel, wait),
        ["restart"] => restart(&sys, RestartTarget::Pad, wait),
        ["get", "global"] => get_global(&sys),
        ["set", "global", edits @ ..] => set_global(&sys, &owned(edits), opts),
        ["get", "profile", slot] => get_profile(&sys, slot),
        ["profiles"] => profiles(&sys),
        ["set", "profile", slot, edits @ ..] => set_profile(&sys, slot, &owned(edits), opts, create),
        ["preset", "list"] => preset_list(&sys),
        ["choices", kind] => choices(&sys, kind),
        ["preset", "get", slot] => preset_get(&sys, slot),
        ["preset", "put", slot, edits @ ..] => preset_put(&sys, slot, &owned(edits), opts),
        ["preset", "clear", slot] => preset_clear(&sys, slot, opts),
        ["game", "put", src @ ..] => game_cmd(&sys, Some(game::source(src)?), false),
        ["game", "get"] => game_cmd(&sys, None, false),
        ["game", "clear"] => game_cmd(&sys, None, true),
        ["image", "get", part, target, file] => image_get(&sys, part, target, file),
        ["image", "put", part, target, file] => image_put(&sys, part, target, Some(file)),
        ["image", "clear", part, target] => image_put(&sys, part, target, None),
        ["macros", "get", target] => macros_get(&sys, target, None),
        ["macros", "get", target, file] => macros_get(&sys, target, Some(file)),
        ["macros", "put", target, file] => macros_put(&sys, target, Some(file)),
        ["macros", "clear", target] => macros_put(&sys, target, None),
        ["variant", "list"] => variant_list(&sys),
        ["variant", "get", n] => variant_get(&sys, n, None),
        ["variant", "get", n, file] => variant_get(&sys, n, Some(file)),
        ["variant", "put", n, file] => variant_put(&sys, n, Some(file)),
        ["variant", "delete", n] => variant_put(&sys, n, None),
        ["variant", "select", n] => variant_select(&sys, n),
        ["variant", "make", file, name, rest @ ..] => variant_make(file, name, rest),
        ["save"] => save(&sys, opts.force),
        ["revert"] => revert(&sys),
        ["backup", file] => backup(&sys, file),
        ["restore", file] => restore(&sys, file, restore_opts),
        ["factory-reset"] => factory_reset(&sys, yes),
        ["xsm3", "load", file] => xsm3_load(&sys, file),
        ["xsm3", "status"] => xsm3_status(&sys, None),
        ["xsm3", "status", file] => xsm3_status(&sys, Some(file)),
        ["xsm3", "erase"] => xsm3_erase(&sys),
        ["host"] if watch => host_watch(&sys, None),
        ["host", secs] if watch => host_watch(&sys, Some(secs)),
        ["host"] => host_port(&sys),
        ["host", "send", bytes @ ..] if !bytes.is_empty() => host_send(&sys, bytes),
        ["host", "control", words @ ..] => host_control(&sys, words),
        ["host", "rumble", words @ ..] => host_rumble(&sys, words),
        ["host", "handshake", word] => host_handshake(&sys, word),
        ["host", "delay"] => host_delay(&sys, false),
        ["host", "delay", "reset"] => host_delay(&sys, true),
        ["capture", "get"] => capture_get(&sys, out.as_deref()),
        ["capture", "clear"] => capture_clear(&sys),
        ["capture", "arm"] => capture_arm(&sys),
        _ => Err(USAGE.into()),
    }
}

/// `capture get [--out FILE]`: the capture log as text (the `Capture`
/// capability, 2026-11-11).
fn capture_get(sys: &Path, out: Option<&Path>) -> Result<(), String> {
    let (mut f, mut seq) = open_config(sys)?;
    let bytes = f.client.read_capture(&f.info, &mut seq).map_err(|e| format!("GetCapture: {}", global::explain(&e)))?;
    let state =
        f.client.capture_state(&f.info, &mut seq).map_err(|e| format!("GetCapture: {}", global::explain(&e)))?;
    if state.armed {
        println!("a capture is armed for the next plug-in");
    }
    if let Some(n) = state.recording {
        println!("{}", recording_line(n));
    }
    if bytes.is_empty() {
        if !state.armed && state.recording.is_none() {
            println!("no capture on the pad: plug it in with L3 (the key above X) held, or use `padctl capture arm`");
        }
        return Ok(());
    }
    if capture::is_xsm3(&bytes) {
        eprintln!("warning: {}", capture::XSM3_WARNING);
    }
    let text = capture::text(&bytes)?;
    let Some(out) = out else {
        print!("{text}");
        return Ok(());
    };
    let mut raw = out.as_os_str().to_owned();
    raw.push(".bin");
    write_new(out, text.as_bytes())?;
    write_new(Path::new(&raw), &bytes)?;
    println!("the capture is in {} ({} bytes of log in {})", out.display(), bytes.len(), Path::new(&raw).display());
    Ok(())
}

/// The line of a capture of this boot that is not saved yet
/// (`CaptureData.recording`, 2026-11-11).
fn recording_line(entries: u32) -> String {
    format!(
        "a capture is recording: {entries} entries; it is not saved yet (the pad saves it about 30 s after the connection)"
    )
}

/// Writes a new file: never over one that is there.
fn write_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    file.write_all(bytes).map_err(|e| format!("{}: {e}", path.display()))
}

/// `capture clear`: erases the capture log (the `Capture` capability).
fn capture_clear(sys: &Path) -> Result<(), String> {
    let (mut f, mut seq) = open_config(sys)?;
    f.client.clear_capture(&f.info, &mut seq).map_err(|e| format!("ClearCapture: {}", global::explain(&e)))?;
    println!("the capture log is erased from the pad's flash");
    Ok(())
}

/// `capture arm`: the next plug-in records a capture (the `CaptureArm`
/// capability, 2026-11-11).
fn capture_arm(sys: &Path) -> Result<(), String> {
    let (mut f, mut seq) = open_config(sys)?;
    f.client.arm_capture(&f.info, &mut seq).map_err(|e| format!("ArmCapture: {}", global::explain(&e)))?;
    println!("a capture is armed for the next plug-in: unplug the pad, then plug it into the host");
    Ok(())
}

fn owned(words: &[&str]) -> Vec<String> {
    words.iter().map(std::string::ToString::to_string).collect()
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The help lists the modes in the menu order (owner, 2026-10-30).
    #[test]
    fn the_help_lists_the_modes_in_the_menu_order() {
        let help = USAGE.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(help.contains(&format!("MODE is {} or learn", global::mode_keys())), "{help}");
    }

    /// A capture that records says so, with its entries (round K, K10).
    #[test]
    fn a_recording_capture_says_so() {
        assert_eq!(
            recording_line(78),
            "a capture is recording: 78 entries; it is not saved yet (the pad saves it about 30 s after the connection)"
        );
    }
}

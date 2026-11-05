---
title: "M4 rounds"
weight: 12
---

The hardware rounds of M4 ([plan](m4-plan.md)), on the S16. The M3
rounds are in the [M3 rounds](m3-rounds.md) page. The manager flashes
from the PC (`mise run pad:flash`, through the channel).

## The config backup round (backup, factory reset, restore) (pass)

Build: the commit that merges the config backup (M4 part D,
2026-11-03; design
[§8.12](design/control-channel.md#812-config-backup-and-restore-m4-part-d-2026-11-03)).
Host only: pad-client and padctl. The firmware does not change, so the
round needs no flash. No protocol change.

**The owner's OK.** Steps D4 and D6 write the flash: each one needs the
owner's OK (D4 erases the config; D6 is a restore). Before D1, make sure
that the gamepadii session is not in a live test on the pad.

### Before the round (host)

- `mise run check:changed` (pad-client, padctl, vpad).
- `cargo test -p vpad --test config_backup`: backup, factory reset,
  restore, the same hash, on the firmware's channel code. No kernel
  modules.
- A flash backup too, for a way back: `mise run pad:backup` (BOOTSEL,
  read-only).

### Steps

| Step | What to do | What to expect |
|---|---|---|
| D1 | `mise run pad:hello`. Note the build, the model and the unsaved sections. | `unsaved: none`. If not, `padctl save` or `padctl revert` first (the owner decides). |
| D2 | `mise run pad:config-backup` (read-only). | A new `s16-config-*.cbor` in `~/.local/share/picopadii/backups/`. The summary lists the global section, the profile slots and the LED presets of the pad; note the config hash. |
| D3 | `mise run pad:get`, `mise run pad:get-profile N` for each slot, `mise run pad:presets` (read-only). Keep the text. | The settings before the reset. |
| D4 | **Owner's OK.** `cargo run -q -p padctl -- factory-reset --yes`. | "the pad took FactoryReset"; the pad restarts with the factory config: profile 1 only, the factory settings, no presets. |
| D5 | `mise run pad:hello`, `mise run pad:get`. | The factory values; `unsaved: none`. |
| D6 | **Owner's OK.** `mise run pad:config-restore <the file of D2>`. | "batch 1 of 1: live in RAM, checked", "saved to flash", then "restored and saved in 1 transaction: the config hash reads back as" the hash of D2. |
| D7 | `mise run pad:get`, `get-profile`, `presets` again (read-only). | The same text as in D3. |
| D8 | Unplug the pad and plug it in again. `mise run pad:hello`. Then `cargo run -q -p padctl -- backup /tmp/s16-after.cbor`. | The pad starts with the restored config (the default profile and mode of D3); the new backup has the config hash of D2. |
| D9 | The pad's own keys: the profile cycle and an LED preset on the keys. | As before D4. |

### Results (2026-11-03, build 05ae9dc0f0d4, the manager and the owner)

The owner OKed the round, D4 and D6 included. Before D1: a flash backup
(`s16-full-20261103-1749.bin`, sha256 `988973f9…`), and
`cargo test -p vpad --test config_backup` (6 pass).

| Step | Result |
|---|---|
| D1 | pass: build `05ae9dc0f0d4`, slot 0, `unsaved: none` |
| D2 | pass: `s16-config-20261103-174937.cbor`, config hash `0x9b28ecda`, 15 sections (1118 bytes): global, profile slots 0 to 5, LED presets 0 and 1; 0.6 s |
| D3 | pass: the global settings, 6 profiles and 2 presets kept as text |
| D4 | pass: "the pad took FactoryReset"; the pad came back as XInput (`045e:028e`) |
| D5 | pass: the factory values (brightness 67, mode xinput, 10 quick keys), no presets, `unsaved: none` |
| D6 | pass: "batch 1 of 1: live in RAM, checked", "saved to flash", the hash reads back as `0x9b28ecda`; 1.3 s. `mise run pad:config-restore` needs `--yes` from a shell with no terminal |
| D7 | pass: every value is the same as in D3; only `config_gen` (3) and the USB line differ |
| D8 | pass: after the replug, XInput++, slot 0, `unsaved: none`; a new backup has the hash `0x9b28ecda`; the global settings equal the baseline of 2026-11-03 |
| D9 | pass: the owner: "profiles and LEDs look right" |

The owner kept the three builder's choices ([decisions](decisions.md),
2026-11-03). The owner's config needs one batch.

### What the round decides

- **The file format, another model, all or nothing**: the three
  builder's choices in [decisions](decisions.md) (open proposals). The
  owner confirms or changes them.
- **One batch for the owner's config.** If D6 says it needs batches,
  the config is larger than 16 unsaved sections: the owner decides
  between `--batches` and a firmware change (a larger overlay).
- **The time.** A backup and a restore over EP0 take a few seconds.
  Note the time of D2 and D6.

## The Switch Pro round (Linux part run; the consoles wait)

Build: the commit that merges the Switch Pro wiring (2026-10-30). M4
part A ([as built](m4-plan.md#as-built-part-a-the-pad-rp-wiring-2026-10-30)):
the Switch Pro is the sixth input mode, `057E:2009`, code 5. A wire
change: gamepadii needs the new commit. The storage is not changed.

### Size (RP2040, release, `llvm-size -A`)

| Section | Before (main, c311efb) | Now | Change |
|---|---|---|---|
| `.text` | 304 356 | 307 452 | +3 096 |
| `.rodata` | 60 468 | 61 008 | +540 |
| `.data` | 3 024 | 3 080 | +56 |
| `.bss` | 102 212 | 102 316 | +104 |

The text: the identity's state machine and SPI image, and its glue.
The bss: the `SwitchPro` state and the longer `LAST_REPORT` (64 bytes,
from 20). The stack frames do not change (`tools/stack-frames.py`).

### Before the round (host)

- `mise run vpad-test` (needs `mise run host:vpad`): the new
  `switch_pro` test puts the identity through hid-nintendo, which does
  the handshake of a real Pro Controller first. Not run yet.

### Steps

1. Flash the build. Pick the Switch Pro mode: `padctl mode switch-pro`,
   or the menu's Input mode (`Switch Pro`). It has no boot key
   (provisional). The sidebar shows `SwPro`.
2. Linux first: `lsusb` shows `057e:2009` with the serial `PADP`.
   `dmesg` shows `hid-nintendo` with "using factory cal", no error.
   `evtest`: each button, the D-pad, the sticks at rest. `fftest`: the
   LEDs show the rumble. `padctl hello` still reaches the pad (EP0).
3. Switch 1, docked: the pad shows as a Pro Controller. System
   Settings → Controllers and Sensors → Test Input Devices: each
   button, the D-pad. Calibrate Control Sticks: both sticks at the
   centre. The left-stick D-pad mode: full deflection in each
   direction.
4. Rumble: Controllers → Find Controllers, then a game with rumble.
   The LEDs show it.
5. The player lights: the console's player number. The pad keeps it
   (`Snapshot::player_lights`); the OLED shows it later.
6. Unplug and plug in again; console sleep and wake; the dock and the
   console's own USB-C port.
7. Switch 2: the same steps 3 and 4.
8. Back to the default mode (`padctl mode xinput`, or the menu).

### Results: the Linux part, without the owner (2026-10-30, build 81d2a81)

The owner was away and gave the OK to flash and test. Before and after
the flash, `get global` and `get profile 0..3` are the same.

| Step | Result |
|---|---|
| 1. Flash, pick the mode | pass: `padctl mode switch-pro --one-boot`, then `padctl restart`. The sidebar waits for the owner |
| 2. `lsusb` | pass: `057e:2009 Nintendo Co., Ltd Switch Pro Controller`, `bcdDevice 2.10` |
| 2. `dmesg` | pass: the `nintendo` driver binds; "using factory cal" for the left stick, the right stick and the IMU; "assigned player 1 led pattern"; no error |
| 2. The sticks at rest | pass: `ABS_X`, `ABS_Y`, `ABS_RX`, `ABS_RY` are 0 (range -32767..32767); `HAT0X`/`HAT0Y` 0 |
| 1. The sidebar | pass (owner): `SwPro` |
| 2. Buttons | pass: evdev shows all 14 buttons (A, B, X, Y, L, R, ZL, ZR, Minus, Plus, Home, Capture, both stick clicks) and the D-pad's four directions |
| 2. Rumble on the LEDs | pass (owner): `tools/rumble.py` 100/100 for 3 s |
| 2. `padctl hello` | **blocked by the host, not the pad**: no access to the USB device node. `70-gamepadii.rules` gives access to 045e:028e, 0f0d:0092 and 1209:0001..4 only. gamepadii owns that rule (`mise run host:udev`); it must add 057e:2009 |
| 3 to 7 | wait for the owner (the consoles) |

The pad stays in the Switch Pro mode until a plug-out, because padctl
cannot reach it. Its next mode at plug-in is XInput.

### Results: the consoles (2026-10-30, build f784b73, the owner)

The owner picked the Switch Pro mode in the menu on each console.

| Step | Result |
|---|---|
| 3. Switch 1 | pass: the console takes the pad as a Pro Controller; Super Smash Bros. Ultimate plays with it |
| 4. Rumble, Switch 1 | pass: the LEDs show the rumble |
| 7. Switch 2 | pass: Hollow Knight: Silksong plays with it, rumble included |
| Stick calibration, player number, replug, sleep and wake | not reported yet |

So the console takes the `PADP` serial, the stream start after `80 04`,
the pairing and MCU replies, the channel on EP0 and the single interface.
The 8 ms poll rate showed no problem in play.

### What the round decides

- **The serial mark.** Does the console take a Pro Controller with the
  serial `PADP`? If not: the capture's `000000000001`
  (`switch_pro::CAPTURE_SERIAL`), and pad-client probes the Switch Pro.
- **The poll rate.** 8 ms first. Is the input late? Then 1 ms.
- **The start of the stream.** Does the console take the reports that
  start after `80 04`, or does it want them only after `03 30`?
- **The pairing and MCU replies.** Does the console accept them, or
  show an error?
- **The channel on EP0.** The console sends no vendor request, so it
  must not see the channel; padctl must reach the pad on Linux.
- **No vendor interface.** The console takes one interface, as a real
  Pro Controller has.

## The sleep and wake round (the "Synchronized" message)

Build: the commit that merges "the Switch state stays across a bus
reset" (2026-10-30;
[as built](m4-plan.md#as-built-the-switch-state-across-a-sleep-2026-10-30)).
A suspend, a resume, a bus reset and a lost configuration now keep the
Switch state. Before, a bus reset and a lost configuration cleared it.
No wire change. The storage is not changed.

### Before the round (host)

- `mise run check:changed`, `mise run firmware`, `mise run uf2:default`.
- `mise run vpad-test` (needs `mise run host:vpad`): the `switch_pro`
  test still passes through hid-nintendo. Not run yet.

### Steps

Do each step in the Switch Pro mode on the Switch 1, and in the Switch
2 Pro mode on the Switch 2. Then do the same steps with the 8BitDo in
Switch mode, on the same port.

1. Flash the build.
2. Plug the pad into the dock. Note what the console shows at this
   plug-in: "Synchronized" or nothing. A plug-in is a new connection,
   so a message here is not a fault.
3. Play for a short time. Note the player number.
4. Put the console to sleep. Wait 1 minute. Note if the pad's screen
   and LEDs stay on. If they go dark, the dock cut the power, and the
   wake is a new plug-in for the pad. A pad that comes back in another
   input mode also lost its power (it starts in its default mode).
5. Wake the console with its power button.
   - **Sleep and wake: no "Synchronized" message, in both modes.**
   - The pad works at once, with the same player number.
6. Do steps 4 and 5 again in the console's own USB-C port, if the
   console has one.
7. Back to the default mode.

### The wake steps (remote wakeup, 2026-11-03)

Build: the commit that merges "Home or Guide wakes a suspended host"
([§5](design/platforms.md#remote-wakeup-2026-11-03); decisions,
2026-11-03). Only Home (Guide) wakes the host, and only in the
identities that declare remote wakeup: XInput, XInput++ and the Switch
Pro. No wire change. The storage is not changed. The resume signal
itself is not tested on the host: these steps test it.

Sizes (release builds, against `main` at `0936c20`): RP2040 flash
+816 bytes (`.text` +752, `.rodata` +64), RAM +8 bytes (`.bss`);
RP2350 flash +816 bytes (`.text` +752, `.rodata` +64), RAM the same.
The stack-frame check passes.

Look at the pad's log (defmt) if a probe is on: "usb: Home asks for a
remote wakeup", then "usb: remote wakeup sent".

| Step | What to do | What to expect | Result |
|---|---|---|---|
| W1 | Switch 1, Switch Pro mode (B1 at plug-in), in the dock. Put the console to sleep. Wait 1 minute. Press Home. | The console wakes and shows the Home menu, as with a real Pro Controller. If the pad lost its power in the sleep (step 4), the console cannot see the press: note it. | partly (2026-11-04, build 61dcdcf): the OLED comes on after a Home press and goes off a little later; the console wakes only after many Home presses (about 10) |
| W2 | Do W1 again, but press A, then a D-pad direction, then wait 10 s. Then press Home. | A and the D-pad do not wake the console. Home does. | |
| W3 | Switch 2, Switch 2 Pro mode, in the dock. Put the console to sleep. Press Home. | The console does not wake: this identity does not declare remote wakeup (S2's capture). Note what the 8BitDo does in Switch mode, for a later decision. | other than expected (2026-11-04): the console wakes, faster than the Switch 1, after 5 to 7 Home presses. It shows "Synchronized" at each wake |
| W4 | Switch 2, Switch Pro mode (B1), if the Switch 2 takes it. Do W1. | The console wakes, or it does not enable remote wakeup: note which. | the pad works; Home does not wake the console (2026-11-04) |
| W5 | Linux PC, XInput mode (B2). Find the pad: `grep -l 028e /sys/bus/usb/devices/*/idProduct`. Run `echo enabled > /sys/bus/usb/devices/<pad>/power/wakeup` as root, then `systemctl suspend`. Wait 30 s. Press A. | The PC stays asleep. | |
| W6 | Press Guide. | The PC wakes. The pad works with no re-plug. If it does not wake, check that the USB controller may wake the PC (`/proc/acpi/wakeup`). | |
| W7 | Do W5 and W6 with `disabled` in `power/wakeup`. | Guide does not wake the PC: the kernel did not enable remote wakeup. | |
| W8 | Linux PC, XInput++ mode (R1). Do W5 and W6; find the pad by its IDs `1209:0005` (`grep -l 0005 /sys/bus/usb/devices/*/idProduct`, then check `idVendor`). | As W5 and W6. | |

### The cause of the many presses (manager, 2026-11-04)

The input loop arms one report at a time, and it arms the current state
only (`pad-rp/src/main.rs`). In a sleep, the last report from before the
sleep stays armed, with no Home in it. A Home press cannot replace it.
At the wake, the console reads that old report, sees no Home, and
sleeps again: the OLED goes on, then off. A tap that ends before the
console reads again is lost. The console wakes only when a read falls
in a press. The Switch 2 Pro mode declares no remote wakeup, but the
Switch 2 seems to read the pad in its sleep; the same rule loses most
presses there. The fix: a Home press stays in the reports until the
host has taken one report with it. The About page also counts the
sleeps, the wake signals and the host's wakeup enable, for the next
round.

### The 8BitDo on the Switch 2 (the owner, 2026-11-04)

- **"Synchronized"**: the 8BitDo Pro 3 (Switch mode, wired, the Switch
  2 dock) shows it at the first pairing only, not after a sleep. The
  pad in the Switch 2 Pro mode shows it at each wake. So the message is
  a fault of the pad, not the console's way with a wired controller.
  The wake counters (bus resets, configurations, the Switch 2 Pro
  inits) show what the console does at a wake.
- **The wake**: the 8BitDo must be shaken; it blinks to show that it
  sends the wake, but the Switch 2 does not wake. The pad's wake is
  already better than that, and one press is the target.

The builder confirmed the cause of the many presses from the code
(2026-11-04): in a suspend `in_enabled()` stays true, so the report
from before the sleep stays in flight, and `want` is false while it
is. After the take, the loop
arms the state of that time; a released Home equals the old state, so
nothing new goes. "The OLED comes on and goes off" is not the pad: the
firmware did nothing at a suspend before this fix, so it is likely the
console's own screen (a Switch OLED).

### The wake steps after the fix (2026-11-04)

Build: the commit that merges "sticky Home, the wake counters, dark in
a suspend, the wake sign"
([§5](design/platforms.md#remote-wakeup-2026-11-03); decisions,
2026-11-04). No wire change: gamepadii needs the new commit only for
the pad-screen and pad-lights API (the About page's new fields, the
LED sign). The storage is not changed.

The About page (menu, last entry, the Now group) shows the counters:
`Sleep` suspends/host resumes, `Wakeup` enable now and enables, `Home`
wakes asked/not possible, `Signal` sent/refused, `Reset`, `Config`
set/cleared, `Init` (Switch 2 Pro init starts). The pad must stay
powered (the dock), or the counts start again at 0.

| Step | What to do | What to expect | Result |
|---|---|---|---|
| W9 | Switch 1, Switch Pro mode (B1), in the dock. Put the console to sleep. Look at the pad for 5 s. Then press Home once, a short tap. | About 1.5 s after the sleep the LEDs and the OLED go dark. At the tap: every key blinks white 3 times (the S16's Home key has no LED), the OLED shows "Wake / sent", and the console wakes at this one press. | |
| W10 | After W9, open the About page. Note every row of the Now group. Do W9 two more times and note them again. | `Sleep` goes up by 1 for each sleep; the second number plus `Signal`'s first number is the first number of `Sleep`. `Wakeup` shows `On`. `Signal` refused stays 0. Note `Reset`, `Config`: do they go up at each wake? | |
| W11 | Switch 2: do W9 and W10 in the Switch Pro mode (B1), then in the Switch 2 Pro mode. | Switch Pro: as W9, or "Wake / off" if the Switch 2 does not enable remote wakeup (`Wakeup Off`). Switch 2 Pro: "Wake / off" (no remote wakeup declared); note if the console wakes, and after how many presses. Note `Init`: does the console start its init at each wake? | |
| W12 | "Synchronized" on the Switch 2 at a wake: still open. Compare with a real Pro Controller and the 8BitDo (wired) on the same port: which shows it at a wake? | The counts of W11 (`Reset`, `Config`, `Init`) say if the console starts over with our pad. | |
| W13 | Switch 2, Switch 2 Pro mode, in the dock. Put the console to sleep. Wait for the first restart: the crash page shows in place of the boot splash. Photograph it. If there is time, photograph it again after the second restart. | The OLED shows the crash page for 8 s in place of the splash: `Crash 1: panic` (or `hard fault`), the uptime, and the message (`file:line: text`, all of it). The photo gives the cause. Then `mise run pad:crash` at the PC is not necessary. | |

### Result W13 (2026-11-04, build d9dac03, the owner)

- No crash page: each restart shows the normal splash ("SH1106 0x3C").
  So the restarts in the Switch 2's sleep are not a panic or a hard
  fault, and the firmware has no other reset of its own in a suspend.
  The pad loses its power: the console cuts the port, or the supply
  falls (a brownout).
- The 3 restarts, then none, are not the crash rule (3 crashes go to
  BOOTSEL). They come from the console.
- Open: a power cut by the console, or an over-current cut of the
  port. A suspended USB device may take 2.5 mA only; the pad takes far
  more, dark or not. The next step measures the current.

### Result W14: the port power in the Switch 2's sleep (2026-11-04, the owner)

- A cable with a status LED, a Pro Controller on it: at the start of
  the sleep the LED goes off and on twice, then stays on and the
  controller charges. The console cuts the port by itself, with any
  device: not the pad's current.
- A re-plug of the pad after the cycles does not wake the console.
- **Closed** (owner): no deep-sleep wake on the Switch 2. A Home press
  in the first seconds of a sleep wakes it (for a sleep by mistake).
  See [decisions](decisions.md), 2026-11-04.

### Result W15: the remote wakeup on the Linux PC (2026-11-04, build d9dac03)

- Switch Pro mode (B1; bmAttributes `a0`), the generic HID driver, its
  input device held open (so Linux allows the remote wakeup), and the
  port's runtime suspend (delay 0). The PC stays awake.
- A Home press in the suspend: the OLED shows "Wake sent". The PC
  resumes the port (its `runtime_active_time` grew by 39 ms), then
  suspends it again (delay 0). Pass: the signal and the host's resume.
- Without a program that holds the device open, Linux suspends with no
  wakeup, and the pad shows "Wake off" (as before). The Switch 2 Pro
  mode declares no remote wakeup (`c0`), so it shows "Wake off" too.

### Results W9 to W12 (2026-11-04, build ba987ec, the owner)

- **The wake signs**: only "Wake off" showed, once. "Wake sent" never
  showed. So both Switches suspend the bus without the remote wakeup
  enable: the pad never sends a resume signal there. The console wakes
  by itself, reads the report, and finds Home in it (sticky Home).
- **Switch 1, Switch Pro mode**: better than before. At a Home press
  the OLED shows "picopadii" and goes off again. A second press: off
  after some seconds. After a short wait, two Home presses wake the
  console.
- **Switch 2, Switch 2 Pro mode**: wakes the same way, much faster: the
  first Home press wakes the pad, then one more press wakes the
  console. "Synchronized" still shows at each wake.
- **Open**: is "picopadii" the boot splash (did the console cut the
  pad's power)? The About page's uptime and counters answer it, with
  why the first press does not wake the console. The owner takes a
  photo of the About "Now" rows after a wake, on each console.
- **A weak choice**: the wake sign shows once per suspend. It must show
  at each Home press in a suspend, so the owner sees each press taken.

### Compare with the 8BitDo

| Step | picopadii, Switch Pro | picopadii, Switch 2 Pro | 8BitDo, Switch mode |
|---|---|---|---|
| 2. Message at plug-in | | | |
| 4. Power in the sleep | | | battery |
| 5. Message after the wake | | | "Synchronized" not shown (round of 2026-10-30) |
| 5. Same player number | | | |

### What the round decides

- **The message after the wake.** If it is gone, the old reset was the
  cause. If it stays, the cause is somewhere else:
  - **The pad lost its power** (step 4). Then the wake is a plug-in.
    In the Switch 2 Pro mode the pad gets a new random address at
    each boot, so the console must pair it again. A fixed address
    from the flash's unique ID (as the Switch Pro) is the next fix.
  - **The console does the handshake again** for each wired
    controller, and it shows the message for ours only. Then a USB
    capture of the wake, ours against the 8BitDo's, shows the step
    that differs (the pairing replies are the first to check).

## The Switch 2 Pro round 2 (the firmware version; C, GL, GR)

Build: the commit that merges "the Switch 2 Pro reports firmware 3.0.0"
and "C, GL and GR as profile actions" (2026-10-30). Two fixes after the
first Switch 2 round (results below):

- The pad reports firmware 3.0.0 (`03 00 00`) in `10 01` and in
  `C0 02`, not S2's 1.1.5
  ([§5.2](design/switch2-pro-notes.md#the-firmware-version-2026-10-30-after-the-first-switch-2-round)).
  The pad still refuses an update (`0D`).
- Logical buttons 14 `c`, 15 `gripl`, 16 `gripr`. A profile map gives
  them; no factory key has them. A wire change: gamepadii needs the new
  commit to show and set them. Only the Switch 2 Pro mode sends them.

### Before the round (host)

- `mise run check:changed`, `mise run firmware`, `mise run uf2:default`.
- Host tests: the `10 01` and `C0 02` replies carry `03 00 00`; a key
  that a profile maps to `gripl` sets report byte 5 bit 3 (`0x08`) in
  the Switch 2 Pro mode and changes no report in the other modes
  (`pad-rp/host-tests`, `a_mapped_grip_button_reaches_only_the_switch_2_pro`).

### Steps

1. Flash the build. With gamepadii (on the new commit), map three keys
   of a test profile to C, GL and GR. Save. (padctl shows a map, but it
   cannot set one.) This writes the pad's config storage: it needs the
   owner's OK.
2. Switch 2, docked, the pad in the Switch 2 Pro mode. **The console
   must not offer a controller firmware update** when the pad connects.
3. System Settings → Controllers → "Update Controllers": the console
   must say that the controllers are up to date. If it offers an
   update, dismiss it, and note the text. The pad refuses the update
   (`0D`), so the pad stays as it is.
4. System Settings → Controllers → Test Input Devices: the three mapped
   keys show C, GL and GR. Every other button as in the first round.
5. C on the Home screen: the console opens GameChat (or its first-use
   screen).
6. The same profile in XInput (Windows or Linux) and in HID: the three
   keys send nothing.
7. The steps that the first round did not report: calibration, player
   lights, re-plug.
8. Back to the default mode and profile.

### What the round decides

- **The version.** If the offer stays: next, the DSP bytes of a 2.x
  reply (`00 02 03 00`); then `bcdDevice` 3.00 (§5.2, "The risk").
- **C, GL, GR.** The bits as S1 and S7 say.

### Results (2026-11-04, build d9dac03, the owner)

The test profile: slot 7 "S2P Test" (gamepadii f84b58e, with the
owner's OK), the factory profile with R3 → `c`, L1 → `gripl`,
R1 → `gripr`.

| Step | Result |
|---|---|
| 2 | Pass: no update offer when the pad connects. |
| 3 | **Partly open.** The first "Update Controllers": up to date. A later one, after the tests: an update offer. "Yes" failed with a generic text ("failed, try again?"), as the pad refuses it (`0D`). The pad works after it. |
| 4 | Pass: C, GL and GR show in Test Input Devices; every other button as in the first round. |
| 5 | Pass: C on the Home screen opens GameChat. |
| 6 | Pass in XInput++ (Linux, xpad): R3, L1 and R1 send nothing; the other keys as before. HID not tested. |
| 7 | Not reported. |

Open: the update offer comes back on a later check. Next, as planned:
the DSP bytes of a 2.x reply, then `bcdDevice` 3.00
([§5.2](design/switch2-pro-notes.md)). Low priority: a failed update
leaves the pad as it is.

## The Switch 2 Pro round (waits for a Switch 2)

Build: the commit that merges the Switch 2 Pro (2026-10-30). M4 part B
([as built](m4-plan.md#as-built-part-b-the-switch-2-pro-identity-2026-10-30)):
the Switch 2 Pro is the eighth input mode, `057E:2069`, code 7. Every
value is from public notes ([§5.2](design/switch2-pro-notes.md)); this
round is the first test. A wire change: gamepadii needs the new commit.
The storage is not changed.

### Before the round (host)

- No vpad test: Linux 7.3 has no driver for `057E:2069`.
- **The udev rule.** gamepadii's `70-gamepadii.rules` must list
  `057e:2069`, or padctl cannot open the pad in this mode on Linux.
  Until then, use the menu to change the mode.

### Steps

1. Flash the build. Pick the mode: `padctl mode switch2-pro`, or the
   menu's Input mode (`Switch 2 Pro`, after `Switch Pro`). It has no
   boot key. The sidebar shows `Sw2Pro`.
2. Linux first: `lsusb -v -d 057e:2069` shows class `EF/02/01`,
   `bcdDevice` 1.01, the serial `PADP`, two interfaces with an IAD each:
   HID (`0x81`, `0x01`, interrupt, 4 ms) and vendor `FF/00/00` (bulk
   `0x02`, `0x82`). No driver binds on 7.3 but usbhid on interface 0;
   nothing streams (the pad waits for `03 0D`). `padctl hello` reaches
   the pad on EP0 (after the udev rule).
3. Switch 2, docked, the pad in the dock's USB port. Record a USB
   capture if one is possible (Cynthion or a USB analyser), from
   plug-in.
   - The console shows the pad as a Pro Controller, with no error.
   - If the console shows nothing: note it, and read the crash record
     if the pad went to BOOTSEL.
4. System Settings → Controllers → Test Input Devices: each button,
   the D-pad, both sticks at the centre and at full deflection.
5. Calibrate the sticks: both at the centre.
6. The player lights: the console's player number. The pad keeps it in
   the snapshot.
7. Rumble: a game with rumble. The LEDs show it.
8. Unplug and plug in again: the console pairs the pad again (a new
   address at each boot). Console sleep and wake. Restart the pad
   (`padctl restart` or the menu) with the console on.
9. The console's own USB-C port (handheld or table mode): steps 3 and
   4 again.
10. A system update check: the console must not start to update the
    pad's firmware (the pad answers "not done"). The console must not
    offer an update (round 2: the pad reports firmware 3.0.0).
11. Back to the default mode (`padctl mode xinput`, or the menu).

### What the round decides

- **The identity.** Does the console take the pad with S2's
  descriptors, our flash image and our replies? If not, a capture of
  the failed sequence shows the step.
- **The pairing.** Does the console pair a new address at each plug-in
  (`15 04`, then `15 02`)? If it asks `15 02` first, the pad must keep
  the key in the flash, or keep one address.
- **The report.** Buttons, sticks and rumble as §5.2 says.
- **C, GL and GR.** Whether the owner wants keys for them (a wire
  change).

### Results (2026-10-30, build a8c0a46, the owner)

| Step | Result |
|---|---|
| The Switch 2 takes the pad | pass: "it works!" |
| C, GL, GR | not reachable: no logical button for them (gap 1). Owner: add them as profile actions |
| An update check | **the console offers a controller firmware update.** The owner dismissed it and played. The pad reports firmware `01 01 05` from capture S2, which the console takes as old. Fix: report the current version |
| Rumble on the LEDs | pass: Hollow Knight: Silksong |
| Sleep and wake | pass: the pad works after the console wakes, with no re-plug. The console shows "Synchronized" (in both Switch modes). To compare: an 8BitDo pad in Switch mode through the same sleep and wake |
| Calibration, player lights, re-plug | not reported yet |

## The XInput++ round (Windows: pass)

Build: the commit that merges XInput++ (2026-10-30). M4 part C
([as built](m4-plan.md#as-built-part-c-xinput-and-the-config-identity-2026-10-30)):
XInput++ is the seventh input mode, `1209:0005`, code 6. A wire
change: gamepadii needs the new commit. The storage is not changed.
The config identity is in no mode yet: this round does not test it.

### Size (release, `arm-none-eabi-size -A`)

| Section | RP2040 before (main, 10a7ec7) | RP2040 now | RP2350 before | RP2350 now |
|---|---|---|---|---|
| `.text` | 307 452 | 307 592 (+140) | 308 796 | 308 924 (+128) |
| `.rodata` | 61 704 | 61 480 (−224) | 61 840 | 61 608 (−232) |
| `.data` | 3 080 | 3 080 | 2 936 | 2 936 |
| `.bss` | 102 316 | 102 316 | 104 512 | 104 512 |

The flash is about the same: the new descriptors and the MS OS 2.0 set
are about 300 bytes, and the shorter `Xbox` name and the menu code
take less. RAM does not change. The stack frames do not change
(`tools/stack-frames.py`).

### Before the round (host)

- `mise run vpad-test` (needs `mise run host:vpad`): the new
  `channel_xinput_plus` test. xpad binds interface 0, no driver takes
  interface 1, the channel answers on EP0 and on the vendor interface,
  a press reaches evdev. Not run yet.
- **The udev rule.** `/etc/udev/rules.d/70-gamepadii.rules` belongs to
  gamepadii (`mise run host:udev` there). It lists `1209:0001`–`0004`
  (`000[1-4]`); it must list `1209:0005` too, or padctl and gamepadii
  cannot open XInput++ on Linux. The gamepadii test that compares the
  rule with `pad_proto::usb::IDENTITIES` fails until it does.

### Steps

1. Flash the build. Pick XInput++: `padctl mode xinput-plus`, or the
   menu's Input mode (`XInput++`, the last line), or hold R1 at
   plug-in (the boot key since 2026-10-30). The sidebar shows `XIn++`.
2. Linux first: `lsusb -v -d 1209:0005` shows class 0, two interfaces
   (`FF/5D/01` and `FF/70/02`), no serial. `dmesg`: xpad
   binds interface 0. `evtest`: each button and the D-pad. `padctl
   hello` reaches the pad (after the udev rule).
3. Windows 10 or 11, on a PC that has not seen `1209:0005`. Device
   Manager, View → Devices by connection: a USB Composite Device with
   two children, no warning, no Code 10. Interface 0
   (`USB\VID_1209&PID_0005&MI_00`) is an Xbox 360 Controller for
   Windows (the driver xusb22). Interface 1 (`MI_01`) uses WinUSB.
   Note each child's hardware IDs and compatible IDs (Details tab).
4. `joy.cpl` (Game Controllers), or a game with XInput: every button,
   the D-pad, the triggers. A game with rumble: the LEDs show it.
5. gamepadii (or padctl on Windows) talks to the pad through WinUSB
   while a game reads the pad: `Hello`, `Status`, a profile switch.
6. Unplug and plug in again; sleep and wake.
7. Back to the default mode (`padctl mode xinput`, or the menu).

If step 3 fails: note the error code and the hardware IDs. Windows
keeps what it read from the MS OS descriptors for each VID, PID and
`bcdDevice` (the `UsbFlags` key, Microsoft Learn, "Microsoft OS
Descriptors for USB Devices"). After a descriptor change, delete
`HKLM\SYSTEM\CurrentControlSet\Control\UsbFlags\12090005*` or change
`bcdDevice`.

### What the round decides

- **The binding.** Does xusb22 bind interface 0 through the `XUSB10`
  compatible ID (or through the class codes)? These come from
  community notes only ([plan](m4-plan.md#as-built-part-c-xinput-and-the-config-identity-2026-10-30)).
- **Two interfaces.** Does xusb22 work with no security interface? If
  not, the security interface goes after the gamepad.
- **The channel.** WinUSB binds interface 1, and gamepadii reaches the
  channel while a game runs: the exit test 3 of M4.

### Results (2026-10-30, build a8c0a46, the owner)

| Step | Result |
|---|---|
| Windows | pass: "windows is working with xinput++". The pad started in XInput++ (the saved default mode). |
| Device Manager details, rumble, gamepadii over WinUSB, sleep and wake | not reported yet |

### Result: the channel while the pad is in use, on Linux (2026-11-04, build d9dac03)

The owner: no gamepadii build for Windows yet, so step 5 runs on Linux
now and on Windows later. XInput++ (xpad on interface 0, the channel
on interface 1). For 30 s, gamepadii (main 334144a) made 26 RAM-only
changes over the channel, each in a new USB session: the global LED
effect at each step, and a switch between slots 1 and 2 at every third
step. The owner tapped B1 about six times a second; a reader logged
the evdev button events with their times.

| Check | Result |
|---|---|
| Taps | Pass: 198 down and 198 up, no burst of late events (the shortest gap between taps 110 ms), holds 47 to 143 ms. |
| Gaps | Four gaps of 2.6 to 5 s, about 6.6 s apart: the time in slot 2, which maps B1 to the left trigger (an axis, not logged). Not a stall. |
| The pad | Pass: no disconnect; at the end slot 1, the effect as before, nothing unsaved. |

The first run (13 steps) had no taps, so it shows nothing.
The Windows part (WinUSB with a game) waits for gamepadii on Windows.

The virtual-pad test on Linux passes (xpad on interface 0, the channel
on the vendor interface).

---
title: "M6 rounds"
weight: 11
---

The hardware rounds of M6 (console authentication;
[roadmap](roadmap.md)), on the S16. The rounds between milestones are
in [their page](maintenance-rounds.md).

## The XSM3 responder round (Xbox 360) (to do)

Build: the commit that adds the XSM3 responder (2026-11-04;
[console authentication §4.4.1](design/console-auth.md#441-as-built-m6-2026-11-04)).
The UF2 is `pad-rp-rp2040-m1-xsm3.uf2` (`mise run uf2:xsm3`). It needs
the xsm3 checkout (`../xsm3`, or `XSM3_CRATE`), so the manager builds
it on the owner's PC. **Do not share the UF2.**

**The owner does this round.** The console test is the owner's. X2 and
X7 write the flash: each one needs the owner's OK. Before X1, make sure
that the gamepadii session is not in a live test on the pad.

**The key file.** The owner's, never in a repository: the format is in
`tools/padctl/README.md`, "The XSM3 key material" (lines of
`field hex`, `#` for a comment).

### Before the round (host)

- `mise run check:changed`, `mise run firmware`.
- `mise run firmware:xsm3`: clippy, the build and the stack frames
  with the real crate.
- `mise run test:xsm3`: a whole exchange (identification, init, three
  verifies, a bus reset, wrong keys) through the firmware's EP0 state
  machine and the real crate, with made-up keys.
- A flash backup, for a way back: `mise run pad:backup` (BOOTSEL,
  read-only). **After X2, a flash backup has the key material: do not
  share it.**

### Steps

| Step | What to do | What to expect |
|---|---|---|
| X1 | Flash `pad-rp-rp2040-m1-xsm3.uf2` (`mise run pad:flash` with that file). `mise run pad:hello`. | The pad answers; the config is the same as before the flash. |
| X2 | **Owner's OK.** `mise run pad:xsm3-load <the key file>`. | "the XSM3 key material of … is in the pad's flash (CRC-32 …)", then `stored: yes`, `file: … the same as the pad's`, `in use: no` (the responder starts at the next plug-in). |
| X3 | Unplug the pad. Plug it in with B2 held (XInput). `mise run pad:xsm3-status <the key file>`. | `in use: yes`, `answered: 0`, `refused: 0`. |
| X4 | On a PC (Linux, xpad): play a few seconds. | XInput works as before: the console requests come only from a 360. |
| X5 | Plug the pad into the Xbox 360 in XInput. Play 10 minutes or more: a 360 without the check drops a controller after about 8 minutes. | The pad stays connected; the console reads the Guide key. |
| X6 | (Optional, with a debug probe) Read the defmt log of X5. | One "xsm3: init answered in N us" line (N about 5,000 to 7,000), then "verify answered" lines; no "refused" line. The counts of `pad:xsm3-status` are in RAM: a new plug-in on the PC starts them again, so they do not show the console's exchange. |
| X7 | (Optional) **Owner's OK.** `mise run pad:xsm3-erase`, then a new plug-in on the console. | The console's requests stall, as before the responder: the pad drops after about 8 minutes. Load the key file again after. |

### When it fails: what to read

The status counts start again at each boot, and the pad boots at each
plug-in. So a status on the PC after the console shows nothing of the
console. Without a probe, the result is what the console does (X5).

- **`stored: no`** after X2: the load did not reach the flash. Read the
  error of `pad:xsm3-load`.
- **`in use: no`** after a plug-in: the mode is not XInput (XInput++ has
  no responder), or the build is not the xsm3 build (`pad:hello` shows
  the build; without the `Secrets` capability, padctl says "no XSM3
  signer"), or the stored value is not 448 bytes (the defmt log says
  so).
- **`answered: 0` and `refused: 0`** after the console: the console did
  not send a challenge. Check that the pad is in XInput, not XInput++,
  on the console.
- **`refused` with the last `mac`**, on the init: wrong key material (the
  crate cannot see wrong keys in another way). Compare with
  `pad:xsm3-status <the key file>`: `file: … NOT the pad's` means that
  the pad has another file.
- **`refused` with the last `checksum` or `length`**: the challenge on the
  wire is not what §4.3 says. A USB capture of the exchange is the next
  step.
- **`refused` with the last `no-init`**: a verify came before an init, or
  after a bus reset. One is normal after a reconnect; many are not.
- **`answered` goes up and the console still drops the pad**: the
  answers are wrong in a way that the console sees and the pad does
  not. The first thing to check is the **offset of the serial** in the
  identification packet: the xsm3 crate puts it at payload byte 1, as
  GP2040-CE does; upstream libxsm3's comment says byte 0 (the xsm3
  crate's `docs/decisions.md`, "Open (owner)"; its `reference.md`,
  trap 2). A change there is in the xsm3 crate.
- **The defmt log** (a probe) has a line for each step: "xsm3: init
  answered in N us", or "xsm3: verify refused: …".

### Results

To do (the owner).

## The PS3 round (to do)

Build: the commit that adds the PS3 mode (M6 part 1, 2026-11-06;
[§5.4](design/ps3-notes.md), [M6 plan](m6-plan.md)). The UF2 is the
default UF2 (`mise run uf2:default`).

**The owner does this round** on a PS3. The mode has no boot key, and a
mode in RAM does not stay after an unplug. So P2 selects the mode in
the menu while the pad is on the console. P8 and P11 save the default
mode: each one needs the owner's OK. Before P1, make sure that the
gamepadii session is not in a live test on the pad.

### Before the round (host)

- `mise run check:changed`, `mise run firmware`.
- `mise run vpad-test`: `ps3` goes through Linux's hid-sony, which
  reads 0xF2 and 0xF5 before it takes the pad.
- Write down the saved default mode (`mise run pad:get`), for P11.

### Steps

| Step | What to do | What to expect |
|---|---|---|
| P1 | Flash the default UF2 (`mise run pad:flash`). `mise run pad:hello`. | The pad answers; the config is the same as before the flash. |
| P2 | Plug the pad into the PS3, with no key held. On the pad: the menu (Fn held 3 s), **Input mode**, **PS3**, Start. | The list shows `PS3` last. The pad restarts; the sidebar shows `PS3`. The console shows no error. |
| P3 | Press PS (<kbd>A1</kbd>). | The console takes the pad as a controller: the XMB answers, and the console shows the controller number. |
| P4 | In the XMB, push the D-pad: Up, Down, Left, Right. | Each direction moves the cursor one step. |
| P5 | In a game or a button test, press each key: B1 B2 B3 B4, L1 R1 L2 R2, S1 S2, L3 R3. | Cross, Circle, Square, Triangle; L1, R1, L2, R2; Select, Start; L3, R3. Each key gives one button only. |
| P6 | In a game with analog movement: hold a direction. | The movement follows the D-pad mode of the profile (the D-pad, or the left stick). |
| P7 | (Optional) A game with rumble. | The LEDs show the rumble with the profile's rumble effect. |
| P8 | **Owner's OK.** The menu: **Default mode**, **PS3**, Start, then **Save**. | The default mode is PS3 in the flash. |
| P9 | Restart the console from the XMB, with the pad attached. Press PS after the restart. | The pad starts in PS3 again (the sidebar shows `PS3`). The console takes it with no unplug. |
| P10 | Unplug the pad. Plug it into the PC, with no key held. `mise run pad:hello`. | `mode ps3`: the channel answers on EP0. Linux shows `Sony PLAYSTATION(R)3 Controller` (hid-sony). |
| P11 | **Owner's OK.** Set the default mode back to the one of "before the round": the menu, **Default mode**, then **Save**. | The pad starts in the old default mode at the next plug-in. |

### When it fails: what to read

- **The console shows nothing at P2 or P3.** Make a capture of the
  console's USB requests, if possible. Compare them with the feature
  reports of §5.4. First check the values in "what is unknown": byte 4
  of 0x01 and 0xEF (GIMX `0x07`, vivid `0x0B`), 0xF2 byte 16, 0xF7 and
  0xF8.
- **A button is wrong at P5.** Write the key, the button you expected
  and the button that the console showed. The bits are in §5.4, "the
  input report".
- **The pad resets** (the screen goes dark, then BOOTSEL): read the
  crash record (`mise run pad:crash`) and keep it.

### Results

To do (the owner).

## The host port round (at the desk) (2026-11-07: partly done; findings)

Build: the commit that adds the host port (2026-11-06;
[§10.3.1](design/rust-stack.md#1031-the-choice-m6-2026-11-06)). The UF2
is `pad-rp-rp2040-m1-host-port.uf2` (`mise run uf2:host-port`). No
console: the pad reports what it sees on its host port, and padctl
reads it from the PC. This round is the base of the PS4 relay with the
owner's DualShock 4.

**Sizes** (RP2040, release, 2026-11-06): the default build has 440,020
bytes in the flash (`.text` + `.rodata` + `.data`) and 108,152 bytes of
RAM (`.data` + `.bss`). The host-port build has 458,352 bytes (+18,332)
and 111,456 bytes (+3,304). The UF2 files: 881,152 and 918,016 bytes.

**The owner's OK** covers the flashes of H1 and H10. No step writes the
settings. Before H1, make sure that the gamepadii session is not in a
live test on the pad.

### Before the round (host)

- `mise run check:changed`, `mise run firmware`, `mise run uf2:host-port`.
- Have three devices: a USB keyboard, the DualShock 4 with its cable, a
  wired Xbox 360 pad. A USB-A to micro-USB cable for the DS4.

### Steps

| Step | What to do | What to expect |
|---|---|---|
| H1 | Flash `pad-rp-rp2040-m1-host-port.uf2` (`mise run pad:flash pad-rp/target/uf2/pad-rp-rp2040-m1-host-port.uf2`). `mise run pad:hello`. | The pad answers; the config is the same as before the flash. The LEDs and the OLED work. |
| H2 | Nothing on the host port. `mise run pad:host`. | `attached: no`, `attaches: 0 …`, `no device since the boot`. `longest gap` is near 1 ms (below 1.5 ms). |
| H3 | Plug the USB keyboard into the host port. Wait 1 s. `mise run pad:host`. | `attached: yes`, `enumerated 1`. The keyboard's ID (as `lsusb` shows it on the PC), `speed: low` or `full`, and an interface `03/01/01 (HID, boot keyboard)`. |
| H4 | Unplug the keyboard. `mise run pad:host`. | `attached: no`, `detaches: 1`; `the last device (detached)` is still the keyboard. |
| H5 | Plug the DualShock 4 in with its cable. Wait 1 s. `mise run pad:host`. | `attaches: 2`, `enumerated 2`, `id: 054c:05c4` (first model) or `054c:09cc` (second model), `speed: full`, interface 0 is `03/00/00 (HID)`. The DS4's light bar may stay dark: the pad sends it nothing. |
| H6 | With the DS4 attached: play on the PC for one minute (a game, or `mise run hwtest`'s key check). Press each key; hold a direction. | The keys work as before; no key is late or lost. |
| H7 | Unplug the DS4. Plug the wired Xbox 360 pad in. `mise run pad:host`. | `id: 045e:028e`, `class: ff/ff/ff (vendor)`, interfaces `ff/5d/01`, `ff/5d/03`, `ff/5d/02`, `ff/fd/13`, `config: 153 bytes`. The ring of the 360 pad may blink: it gets no LED command. |
| H8 | Unplug and plug the 360 pad three times, 2 s apart. `mise run pad:host`. | The attaches and the detaches go up by three each; `failed 0`. |
| H9 | `mise run pad:host` once more. | `longest gap`: write it down. Over 3 ms: a full-speed device can suspend between two frames (the next step changes the keep-alive). |
| H10 | Flash the default UF2 (`mise run pad:flash`). `mise run pad:hello`. | The pad answers with the default build (no `HostPort`: `padctl host` says "no host port"). |

### When it fails: what to read

- **`attaches: 0` with a device plugged in.** The port does not see the
  device: the pins (D+ 23, D- 24) or the port's 5 V. Check that the
  device gets power (its LED). Then try another device. Write which.
- **`last error: timeout` or `bad-packet`.** The pad sees the device,
  but the packets fail: the clock, the timing or the cable. Try the
  device twice; write the error and the speed.
- **`last error: stall` or `bad-descriptor`.** The device refused a
  request, or sent a descriptor the parse does not take. Plug the same
  device into the PC and save `lsusb -v -d VID:PID` for the manager.
- **The keys are late at H6.** Write it, and the `longest gap`. The
  host task is on core 1, so this is not expected.
- **The pad resets** (the screen goes dark, then BOOTSEL): read the
  crash record (`mise run pad:crash`) and keep it.

### Results

Results (2026-11-07, host-port build `fff1bdec141f`). The owner had a
USB keyboard (with a battery) and an 8BitDo pad, not the DS4 or a 360
pad at the desk.

| Step | Result |
|---|---|
| H1 | Pass. Flash; the settings are the same. |
| H2 | **Finding.** The longest keep-alive gap is 15.06 ms at the first read, and 15.16 ms later. Target: below 1.5 ms; over 3 ms a full-speed device can suspend. |
| H3 | **Fail, the keyboard.** Attached at full speed and powered (it charges), but the first descriptor read times out (`timeout`). After the failure the record says "attached: no" and the pad does not try again, while the keyboard stays plugged in. |
| H4 | The keyboard's replug: the same timeout, attaches 2, failed 2, detaches 2. |
| H5 (8BitDo, in place of the DS4) | Pass. `2dc8:310b`, full speed, USB 2.00, EP0 64, config 105 bytes, interfaces `ff/5d/01` (XInput), `03/01/01` (boot keyboard), `03/00/00` (HID). 9 attaches, 4 enumerated, 5 failed (`stall`): the 8BitDo connects again while it changes modes. Then it blinks and turns off: the pad sends no SET_CONFIGURATION and no polls (step 2 work), as expected. |
| H6 | Pass. The S16's keys work on the PC while a device is on the host port. |
| H7–H9 | Not run: no wired 360 pad at the desk. |
| H10 | Pass. The default build `fff1bdec141f` again: `padctl host` says "no host port"; the settings are the same. |

**Findings for step 2:**
1. The keep-alive gap of about 15 ms. The design names the fix:
   an interrupt executor on core 1 for the host task.
2. The keyboard's timeout. A device that answers slowly, or that the
   late keep-alive suspends, can explain it. Fix finding 1 first, then
   test the keyboard again.
3. After a failed enumeration, the record says "attached: no" although
   the device is still plugged in, and the pad does not try again.
   Step 2 must retry, or report the line state correctly.


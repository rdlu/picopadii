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

Step 2 (2026-11-07) answers the three findings
([§10.3.1](design/rust-stack.md#1031-the-choice-m6-2026-11-06)); its
round is [the host port step 2 round](#the-host-port-step-2-round-failed-core-1-stalls).


## The host port step 2 round (failed: core 1 stalls)

Build: the commit of step 2 (2026-11-07;
[§10.3.1](design/rust-stack.md#1031-the-choice-m6-2026-11-06)). The UF2
is `pad-rp-rp2040-m1-host-port.uf2` (`mise run uf2:host-port`). No
console: the pad reports what it sees on its host port, and padctl
reads it from the PC.

What changed since the first round:

- **The frame clock.** A timer interrupt on core 1 starts each USB
  frame on a fixed 1 ms grid. The 15 ms gap came from core 1's
  executor, not from the wire: with no device, step 1 sent no frame at
  all.
- **Core 1's wait.** The record measures the longest delay of core 1's
  tasks (`core 1 wait`) and the place markers then (`places`). This
  round names the task that held core 1 for 15 ms.
- **The busy stage.** The driver polls a stage that the device NAKs
  again after a frame, with no new SETUP (the likely cause of the
  keyboard's timeout, with the irregular frames).
- **The retries.** At most 4 tries for each attach, each after a
  back-off (250, 500, 1000 ms) and a bus reset. `attached` follows the
  line.
- **The polls.** After the enumeration the pad polls the input endpoint
  of the first HID or XInput interface and keeps the last report.
  Nothing goes to the PC from the device: the S16's own reports do not
  change.

**Sizes** (RP2040, release, against `main` `71e2a2d`): the host-port
build has 492,076 bytes in the flash (+4,944) and 121,224 bytes of RAM
(+280). The default build: 469,424 bytes (+636) and 117,640 bytes (the
same).

**The owner's OK** covers the flashes of P1 and P12. No step writes the
settings. Before P1, make sure that the gamepadii session is not in a
live test on the pad. If the S16 is in gamepadii's Windows VM, take it
out of the VM first (gamepadii's `win:usb-off`).

### Before the round (host)

- `mise run check:changed`, `mise run firmware`, `mise run uf2:host-port`.
- Have the USB keyboard of the first round, the 8BitDo pad
  (`2dc8:310b`), and the DualShock 4 with its cable if it is at the
  desk.

### Steps

| Step | What to do | What to expect |
|---|---|---|
| P1 | `mise run pad:get` (keep the output). Flash `pad-rp-rp2040-m1-host-port.uf2` (`mise run pad:flash pad-rp/target/uf2/pad-rp-rp2040-m1-host-port.uf2`). `mise run pad:hello`, then `mise run pad:get`. | The pad answers; the settings are the same as before the flash. The LEDs and the OLED work. |
| P2 | Nothing on the host port. `mise run pad:host` at once. Write down all of the output. | `attached: no`, `no device since the boot`. `longest gap` near 1.00 ms. `core 1 wait` and `places`: write them down (they name the task that holds core 1). |
| P3 | Nothing on the host port. Touch nothing for one minute. `mise run pad:host`. | `longest gap` below 1.5 ms (target: about 1.00–1.05 ms). `core 1 wait`: write it down again. |
| P4 | Plug the USB keyboard in. Wait 3 s. `mise run pad:host`. | `attached: yes`, `enumerated 1`, its ID, `speed: full`, an interface `03/01/01 (HID, boot keyboard)`, `input: interface 0, endpoint 81` (or the endpoint that the keyboard has), `reports: N`. If it failed: write down `failed`, `retries` and `last error`; `attached` stays `yes` while the keyboard is in. |
| P5 | With the keyboard in: hold the key A, and run `mise run pad:host` while you hold it. Release it; run `mise run pad:host` again. | `reports` goes up. While A is held, the last report has `04` in its third byte (the boot report: modifiers, reserved, key codes; HID 1.11 Appendix B.1), for example `00 00 04 00 00 00 00 00`. After the release, the key bytes are `00`. A keyboard with report IDs can show another layout: write it down. |
| P6 | Unplug the keyboard. Plug the 8BitDo pad in (in the mode of the first round). Wait 3 s. `mise run pad:host`. | `2dc8:310b`, enumerated, `input: interface 0, endpoint 81` (its XInput interface), `reports` goes up. The last report starts `00 14` (an XInput report: message 0, 20 bytes). |
| P7 | Leave the 8BitDo in for two minutes. Move its left stick and press A; run `mise run pad:host` twice during that. | The 8BitDo stays on: no blink, no power-off. The last report changes with the stick and the key. `failed` does not go up. |
| P8 | Unplug the 8BitDo. Plug the DualShock 4 in (skip if it is not at the desk). Wait 3 s. `mise run pad:host`. | `054c:05c4` (first model) or `054c:09cc` (second model), `speed: full`, interface 0 `03/00/00 (HID)`, an input endpoint, `reports` goes up; the last report starts `01` (its report ID). Moving a stick changes it. The light bar can stay dark: the pad sends it nothing. |
| P9 | Unplug and plug each device three times, 2 s apart (keyboard, 8BitDo, DS4). `mise run pad:host` after each device. | The attaches and the detaches go up by three each; `enumerated` goes up by three; `reports` starts again at each attach. `retries` can go up while the 8BitDo changes its mode (it stalled in the first round). |
| P10 | With the 8BitDo (or the DS4) in and sending: play on the PC for one minute with the S16 (`mise run hwtest`'s key check, or a game). Press each key; hold a direction. | The S16's keys work as before; no key is late or lost. |
| P11 | `mise run pad:host`. | `longest gap` below 1.5 ms over the whole round (no save happened). Write down `core 1 wait` and `places`. |
| P12 | Flash the default UF2 (`mise run pad:flash`). `mise run pad:hello`, `mise run pad:get`. | The default build answers: `padctl host` says "no host port"; the settings are the same as at P1. |

### When it fails: what to read

- **`longest gap` over 1.5 ms with no save.** Write down the value and
  the step. 2 ms: one frame was missed. More: core 1 had its interrupts
  off for that long; give the manager the `places` line.
- **`places`.** Four hex words: the OLED, the lights, the config
  service, the input events. The top byte is the part
  (`pad-rp/src/stall.rs`): a task that is not at its wait part (OLED
  `0f`, lights `04`, config `02`, events `01`) held core 1. All four at
  their wait parts: the host task or another task held it.
- **The keyboard fails again.** Write down `failed`, `retries`, `last
  error` and `speed`. Plug it into the PC and save `lsusb -v -d
  VID:PID` for the manager.
- **The 8BitDo blinks off.** Write down `reports` before and after:
  no reports means the polls do not reach it.
- **`last error` after `enumerated`.** A poll failed (the polls stop
  until a replug). Write the error down.
- **The pad resets** (the screen goes dark, then BOOTSEL): read the
  crash record (`mise run pad:crash`) and keep it.

### Results

2026-11-07, build `df91ad8a3bfa`, at the desk. The round stopped after
P6: core 1 stalled twice with a device on the port. The default UF2 is
back (P12); the settings are the same as at P1.

| Step | Result |
|---|---|
| P1 | Pass. The settings are the same after the flash. |
| P2 | Pass, with a small finding. `longest gap` 2.11 ms (one frame missed); `core 1 wait` 16.75 ms. |
| P3 | Pass, with the same finding. Over one minute: `longest gap` 2.11–2.14 ms (target below 1.5 ms). |
| P4 | Pass. The keyboard `1d50:615e` (ZMK; interfaces CDC, CDC data, HID) enumerated at the first try, no retries. `input: interface 2, endpoint 83`. The first round's timeout is gone. |
| P5 | Pass, after a change of the keyboard's output to USB. 182 reports; the last `01 00 00 00 00 00 00 00 00` (report ID 1, no key). With its output on Bluetooth, the keyboard sent no report on the USB. |
| — | **Fail: core 1 stall.** With the keyboard in, the pad reset twice. Crash record: `src/watch.rs:128: c1 stall beat b=1478 o=0f001ce0 l=0400171e c=02000004 e=01000002 s=12892` at 150.0 s. After that reset, 4 tries failed with `timeout` (`retries 3`). |
| P6 | **Fail: core 1 stall.** The 8BitDo Ultimate, plugged in its Switch mode: `057e:2009`, one HID interface, `input: interface 0, endpoint 81`, 0 reports. The pad reset: `c1 stall beat b=696 o=0f000d98 l=04000ae4 c=02000002 e=01000000 s=13164` at 71.9 s. |
| P7–P11 | Not run. |
| P12 | Pass. The default UF2 is back, and the settings are the same. |

Findings:

1. **Core 1 stalls with a device attached** (blocks step 2). In both
   records all four place markers are at their wait parts (OLED `0f`,
   lights `04`, config `02`, events `01`). So no executor task held
   core 1: the frame clock interrupt or the host task held it, longer
   than the stall watch allows. With nothing on the port the pad ran
   for minutes with no stall.
2. **A missed frame now and then** (small). `longest gap` 2.1 ms with
   no device.
3. **Switch-mode pads send no report on polls.** A Switch Pro identity
   (`057e:2009`) sends input reports only after the USB handshake
   (`80 02`, `80 04`). This is not a bug of the polls; a relay of such
   a pad needs the handshake.
4. **A ZMK keyboard sends on one output only.** With its output on
   Bluetooth it sends no report on the USB. Not a bug.
5. Not confirmed: the first stall happened while the keyboard charged
   from the port. The second came with the 8BitDo, so power is not the
   likely cause.

Step 2b (2026-11-07) answers findings 1 and 2
([§10.3.1](design/rust-stack.md#1031-the-choice-m6-2026-11-06), "The
core 1 stall"); its round is
[the host port step 2b round](#the-host-port-step-2b-round-partly-done-the-stall-is-fixed).


## The host port step 2b round (partly done: the stall is fixed)

Build: the commit of step 2b (2026-11-07;
[§10.3.1](design/rust-stack.md#1031-the-choice-m6-2026-11-06), "The
core 1 stall"). The UF2 is `pad-rp-rp2040-m1-host-port.uf2` (`mise run
uf2:host-port`). The steps are those of the step 2 round, with the same
devices, and a soak step.

What changed since the step 2 round:

- **The frame alarm is always ahead.** The cause of both stalls was a
  livelock of the frame interrupt: a late interrupt while the bus was
  held set its alarm in the past, again and again, and core 1's thread
  mode never ran again. Now the interrupt looks again after 20 µs, at
  most 4 times for a frame, then goes to the next frame.
- **The holder of the bus starts an overdue frame** when it releases
  the bus. This can also remove the 2.1 ms `longest gap` of P2 and P3.
- **A poll is one transaction,** then a wait of `bInterval` on the host
  task's timer.
- **The host task's place marker.** A stall's crash record has
  `h=PPNNNN` before `s=`: the part of the host task (`01` wait for a
  device, `02` enumeration, `03` back-off, `04` reset, `05` poll, `06`
  wait between polls, `07` wait for the detach) and its poll count.

**Sizes** (RP2040, release, against `main` `8500a8c`): the host-port
build has 493,880 bytes in the flash (+1,808) and 121,232 bytes of RAM
(+8). The default build: 469,516 bytes (+96, the crash message's
format) and 117,640 bytes (the same).

**The owner's OK** covers the flashes of Q1 and Q14. No step writes the
settings. Before Q1, make sure that the gamepadii session is not in a
live test on the pad. If the S16 is in gamepadii's Windows VM, take it
out of the VM first (gamepadii's `win:usb-off`).

### Before the round (host)

- `mise run check:changed`, `mise run firmware`, `mise run uf2:host-port`.
- Have the ZMK keyboard `1d50:615e` (its output on USB), the 8BitDo
  Ultimate (XInput mode `2dc8:310b` and Switch mode `057e:2009`), and
  the DualShock 4 with its cable if it is at the desk.
- `mise run pad:crash` before Q1: it clears an old record, so that a
  record after Q1 is from this round.

### Steps

| Step | What to do | What to expect |
|---|---|---|
| Q1 | `mise run pad:get` (keep the output). Flash `pad-rp-rp2040-m1-host-port.uf2` (`mise run pad:flash pad-rp/target/uf2/pad-rp-rp2040-m1-host-port.uf2`). `mise run pad:hello`, then `mise run pad:get`. | The pad answers; the settings are the same as before the flash. The LEDs and the OLED work. |
| Q2 | Nothing on the host port. `mise run pad:host` at once. Write down all of the output. | `attached: no`, `no device since the boot`. `longest gap` near 1.00 ms. Write down `core 1 wait` and `places`. |
| Q3 | Nothing on the host port. Touch nothing for one minute. `mise run pad:host`. | `longest gap` below 1.5 ms (the step 2 round: 2.11–2.14 ms). Write it down, and `core 1 wait`. |
| Q4 | Plug the ZMK keyboard in, its output on USB. Wait 3 s. `mise run pad:host`. | `attached: yes`, `enumerated 1`, `1d50:615e`, `speed: full`, `input: interface 2, endpoint 83`, `reports: N`. |
| Q5 | With the keyboard in: hold the key A, and run `mise run pad:host` while you hold it. Release it; run `mise run pad:host` again. | `reports` goes up. While A is held, the last report has `04` in a key byte (after the report ID `01`). After the release, the key bytes are `00`. |
| Q6 | Unplug the keyboard. Plug the 8BitDo in, in XInput mode (`2dc8:310b`). Wait 3 s. `mise run pad:host`. | `2dc8:310b`, enumerated, `input: interface 0, endpoint 81`, `reports` goes up. The last report starts `00 14`. |
| Q7 | Leave the 8BitDo in for two minutes. Move its left stick and press A; run `mise run pad:host` twice during that. | The 8BitDo stays on: no blink, no power-off. The last report changes with the stick and the key. `failed` does not go up. |
| Q8 | Unplug the 8BitDo. Plug it in again in Switch mode (`057e:2009`). Wait 3 s. `mise run pad:host`. | `057e:2009`, enumerated, `input: interface 0, endpoint 81`, `reports: 0` (a Switch Pro sends nothing before the `80 02` handshake). **No reset** (the step 2 round reset here). |
| Q9 | Unplug the 8BitDo. Plug the DualShock 4 in (skip if it is not at the desk). Wait 3 s. `mise run pad:host`. | `054c:05c4` or `054c:09cc`, `speed: full`, interface 0 `03/00/00 (HID)`, `reports` goes up; the last report starts `01`. Moving a stick changes it. |
| Q10 | Unplug and plug each device three times, 2 s apart (the keyboard, the 8BitDo in both modes, the DS4). `mise run pad:host` after each device. | The attaches and the detaches go up by three each; `enumerated` goes up by three; `reports` starts again at each attach. `retries` can go up while the 8BitDo changes its mode. |
| Q11 | **Soak.** Each device in for 5 minutes, one after the other: the keyboard (press a key now and then), the 8BitDo in XInput mode, the 8BitDo in Switch mode, the DS4. After each device: `mise run pad:host`, then `mise run pad:crash`. | No reset in the 20 minutes. `mise run pad:crash` says that there is no record each time. `failed` does not go up while a device stays in. |
| Q12 | With the 8BitDo (or the DS4) in and sending: play on the PC for one minute with the S16 (`mise run hwtest`'s key check, or a game). Press each key; hold a direction. | The S16's keys work as before; no key is late or lost. |
| Q13 | `mise run pad:host`. | `longest gap` below 1.5 ms over the whole round (no save happened). Write down `core 1 wait` and `places`. |
| Q14 | Flash the default UF2 (`mise run pad:flash`). `mise run pad:hello`, `mise run pad:get`. | The default build answers: `padctl host` says "no host port"; the settings are the same as at Q1. |

### When it fails: what to read

- **The pad resets** (the screen goes dark, then the pad comes back or
  goes to BOOTSEL): `mise run pad:crash` and keep the record. Write down
  the step and the device. In `c1 stall …`, `h=` names the host task's
  part: at `05` (poll) or `02` (enumeration), thread mode held the bus
  when core 1 stopped; at a wait part (`01`, `06`, `07`), something else
  held core 1. Leave the device in, and write down whether it
  enumerates again after the boot (the step 2 round: 4 timeouts with
  the keyboard).
- **`longest gap` over 1.5 ms with no save.** Write down the value and
  the step. Near 2 ms: one frame missed; more: core 1 had its
  interrupts off that long. Give the manager the `places` line.
- **The keyboard fails.** Write down `failed`, `retries`, `last error`
  and `speed`. Plug it into the PC and save `lsusb -v -d 1d50:615e`.
- **The 8BitDo blinks off in XInput mode.** Write down `reports`
  before and after: no reports means the polls do not reach it.
- **`last error` after `enumerated`.** A poll failed (the polls stop
  until a replug). Write the error down.

### Results

2026-11-07, build `827976d0bd98`, at the desk. Partly done: the owner
took the S16 away after the dongle's soak. The test build is still on
the S16; Q14 (the default UF2 back) is open.

| Step | Result |
|---|---|
| Q1 | Pass. The settings are the same after the flash. |
| Q2 | Pass. `longest gap` 1.34 ms; `core 1 wait` 17.79 ms. |
| Q3 | Small finding, as in step 2. After one minute: `longest gap` 2.02 ms (one frame missed); `core 1 wait` 18.31 ms. |
| Q4 | Pass. The Sofle keyboard (ZMK, `1d50:615e`) enumerated at the first try, `input: interface 2, endpoint 83`, reports. A plug that was not fully in gave no attach; the keyboard then sent on Bluetooth. |
| Q5 | Pass. While A was held: `01 00 00 04 00 00 00 00 00` (report ID 1, then the key code 04). |
| Q6 | Partly. The owner's 8BitDo is a dongle. It enumerated as XInput `2dc8:3106` (interface 0 `ff/5d/01`, endpoint 81), 0 reports. |
| Q7 | Changed. The dongle stayed on with a steady light (no blink-off), but sent 0 reports. A few seconds later it detached and came back as a Switch Pro (`057e:2009`). One enumeration timed out in the change; a retry passed. |
| Q8 | **Pass: no reset.** The dongle in Switch mode, 0 reports (no `80 02` handshake). The step 2 round reset here. |
| Q11 (dongle) | **Pass.** The dongle in Switch mode for more than 5 minutes: uptime 655 s, no reset, `failed` stayed at 1. |
| Q9, Q10, Q11 (other devices), Q12, Q13 | Not run. |
| Q14 | Open: the test build is still on the S16. |

Findings:

1. **The core 1 stall is fixed** for the device that caused it in
   step 2 (the dongle in Switch mode, 5 minutes). The keyboard's and
   the DS4's soaks are still to do.
2. **A missed frame now and then** (small, as in step 2): `longest gap`
   2.0 ms with no device.
3. **The 8BitDo dongle picks its mode from the host.** It starts as
   XInput. A host that sends nothing XInput-specific gets a Switch Pro
   a few seconds later. In neither mode does it send reports to a host
   that only polls: XInput needs the host's first OUT message (for
   example the LED), and the Switch Pro needs the `80 02` handshake.
   A relay of this dongle (step 3 or later) needs one of them. The
   facts went to the owner's 8BitDo project session.

## The host port send round (partly done: long OUT packets fail)

Build: the commit of the send (2026-11-07;
[§10.3.1](design/rust-stack.md#1031-the-choice-m6-2026-11-06), "The
send"). The UF2 is `pad-rp-rp2040-m1-host-port.uf2` (`mise run
uf2:host-port`). For the owner's 8BitDo project: with the dongle held
in Switch mode by the pad's quiet host, send one Switch Pro USB message
at a time. Find which message makes the dongle drop (a detach and a new
attach) and which starts its input reports. The open soaks of step 2b
come after.

What is new since the step 2b round:

- **`padctl host send BYTES`** (`mise run pad:host-send BYTES`): the
  pad sends the bytes (hex, at most 64) to the device as one interrupt
  OUT transaction. It uses the OUT endpoint of the interface whose
  reports it reads (`output:` in `padctl host`). After a NAK it tries
  again for about 100 ms. padctl prints the result and the pad's time:
  `sent`, `nak-timeout`, `stall`, `no-device`, `no-out-endpoint`,
  `failed`.
- **`padctl host --watch`** (`mise run pad:host-watch`): the record
  each 200 ms, with the pad's times in s since the boot. It prints
  each `attach`, `enumerated` (with the ID), `detach`, `first-report`
  and `send` (with its result), a new failure, and each report whose
  bytes changed. A report line has all its bytes (64 for a full Switch
  Pro report), its number and the reports since the last line.
- **The record's log:** `padctl host` shows the last 8 events with
  their times.
- **The host task's place marker** has two new parts: `08` a send's
  try, `09` the wait after a NAK.

**The messages** come from the owner's 8BitDo session. The firmware
does not know them; the PC chooses each byte. A Switch Pro answers a
USB command `80 xx` with a report that starts `81 xx`, a subcommand
(`01 …`) with a report that starts `21`. The full input report starts
`30`; its last 36 bytes are the IMU block (three samples of accel and
gyro).

**Sizes** (RP2040, release, `arm-none-eabi-size -A`, against `main`
`ebfeac7`): the host-port build has 499,392 bytes in the flash (+4,156)
and 121,736 bytes of RAM (+504). The default build: 471,584 bytes
(+712) and 117,640 bytes (the same).

**The owner's OK** covers the flashes of S1 and S15. No step writes the
pad's settings; a send writes to the device on the host port only.
Before S1, make sure that the gamepadii session is not in a live test
on the pad. If the S16 is in gamepadii's Windows VM, take it out of the
VM first (gamepadii's `win:usb-off`).

### Before the round (host)

- `mise run check:changed`, `mise run firmware`, `mise run uf2:host-port`.
- Have the 8BitDo Ultimate 2.4G dongle, the Sofle keyboard (ZMK
  `1d50:615e`, its output on USB), and the DualShock 4 with its cable
  if it is at the desk.
- `mise run pad:crash` before S1: it clears an old record, so that a
  record after S1 is from this round.
- Two terminals: one runs `mise run pad:host-watch` for the whole
  round (stop it with Ctrl-C), the other sends.

**A fresh plug-in** (S4 to S10): unplug the dongle. Plug it in. Wait
for the watch to show `enumerated 057e:2009` (the Switch mode). Wait 10
s more. Then send the step's messages one at a time, each after the
reply of the one before. Watch for 30 s after the last one.

**For each send, write down:** the reply line (`sent` or not, the NAKs);
a drop or not, and its time after the send (a `detach` line, then a new
`attach`); reports or not (`first-report`); the first bytes of each new
report (`81 xx`, `21`, `30`).

### Steps

| Step | What to do | What to expect |
|---|---|---|
| S1 | `mise run pad:get` (keep the output). Flash `pad-rp-rp2040-m1-host-port.uf2` (`mise run pad:flash pad-rp/target/uf2/pad-rp-rp2040-m1-host-port.uf2`). `mise run pad:hello`, then `mise run pad:get`. | The pad answers; the settings are the same as before the flash. The LEDs and the OLED work. |
| S2 | Start `mise run pad:host-watch`. Plug the dongle in. Leave it for one minute. Then `mise run pad:host` in the other terminal. | The watch shows `attach`, `enumerated 2dc8:3106` (XInput), then `detach`, `attach`, `enumerated 057e:2009` (Switch mode), each with its time. Write down the time from the first `attach` to the change. `padctl host` shows `output: endpoint 01` (the Switch Pro's OUT endpoint, if the dongle has the same one). |
| S3 | In Switch mode, wait 30 s from the change. Send nothing. | No `detach`; no report (as in step 2b). |
| S4 | A fresh plug-in. `mise run pad:host-send 80 01` (status). | Unknown: this is what the round finds. A Switch Pro answers `81 01 …`. |
| S5 | A fresh plug-in. `mise run pad:host-send 80 02` (handshake). | Unknown. A Switch Pro answers `81 02`. |
| S6 | A fresh plug-in. `mise run pad:host-send 80 03` (baud rate 3M). | Unknown. A Switch Pro answers `81 03`. |
| S7 | A fresh plug-in. `mise run pad:host-send 80 04` (HID only, no timeout). | Unknown. A Switch Pro sends no `81` reply to it. |
| S8 | A fresh plug-in. `80 02`, then `80 04`. | Unknown. |
| S9 | A fresh plug-in. The usual order: `80 01`, `80 02`, `80 03`, `80 02`, `80 04`. | Unknown. |
| S10 | A fresh plug-in. `80 02`, `80 04`, then the subcommand `01 00 00 01 40 40 00 01 40 40 03 30` (counter 0, neutral rumble, set input report mode 0x30). | Unknown. A Switch Pro answers `21 …`, then sends `30` reports. |
| S11 | A fresh plug-in. `80 02`, `80 04`, `01 00 00 01 40 40 00 01 40 40 03 30` (report mode 0x30), then `01 01 00 01 40 40 00 01 40 40 40 01` (counter 1: enable the IMU). Move the dongle's controller while the watch runs. | Unknown. For the `30` reports: is the IMU block (the last 36 bytes of the 64) not all zeros, and does it change when the controller moves? Copy two report lines, one at rest and one in motion. |
| S12 | **Soak.** The Sofle keyboard (output on USB) in for 5 minutes; press a key now and then. Then `mise run pad:host`, then `mise run pad:crash`. | No reset. `pad:crash` says that there is no record. `failed` does not go up. |
| S13 | **Soak.** The DS4 in for 5 minutes (skip if it is not at the desk). Then `mise run pad:host`, then `mise run pad:crash`. | No reset, no record, `failed` does not go up; the reports go up and start `01`. |
| S14 | With a device that sends reports in (the dongle after S10 or S11 if it sent `30` reports; else the DS4 or the keyboard): play on the PC for one minute with the S16 (`mise run hwtest`'s key check, or a game). Press each key; hold a direction. | The S16's keys work as before; no key is late or lost. |
| S15 | Stop the watch. Flash the default UF2 (`mise run pad:flash`). `mise run pad:hello`, `mise run pad:get`. | The default build answers: `padctl host` says "no host port"; the settings are the same as at S1. |

### When it fails: what to read

- **`no-out-endpoint`.** The dongle has no interrupt OUT endpoint on
  the polled interface in that mode. Keep the `padctl host` output (the
  interfaces), and plug the dongle into the PC: save `lsusb -v -d
  057e:2009`.
- **`nak-timeout`.** The dongle did not take the bytes in about 100 ms.
  Write down the NAKs and the step. Send the same message once more.
- **`stall`.** The dongle stalled its OUT endpoint. The pad does not
  clear the stall: each later send stalls too, until a replug. Replug
  before the next step.
- **`no-device`.** The send came before the enumeration, or after the
  polls stopped (`failure:` in the watch). Wait for `enumerated`, then
  send again.
- **The pad resets** (the screen goes dark, then the pad comes back or
  goes to BOOTSEL): `mise run pad:crash` and keep the record. In
  `c1 stall …`, `h=08` or `h=09` is a send (a try, the wait after a
  NAK); the other parts are as in step 2b.
- **The watch misses a report.** It reads each 200 ms and shows the
  last report only; `+N` is the count of reports since the line before.
  A dongle that sends one `81` reply and then nothing shows one line.

### Results

2026-11-07, build `0cfa2a43d240`, at the desk. The DS4 was not at the
desk. The PC had the `xpad` driver removed (the owner's 8BitDo test),
so no PC driver bound the S16 in XInput++.

| Step | Result |
|---|---|
| S1 | Pass. The settings are the same after the flash. A gamepadii vpad test on dummy_hcd ran at the same time: padctl first read the vpad (`045e:028e` comes before `1209:0005`). The reads were repeated after the vpad was gone. |
| S2 | Pass. The dongle with its controller off: XInput-class `2dc8:3106` (interface `ff/5d/01`) from 0.26 s, a detach at 16.94 s, then `057e:2009` (one HID interface, IN 81, OUT 02). With the controller on: one more enumeration as `2dc8:3106` when the controller paired, then `057e:2009` about 3 s later. Unplugging the dongle turns its controller off. |
| S3 | Pass. 55 s in Switch mode with no send, no drop. |
| S4 | `80 01` sent (controller off, and again with it on). No drop; 0 reports (no `81 01` reply). |
| S5, S7 | `80 02` and `80 04` sent (controller on, the same plug-in). No drop in about 2 minutes; 0 reports. |
| S6, S8, S9 | Not run as separate plug-ins. |
| S10, S11 | `01 00 00 01 40 40 00 01 40 40 03 30` and `01 01 … 40 01`: `nak-timeout` (12 tries). No drop. |
| — | **Finding: the long OUT packets fail.** `80 02` with zero padding: 2–4 bytes sent at once, 8 bytes after 11 tries, 9 bytes after 4, 10 and 12 bytes never; 16, 32 and 64 bytes never. The driver counts "no answer" as a NAK. So the S10 and S11 results and the 64-byte test say nothing about the dongle. |
| S12 | Pass. The Sofle keyboard for about 4.5 minutes: 754 reports, no reset, no crash record. A held A gave `01 00 00 04 …`, so the polls work on this build. |
| S13 | Not run: no DS4. |
| S14 | Partly. While the dongle was in, the S16's keys made the LEDs and the screen react at once. The USB output was not checked: no PC driver for XInput++ on Linux without `xpad`. |
| S15 | Pass. The default UF2 is back; `padctl host` says that there is no host port; the settings are the same; no crash record. |

Findings:

1. **OUT packets longer than about 8 bytes do not reach the device.**
   Most likely the pad garbles them; the length pattern does not fit a
   device that refuses. A probable cause, not checked: the frame
   clock interrupt (P0, core 1) runs while thread mode feeds the PIO,
   and the transmit underruns. It blocks the 64-byte Switch session
   and every relay that sends reports (the DS4's output report is 32
   bytes).
2. **No reset with sends and polls** (the step 2b fix holds): 12
   minutes with the dongle and the Sofle, no crash record.
3. **The dongle's mode change** takes about 3 s with its controller
   paired and about 17 s with no controller. On the quiet host it
   holds Switch mode for minutes, with the 2-byte `80 xx` messages.
4. **The dongle sends no `81 xx` reply to 2-byte `80 xx` messages.**
   A real host pads them to 64 bytes; that test needs finding 1 fixed.
5. **padctl picks the first pad by VID:PID.** With a vpad on
   dummy_hcd, it reads the vpad, not the S16. A way to choose the pad
   (or a refusal when two pads are on the bus) would stop this.

## The host port long-packet round (done: the serial read is the gate)

Build: the commits of the long-packet fix and the control transfer
(2026-11-07; [§10.3.1](design/rust-stack.md#1031-the-choice-m6-2026-11-06),
"The long OUT packets" and "The control transfer"). The UF2 is
`pad-rp-rp2040-m1-host-port.uf2` (`mise run uf2:host-port`). The goal:
OUT packets up to 64 bytes reach the device, then the 64-byte Switch
session that the added controller needs (M6 part 3, next after the host
port). The control transfer steps look for the dongle's drop that Linux
sees about 2.8 s after its string reads.

What is new since the send round:

- **One stream for a token and its DATA packet,** with 3 bit times
  between them for each length, and each transaction masked on core 1.
  Expected: each length from 0 to 64 bytes goes out.
- **The send's answers apart:** the reply line counts NAKs, no answers
  and bad handshakes, and gives the PID byte of the last bad handshake.
  New results: `no-answer`, `bad-handshake`.
- **`IN dropped`** in `padctl host` and in the watch: the IN packets
  with a bad CRC, and those of the wrong data toggle, since the boot.
- **The rate:** a report line of the watch has the reports per second
  after `+N`.
- **`padctl host control TYPE REQUEST VALUE INDEX LENGTH [DATA]`**
  (`mise run pad:host-control …`): one control transfer on the device's
  EP0. TYPE, REQUEST, VALUE, INDEX in hex; LENGTH in decimal. It prints
  the result, the pad's time and the IN data. The log has each transfer
  with its time, its result and its `wValue` (`control: done, wValue
  0301`).
- **`tools/host-switch.sh`:** `send BYTES` pads the bytes with zeros to
  64 and sends them; `wait81` waits for the `81 01` report in the
  record; `burst` waits for it and sends the hid_nintendo order.
- **The host task's place marker** has a new part: `0A` a control
  transfer.

**The Switch messages.** `RUMBLE` is the neutral rumble, `00 01 40 40
00 01 40 40`. Each Switch message goes out padded to 64 bytes on OUT
0x02 (`tools/host-switch.sh send …`). A Switch Pro answers `80 xx` with
`81 xx …`, a subcommand with a `21` report (its ack at bytes 13 and 14,
`80 xx` or `82 xx`). A `30` report has the IMU block at bytes 13 to 48.

**The parked dongle.** After a few failed Switch attempts, the dongle
stays in `2dc8:3106` until its controller is turned off and on again.
If a fresh plug-in does not change to `057e:2009` in about 20 s, turn
the controller off and on.

**The owner's OK** covers the flashes of L1, L13 (optional) and L14.
No step writes the pad's settings. A send or a control transfer writes
to the device on the host port only. Before L1, make sure that the
gamepadii session is not in a live test on the pad. If the S16 is in
gamepadii's Windows VM, take it out first (gamepadii's `win:usb-off`).

### Before the round (host)

- `mise run check:changed`, `mise run firmware`, `mise run uf2:host-port`.
- For the optional L13: the host-port UF2 of `main` before the fix
  (`4129958`). In a separate worktree: `git worktree add /tmp/old
  4129958`, then `mise run uf2:host-port` there. Keep
  `pad-rp/target/uf2/pad-rp-rp2040-m1-host-port.uf2` of that worktree
  as `old-host-port.uf2`.
- Have the 8BitDo Ultimate 2.4G dongle with its controller, and the
  Sofle keyboard (ZMK `1d50:615e`, its output on USB).
- `mise run pad:crash` before L1.
- Two terminals: one runs `mise run pad:host-watch` for the whole
  round, the other sends.

**A fresh plug-in:** unplug the dongle. Plug it in. Wait for the watch
to show `enumerated 057e:2009`. Write down the pad's time of that line:
the times below are from it.

**For each Switch step, write down:**

- the time since `enumerated 057e:2009`;
- the reply line of the send (`sent`, the NAKs, the no answers);
- the first 16 bytes of the reply report;
- the report rate (the `/s` in the watch);
- for a `30` report: the IMU block (bytes 13 to 48) is not all zeros,
  and it changes when the controller moves;
- a drop (`detach`, then `attach`), with its time.

### Steps

| Step | What to do | What to expect |
|---|---|---|
| L1 | `mise run pad:get` (keep the output). Flash `pad-rp-rp2040-m1-host-port.uf2` (`mise run pad:flash pad-rp/target/uf2/pad-rp-rp2040-m1-host-port.uf2`). `mise run pad:hello`, then `mise run pad:get`. | The pad answers; the settings are the same as before the flash. |
| L2 | **The unprompted `81 01`.** Start the watch. Plug the dongle in, its controller on. Send nothing. | `enumerated 057e:2009`. Then, about 3 s after the attach of that ID, a `first-report` and a report `81 01 00 03 …` (Linux sees it 2.75 s after the attach). Write down its time and its bytes. No report: write down `IN dropped`. |
| L3 | **The lengths.** The same plug-in. `mise run pad:host-send` with `80 02` padded with zeros to 3, 8, 9, 10, 16 and 32 bytes (`80 02 00`, `80 02 00 00 00 00 00 00`, …). Then `tools/host-switch.sh send 80 02` (64 bytes). | Each one `sent`, with no no-answers. A reply `81 02` to the padded ones is possible. A length that fails: write down its counts and the last bad PID. |
| L4 | **The Switch session, part 1.** A fresh plug-in. `tools/host-switch.sh send 80 01`. | A report `81 01 00 03` and the MAC in reverse order. |
| L5 | `tools/host-switch.sh send 80 02`. Wait for `81 02` (5 s at most). Then `send 80 04`. | `81 02`. After `80 04`, no `81` reply. |
| L6 | `tools/host-switch.sh send 01 00 00 01 40 40 00 01 40 40 03 30` (set the report mode 0x30). Then `send 01 01 00 01 40 40 00 01 40 40 40 01` (enable the IMU). Move the controller. | A `21` report for each (ack `80 03`, `80 40`), then `30` reports at about 60 to 125 per second. The IMU block is not zero and changes with a move. Copy one report line at rest and one in motion. |
| L7 | While the `30` reports come: `tools/host-switch.sh send 01 02 00 01 40 40 00 01 40 40 02` (device info). | A `21` report with the ack `82 02`. Copy its first 16 bytes. |
| L8 | Let the `30` reports run for 2 minutes. Then `mise run pad:host`. | No drop. The rate stays the same. Write down the rate and `IN dropped`. |
| L9 | After about 30 s more of `30` reports: `tools/host-switch.sh send 80 03` (3 Mbit baud). Keep the watch for 60 s. | Unknown. Write down a `81 03` reply, a drop and its time after the `80 03`, and whether the `30` reports go on. |
| L10 | **The hid_nintendo order.** A fresh plug-in. `tools/host-switch.sh burst`: it waits for the `81 01` report, then sends `80 01`, `80 02`, `80 03`, `80 02`, `80 04`, `01 00 RUMBLE 03 30`, `01 01 RUMBLE 40 01`, each as soon as the one before ends. Watch for 60 s. | Unknown. Write down each reply, the first `30` report and its time, the IMU block, and a drop with its time. If no `81 01` comes in 10 s, the script stops: write that down. |
| L11 | **The control plug-in.** A fresh plug-in. Send nothing, no control transfer: polls only, for 5 minutes. | No drop for 5 minutes. A drop: write down its time from `enumerated`. |
| L12a | **The string reads,** in the same sitting as L11. A fresh plug-in; no send. At once, one after the other: `mise run pad:host-control 80 06 0300 0000 255` (string 0), then `80 06 0301 0409 255`, `80 06 0302 0409 255`, `80 06 0303 0409 255`. Then poll only for 2 minutes. | Each `done`, with the string's bytes in hex. Write down each pad time (the reply line and the `control` lines of the watch). A drop: its time after the last string read (Linux: about 2.80 s). |
| L12b | **The HID requests.** A fresh plug-in; no send. `mise run pad:host-control 21 0A 0000 0000 0` (SET_IDLE), then `81 06 2200 0000 203` (the report descriptor). Then poll only for 2 minutes. | `done` for each (a `stall` for SET_IDLE is possible). The report descriptor's bytes in hex: keep them. A drop: its time after the last transfer. |
| L13 | **Optional, before and after.** Flash `old-host-port.uf2`. A fresh plug-in; polls only, for 5 minutes, as L11. Then L3's lengths. Then flash the new UF2 again. | The old build: the dongle holds as in the send round; 9 bytes and more fail. A difference in the hold between L11 and L13 comes from the masked transactions. |
| L14 | **The keyboard.** The Sofle in for 1 minute; press a key now and then. `mise run pad:host-control 80 06 0100 0000 18` (its device descriptor). Then `mise run pad:host` and `mise run pad:crash`. | No reset, no crash record. The descriptor starts `12 01`; bytes 8 to 11 are `50 1d 5e 61` (`1d50:615e`, low byte first). |
| L15 | Stop the watch. Flash the default UF2 (`mise run pad:flash`). `mise run pad:hello`, `mise run pad:get`. | `padctl host` says "no host port"; the settings are the same as at L1. |

### When it fails: what to read

- **A length still fails (L3).** The counts tell why: `no answers` means
  the device saw no good packet; `bad handshakes` with a PID means the
  pad saw a broken answer; `NAKs` means the device took the packet and
  was busy. Keep the reply lines of each length.
- **No `81 01` report (L2).** `IN dropped` in `padctl host`: a bad CRC
  count means the pad lost the packet on the wire; a toggle count means
  it took the packet as a repeat. Both 0: the dongle sent nothing to
  this host.
- **`timeout` for a control transfer.** The dongle did not end a stage
  in 500 ms. Send it once more; then write down the step.
- **The pad resets.** `mise run pad:crash` and keep the record. In
  `c1 stall …`, `h=0A` is a control transfer, `h=08`/`h=09` a send.

### Results

2026-11-07, build `6de945e74a92`, at the desk, with the 8BitDo dongle
and the Sofle keyboard. The steps changed during the round: the
string reads came early and became the main result, and the variants
of the owner's 8BitDo investigation took the place of L4 to L11. Each
"session" is a fresh plug-in: the dongle in, then its controller on.

| Step | Result |
|---|---|
| L1 | Pass. The settings are the same after the flash. |
| L2 | No unprompted `81 01`, and no drop: 72 s in Switch mode with no report (no string read yet). `in_bad_crc` and `in_toggle_drops` stayed 0. |
| L3 | **Pass: the long packets go out.** `80 02` padded to 3, 8, 9, 10, 16, 32 and 64 bytes: each `sent`. EP0 reads of the device descriptor (18 bytes) and the config descriptor (41 bytes): done. The dongle's endpoints: 81 interrupt IN, 64 bytes, bInterval 8; 02 interrupt OUT, 64 bytes, bInterval 8. |
| L12a | **The main result.** Strings 0 to 3 read at 93.2–93.4 s: "Nintendo.Co.Ltd.", "Pro Controller", "000000000001". 13 ms after the last read, the first reports: the held replies (`81 02`, 64 bytes, whole). A detach 3.11 s after the reads. |
| — | **One string at a time** (one session, about 14 s apart): string 0, then 2, then 1: nothing. String 3 (the serial): `81 01 00 03 e4 17 d8 80 3d fb` 13 ms later, a detach 3.11 s later. |
| — | The serial with `wLength` 2 (the header only): a detach 3.09 s later. The serial with `wIndex` 0000: `81 01` 14 ms later, a detach 3.11 s later. |
| L12b | SET_IDLE: done. The report descriptor: done, 203 bytes. No report released, no detach in 18 s. |
| L10 (changed) | The same session as L12b, then the serial read, then at once (120 ms apart, 64 bytes each) `80 01`, `80 02`, `80 03`, `80 02`, `80 04`, device info `02`, an SPI read (0x6020), `03 30`, `48 01`, `40 01`, `30 01`, `38 01`. Each answered (`81 02`; `21` with `82 02`, `80 03`, `80 40`, `80 38`; the last `21` has byte 2 `71`). **No `0x30` report.** A detach 3.11 s after the serial read. The same as on Linux. |
| — | `80 02` as a HID SET_REPORT on EP0 (`21 09 0280 0000`, 64 bytes): `stall`. |
| L4–L9, L11, L13 | Not run as written. L11's hold is shown by L2 (72 s) and the other sessions before their serial read. |
| L14 | Pass. The Sofle: 72 reports; its device descriptor read on EP0 (`12 01 … 50 1d 5e 61`); no crash record. |
| L15 | Pass. The default UF2 is back; no host port; the settings are the same. |

Findings:

1. **The long-packet fix works** for OUT, IN and EP0: 64-byte packets
   go out and come in whole.
2. **The dongle's gate is the serial string read.** It holds its
   replies until the host reads string 3 (any `wLength`, any `wIndex`).
   The read releases them and starts a timer: the dongle detaches
   3.1 s later, whatever the host sends. With no serial read it stays
   in Switch mode for minutes, silent. Strings 0, 1, 2, SET_IDLE and
   the report descriptor do nothing.
3. **The dongle never streams `0x30` to the S16**, the same as on
   Linux, although it answers the whole Switch Pro init. So a real
   Switch does something that neither host does. The capture proxy
   ([decisions](decisions.md), 2026-11-07) shows it.
4. The dongle refuses output on EP0 (SET_REPORT stalls).
5. After a failed Switch session the dongle stays in `2dc8:3106`
   until the controller is turned off and on, or the dongle is
   replugged.


## The new 8BitDo dongles at the desk (2026-11-07)

Build `6de945e74a92` (host-port), at the desk, after the long-packet
round. The owner's 8BitDo Pro 3 receiver and the USB Adapter 2. The
same init as the long-packet round's L10. The settings are the same
before and after; the default UF2 is back; no crash record.

| Device | Result |
|---|---|
| **Pro 3 receiver** (with the Pro 3) | `2dc8:310b`, then `057e:2009` after 3.5 s. The device descriptor and strings 1 to 3 are the same as the Ultimate dongle's. Strings 1 and 2 released nothing. The serial read released `81 01` (MAC `e4:17:d8:a5:95:d3`) in 13 ms. `80 03` is answered (`81 03`). **`0x30` reports from 0.1 s after `03 30`**, about 83 per second, with a live IMU block and a counting timer byte. **Rumble works:** `10 <n> 28 88 60 61 28 88 60 61` made the controller buzz. **No detach** in 2 min 45 s (13,513 reports). |
| **USB Adapter 2** (with a genuine Switch Pro Controller) | `2dc8:3106` with interfaces `ff/5d/01` and `03/01/01`; strings "8BitDo", "8BitDo Receiver". With no host answer it cycles its identity each 2–4 s: `2dc8:3106`, `057e:2009`, `045e:028e`. A script sent the serial read and the init while it was `2dc8:3106` (a manager's error). After that it does not enumerate on the S16: its LED lights for less than 1 s, and it detaches 30–80 ms after the attach, before the first `GET_DESCRIPTOR`. A replug, a time on the PC (it works there) and a power cycle of the S16 did not help. The Sofle and the Ultimate dongle enumerate on the same port. No Switch-mode result. |

Findings:

1. **The Pro 3 receiver works with the S16 as a Switch host:** live
   `0x30` with the IMU, rumble, and no detach. So M6 part 3 (the added
   controller) can start with it. The Ultimate dongle's firmware is
   the one with the 3 s gate.
2. **The Adapter 2 fails to enumerate on the S16** after its identity
   cycle. Cause not known: the owner suspects an enumeration detail
   (Linux reads 64 bytes of the device descriptor first; the S16 reads
   8), or power at its start. Next: a usbmon capture of its enumeration
   on the PC, to compare.

## The Switch host round (done: the Pro 3 streams; the Adapter 2 enumerates)

What it tests: M6 part 3 step 1
([§10.3.2](design/rust-stack.md#1032-the-switch-host-m6-part-3-step-1-2026-11-07)).
The S16 runs the Switch Pro handshake by itself on its host port and
decodes the controller's input. It also tests the root port's new
timing ([§10.3.1](design/rust-stack.md#1031-the-choice-m6-2026-11-06),
"The root port's timing") with the USB Adapter 2.

### Before the round (host)

- `mise run check:changed`, `mise run firmware`, `mise run uf2:host-port`.
- Have the 8BitDo Pro 3 receiver with the Pro 3, the Ultimate 2.4G
  dongle with its controller, the USB Adapter 2 with the genuine Switch
  Pro Controller, and the Sofle keyboard (ZMK `1d50:615e`, its output
  on USB).
- `mise run pad:crash` before W1.
- Two terminals: one runs `mise run pad:host-watch` for the whole
  round, the other runs the commands.

### Steps

| Step | What to do | What to expect |
|---|---|---|
| W1 | `mise run pad:get` (keep the output). Flash `pad-rp-rp2040-m1-host-port.uf2` (`mise run pad:flash pad-rp/target/uf2/pad-rp-rp2040-m1-host-port.uf2`). `mise run pad:hello`, then `mise run pad:get`. | The pad answers; the settings are the same as before the flash. |
| W2 | **The handshake by itself.** Plug the Pro 3 receiver in, the Pro 3 on. Send nothing. | The watch shows `enumerated 057e:2009` (after `2dc8:310b`), then `switch: strings`, and the next states to `switch: streaming` in about 1 s, with one attempt. Write down the time from the enumeration to `streaming`. |
| W3 | `mise run pad:host`. | `handshake: streaming (automatic on)`, `MAC: e4:17:d8:a5:95:d3`, the product string, `firmware` with `type 3`, `reports` at about 83/s with 0 gaps, and the stick calibration (the controller's or the default). Copy the `switch host:` part. |
| W4 | **The input.** Move each stick to its four ends and back. Press each button once. Turn the controller. | The watch prints a `switch` line for each change. The buttons' bits change. The sticks go near ±32767 at the ends and near 0 at rest. The gyro moves when the controller turns and stays near 0 at rest. Write down a stick's value at each end. |
| W5 | **The rumble.** `mise run pad:host-rumble 50 50`. After 2 s: `mise run pad:host-rumble off`. Then `mise run pad:host-rumble raw 28 88 60 61 28 88 60 61`, then `off`. | The controller buzzes from the first command and stops at `off`, each time. `padctl host` counts the reports 10. |
| W6 | **5 minutes stable.** Leave the Pro 3 for 5 minutes; move it now and then. Then `mise run pad:host`, then `mise run pad:crash`. | `streaming`, the same rate, `gaps` 0 or a few, no reset, no crash record. |
| W7 | **Replug 3 times.** Unplug the receiver, wait 5 s, plug it in again. Do this 3 times. | Each time: `streaming` again with one attempt, the same MAC. No reset. |
| W8 | **The Ultimate dongle.** Plug it in, its controller on. Watch for 30 s. Then `mise run pad:host` and `mise run pad:crash`. | The handshake runs to the wait for the stream. Then `switch: stopped: no-stream, at the wait for the first full report`, and a detach about 3 s after the serial read. A new attach can follow (the dongle's cycle). At most 3 attempts for each enumeration. No reset, no crash record. |
| W9 | **The Adapter 2.** Plug it in, the Switch Pro Controller on. Watch for 30 s. | It enumerates again (this failed in [the round of the new dongles](#the-new-8bitdo-dongles-at-the-desk-2026-11-07)). Write down each ID that it shows. If it shows `057e:2009`: the handshake's result. If it does not enumerate: the attach and detach times. |
| W10 | **The Sofle.** Plug it in. Press keys for 30 s. `mise run pad:host`. | `1d50:615e`, reports; `handshake: idle` (no handshake). |
| W11 | **The S16's keys while the controller streams.** The Pro 3 receiver in and `streaming`. Press the S16's keys in a gamepad test on the PC (for example `jstest`). | The S16's keys work as before. The controller's input does not go to the PC (step 1 records it only). |
| W12 | Stop the watch. Flash the default UF2 (`mise run pad:flash`). `mise run pad:hello`, `mise run pad:get`. | `padctl host` says "no host port"; the settings are the same as at W1. |

### When it fails: what to read

- `mise run pad:host` after the step: the `switch host:` part has the
  state, the stop reason, the step and the attempts.
- `stopped: no-reply` at a step: that step had no reply in 3 tries.
  Write down the step.
- A reset: `mise run pad:crash`. The host task's place marker `0B` is
  a Switch host step.

### Results

2026-11-07, build `1d65a79a3ac5`, at the desk. The settings are the
same before and after; the default UF2 is back; no crash record.

| Step | Result |
|---|---|
| W1 | Pass. |
| W2 | Pass. The Pro 3 receiver: the handshake ran by itself, 1 attempt, no resends, state `streaming`. |
| W3 | Pass. MAC `e4:17:d8:a5:95:d3`, firmware 03.48, type 3; 83 full reports per second, no gaps. |
| W4 | Pass. Both sticks reached about full travel (up to ±32767), several button sets decoded, the gyro and accel follow the moves. |
| W5 | Pass. `padctl host rumble 100 100` buzzed for 2 s (42 reports `28 c8 60 72 …`); `off` stopped it. A step above 100 is refused. |
| W6 | Pass. 5 min 12 s streaming: 25,682 reports, 83/s, no gap, no detach. |
| W7 | Pass. 3 replugs: each time the handshake ran again (1 attempt) and streamed about 0.2 s after `057e:2009`. |
| W8 | Pass. The Ultimate: the whole handshake in about 0.2 s, every ack, no `0x30`; a second attempt after 1 s; a detach 3.2 s after the first serial read; then it parked in `2dc8:3106`. No crash. |
| W9 | Partly. **The Adapter 2 enumerates again** with the root-port timing (`2dc8:3107`, then `057e:2009` after − + L). The handshake stopped `no-reply` at `80 02` (3 attempts). A restart (`host handshake off`, `on`) gave control timeouts on the string reads and OUT reports not taken. |
| W10 | Pass. The Sofle: plain HID reports; the handshake stayed idle. |
| W11 | Pass. The S16's keys made the LEDs and the screen react. |
| W12 | Pass. |

Findings:

1. **The Switch host works with the Pro 3 receiver**: automatic
   handshake, decoded sticks, buttons and IMU, rumble, 5 minutes
   stable, replugs. Step 2 (merge and relay) can build on it.
2. **The root-port timing fixes the Adapter 2's enumeration.**
3. **The Adapter 2's handshake fails** in forced Switch mode. The
   8BitDo session reports a placeholder `057e:2009` phase before the
   controller links (its `81 01` carries the adapter's own MAC), in
   which an early `80 02` fails. The handshake must wait for the
   controller's link (a second `81 01`, or a MAC change) before
   `80 02`. After the failed attempts the adapter stopped answering
   control requests until a replug.
4. **The stop record keeps the last handshake step** ("at the wait for
   the first full report") although the session streamed. Small.
5. **The first watch line of a new stream** shows the sticks at full
   travel and the IMU at zero before the first report. Small.
6. **The channel's HostPort reads timed out for a short time** (5 in a
   row) while the stuck Adapter 2 held the host task. They recovered.

## The relay round (done, 2026-11-09)

What it tests: M6 part 3 step 2a
([§10.3.3](design/rust-stack.md#1033-the-relay-m6-part-3-step-2a-2026-11-08)).
The S16 carries the Pro 3 to the PC as a Switch Pro: an exact copy of
each full report, with the gyro and the rumble. It also tests the
placeholder rule with the USB Adapter 2, and the new clock (132 MHz).
Since 2026-11-09 it first checks the fix of the relay boot's EP0 hang
(R1a; [§10.3.3](design/rust-stack.md#1033-the-relay-m6-part-3-step-2a-2026-11-08)).

### Before the round (host)

- `mise run check:changed`, `mise run firmware`, `mise run uf2:host-port`.
- `mise run pad:crash` before R1.
- The 8BitDo Pro 3 receiver with the Pro 3, the USB Adapter 2 with the
  Switch Pro Controller.
- `evtest` and `fftest` on the PC (Linux, `hid-nintendo`).
- The steps R1a, R3 and R10 change `added` in RAM only (`--no-save`): no
  flash write. A save of `added` needs the owner's OK, as each
  `pad:set`.
- Two terminals: one runs `mise run pad:host-watch`, the other runs the
  commands.

### Steps

| Step | What to do | What to expect |
|---|---|---|
| R1 | `mise run pad:get` (keep the output). Flash `pad-rp-rp2040-m1-host-port.uf2` (`mise run pad:flash pad-rp/target/uf2/pad-rp-rp2040-m1-host-port.uf2`). `mise run pad:hello`, then `mise run pad:get`. | The pad boots at 132 MHz and answers. The settings are the same as before the flash, with `added: off`. The LEDs and the OLED work. |
| R1a | **The relay boot with no controller** (2026-11-09: the EP0 hang of build `bad6ba74665a`). Nothing on the host port. Start `sudo dmesg -w` in a third terminal. `mise run pad:set --no-save added=relay`. Wait 5 s. `mise run pad:hello`. Then `mise run pad:set --no-save added=off`. | The `set` ends with no error and says that the pad restarts. About 0.3 s later the S16 restarts. `dmesg`: `057e:2009` "Pro Controller", then usbhid and hid-nintendo bind (an input device "Nintendo Switch Pro Controller", no `-110`, no "can't add hid device"). `pad:hello` answers in the Switch Pro mode. After `added=off`: a restart in the boot mode of R1. If usbhid fails or `pad:hello` times out, stop the round and write down the `dmesg` lines. |
| R2 | **The Pro 3 streams.** Plug the Pro 3 receiver in, the Pro 3 on. `mise run pad:host`. | `switch: listen` for 1 s, then the handshake, then `streaming`. The `relay:` line says `off` and `not active`. |
| R3 | **Relay on.** `mise run pad:set --no-save added=relay`. | The command ends with no error, then the S16 restarts: the PC sees a replug as a Pro Controller (`057e:2009`, `dmesg`). The OLED shows the Switch Pro mode. `mise run pad:host`: `relay: relay, active, fresh`, the copies go up at the controller's rate. |
| R4 | **The input on the PC.** `evtest` on the S16's Pro Controller. Move each stick to its ends, press each button. | Each stick and button of the Pro 3 shows, with the right names. The S16's own keys do nothing in the report. |
| R5 | **The IMU.** `evtest` on the S16's IMU device (`Nintendo Switch Pro Controller IMU`). Turn the Pro 3, then put it down. | The gyro and the accel axes move when it turns and stay near 0 (gyro) at rest. Write down whether the axes and the signs look right. |
| R6 | **The rumble.** `fftest` on the S16's Pro Controller; play the effects 0 and 1. | The Pro 3 buzzes. `mise run pad:host`: the rumble changes count up. |
| R7 | **Unplug and replug.** Unplug the receiver; watch `evtest` for 2 s. Plug it in again. | At the unplug the report goes neutral in about 100 ms (no button held, sticks at the centre). After the replug and the handshake, the input comes again. The S16 does not restart. |
| R8 | **The Fn menu.** Hold Fn 3 s; move in the menu; close it. | The menu works. While it is open, the PC gets neutral reports. After it closes, the Pro 3's input comes again. |
| R9 | **Latency** (if the tools are there). Press a Pro 3 button and watch both `evtest` streams (the receiver on the PC directly, then through the S16). | Write down the extra delay. Else note "for the gate". |
| R10 | **Relay off.** `mise run pad:set --no-save added=off`. | The S16 restarts in the mode before the relay (the boot mode of R1). `mise run pad:get`: `added: off`. |
| R11 | **The Adapter 2's placeholder.** Plug the Adapter 2 in, its controller off, then on. Watch for 60 s. | With the controller off: `switch: listen`, then `placeholder`, nothing sent, a detach after about 0.6 s, and new cycles. With the controller linked: the handshake from `80 02` (no `80 01`) and `streaming`, or write down where it stops. |
| R12 | **Plug-in with relay saved** (only with the owner's OK for a save). `mise run pad:set added=relay`; unplug the S16, plug it in. Then `mise run pad:set added=off`. | At plug-in the S16 is a Pro Controller with the relay on. After `off`, the boot mode again. |
| R13 | Stop the watch. `mise run pad:crash`. Flash the default UF2 (`mise run pad:flash`). `mise run pad:hello`, `mise run pad:get`. | No crash record. `padctl host` says "no host port"; the settings are the same as at R1. |

### When it fails: what to read

- `mise run pad:host`: the `relay:` line has the setting, active,
  fresh, the age of the last report, the copies, the neutral reports
  and the rumble.
- No restart at R3: the reply of `set global`, and `mise run pad:get`
  (`added`). The restart comes about 0.3 s after the last request of the
  command (at most 2 s after the change).
- EP0 times out in the relay boot (R1a, R3): the `dmesg` lines from the
  enumeration to the first `-110`. Write down whether the keys, the
  LEDs and the Fn menu still work (core 0's input task).
- The PC sees the Pro Controller but no input: `fresh` and the copies.
  `neutral` that grows means that no fresh report comes.
- A boot that does not come up after R1: the 132 MHz flash risk
  (§10.3.1). Hold S1 + S2 for BOOTSEL and flash the default UF2.
- A reset: `mise run pad:crash`.

### Results (first try, 2026-11-09)

Build `bad6ba74665a` (host-port), RP2040 at 132 MHz. Stopped at R3.

| Step | Result |
|---|---|
| R1 | Pass. The pad boots at 132 MHz and answers; the settings are the same, `added: off`. |
| R2 | Pass. The Pro 3: `streaming`, 80/s. |
| R3 | **Fail.** `pad:set --no-save added=relay`: the pad restarted and enumerated as `057e:2009` "Pro Controller", serial `PADP`, bcdDevice 2.10. Then every EP0 request timed out: usbhid's probe failed with `-110` about 36 s after the enumeration, and padctl's channel requests timed out. Core 0 was alive (the OLED showed Switch Pro, the keys lit the LEDs, the Fn menu opened). The same with nothing on the host port. padctl's `set` also reported an error (os error 108): the restart came before the end of its write, although the change applied. |
| R4–R12 | Not run. |
| R13 | A replug (the RAM setting went back to off), then the default UF2 (`7ef1060d0c15`). The settings are the same; no crash record. |

Finding: **the relay boot's EP0 hangs** (blocks the round). A builder
works on it (2026-11-09).

### Results (second try, 2026-11-09)

Build `00d88650efa3` (host-port, with the pace fix), RP2040 at 132 MHz.
The Pro 3 receiver. Recorded with `evtest` on the PC.

| Step | Result |
|---|---|
| R1 | Pass. The settings are the same as before the flash. |
| R1a | Pass. With no controller, `added=relay` (RAM): the pad restarts as `057e:2009`; usbhid and hid-nintendo bind at once (the Pro Controller and its IMU device, the factory calibration read); `padctl hello` answers. `set` ends with no error. Then `added=off`. |
| R2 | Pass. `streaming`, 84/s. |
| R3 | Pass with a finding. The pad restarts as a Pro Controller and sends neutral reports. The receiver, plugged in through the restart, fails its first enumerations (4 timeouts in 8 s), then enumerates as `2dc8:310b` and stays there: no Switch mode, no relay. A replug of the receiver gives `057e:2009`, the handshake, and the relay (68/s, fresh). See finding 1. |
| R4 | Pass. A, B, X, Y, L, R, ZL, ZR, −, +, Home, L3, R3 and the D-pad show with the right names; both sticks reach both ends. The S16's keys do not show. Capture does not show: the receiver sent no button bit for it (all button bytes 0 while it was held). Later the same day the cause was found: the owner had remapped Capture in the 8BitDo software. With the remap undone, the receiver sends Capture (byte 4 bit 5, buttons `002000`). |
| R5 | Pass. The three gyro axes move when the Pro 3 turns and stay near 0 at rest; the accel reads about 1 G on the axis that points up. |
| R6 | Pass. `fftest` effects 0, 4 and 5: the owner felt 3 buzzes; 4 rumble changes forwarded. Effect 1 (constant) is not supported by hid-nintendo. |
| R7 | Pass. A held stick goes to the centre at the unplug. After the replug, Switch mode and the relay again in about 1 s, with no failed enumeration. The S16 does not restart. |
| R8 | Pass. A reaches the PC before and after the menu, nothing while it is open. **The OLED shows garbage characters, mostly on the title** (finding 2). |
| R9 | Not run (for the default-build latency gate). |
| R10 | Pass. `added=off` (RAM): the pad restarts in XInput++. The receiver fails the same way as at R3. |
| R11 | Not run: the Adapter 2 is not at the desk. |
| R12 | Pass. `added=relay` saved; at a real power-up the pad is a Pro Controller with the relay on, the receiver enumerates at once, the OLED shows "Controller" until the Pro 3 links, then the relay screen. Then `added=off` saved. |
| R13 | Pass. No crash record. The default UF2 (`00d88650efa3`): "no host port"; the settings are the same as at R1. |

Findings:

1. **The receiver fails after a software restart, not at a power-up.**
   At R3 and R10 the receiver stayed plugged in while the pad
   restarted. Its enumeration timed out for 8 s, then it stayed at
   `2dc8:310b`. At a power-up (R12) and at a replug (R7) it enumerated
   at once. A likely cause: the host port's power stays on through the
   restart, so the receiver does not reset. To fix before the relay is
   usable.
2. **Garbage characters on the OLED, mostly on the title**, in the
   relay boot with the menu (owner, R8). Likely in the step 2b code.
3. **The owner's view of the relay screen** (2026-11-09): leave out the
   S16 key map. Use the main area for the relayed pad, with some status
   on the right.
4. Capture was missing because of the owner's remap in the 8BitDo software, not the receiver or the relay. With the remap undone, the bit comes.

## The Controller screen round (to do)

What it tests: M6 part 3 step 2b
([§6.8.9](design/screen.md#689-the-added-controller-built-2026-11-08-not-tested-on-the-s16)).
The user sees the added controller: the host mark, the banners, the
relay screen and the menu's Controller entry.

**Writes need the owner's OK.** C5 and C9 change `added` from the
menu (a global edit in RAM, and the relay's restart); C10 changes the
theme in RAM. Each one needs the owner's OK in the round. No step saves; C11 puts the settings of C1
back. Before C1, make sure that the gamepadii session is not in a live
test on the pad.

### Before the round (host)

- `mise run check:changed`, `mise run firmware`, `mise run uf2:host-port`.
- `mise run pad:crash` before C1.
- The 8BitDo Pro 3 receiver with the Pro 3, and the Sofle keyboard.
- `evtest` on the PC (Linux, `hid-nintendo`).
- The images of §6.8.9, to compare with the OLED.

### Steps

| Step | What to do | What to expect |
|---|---|---|
| C1 | `mise run pad:get` (keep the output). Flash `pad-rp-rp2040-m1-host-port.uf2` (`mise run pad:flash pad-rp/target/uf2/pad-rp-rp2040-m1-host-port.uf2`). `mise run pad:hello`, then `mise run pad:get`. | The pad answers; the settings are the same, with `added: off`. The sidebar's last row shows the LED value: no device, no mark. |
| C2 | **Not a controller.** Plug the Sofle into the host port. Unplug it. | The mark `USB` in the last row. After the unplug, the LED value again. No banner. |
| C3 | **The link.** Plug the Pro 3 receiver in, the Pro 3 on. | During the handshake the mark `Pad` blinks (about twice a second). Then the banner "Pro Controller linked" (or the product, cut) for about 1.5 s, and the mark `Pad` with the battery (text sidebar). |
| C4 | **The menu.** Hold Fn 3 s. Go to Controller (after Rumble). Open it; open Device; Back; open Test. Move the sticks, press buttons, turn the Pro 3. Press A. Wait 10 s with no key. | The entry shows the gamepad icon and `Off`. Device: the product, `Linked`, the battery word, the firmware, the rate (about 60/s to 120/s). Test: the dots follow the sticks, the button marks grow when pressed, the gyro bar moves. A: the Pro 3 buzzes for about 0.3 s. The page stays open with no key. |
| C5 | **Mode Relay** (owner's OK). Back to the submenu; Mode; Down to Relay; Start. | The unsaved mark shows. The pad restarts as a Pro Controller (`dmesg`: `057e:2009`). After the boot: the banner "Relay on", then the relay screen (2026-11-09): `RELAY`, the live view and the product, and the status column (`Live`, the battery, the rate). No key map. |
| C6 | **The live view.** Move each stick, press each button, turn the Pro 3. Watch `evtest` too. | The dots, the button marks and the gyro bar follow the controller. `evtest` shows the same input. Write down any button mark that does not light. |
| C7 | **The menu during the relay.** Hold Fn 3 s; Controller; Test; press A. Then Back to Mode: it shows Relay checked. Close the menu. | The Test page and the buzz work during the relay. The PC gets neutral reports while the menu is open. After it closes, the relay screen again. |
| C8 | **The loss.** Turn the Pro 3 off (or unplug the receiver), then on again. | The banner "Controller lost", the mark blinks while it links again, then "... linked". The relay screen shows the live view again. |
| C9 | **Mode Off** (owner's OK). Menu, Controller, Mode, Off, Start. | The pad restarts in the mode of C1. No "Relay off" banner after the restart. The mark `Pad` and the battery; the main screen. |
| C10 | **Every theme** (owner's OK). Menu, Theme; pick a theme, Start keep, close the menu and look at the mark. Do it for each theme, then with the icon sidebar. At the end, pick the theme and the sidebar of C1 again. | The mark and the battery fit in each theme; in the narrow icon sidebars the word shows without the battery. No row goes off the screen. |
| C11 | Unplug the receiver. `mise run pad:crash`. Flash the default UF2 (`mise run pad:flash`). `mise run pad:hello`, `mise run pad:get`. | No crash record. The settings are the same as at C1 (`added: off`). The menu has no Controller entry. |

### When it fails: what to read

- `mise run pad:host`: the state of the host port, the `relay:` line.
- No mark with a controller that streams: `pad:host` says `streaming`?
  If so, the screen's view does not update: note the theme and the
  sidebar style.
- No restart at C5: `mise run pad:get` (`added`), and whether the
  unsaved mark showed.
- A reset: `mise run pad:crash`.

## The relay fixes round (done, 2026-11-09)

What it tests: the three fixes after the relay round (2026-11-09):

1. The receiver after a software restart: the warm attach's resume
   ([§10.3.3](design/rust-stack.md#1033-the-relay-m6-part-3-step-2a-2026-11-08),
   "The receiver after a software restart").
2. The OLED after a cut transfer: the abort and the full resend
   ([§6.8.6](design/screen.md#686-how-the-frame-buffer-is-drawn-2026-11-02),
   "A cut transfer").
3. The new relay screen: no key map, the status column
   ([§6.8.9](design/screen.md#689-the-added-controller-built-2026-11-08-not-tested-on-the-s16)).

**Writes need the owner's OK.** F2, F4, F5 and F7 change `added` in
RAM only (`--no-save`); F6 changes the theme in RAM. No step saves.

### Before the round (host)

- `mise run check:changed`, `mise run firmware`, `mise run uf2:host-port`.
- `mise run pad:crash` before F1.
- The 8BitDo Pro 3 receiver with the Pro 3. `evtest` on the PC.
- Two terminals: one runs `mise run pad:host-watch`, the other runs the
  commands.

### Steps

| Step | What to do | What to expect |
|---|---|---|
| F1 | `mise run pad:get` (keep the output). Flash `pad-rp-rp2040-m1-host-port.uf2`. `mise run pad:hello`, `mise run pad:get`. | The settings are the same, with `added: off`. |
| F2 | **The warm restart into the relay.** The receiver plugged in, the Pro 3 on, `streaming`. `mise run pad:set --no-save added=relay`. Watch for 30 s. Then `mise run pad:host`. | The pad restarts as a Pro Controller. The receiver enumerates at the first try (`failed 0`, `retries 0`), as `057e:2009` or as `2dc8:310b` and then `057e:2009`. The handshake, then `streaming` and the relay (`relay: relay, active, fresh`). Write down the time from the restart to `streaming`. |
| F3 | **The new relay screen.** Move the sticks, press buttons, turn the Pro 3. Turn the Pro 3 off, then on. | No S16 key map. The circles, the button marks and the gyro bar follow the Pro 3. The column shows `Live`, the battery and the rate (about 80/s). With the Pro 3 off: `Wait` and `0/s`; then `Live` again. The product under the live view. |
| F4 | **The warm restart out of the relay.** `mise run pad:set --no-save added=off`. Watch for 30 s. | The pad restarts in the mode of F1. The receiver enumerates at the first try and streams again (`Pad` mark). |
| F5 | **The menu in the relay boot.** `added=relay` again (`--no-save`). Hold Fn 3 s. Move through every entry and page for 1 min: Controller, Mode, Device, Test, and the others. Close the menu. | No garbage on the title or elsewhere, on every page. Write down any page with garbage and the theme. |
| F6 | **Every theme in the relay boot** (owner's OK). Menu, Theme; for each theme and both bars: keep it, open the Controller pages, close the menu, look at the relay screen. Then the theme of F1 again. | Each title and page is clean. The relay screen fits: the column's three rows, the product cut, no part on another. |
| F7 | **Three warm restarts.** `added=off`, `added=relay`, `added=off` (`--no-save`), 20 s apart. | Each time the receiver enumerates at the first try and streams. |
| F8 | Unplug the receiver. `mise run pad:crash`. Flash the default UF2 (`mise run pad:flash`). `mise run pad:hello`, `mise run pad:get`. | No crash record. The settings are the same as at F1. |

### When it fails: what to read

- F2, F4, F7 with failures: `mise run pad:host`: `attaches`, `failed`,
  `retries`, the last error and the attach times. Write down whether
  the receiver ends at `2dc8:310b`. If the resume does not help, the
  next step is a logic analyser on D+ and D- through the restart.
- F5, F6 with garbage: the theme, the page, and whether it goes away
  at the next page change (a resend) or stays. `mise run pad:host`
  while it shows: the state of the host port.
- A reset: `mise run pad:crash`.

### Results (2026-11-09)

Build `061a0c60cb90` (host-port), RP2040 at 132 MHz, the Pro 3 receiver.

| Step | Result |
|---|---|
| F1 | Pass. The settings are the same, `added: off`. |
| F2 | **Part pass.** The pad restarts as a Pro Controller. The receiver still fails its first enumerations (`failed 4, retries 3`), and enumerates as `2dc8:310b` at about 9 s. But now it detaches at about 15 s and comes back as `057e:2009`: the handshake and the relay run at about 16 s. Before the fix it stayed at `310b`. The Pro 3 loses its link at the restart and links again. |
| F3 | Pass. No S16 key map; the live view follows the Pro 3; the column shows `Live`, then `Wait` with the Pro 3 off, then `Live` again. Owner's notes: the gyro bar moves only a little, even at a hard shake; the button marks should follow the pad's real layout (the Pro 3: a Switch Pro shape with the sticks in the middle and the D-pad in the main left place, like a PS3 pad). |
| F4 | Part pass, as F2: back in XInput++, the receiver streams again at about 16 s after 4 failed enumerations. |
| F5 | Pass. No garbage on the relay screen or in any menu page. |
| F6 | Pass. Every theme: the Controller pages (with Test) and the relay screen are clean. The theme of F1 is set again (RAM). |
| F7 | Part pass, as F2: each of three restarts gives 4 failed enumerations, then `057e:2009` and `streaming`. |
| F8 | Pass. No crash record. The default UF2 (`061a0c60cb90`); the settings are the same as at F1; nothing unsaved. |

Findings:

1. **The warm attach is better, not fixed.** The receiver now reaches
   Switch mode after a restart, at about 16 s. Most of the time after
   the enumeration is the Pro 3's: the restart breaks its radio link,
   and the owner turns it off and on again (owner, 2026-11-09); the
   receiver goes to `057e:2009` when the controller links. The part of
   the pad is the first about 8 s: the first enumerations time out.
   Next: see whether the resume runs (the `warm_resumes` count), and
   capture D+/D- through the restart.
2. **The OLED garbage is gone** (F5, F6).
3. **The relay screen, owner's requests:** a gyro bar scale that shows a
   normal movement; button marks in the pad's real layout.
   Done in the next round's build: see "The relay improvements round".

## The relay improvements round (done, 2026-11-09)

What it tests: the changes after the relay fixes round (2026-11-09):

1. The warm attach's resume, which now drives K (it drove SE0), and the
   attach trace that shows each failed try
   ([§10.3.3](design/rust-stack.md#1033-the-relay-m6-part-3-step-2a-2026-11-08),
   "The resume drove SE0, not K").
2. The gyro bar: the rate's size, full at 360 dps, with a peak hold
   ([§6.8.9](design/screen.md#689-the-added-controller-built-2026-11-08-not-tested-on-the-s16),
   "The gyro bar").
3. The live view in the controller's layout: the Pro 3's shape
   ([§6.8.9](design/screen.md#689-the-added-controller-built-2026-11-08-not-tested-on-the-s16),
   "The live view").

**Writes need the owner's OK.** G2 and G5 change `added` in RAM only
(`--no-save`). No step saves.

### Before the round (host)

- `mise run check:changed`, `mise run firmware`, `mise run uf2:host-port`.
- `mise run pad:crash` before G1.
- The 8BitDo Pro 3 receiver with the Pro 3. **Leave the Pro 3 on
  through every restart**: do not turn it off and on.
- Two terminals: one runs `mise run pad:host-watch`, the other runs the
  commands.

### Steps

| Step | What to do | What to expect |
|---|---|---|
| G1 | `mise run pad:get` (keep the output). Flash `pad-rp-rp2040-m1-host-port.uf2`. `mise run pad:hello`, `mise run pad:get`. | The settings are the same, with `added: off`. |
| G2 | **The warm restart, the Pro 3 left on.** The receiver plugged in, the Pro 3 on, `streaming`. `mise run pad:set --no-save added=relay`. Do not touch the Pro 3. Watch for 30 s. Then `mise run pad:host` (keep the whole output). | The pad restarts as a Pro Controller. The trace shows `first sample: full`, `1 resumes` and `attach (warm: a resume first)`. Best: `enumerated` at the first try, under 2 s. Write down each trace line, the time to `streaming`, and whether the Pro 3 linked again by itself. |
| G3 | **The gyro bar.** In the relay, on the relay screen: (a) put the Pro 3 on the table for 5 s; (b) turn it slowly, as to aim (about a quarter turn a second); (c) shake it hard. | (a) The bar is empty, or at most one pixel that flickers. (b) The bar is a quarter to a half full and follows the turn. (c) The bar fills, and falls to empty in about 0.5 s after the shake. |
| G4 | **The layout against the real Pro 3.** Press each button once and hold it for 1 s: the D-pad's four, X, A, B, Y, L, ZL, R, ZR, −, +, Capture, Home, both stick clicks. Move each stick to its four sides. Then the menu's Controller, Test page: the same. | Each mark is where its button is on the Pro 3: the D-pad top left, the face buttons top right (X top, A right, B bottom, Y left), the sticks lower in the middle, ZL over L and R over ZR at the top corners, −/+ and Capture/Home in the middle. A pressed button fills; a stick click thickens its ring. The stick's dot goes the way of the stick. |
| G5 | **The warm restart out of the relay, the Pro 3 left on.** `mise run pad:set --no-save added=off`. Watch for 30 s. `mise run pad:host`. | As G2: the trace with the resume. Write down each trace line. |
| G6 | Unplug the receiver. `mise run pad:crash`. Flash the default UF2 (`mise run pad:flash`). `mise run pad:hello`, `mise run pad:get`. | No crash record. The settings are the same as at G1. |

### When it fails: what to read

- G2, G5 with failed tries: the trace lines of `mise run pad:host`.
  - `0 resumes` or `attach (warm` missing: the boot did not see the
    device on the line (read `first sample`).
  - `first-read …: timeout; … address 0, setup stage, no-answer` and
    `old-address: it answered`: the device kept its address through the
    reset.
    The fix is in the reset, not in the resume.
  - `… nak` at address 0: the device is there and busy; it answers
    later.
  - `no-answer` at address 0 and `old-address: timeout`: the device's
    USB is off. If the resume does not help, the cause is likely the
    receiver's own timer; the next step is a logic analyser on D+ and
    D- through the restart.
  - Write down the time of each failed try and of `enumerated 310b`.
- G3 with a bar that does not move or is always full: the gyro scale.
  Write down the level at each of (a), (b), (c).
- G4: write down each mark in the wrong place.
- A reset: `mise run pad:crash`.

### Results (2026-11-09)

Build `8e39c589b164` (host-port), RP2040 at 132 MHz, the Pro 3 receiver.

| Step | Result |
|---|---|
| G1 | Pass. The settings are the same, `added: off`. The flash was a warm restart with the receiver idle (no controller session): `1 resumes`, `attach (warm: a resume first)` at 0.502 s, `enumerated 310b` at 0.632 s. |
| G2 | Pass with a finding. First try: the pad restarted, but the PC's xHCI failed to give it a slot (`Error while assigning device slot ID: Command Aborted`, then `Command Ring Stopped`), before any packet to the pad. A replug of the S16 worked with the receiver out. The second try was clean on the PC. Trace: `1 resumes`; four first reads, each `timeout; GET_DESCRIPTOR device on address 0, data stage, nak, 1 SETUPs` (about 500 ms each); the receiver detaches by itself at 8.5 s, attaches again (no resume), enumerates as `310b` at 9.4 s, and as `057e:2009` at 15.3 s when the Pro 3 links again by itself. The relay runs. |
| G3 | Pass. The gyro bar: empty at rest, part full in a slow turn, full at a hard shake. |
| G4 | Pass. Every button mark and both sticks in the right place, on the relay screen and on the Test page. |
| G5 | As G2: four data-stage NAKs, the receiver's own detach at 8.2 s, then `310b` at 8.9 s. The PC was clean. |
| G6 | Pass. No crash record; the settings are the same as at G1; nothing unsaved. The host-port build stays on the pad (owner's use of the relay), not the default UF2. |

Findings:

1. **The resume works; the 8 s is the receiver's.** After a restart in
   the middle of a session, the receiver takes each SETUP and NAKs each
   data stage, until it detaches by itself at about 8 s. When it has no
   session (G1), it answers at once. A next step to try: end the
   receiver's session before the restart (for example a USB reset of
   the host port, or the Switch commands that end the session), so it
   is idle at the warm attach as at G1.
2. **The PC's xHCI failed once** (G2, first try), after about 40
   attaches on its port that day. Not seen again. Watch for it.

## The dongles and a wired Pro Controller (2026-11-09, no plan)

Build `8e39c589b164` (host-port). Owner's desk test after the relay
improvements round.

- **The Adapter 2, its controller off.** It attaches every 8 s and
  detaches about 0.4 s later. The trace (a restart with it plugged in):
  the device descriptor and SET_ADDRESS work; then `SET_CONFIGURATION on
  address 1, setup stage, no-answer, 28–34 SETUPs`, and a detach. The
  S16 reads no string and no HID report descriptor before
  SET_CONFIGURATION; a PC and a Switch do. Likely: the adapter decides
  its mode from the host's enumeration, and leaves when it does not
  match.
- **The Adapter 2 after a new sync and − + L.** It enumerates as
  `057e:2009` "Pro Controller"; the strings read. It sends no 81 01, so
  the handshake starts from `80 02` and stops `no-reply` at `80 02`
  (3 attempts, OUT reports not taken 7 after a handshake restart). No
  report comes.
- **The Ultimate.** `057e:2009`; the strings read; an 81 01 comes right
  after the serial read. The placeholder rule takes it as a placeholder
  and sends nothing; about 3 s later the dongle detaches and parks as
  `2dc8:3106`.
- **A genuine Switch Pro Controller, wired.** `057e:2009`, OUT endpoint
  01. It sends an unprompted `81 01 00 03 <MAC>` at the attach. The
  placeholder rule takes it as a placeholder and sends nothing. With
  the automatic handshake off, `80 02` then `80 04` by hand: it streams
  0x30 at once (232 reports in about 3 s; the IMU is zero because no
  `40 01` was sent).

Findings:

1. **The placeholder rule is wrong.** A genuine Pro Controller sends an
   unprompted 81 01 too. Remove the rule: always run the handshake.
2. **The S16's enumeration differs from a Switch's.** The Adapter 2
   leaves at SET_CONFIGURATION. Stage 1 of the capture proxy (log the
   Switch's requests to the S16 in Switch Pro mode) gives the order to
   copy.
3. The attach trace keeps only the first 8 steps since the boot. A
   later plug-in needs a restart to show its steps.
4. `tools/host-switch.sh burst` fails: its `wait81` sees no 81 01 and
   padctl panics on a broken pipe.

## The session end round (stopped, 2026-11-09)

What it tests: the session end before the relay's restart
([§10.3.3](design/rust-stack.md#1033-the-relay-m6-part-3-step-2a-2026-11-08),
"The session end"). Before the restart, the host task sends `80 05`,
resets the port and reads the device descriptor once. The goal: the
receiver is idle at the warm attach, as at G1 of the relay improvements
round, not 8.2 to 8.5 s of NAKs as at G2 and G5.

**Writes need the owner's OK.** E2 to E5 change `added` in RAM only
(`--no-save`). No step saves.

### Before the round (host)

- `mise run check:changed`, `mise run firmware`, `mise run uf2:host-port`.
- `mise run pad:crash` before E1.
- The 8BitDo Pro 3 receiver with the Pro 3. **Leave the Pro 3 on
  through every restart**: do not turn it off and on.
- Two terminals: one runs `mise run pad:host-watch`, the other runs the
  commands.

**For each restart, write down** from `mise run pad:host` about 20 s
after it: the `end-command`, `end-reply` and `end-reset` lines (the
boot before), then the times of `attach`, of each failed `first-read`
and of each `enumerated` (`310b`, `2009`). Also the time to `streaming`
in the watch, and whether the Pro 3 linked again by itself.

### Steps

| Step | What to do | What to expect |
|---|---|---|
| E1 | `mise run pad:get` (keep the output). Flash `pad-rp-rp2040-m1-host-port.uf2`. `mise run pad:hello`, `mise run pad:get`. | The settings are the same, with `added: off`. |
| E2 | **Relay on, three times.** The receiver plugged in, the Pro 3 on, `streaming`. `mise run pad:set --no-save added=relay`. Watch for 30 s; `mise run pad:host`. Do E2 and E3 in turn, three times each. | The trace starts with `end-command 80 05 (the boot before): taken`, maybe `end-reply 81 05`, then `end-reset`. Best: `end-reset … it answered, 310b` (or `2009`), then `enumerated` under 1 s after the attach, with no failed `first-read`. Compare to G2: four `first-read` NAK timeouts, the detach at 8.5 s. |
| E3 | **Relay off, three times** (between the E2 tries). `mise run pad:set --no-save added=off`. Watch for 30 s; `mise run pad:host`. | As E2. Compare to G5 (the detach at 8.2 s). |
| E4 | **No controller.** Turn the Pro 3 off; wait until the receiver shows `2dc8:310b`. `added=relay`, then `added=off` (`--no-save`), 20 s apart. | No `end-*` lines (the receiver is not in Switch mode: no end). `enumerated 310b` about 130 ms after the attach, as G1. |
| E5 | **Nothing in the port.** Unplug the receiver. `added=relay`, then `added=off` (`--no-save`). | No `end-*` lines. The restart comes about 0.3 s after the command, as before. |
| E6 | Plug the receiver in again, the Pro 3 on. `mise run pad:crash`. Flash the default UF2 (`mise run pad:flash`) or keep the host-port build (owner's choice). `mise run pad:hello`, `mise run pad:get`. | No crash record. The settings are the same as at E1. |

### When it fails: what to read

- `end-command … : timeout, nak` or `no-answer`: the receiver did not take
  `80 05`. Write down the answer.
- `end-reset … timeout; GET_DESCRIPTOR device on address 0, data stage,
  nak`: the receiver still held its session after `80 05` and the reset.
  Then the warm attach shows the NAKs of G2. The next try is the
  fallback build (`session_end::END_COMMAND = EndCommand::Reset`, `80
  06`).
- `end-reset … it answered`, but the warm attach still NAKs: the
  receiver was idle before the restart, and the restart's dead bus put
  it back. Write down the times.
- No `end-*` line after a restart with the receiver in Switch mode: the
  end did not run (`config: the host port's session ends` is missing in
  the log) or the note did not survive the reset.
- The restart comes more than about 1.3 s after `set`: write down the
  time; the end's limit is 1 s after the quiet channel.
- A reset: `mise run pad:crash`. `h=0C` is the session end.

### Results (2026-11-09)

Build `5544e7c87741` (host-port), the Pro 3 receiver, the Pro 3 on.

| Step | Result |
|---|---|
| E1 | Pass. The settings are the same, `added: off`. |
| E2 (1) | `end-command 80 05 (the boot before): taken`; no `81` reply. `end-reset (the boot before): timeout; GET_DESCRIPTOR device on address 0, data stage, nak`. After the restart: four first reads, data stage NAK, a detach at 8.3 s. The relay runs after the dongle's own detach, as in G2. |
| E3 (1) | The same: `80 05` taken, the reset before the restart already NAKed, then the same after the restart. |
| E2–E6 rest | Not run: the first two tries settled the question. |

Finding: **a USB reset in a Switch session puts the receiver into a NAK
state until its own detach at about 8 s.** The `80 05` does not change
this, and the restart is not the trigger: the reset before the restart
gets the NAK already. Next (owner, 2026-11-09): no reset at the relay
restart. Keep the device's address and descriptors across the restart,
resume the bus, and use the device at its old address.

## The carried session round (stopped, 2026-11-09)

What it tests: the carried session
([§10.3.4](design/rust-stack.md#1034-the-carried-session-2026-11-09)).
Before the relay's restart, the host task stops its polls and writes the
carry record. After the restart, the receiver gets a resume and no
reset, and the pad uses it at its old address with no enumeration. The
goal: the relay runs about 0.5 s after the restart, with no 8 s of
NAKs and no new handshake.

**Writes need the owner's OK.** C2 to C6 change `added` in RAM only
(`--no-save`). C7 saves `added=relay` (owner's OK), and C8 sets it back.

### Before the round (host)

- `mise run check:changed`, `mise run firmware`, `mise run uf2:host-port`.
- `mise run pad:crash` before C1.
- The 8BitDo Pro 3 receiver with the Pro 3. **Leave the Pro 3 on
  through every restart**: do not turn it off and on.
- Two terminals: one runs `mise run pad:host-watch`, the other runs the
  commands.

**For each restart, write down** from `mise run pad:host` about 10 s
after it: each trace line with its time (`carry-saved`, `attach`,
`adopted` or `adopt-failed`, `first-report`, `enumerated`), the IN
toggle drops (`in_toggle_drops`), and the time from the `set` to
`streaming` in the watch.

### Steps

| Step | What to do | What to expect |
|---|---|---|
| C1 | `mise run pad:get` (keep the output). Flash `pad-rp-rp2040-m1-host-port.uf2`. `mise run pad:hello`, `mise run pad:get`. | The settings are the same, with `added: off`. |
| C2 | **Relay on, three times.** The receiver plugged in, the Pro 3 on, `streaming`. `mise run pad:set --no-save added=relay`. Watch for 20 s; `mise run pad:host`. Do C2 and C3 in turn, three times each. | `carry-saved 2009 on address 1 (the boot before)`, `attach (warm: a resume first)` at about 0.4 s, `adopted 2009 on address 1` about 130 ms later, `first-report (0 toggle drops)` a few ms after it. No `first-read`, no `enumerated`. `streaming` and the relay (`relay: relay, active, fresh`) under 1 s after the restart. The Pro 3's lights do not change. |
| C3 | **Relay off, three times** (between the C2 tries). `mise run pad:set --no-save added=off`. Watch for 20 s; `mise run pad:host`. | As C2. The receiver streams in the mode of C1 (`Pad` mark). |
| C4 | **No controller.** Turn the Pro 3 off; wait until the receiver shows `2dc8:310b`. `added=relay`, then `added=off` (`--no-save`), 20 s apart. | No `carry-saved` (no Switch session: no carry). `enumerated 310b` about 130 ms after the attach, as G1. |
| C5 | **Nothing in the port.** Unplug the receiver. `added=relay`, then `added=off` (`--no-save`). | No `carry-*` lines. The restart comes about 0.3 s after the command. |
| C6 | **A genuine wired Switch Pro Controller** (if one is at hand). Plug it in; `streaming`. `added=relay`, then `added=off` (`--no-save`), 20 s apart. | As C2: `adopted 2009`, then `first-report`. If it does not stream in 1 s, the handshake runs again with no reset (the trace shows no `enumerated`; the Switch record shows 2 attempts). Write down which. |
| C7 | **A power-up with relay saved** (owner's OK to save). The receiver in, the Pro 3 on. `mise run pad:set added=relay` (saved). Unplug the S16 for 5 s, plug it in. `mise run pad:host`. | No `carry-saved` and no `adopted`: a power-up does not use a carry record. The usual attach and enumeration. |
| C8 | `mise run pad:set added=off` (saved, owner's OK). Unplug the receiver. `mise run pad:crash`. Flash the default UF2 or keep the host-port build (owner's choice). `mise run pad:hello`, `mise run pad:get`. | No crash record. The settings are the same as at C1. |

### When it fails: what to read

- `adopt-failed (cold)`: the attach was not warm. Read `first sample` and
  the empty samples: the line went empty in the restart.
- `adopt-failed (check): timeout; … address 1, data stage, nak`: the
  receiver holds the address, but NAKs; the trial of 300 ms then decides
  (`adopted`, then `first-report` or `adopt-failed (no-data)`).
- `adopt-failed (check): timeout; … setup stage, no-answer`: the device
  is not at the old address. It took the restart as a reset, or it lost
  power. Write down the times.
- `adopt-failed (other-device)`: another device descriptor came on the
  old address.
- `adopt-failed (poll): …`: a poll of the adopted session failed. Then
  the reset and the enumeration follow, as before.
- `first-report (1 toggle drops)` or more: a toggle did not agree. One
  drop costs one report; more than one is a finding.
- `adopted` but no `first-report`, and the Switch record goes from
  `wait-stream` to `stopped`, then to a new handshake: the receiver
  needs a handshake after the resume. Write down whether it streams
  after it.
- No `carry-saved` after a restart with the receiver streaming: the
  carry did not run (`config: the host port's session is carried` is
  missing in the log), or the record did not count.
- A reset: `mise run pad:crash`. `h=0C` is the carry, `h=0D` the
  adopt's check.

### Results (2026-11-09)

Build `588d96d31df4` (host-port), the Pro 3 receiver, the Pro 3 on.

| Step | Result |
|---|---|
| C1 | Pass. The settings are the same, `added: off`. |
| C2 (1) | **Fail.** `carry-saved 2009 on address 1 (the boot before)`; after the restart `attach (warm: a resume first)` at 0.445 s, then `adopt-failed (check): timeout; GET_DESCRIPTOR device on address 1, setup stage, no-answer, 128 SETUPs`. The fallback: four first reads on address 0, data stage NAK; the receiver's own detach at 8.6 s. |
| C3–C8 | Not run: C2 settled the question. `added=off` (RAM) again; no crash record. |

Finding: **the receiver does not keep its address through the
restart.** It answers nothing on address 1, and on address 0 it NAKs
as after a reset. So the receiver sees a reset (or a disconnect) during
the restart, although the S16 sends none on purpose. Places to look: the
pins' state while the RP2040 restarts and while the new boot sets up
the PIO (an SE0 of 2.5 µs or more is a reset, USB 2.0 §7.1.7.5); the
resume's end (the low-speed EOP must stay short); the receiver's own
reaction to a long suspend. A logic analyser on D+/D- through the
restart would settle it.

## The carried session round, second try (done, 2026-11-09)

What it tests: the resume's EOP that the PIO times
([§10.3.4](design/rust-stack.md#1034-the-carried-session-2026-11-09),
"The reset in the restart"). The audit after C2 found that the old EOP
held SE0 for about 4 to 7 µs, which a device may take as a reset. Now
the SE0 is 1.33 µs. The goal is the goal of the first try: the relay
runs about 0.5 s after the restart, with no 8 s of NAKs and no new
handshake.

**Writes need the owner's OK.** As in the first try: C2 to C6 change
`added` in RAM only (`--no-save`); C7 saves `added=relay` (owner's OK),
and C8 sets it back.

### Before the round (host)

- `mise run check:changed`, `mise run firmware`, `mise run uf2:host-port`.
- `mise run pad:crash` before C1.
- The 8BitDo Pro 3 receiver with the Pro 3. **Leave the Pro 3 on
  through every restart**: do not turn it off and on.
- Two terminals: one runs `mise run pad:host-watch`, the other runs the
  commands.

**For each restart, write down** what the first try asks: each trace
line with its time, `in_toggle_drops`, and the time from the `set` to
`streaming`.

### Steps

The steps of [the first try](#the-carried-session-round-stopped-2026-11-09),
in this order: C1, then C2 and C3 (three times each, in turn), then C4
to C8. The expected results are the same.

| Step | What to do | What to expect |
|---|---|---|
| C1 | `mise run pad:get` (keep the output). Flash `pad-rp-rp2040-m1-host-port.uf2`. `mise run pad:hello`, `mise run pad:get`. | The settings are the same, with `added: off`. |
| C2 | Relay on (`--no-save`), the receiver streaming. Watch for 20 s; `mise run pad:host`. | `carry-saved 2009 on address 1`, `attach (warm: a resume first)`, `adopted 2009 on address 1`, `first-report`. No `first-read`, no `enumerated`. |
| C3 | Relay off (`--no-save`). Watch for 20 s; `mise run pad:host`. | As C2. |
| C4–C8 | As in the first try. | As in the first try. |

### When it fails: what to read

- `adopt-failed (check): … address 1, setup stage, no-answer`, as at
  the first try: the EOP was not the cause, or not the only one. The
  line's states that the code makes are now all checked
  ([§10.3.4](design/rust-stack.md#1034-the-carried-session-2026-11-09),
  the audit's six moments). Stop the round. The next steps: a logic
  analyser on D+ and D- through the restart, or the identity change with
  no restart (the design note in §10.3.4).
- `adopt-failed (check): … address 1, data stage, nak`, then `adopted`
  on trial: the receiver kept its address, but is busy. Write down
  whether `first-report` comes in 300 ms.
- `adopted`, but no `first-report` and a new handshake: the receiver
  kept the USB session, but not the Switch session. Write down whether
  it streams after the handshake.
- The rest: as in the first try.

### Results (2026-11-09)

Build `532f2cfab5ae` (host-port, the PIO-timed resume EOP).

| Step | Result |
|---|---|
| C1 | Pass. The settings are the same, `added: off`. |
| C2/C3 | **Pass, six of six.** The Pro 3 receiver and the Pro 3, left alone. Each restart (relay on, off, on, off, on, off): `carry-saved 2009 on address 1 (the boot before)`, `adopted 2009 on address 1: no reset, no enumeration` at 0.642–0.646 s, `first-report (0 toggle drops)` 2–3 ms later. The relay sent 4–5 neutral reports in the gap. The Pro 3 kept its link (owner). Before: about 8.5 s and a new link. |
| C4 | Pass. The Pro 3 off, the receiver at `310b`: no carry; `enumerated 310b` at about 0.7 s, both directions. |
| C5 | Pass. Nothing in the port: no carry lines; the restart at once. |
| C6 | Part pass. A genuine wired Switch Pro Controller. Its first plug-in failed (enumeration on address 1 `setup stage, no-answer`, first read on address 0 `status stage, no-answer`), then a later plug-in enumerated in 0.13 s. The placeholder rule stopped its handshake; started by hand (`80 02`, `80 04`, then the automatic handshake). Relay on: `adopted 2009` at 0.448 s, `first-report` at 0.450 s, then at 10.4 s `adopt-failed (poll): bad-packet` and the fallback. Relay off: no carry (no session left), `enumerated 2009` at 0.69 s. |
| C7 | Pass for the carry. `added=relay` saved (by the owner; the auto-mode classifier blocked the manager's save). A power-up with the Pro Controller in: `first sample: empty; 221 empty samples`, `0 resumes`, no carry. The Pro Controller's enumeration failed again as at C6. |
| C8 | Pass. `added=off` saved (owner). No crash record; the settings are the same as at C1; nothing unsaved. The host-port build stays on the pad. |

Findings:

1. **The carried session works.** The resume's long SE0 was the reset.
   A relay restart now takes about 0.65 s to the first relayed report,
   and the controller keeps its radio link.
2. **The genuine Pro Controller's plug-in enumeration is unreliable**
   (C6, C7, and once in the afternoon): `setup stage, no-answer` on
   address 1 and `status stage, no-answer` on address 0, for many
   seconds. The receiver never does this. Suspects: its charging
   current at the plug-in, or a timing it needs after SET_ADDRESS.
3. **The genuine Pro Controller stops or sends a bad packet after
   about 10–20 s of the automatic handshake** (C6, and twice in the
   afternoon); a start with `80 02` and `80 04` alone streams for 90 s
   and more. Something in the handshake's later steps.
4. The placeholder rule (still in this build) blocks the genuine Pro
   Controller.

## The Pro Controller round (to do)

What it tests: the wired genuine Switch Pro Controller on the host port
(2026-11-09). The placeholder rule is gone
([§10.3.2](design/rust-stack.md#1032-the-switch-host-m6-part-3-step-1-2026-11-07)):
the handshake runs for every `057e:2009` device, in the order of
`hid-nintendo`. A bad packet on a poll no longer ends the polls
(`in_bad_packets` counts them). The root port gives a slow device more
time ([§10.3.1](design/rust-stack.md#1031-the-choice-m6-2026-11-06),
"The genuine Pro Controller's plug-in"). The relay screen's small
buttons are larger ([screen §6.8.9](design/screen.md#689-the-added-controller-built-2026-11-08-not-tested-on-the-s16)).

**Writes need the owner's OK.** P8 changes `added` in RAM only
(`--no-save`).

### Before the round (host)

- `mise run check:changed`, `mise run firmware`, `mise run uf2:host-port`.
- `mise run pad:crash` before P1.
- The genuine Switch Pro Controller with its USB cable, and the 8BitDo
  Pro 3 receiver with the Pro 3.
- Two terminals: one runs `mise run pad:host-watch` for the whole
  round, the other runs the commands.

### Steps

| Step | What to do | What to expect |
|---|---|---|
| P1 | `mise run pad:get` (keep the output). Flash `pad-rp-rp2040-m1-host-port.uf2`. `mise run pad:hello`, `mise run pad:get`. | The settings are the same as before the flash. |
| P2 | **Ten plug-ins.** Plug the Pro Controller in, wait for `streaming`, unplug it, wait 5 s. Ten times. Some with a low battery if you can. | Each time: `enumerated 2009`. Write down the time from the attach to `enumerated`, and any `failed` lines of the trace (`mise run pad:host`). A slow plug-in is a pass if it enumerates in the 6 s of tries. |
| P3 | **The handshake by itself.** Plug it in; send nothing. `mise run pad:host`. | `handshake: streaming (automatic on)`, 1 attempt, the MAC of its unprompted `81 01`, about 60 to 125 reports a second. The home light is on, player light 1. No `80 01` in the steps. |
| P4 | **5 minutes.** Leave it streaming for 5 minutes; move it and turn it now and then. Then `mise run pad:host`. | Still `streaming`, the report count goes on, the IMU moves when it turns. Write down `in_bad_packets`, `in_bad_crc` and `in_toggle_drops` ("IN dropped" line). Bad packets with no stop are a pass. |
| P5 | **The input and the rumble.** Each button, both sticks to their ends. `mise run pad:host-rumble 50 50`, then `off`. | The watch shows each change. The controller buzzes and stops. |
| P6 | **The relay.** Relay on (`--no-save`), the Pro Controller streaming. On the PC: a gamepad test (`jstest` or Steam). The buttons, the sticks, the gyro; a rumble from the PC. | The PC sees a Switch Pro with the controller's input and IMU. The rumble buzzes the controller. The relay screen: the small buttons −, +, Home and Capture are squares of 5 px, and a press fills each one clearly. |
| P7 | **Relay on and off with the carry, three times.** Relay off, on, off, on, off, on (`--no-save`), 20 s each. | Each restart: `carry-saved`, `adopted 2009`, `first-report`, and the stream goes on past 20 s. No `adopt-failed (poll): bad-packet`. |
| P8 | Relay off (`--no-save`). **The Pro 3 receiver.** Plug it in with the Pro 3 on. Leave it 5 minutes. `mise run pad:host`. | `streaming` with 1 attempt (the new order), the IMU, about 83 reports a second, no stop in 5 minutes. |
| P9 | **The centre marks.** On the menu's Controller Test page, press −, +, Home and Capture in turn. | Each square fills; nothing overlaps. |
| P10 | `mise run pad:crash`. Flash the default UF2 if the round ends there. `mise run pad:get`. | No crash record. The settings are the same as at P1. |

### When it fails: what to read

- A plug-in that does not enumerate in 6 s: the trace's `failed` lines
  (the stage, the answer, the SETUPs). Write down whether the
  controller's battery was low and whether it charged. Unplug and plug
  it in again.
- A stop while streaming: `mise run pad:host` (the `switch host:` part
  and `IN dropped`). If `in_bad_packets` grows fast and the reports
  stop: write down the counts before and after.
- `stopped: no-reply` at a step: the step's code.
- The Pro 3 receiver does not stream with the new order: the step where
  it stopped. The old order is in the decisions of 2026-11-09.

## The 144 MHz round (stopped, 2026-11-09)

What it tests: whether the system clock is why a genuine wired Switch
Pro Controller ignores the host's SETUP and OUT packets
([§10.3.1](design/rust-stack.md#1031-the-choice-m6-2026-11-06), "The
144 MHz test build"). At 132 MHz the host port's PIO dividers are
fractional (2.75 and 1.375); at 144 MHz the send divider is 3. By the
model of the divider, 132 MHz already gives bits of the same length, so
a pass is not certain. The build is the host-port build with three
changes only: `clk_sys` 144 MHz, the core at 1.15 V, and the flash's
SPI clock at 36 MHz (was 66 MHz).

**Writes need the owner's OK.** No step saves a setting.

### Before the round (host)

- `mise run check:changed`, `mise run firmware`,
  `mise run uf2:host-port-144`.
- `picotool info pad-rp/target/uf2/pad-rp-rp2040-m1-host-port-144.uf2`:
  the description ends with `test build: clk_sys 144 MHz, flash SPI 36
  MHz`.
- `mise run pad:crash` before T1.
- The genuine Switch Pro Controller with its USB cable, and the 8BitDo
  Pro 3 receiver with the Pro 3.
- Two terminals: one runs `mise run pad:host-watch` for the whole
  round, the other runs the commands.

### Steps

| Step | What to do | What to expect |
|---|---|---|
| T1 | `mise run pad:get` (keep the output). Flash `pad-rp-rp2040-m1-host-port-144.uf2` (`mise run pad:flash pad-rp/target/uf2/pad-rp-rp2040-m1-host-port-144.uf2`). `mise run pad:hello`, `mise run pad:get`. | The pad boots and answers. The settings are the same as before the flash. |
| T2 | **Ten plug-ins.** Plug the Pro Controller in, wait for `streaming` (or 10 s), unplug it, wait 5 s. Ten times. | Each time: `enumerated 2009`. Write down for each: the time from the attach to `enumerated`, the `failed` lines of the trace (`mise run pad:host`: the stage, the answer, the SETUPs), and `in_bad_packets`. At 132 MHz, three plug-ins failed for seconds (the carried session round, C6 and C7, and one more). |
| T3 | **5 minutes.** Leave the Pro Controller streaming for 5 minutes; move it and turn it now and then. `mise run pad:host`. | Still `streaming`. Write down `in_bad_packets`, `in_bad_crc` and `in_toggle_drops`. |
| T4 | **The Pro 3 receiver.** Unplug the Pro Controller. Plug the receiver in with the Pro 3 on. Leave it 2 minutes. `mise run pad:host`. | `enumerated 310b` or `2009`, `streaming`, about 83 reports a second, no stop. |
| T5 | **The LEDs and the OLED.** Look at the LED effects (a colour cycle, a press effect) and the OLED pages (the main screen, the menu, the relay screen if the relay is on). | The LED colours and the timing look as at 132 MHz: no wrong colour, no flicker (the WS2812 timing). The OLED draws each page (the I2C). |
| T6 | `mise run pad:crash`. `mise run pad:get`. | No crash record. The settings are the same as at T1. |

**Then:** if T2 passes, the Pro Controller round's P3 to P9 follow on
this build (its P1 flash is this build; skip P2, which is T2). If the
round ends here, flash `pad-rp-rp2040-m1-host-port.uf2` again (or the
default UF2) and check `pad:get`.

### When it fails: what to read

- **The pad does not boot** after the flash (no Hello in 30 s, no
  BOOTSEL): the clock, the voltage or the flash's boot2. Hold S1 + S2 at
  plug-in for BOOTSEL and flash the host-port UF2 again. Then
  `mise run pad:crash`.
- **A crash record** at T6: write down its place. A crash on an XIP read
  points to the flash; read the record before a new flash.
- **T2 fails as at 132 MHz** (`setup stage, no-answer` or `status
  stage, no-answer`, `255 SETUPs`): the PIO divider is not the cause.
  Write down the counts of the fails and the passes; compare them with
  132 MHz. The next step is a logic analyser on D+
  and D-, or the GPIO drive strength and slew rate (§10.3.1).
- **T2 passes ten of ten:** write down the times; the owner decides
  the clock of the host-port build (§10.3.1, "The candidates").
- **The LEDs show wrong colours** (T5): the WS2812 program's divider at
  144 MHz. Write down the effect and the colour.

### Results (2026-11-09)

Build `3c92655b2808` with `clk-144` (144 MHz, 1.15 V, flash SPI 36 MHz).

| Step | Result |
|---|---|
| T1 | Pass. The pad boots at 144 MHz; the settings are the same; no crash record. |
| T2 | **Fail.** Four plug-ins of the genuine Pro Controller: 0 enumerated, 22 failed tries. The same trace as at 132 MHz: `GET_DESCRIPTOR device on address 1, setup stage, no-answer, 166–174 SETUPs` and on address 0 `setup stage, no-answer, 125–128 SETUPs`. No lights on the controller (owner). |
| T3–T5 | Not run. |
| T6 | No crash record. The 132 MHz host-port build (`3c92655b2808`, no `clk-144`) is flashed back; the settings are the same. |

Finding: **the clock is not the cause** of the Pro Controller's failed
enumeration (as the builder expected from the divider model). The Pro
Controller is parked. Suspects left: the pins' drive strength and slew
rate, the charging current at the plug-in, a timing the controller
needs. A logic analyser or a USB meter would split them.

## The Ultimate after the placeholder rule (2026-11-09, no plan)

Build `3c92655b2808` (host-port, 132 MHz; the placeholder rule removed).
The 8BitDo Ultimate's dongle with its controller on.

- The dongle cycles: `2dc8:3106`, then `057e:2009`; the strings read;
  an `81 01` 18–25 ms after the serial read.
- The handshake (hid-nintendo's order) ends in about 0.15 s: each
  subcommand gets a `21` reply, up to `38`. Then no `0x30` report
  comes: `stopped: no-stream, at the wait for the first full report`.
  A second attempt (the strings again, the subcommands) ends the same.
- The dongle detaches 3.2 s after the first serial read and comes back
  as `2dc8:3106` (parked). The OLED shows "Pad!", then "USB".

Finding: the Ultimate answers the whole handshake (canned replies) and
never streams to the S16. Something in the first 3 s after the serial
read tells it the host is not a Switch. Next: the capture proxy, stage
1 (the Switch's enumeration of a Pro Controller), then stage 2 (the
packets between a Switch and the Ultimate).

## The capture round, stage 1 (2026-11-11, pass)

What it tests: whether the S16 logs a Switch 1's enumeration and
handshake of a Switch Pro Controller, and keeps the log for the PC
([M6 plan](m6-plan.md#stage-1-as-built-2026-11-11)). The build is the
default UF2.

**Writes need the owner's OK.** The capture writes its own flash area
only (configuration §7.2.3), not the settings. `padctl capture clear`
is a write.

### Before the round (host)

- `mise run check:changed`, `mise run firmware`, `mise run uf2:default`.
- `mise run pad:crash`, `mise run pad:get` (keep the output).
- A Switch 1 on its Home screen, with "Pro Controller Wired
  Communication" on (System Settings, Controllers and Sensors).

### Steps

| Step | What to do | What to expect |
|---|---|---|
| C1 | Flash the default UF2. `mise run pad:hello`, `mise run pad:get`. `padctl capture get`. | The pad answers; the settings are the same. `no capture on the pad` (or an old log). |
| C2 | Unplug the pad. Hold B1 + L3 (the key above X, B3; not L3b, the thumb key at the left of Up), plug the pad into the Switch (the dock or a USB-C cable). Release the keys when the screen shows. | The OLED shows `REC` and a count that goes up. The Switch shows the pad as a Pro Controller. |
| C3 | Play for about 30 s: press keys, open and close a game or the controller menu (rumble). | At about 30 s after the connection: `REC save N`, then `REC saved N`. The pad still plays. |
| C4 | Unplug the pad and plug it into the PC (no key held). `padctl capture get --out c1.txt`. | `c1.txt` and `c1.txt.bin`. The header: `# stopped: time`. No CRC error (padctl checks it). The lines start with `attach`, `reset`, the `GET_DESCRIPTOR` SETUPs, `address`, `SET_CONFIGURATION`, then the class requests and the `80 0x` and `01 …` OUT reports. |
| C5 | Optional, the second capture: plug the pad into the Switch with B1 + L3 while the Switch is in sleep mode, then wake it. Then C4 again with `c2.txt`. | As in C3 and C4. |
| C6 | `mise run pad:crash`. `mise run pad:get`. | No crash record. The settings are the same as at C1. |

### When it fails: what to read

- **`REC` does not show:** a key was not held at plug-in, or the
  mode is not the Switch Pro (the sidebar). Hold both keys before the
  cable goes in.
- **`REC fail`:** the flash write failed. `mise run pad:crash`, then
  write down the defmt log if a probe is on.
- **`# stopped: no-configuration`:** the Switch never configured the pad.
  The log shows how far the enumeration went.
- **`# stopped: full`** before 30 s: the OUT reports fill the log. Write
  down the time of the last entry; the owner decides a larger log or a
  filter for repeated OUT reports.
- **`no capture on the pad`** after `REC saved`, or **`the capture
  fails its CRC-32`:** the save did not end (a power cut before the
  header page), or the flash changed. Capture again.

### Results (2026-11-11, host-port build `7d11f1c`, a Switch 1)

| Step | Result |
|---|---|
| C1 | Pass. The settings are the same after the flash; `no capture on the pad`. |
| C2 | Pass at the second try. The first try held L3b (the thumb key at the left of Up), because the round said only "L3": no `REC`, no capture. With the key above X: `REC`, and the Switch took the pad. The steps now name the key. |
| C3 | Pass. The log was full at 11.36 s, before the 30 s stop, and the save ended. |
| C4 | Pass. `c1.txt`: 1710 entries, 32756 bytes, 7 dropped, 592 stream reports not in full, CRC good. Kept in `~/.local/share/picopadii/captures/` (not in the repository). |
| C5 | Not done. |
| C6 | Pass. No crash record; the settings are the same. |

**What the Switch 1 does** (times from the pad's boot):

1. **The enumeration.** A bus reset, a GET_DESCRIPTOR of the device
   (18 bytes), a suspend and a second reset. Then the device descriptor
   (8 bytes, then 18), SET_ADDRESS 3, the configuration (9, then 41
   bytes), string 0 (wLength 0x82), SET_CONFIGURATION 1, the
   configuration again (41), the HID report descriptor (203 bytes),
   string 0 (wLength 0xff) and strings 1, 2 and 3 (language 0x0409,
   wLength 0x40). No SET_IDLE, no SET_REPORT and no GET_STATUS. It ends
   0.80 s after the boot.
2. **A pause of 1.5 s.** Then the USB commands on EP 1 OUT: `00 00`
   twice, `80 05`, `00 00`, `80 01` (reply `81 01`), `80 02` (reply
   `81 02`). No `80 03` (the baud rate) and no second `80 02`, unlike
   hid-nintendo.
3. **The subcommands**, about 16 ms apart, each answered by a `0x21`
   reply: `03 30` (the report mode), then `80 04` (USB only), then
   `48 00`, `02` (the device info), `08 00`, the SPI reads 0x6000 (16),
   0x6050 (13), `01 04` (with the name "Nintendo Switch"), `03 30`
   again, `04`, the SPI reads 0x6080 (24), 0x6098 (18), 0x8010 (24),
   0x603D (25), 0x6020 (24), then `40 01` (the IMU on). A pause of
   0.6 s with `0x30` reports. Then `48 01` (the vibration on),
   `21 21`, the first rumble report (`0x10`), `30 01` (the player
   lights).
4. **`21 21` again and again.** From 3.3 s to the end (11.4 s) the
   Switch sends the subcommand `21 21` (the MCU configuration) about
   each 16 ms, with rumble data, and the pad answers each one. This
   filled the log. The pad answers `A0 21` with 34 zero bytes: its own
   code says "Zeros until a capture"
   (`crates/pad-identity/src/switch_pro.rs`). The Switch does not accept
   that answer, so it asks again. The pad still plays. The data of a
   genuine Pro Controller's reply is the fix; stage 2, with the genuine
   wired Pro Controller on the host port, can capture it.


## The Switch 1 order round (2026-11-11: pass, the Ultimate streams; the Adapter 2 does not)

What it tests: the host port with the enumeration and the handshake of
a Switch 1 ([M6 plan](m6-plan.md#the-switch-1-order-built-2026-11-11-not-tested-on-the-s16),
[§10.3.2](design/rust-stack.md#1032-the-switch-host-m6-part-3-step-1-2026-11-07)).
The key question: do the 8BitDo Ultimate and the USB Adapter 2 stream
now? With the order of `hid-nintendo` the Ultimate answered and
dropped about 3 s after the serial read; the Adapter 2 left at
`SET_CONFIGURATION`, or (linked) did not answer `80 02`.

**Writes need the owner's OK.** O7 changes `added` in RAM only
(`--no-save`).

**A dongle step (O4 to O6) needs the heads-up** to the
8bitdo-switch-investigation session before the round (the manager
sends it).

### Before the round (host)

- `mise run check:changed`, `mise run firmware`, `mise run uf2:host-port`.
- `mise run pad:crash`, `mise run pad:get` (keep the output).
- The genuine wired Switch Pro Controller and its USB cable; the 8BitDo
  Pro 3 with its receiver; the 8BitDo Ultimate with its dongle; the
  8BitDo USB Adapter 2 with a controller to link.
- Two terminals: one runs `mise run pad:host-watch` for the whole
  round, the other runs the commands.
- The attach trace keeps the first 8 steps since the boot. Before each
  device of O4 to O6, flash the same UF2 again (`mise run pad:flash`),
  so that the trace of that device is in full.

### Steps

| Step | What to do | What to expect |
|---|---|---|
| O1 | Flash `pad-rp-rp2040-m1-host-port.uf2`. `mise run pad:hello`, `mise run pad:get`. | The settings are the same as before the flash. |
| O2 | **The genuine Pro Controller.** Plug it in. Send nothing. After 5 s: `mise run pad:host` (keep the whole output: the record and the attach trace). | The watch: `attach`, `enumerated 057e:2009`, then `first-report`. Player light 1, then a buzz that a player feels (the right actuator). `padctl host`: `handshake: streaming (automatic on)`, 1 attempt, 0 resends, the MAC, about 60 to 125 reports a second, `stick cal` and `imu cal` set. The trace: `enumerated` with no `failed` line. Write down the time from `enumerated` to `streaming`. |
| O3 | **5 minutes and the rumble.** Leave the Pro Controller streaming for 5 minutes; move it now and then. `mise run pad:host`. Then `mise run pad:host-rumble 50 50`, then `mise run pad:host-rumble off`. | Still `streaming`; the reports go on; the IMU moves. The rumble count goes up about 15 a second (one each 64 ms) with no rumble set. The controller buzzes and stops. Write down `in_bad_packets`, `in_bad_crc` and `IN dropped`. |
| O4 | Unplug the Pro Controller. **The Pro 3 receiver** (`2dc8:310b`), the Pro 3 on. Plug it in. After 10 s: `mise run pad:host`. | `enumerated 2dc8:310b`, then a detach and `enumerated 057e:2009` (Switch mode), then `first-report` and `streaming`, 1 attempt, about 83 reports a second. Keep the trace. |
| O5 | Unplug it. **The Ultimate dongle**, its controller on. Plug it in. Wait 30 s. `mise run pad:host`. | The new result we want: `057e:2009`, then `streaming`, and no detach after 3 s. If it does not stream: the state, the stop, the step, and the time of the detach after `enumerated` (the watch). Keep the trace. |
| O6 | Unplug it. **The USB Adapter 2.** Link a controller to it (its sync), then plug it in. Wait 30 s. `mise run pad:host`. | The new result we want: no detach at `SET_CONFIGURATION` (the trace has no `failed … SET_CONFIGURATION` line), `enumerated 057e:2009`, then `streaming`. If not: the trace's `failed` lines (the request, the stage, the answer), or the step where the handshake stopped. Keep the trace. |
| O7 | Plug the genuine Pro Controller in again, `streaming`. `mise run pad:set --no-save added=relay`. On the PC: a gamepad test (`jstest` or Steam) for 1 minute. Then `mise run pad:set --no-save added=off`. | The relay boot: `carry-saved`, `adopted 2009`, `first-report`, the stream goes on (no new handshake). The PC sees the controller's input; a rumble from the PC buzzes it. After `added=off`: the mode before. |
| O8 | `mise run pad:crash`. Flash the default UF2 if the round ends there. `mise run pad:get`. | No crash record. The settings are the same as at O1. |

### When it fails: what to read

- **No `enumerated` line:** the trace's `failed` lines. A failure at
  string 0 or at the HID report descriptor does not stop the
  enumeration (they are optional); a failure there is logged on the
  defmt log only.
- **`stopped: no-reply`:** the step's code (`at …` in `padctl host`).
  `80 02` and `03 30` and `02` are the needed steps.
- **`stopped: no-stream` at `3000`:** the device answered every step
  and sent no full report in the last second after `30 01`.
- **A detach during the handshake:** the time from `enumerated` to the
  detach (the watch), and the step in `padctl host` before it.
- **Something new in the order is wrong for a device that streamed
  before** (the Pro 3): the order of `hid-nintendo` is in the git
  history (`crates/pad-identity/src/switch_pro/host.rs` before
  2026-11-11).

### Results (2026-11-11, host-port build `9182545`, then `9182545+` with the second buzz)

| Step | Result |
|---|---|
| O1 | Pass. The settings are the same after the flash; no crash record. |
| O2 | Pass. The genuine Pro Controller: `streaming`, 1 attempt, 5 resends, 63 reports a second, its own stick calibration, firmware 03.49. Finding: no buzz with only the left pulse (`00 01 40 72`); the capture also has a strong right pulse (`81 00 63 ad`) 56 ms after `30 01`. With it added (`9182545+`), the owner: "buzzed now, feels like the switch". |
| O3 | Part. The rumble report each 64 ms runs (263 in about 17 s). The genuine Pro Controller's link has bad CRCs: 29 in about 20 s, then 31 after the next boot, with 5 to 10 gaps over 50 ms and 5 to 9 resends. The Pro 3 and the Ultimate had no gap over 50 ms. To find: the controller or its cable, or the host. The 5 minutes and the rumble test were not done. |
| O4 | Pass. The Pro 3 receiver: `057e:2009`, MAC `e4:17:d8:…`, firmware 03.48, 60 reports a second, 0 gaps over 50 ms. Tested in the relay. |
| O5 | **Pass: the Ultimate streams, for the first time.** `2dc8:3109`, a detach, `057e:2009`; `first-report` 24 ms after the enumeration; `streaming` at 1 attempt, no resend; 57 reports a second, 0 gaps over 50 ms; no detach (before: a detach about 3 s after the serial read). |
| O6 | **Fail at `80 02`.** The Adapter 2 enumerates as `057e:2009` (no detach at `SET_CONFIGURATION` now) and sends `81 01` (MAC `4b:c5:…`). It answers no string read (each times out after 500 ms) and no `80 02`: `stopped: no-reply, at USB command 80 02`, 3 attempts. The same with the adapter blinking (no controller) and after a sync and a new plug-in. Next: stage 2 of the capture proxy, the Adapter 2 on a real Switch. |
| O7 | Pass. The relay with the Pro 3 and with the Ultimate: a carried session (`adopted 2009`, no new handshake), the PC's rumble forwarded, the button presses on the OLED (the owner: "working great"). |
| O8 | Pass. No crash record; the settings are the same as at O1; `added` off (it was set in RAM only). |



## The capture round, every mode (2026-11-11: pass)

What it tests: the capture in every device mode, its filters, and its
two ways to arm ([configuration §7.2.3](design/configuration.md#723-the-capture-log-2026-11-11);
decisions 2026-11-11). The build is the default UF2.

**Writes need the owner's OK.** The capture writes its own flash area
only, not the settings. `padctl capture clear` and `padctl capture
arm` are writes; so is the menu's Capture entry.

**The key:** L3 is the key above X (B3). It is not L3b, the thumb key
at the left of Up.

### Before the round (host)

- `mise run check:changed`, `mise run firmware`, `mise run uf2:default`.
- `mise run pad:crash`, `mise run pad:get` (keep the output).
- A Switch 1 or 2 with "Pro Controller Wired Communication" on, and a
  Switch 2 for step K6.

### Steps

| Step | What to do | What to expect |
|---|---|---|
| K1 | Flash the default UF2. `mise run pad:hello`, `mise run pad:get`. `padctl capture get`. | The pad answers; the settings are the same. The old log of stage 1 (or `no capture on the pad`). No `armed` line. |
| K2 | **XInput on the PC.** Unplug the pad. Hold B2 + L3, plug it into the PC. Release the keys when the screen shows. Press a few keys. Wait for `REC saved N` (about 30 s after the connection). | The sidebar shows `Xbox`; the OLED shows `REC` and a count that goes up slowly, then `REC saved N`. The pad plays as before. |
| K3 | `padctl capture get --out k2.txt`. | The header: `# stopped: time`, `stream reports not in full` in the thousands. The lines: `attach`, `reset`, the enumeration (the XInput descriptors and the security strings), then the first 4 `in 81 20 0014…` reports in full, then `skipped count=…` events between the other entries (the LED report `in 81 3 01…`, the rumble OUT reports on `02`). A rumble packet that the PC sends again is a `repeated ep=02 count=…` event. No `full` stop. |
| K4 | **HID on the PC.** Unplug. Hold B3 + L3, plug it in. Press a few keys. Wait for `REC saved N`. `padctl capture get --out k4.txt`. | The sidebar shows `HID`. The first 4 `in 81 …` reports in full after each `reset`, then `skipped` counts. The `stopped` is `time`. |
| K5 | **The menu arm.** On the PC: hold Turbo 3 s; Default mode, Switch 2 Pro; Save (a settings write: the owner's OK). Then Maintenance, Capture. Press Start. Back, Home. | The Capture line shows `Armed`; the page shows `Armed` with a full bar. The main screen shows `REC next` in place of the profile name. `padctl capture get` says `a capture is armed for the next plug-in` and still prints the log of K4. |
| K6 | **Switch 2 Pro on the Switch 2.** Unplug. Plug the pad into the Switch 2 with no key held: the default mode of K5. Play about 30 s. | The OLED shows `REC` and a count, then `REC saved N`. The Switch 2 takes the pad. |
| K7 | Plug the pad into the PC (no key held). `padctl capture get --out k6.txt`. | No `armed` line (the arm erased the marker). The enumeration of the Switch 2, the bulk commands on `02` and their replies on `82` in full, the first 4 `in 81 64 09…` reports, then `skipped` counts. |
| K8 | **`padctl capture arm`.** `padctl capture arm`, then `padctl capture get`. Then `padctl capture clear` and `padctl capture get`. | `a capture is armed for the next plug-in`, and the log of K6 still prints. The OLED shows `REC next`. After the clear: `no capture on the pad`, no `armed` line, the OLED shows the profile name. |
| K9 | **The Switch Pro, as before.** Unplug. Hold B1 + L3, plug the pad into the Switch. Play about 30 s. Then `padctl capture get --out k9.txt` on the PC. | As stage 1 (C2 to C4): the enumeration, `80 0x`, the subcommands with their `0x21` replies in full, 4 `0x30` reports after each reset, then `skipped` counts. The `21 21` subcommands are each in full (their counters differ). |
| K10 | **Learn never arms.** `padctl capture arm`. Unplug. Hold R3 + L3, plug it in. Then plug in again with no key held, into the PC. | Learn mode: no `REC`. The next plug-in in a game mode: `REC`, the marker is gone after it. `padctl capture clear` at the end. |
| K11 | Set the default mode back as at K1 (menu, Default mode, Save). `mise run pad:crash`. `mise run pad:get`. | No crash record. The settings are the same as at K1. |

### When it fails: what to read

- **`REC` does not show with a boot key:** L3b was held, not L3; or two
  boot keys were held (then the default mode, with a capture).
- **`# stopped: full` in a few seconds:** a stream that the filter does
  not know. Write down the `in` lines that repeat (the endpoint and the
  first byte).
- **`REC next` stays after a plug-in:** that boot was a restart, a
  crash or learn mode; the marker waits for the next plug-in.
- **`made with the xsm3 build: keep it private`:** the log is of the
  `xsm3` build. Do not share it.

### Results

Not yet run.

### Results (2026-11-11, host-port build `b934c57`)

| Step | Result |
|---|---|
| K1 | Pass. The settings are the same after the flash. The stage 1 log still reads (1710 entries). |
| K2 | Pass. XInput on the PC (B2 + L3): `REC`, then `REC saved`. The next capture erased its log (only the last capture stays). |
| K4 | Pass. HID on the PC (Linux): the whole enumeration, `SET_IDLE`, the report descriptor; 2 input reports (HID sends on a change only). |
| K5 | Pass. The menu arm: `Armed`, `REC next`; `padctl capture get` says armed and still prints the last log. Finding: after the menu's Save of the default mode, the pad still had `unsaved: global`; a second Save cleared it. To find. |
| K6, K7 | Pass. Switch 2 Pro on the Switch 2: the enumeration, every bulk command on `02` and its reply on `82` in full, 4 input reports in full, 7499 counted, 13 repeated OUT packets on `01` counted. 2527 bytes for 30 s. The marker was gone after the arm. The log holds the console's pairing data: it stays on the owner's PC. |
| K8 | Pass. `padctl capture arm`: armed, the last log still prints, `REC next`. `capture clear` erases the log and the marker. |
| K9 | Pass, as stage 1. Switch Pro on the Switch 1 (B1 + L3): the `0x21` replies in full, 686 `0x30` reports counted. The log is full at 12 s: the Switch sent `21 21` 489 times (each with a new counter, so each in full). The fix is a real `21 21` reply (stage 2). |
| K10 | Pass. Learn mode (R3 + L3) does not arm and shows `REC next`; the next plug-in records (78 entries) and removes the marker. Finding: while a capture records, `padctl capture get` says `no capture on the pad`; it must say that a capture is recording. |
| K11 | Pass. The default mode is XInput++ again, saved; the settings are the same as at K1; no crash record. |

**After the round (builder, 2026-11-11):**

- **K10, fixed in `9ca3594`.** `CaptureData` has field 4,
  `recording`: the entries of this boot's capture while it is not
  saved yet. `padctl capture get` then says `a capture is recording: N
  entries; it is not saved yet`.
- **K5, not found in the code.** A host test runs the owner's keys
  (Default mode, Switch 2 Pro, Save; Maintenance, Capture, Start; Back,
  Home) through the menu and the save: nothing stays unsaved. After a
  save that writes, `Config::saved` makes the RAM globals the copy of
  the flash, and none of these keys edits the globals after the Save.
  So the first Save did not write: its press did not reach the save, or
  the write failed (the banner then says `Save` / `failed`). The mini
  round below finds which.

### Mini round: the capture state and the menu's Save (build after `9ca3594`)

The default UF2. The gamepadii session must not be on the pad (a
host's `Apply` also edits the globals). M2 and M3 write the settings:
the owner's OK.

| Step | What to do | What to expect |
|---|---|---|
| M1 | `padctl capture arm`. Unplug, plug into the PC (no key held). Before `REC saved` shows: `padctl capture get`. After it: `padctl capture get` again. `padctl capture clear`. | First: `a capture is recording: N entries; it is not saved yet …`, no `no capture` line. Then the log prints, with no `recording` line. |
| M2 | Menu: Default mode, Switch 2 Pro, Start. Then Save, and read the banner. At once: `padctl status`. | The banner says `Save` / `done`. `padctl status` shows no `unsaved` flag. If the banner says `failed`, or no banner shows, write it down: that is the K5 cause. |
| M3 | Menu: Maintenance, Capture, Start. Back, Home. `padctl status`. Then Default mode, XInput++, Save. `padctl capture clear`. | No `unsaved` flag after the arm. The default mode is XInput++ again, saved. |

Results (2026-11-11, build `ec78056`):

| Step | Result |
|---|---|
| M1 | Pass. While the capture records: `a capture is recording: 55 entries; it is not saved yet …`. After the save: the log (161 entries, `stopped: time`), no `recording` line. |
| M2 | Pass. The banner said `Save` / `done`; `padctl status` at once: no `unsaved` flag; the default mode Switch 2 Pro, saved. |
| M3 | Pass. After the arm: no `unsaved` flag. The default mode is XInput++ again, saved; the settings are the same as before the round. |

The K5 finding did not occur again. gamepadii sent no write during K5. The cause stays unknown; the likely cause is a Save press that did not reach the save. If it occurs again: read the banner and run `padctl status` at once.

## The capture round, stage 2 (to do)

What it tests: the capture proxy, stage 2
([M6 plan](m6-plan.md#stage-2-the-proxy-owner-2026-11-11-built-not-tested-on-the-s16),
[configuration §7.2.3](design/configuration.md#723-the-capture-log-2026-11-11)).
The S16 on a Switch 1 passes each report between the Switch and a
Switch Pro device on its host port, and logs both sides on one clock.
Two goals:

- **(a)** The genuine Pro Controller's reply to `21 21` (the MCU
  configuration). The S16 now sends a provisional reply (joycontrol's:
  `a0 21 01 00 ff 00 08 00 1b 01`, zeros, `c8` at byte 48). The round
  compares it with the genuine reply.
- **(b)** What a real Switch sends to the 8BitDo USB Adapter 2, in
  which order and with which times, and what the adapter answers (it
  does not answer `80 02` on the S16's own host: O6).

**Writes need the owner's OK:** T5 and T11 (`added`, saved), and
`padctl capture clear`. The capture writes only its own flash area.

**The dongle steps (T8, T9) need the heads-up** to the
8bitdo-switch-investigation session before the round (the manager
sends it).

**The logs are private.** A proxy log has the controller's Bluetooth
address and the console's (the Switch sends its address in `01 04`).
Keep the files in `~/.local/share/picopadii/captures/`, not in the
repository. `padctl capture get` says `keep it private` for a proxy
log.

### Before the round (host)

- `mise run check:changed`, `mise run firmware`, `mise run uf2:host-port`.
- `mise run pad:crash`, `mise run pad:get` (keep the output).
- The gamepadii session is not in a live test on the pad.
- A Switch 1 on its Home screen, with "Pro Controller Wired
  Communication" on (System Settings, Controllers and Sensors).
- The genuine wired Switch Pro Controller with its USB cable. The
  8BitDo USB Adapter 2 with a controller that is linked to it.
- **The key:** L3 is the key above X (B3), not L3b.

### Steps

| Step | What to do | What to expect |
|---|---|---|
| T1 | Flash `pad-rp-rp2040-m1-host-port.uf2`. `mise run pad:hello`, `mise run pad:get`. | The settings are the same as before the flash; `added` is `off`. |
| T2 | **The Switch Pro as before, on the Switch** (no capture). Unplug. Hold B1, plug the pad into the Switch 1. Press keys in the controller menu; open a game for 1 minute. | The Switch takes the pad as a Pro Controller; each key works; the pad plays as before. |
| T3 | **The Switch Pro on the PC** (no capture). Unplug. Hold B1, plug the pad into the PC. A gamepad test (`jstest` or Steam) for 30 s. Then plug in again with no key. | The PC sees a Pro Controller; the keys and the sticks work. The next plug-in is the default mode. |
| T4 | **The S16 alone, with the provisional reply** (stage 1). Unplug. Hold B1 + L3, plug the pad into the Switch 1. Play about 30 s. Plug the pad into the PC. `padctl capture get --out t4.txt`. | `REC`, then `REC saved N`. The header: `# stopped: time` (not `full` at 12 s as in K9). Count the `2121` lines on `out 01`: a few, not hundreds. If the Switch still repeats `21 21` each 16 ms, write down the count: the provisional reply is wrong. |
| T5 | `mise run pad:set added=relay` (a save: the owner's OK). | The pad restarts as a Switch Pro (the relay boot). `added` is `relay`. |
| T6 | **(a) The genuine Pro Controller.** Unplug the pad. Plug the Pro Controller into the pad's host port. Hold L3 and plug the pad into the Switch 1. Release L3 when the screen shows. Play about 30 s with the Pro Controller (sticks, buttons, the controller menu's rumble). | The OLED shows `REC N`. Within about 2 s the Switch shows a Pro Controller; the Pro Controller's player light 1 comes on and its buttons work on the Switch. Then `REC saved N` (or `REC full N`). |
| T7 | Plug the pad into the PC (no key: a relay boot, no capture). `padctl capture get --out t6.txt`. | The line `# the capture proxy: …`. The order: `h-event attach`, the `h-setup` lines of the enumeration with the `h-in 80` descriptors, the strings (`h-setup 00 8 800601030904…`), then `event attach` of the device side and the Switch's enumeration. Then each `out 01 …` of the Switch with its `h-out 01 …` a few ms later, and each `h-in 81 …` with its `in 81 …`. **The key line:** the `h-in 81 64 21…` after the `h-out 01 49 01..…2121`: bytes 13 to 48 are the genuine reply. Compare them with `a0 21 01 00 ff 00 08 00 1b 01 … c8`. Count the `2121` OUT lines. |
| T8 | **(b) The Adapter 2** (the heads-up sent). Unplug the pad. Plug the Adapter 2 into the pad's host port, its controller on and linked. Hold L3 and plug the pad into the Switch 1. Wait 30 s; press buttons on the controller. | `REC N`. The device side starts within 10 s even with no device. Write down: does the Switch take the controller? Does it play? `REC saved N` at the end. |
| T9 | `padctl capture get --out t8.txt` on the PC. | What to look for: (1) the adapter's descriptors (`h-in 80` after the device descriptor SETUP) against the Pro Controller's in `t6.txt`; (2) the string reads: bytes, or `h-event stall` / `abort`; (3) the times from `h-event attach` to the first `h-out`; (4) for each of the Switch's `80 01`, `80 02`, `03 30`, `02`, …: the adapter's `h-in` reply and its delay; (5) the first `h-in 81 64 30…` (a full report) and its time; (6) each `h-event detach` and the new enumeration after it. |
| T10 | Optional (item 5 of the list): T8 and T9 again with the controller off at the plug-in; turn it on after `REC` shows. `--out t10.txt`. | As T8. The log shows when the adapter starts to answer. |
| T11 | `mise run pad:set added=off` (a save: the owner's OK). `mise run pad:crash`. Flash the default UF2 if the round ends there. `mise run pad:get`. | No crash record. The settings are the same as at T1. |

### Results so far (2026-11-12, host-port build `8af8d66`)

| Step | Result |
|---|---|
| T1 | Pass. The settings are the same after the flash; `added` off. |
| T2, T3 | Pass. The Switch Pro without a capture works on the Switch 1 and on the PC. |
| T4 | Pass. With the provisional `21 21` reply (`a0 21 01 00 ff 00 08 00 1b 01`), the Switch sent `21 21` once and went on (`30 01`, the rumble reports). The log stopped by time at 30.9 s, not full (K9: full at 12 s, 489 × `21 21`). The reply stays provisional until T6. |
| T5 | Done. `added` = `relay`, saved. |
| T6 | Not done. On the dock's USB port, the S16 turned off when the genuine Pro Controller (on its host port) came on: no crash record, no saved log. On the PC the same set stayed on (the PC test below). Cause: the dock port's power, most likely. Next: a powered USB hub. |
| — | **The PC test** (relay boot, no capture): the genuine Pro streams on the host port (75/s, no gap over 50 ms). After a replug it did not enumerate (timeouts) until a button press (L+R): a Pro Controller that sleeps on USB does not answer before a press. |
| — | **The Adapter 2 on the PC** (relay boot, the S16's own handshake): it streams (155/s, no gap over 50 ms) after a sync on both the adapter and the controller. With no linked controller it answers no string read and no `80 02` (`stopped: no-reply, at USB command 80 02`). A replug without a sync does not link again. |
| T8 | Done; the relay screen did not show `REC` (a finding), but the log ran (205 entries, stopped by time at 38.5 s). The owner pressed sync on both, twice. (1) With no link: the adapter answers the enumeration and strings 1–3 (wLength 0x40), sends `81 01` by itself, and takes no OUT report (each `h-out` ends with `abort`). The Switch does not reset it; it waits. (2) After the first sync (20.6 s) the adapter detaches and attaches again (27.3 s); then `81 01`, the Switch's `80 02` → `81 02`, `03 30`, `02`, `08 00`, the SPI reads: the stream runs. (3) After the second sync the adapter detached again; the proxy does not pass a host-port detach to the Switch, so the Switch sent no new handshake: steady LEDs, no input. |

Findings for the next build: the proxy passes a host-port detach to the Switch (the device side leaves the bus and comes back); `REC` on the relay screen; the S16's own handshake waits for a device that does not answer yet (a sleeping Pro, an adapter with no link) with no reset storm, and the OLED says so.

- The proxy passes a host-port detach to the Switch: fixed in `b8ce276` (the device side leaves the bus and comes back with the device; the relay boot keeps its device side).
- `REC` on the relay screen: fixed in `b8ce276` (the note in the product's place).
- The S16's own handshake waits for a device that does not answer yet: fixed in `b930cc8` (the state `waiting`, code 11) and `b8ce276` (the wait, the enumeration's tries each 2 s after a timeout, `Wait for link` and `Press a button` on the OLED).
- To test: [the stage 2 fixes round](#the-stage-2-fixes-round-to-do).

### When it fails: what to read

- **No `REC` in T6 or T8:** L3b was held, not L3; or `added` is not
  `relay` (`mise run pad:get`).
- **No `# the capture proxy` line:** the build is not the host-port
  build, or `added` was not `relay` at the plug-in.
- **The Switch shows nothing for 10 s, then the pad:** the host port
  had no configured device. The log's `h-` lines show where the
  enumeration stopped.
- **The Switch takes the genuine Pro Controller in T6 but no button
  works:** look for `h-in 81 64 30…` lines (the device streams) and
  `in 81 64 30…` lines after them (the pad passes them). Write down
  the counts on the defmt log (`proxy: … lost`) if a probe is on.
- **`# stopped: full` early:** the rumble reports fill the log (each
  has a new counter, on both sides). The start of the log is the
  point; write down the time of the last entry.

## The stage 2 fixes round (to do)

What it tests: the three fixes of 2026-11-12 (decisions 2026-11-12)
for the findings of the stage 2 round:

- **The proxy passes a host-port detach to the Switch**: the device
  side leaves the bus and comes back with the device
  ([M6 plan](m6-plan.md#stage-2-the-proxy-owner-2026-11-11-built-not-tested-on-the-s16)).
- **`REC` on the relay screen**: the capture's mark in the product's
  place ([screen §6.8.9](design/screen.md#689-the-added-controller-built-2026-11-08-not-tested-on-the-s16)).
- **The Switch host waits for a device that does not answer yet**: the
  state `waiting`, no reset storm; the enumeration of a sleeping Pro
  Controller tries again each 2 s with no stop
  ([rust stack §10.3.2](design/rust-stack.md#1032-the-switch-host-m6-part-3-step-1-2026-11-07)).

**Writes need the owner's OK:** `pad:set` (R1, R9). **The dongle
steps (R4, R8) need the heads-up** to the 8bitdo-switch-investigation
session. **The logs are private** (as in the stage 2 round).

### Before the round (host)

- `mise run check:changed`, `mise run firmware`, `mise run uf2:host-port`.
- `mise run pad:crash`, `mise run pad:get` (keep the output).
- The gamepadii session is not in a live test on the pad.
- A Switch 1 on its Home screen, "Pro Controller Wired Communication"
  on. A **powered USB hub** for the Switch side (T6: the dock's port
  did not give the power for the S16 and the genuine Pro Controller).
- The genuine wired Pro Controller, the 8BitDo USB Adapter 2 and its
  controller.

### Steps

| Step | What to do | What to expect |
|---|---|---|
| R1 | Flash `pad-rp-rp2040-m1-host-port.uf2`. `mise run pad:hello`, `mise run pad:get`. If `added` is not `relay`: `mise run pad:set added=relay` (the owner's OK). | The settings are the same as before the flash. |
| R2 | **T6 again, with the powered hub.** The pad on the hub, the hub on the Switch 1. The genuine Pro Controller on the pad's host port. Hold L3 and plug the hub's cable into the pad. Play about 30 s (sticks, buttons, the controller menu's rumble). | The relay screen shows `REC N` under the live view (not the product), then `REC saved N`. The Switch takes the Pro Controller; player light 1; the buttons work. The S16 stays on. |
| R3 | Plug the pad into the PC (no key). `padctl capture get --out r2.txt`. | **The key line:** the `h-in 81 64 21…` after the `h-out 01 … 2121`: bytes 13 to 48 are the genuine reply. Compare them with the provisional `a0 21 01 00 ff 00 08 00 1b 01 … c8`. |
| R4 | **T8 again, two syncs** (the heads-up sent). The Adapter 2 on the host port, its controller not linked. Hold L3 and plug the pad into the Switch 1. Sync the controller and the adapter. Play 10 s. Sync again. Play 10 s. | `REC N` on the relay screen. After each sync: the Switch shows a controller that connects again (the player lights blink, then light 1), and the buttons work. **The second sync works too.** |
| R5 | `padctl capture get --out r4.txt` on the PC. | For each sync: `h-event detach`, then `event detach` (the device side leaves), the new enumeration (`h-event attach`, `h-setup` lines), then `event attach`, `event reset` and the Switch's enumeration, and a new handshake (`out 01 2 8001` … `8002`, `0330`). At least 0.5 s between `event detach` and `event attach`. |
| R6 | **The sleeping Pro Controller** (relay boot, no capture, on the PC). Unplug. Plug the pad into the PC with no key. Plug the genuine Pro Controller into the host port with no button press. Wait 10 s. Then press a button. `mise run pad:host` before and after the press. | Before the press: the relay screen says `Press a button`; the Controller → Device page says `Press a button`; `pad:host` shows the failed tries, one each 2 s, and no stop. After the press: it enumerates and streams (`streaming`); the relay screen shows the live view. |
| R7 | **The Adapter 2 on the S16's own handshake** (relay, no capture, on the PC; the heads-up sent). Plug the Adapter 2 into the host port, its controller not linked. Wait 15 s. `mise run pad:host-watch` in a second terminal. Then sync. | Before the sync: `switch: waiting: the device does not answer yet (a try each 1 s), at …`, attempts 1, no new enumeration in the attach trace and no bus reset; the relay screen says `Wait for link`. After the sync: the adapter detaches and attaches; `switch: streaming`, about 155/s. |
| R8 | The same as R7, sync a second time. | The adapter detaches and attaches again; it streams again. |
| R9 | If the round ends there: `mise run pad:set added=off` (the owner's OK). `mise run pad:crash`. Flash the default UF2. `mise run pad:get`. | No crash record. The settings are the same as at R1. |

### Results so far (2026-11-12, host-port build `dc0b87f`)

| Step | Result |
|---|---|
| R1 | Pass. The settings are the same after the flash; `added` is `relay`. |
| R2, R3 | Not needed (owner, 2026-11-12). The wired genuine Pro was only a reference for the Switch's traffic. The Adapter 2 gave a real device's `21 21` reply (R4); it has the provisional reply's layout. The main case is the Pro over Bluetooth on the Adapter 2. |
| R4 | Pass for the first sync, on the dock. `REC` showed on the relay screen, then `REC saved`. The Switch configured the S16 8 s after the boot (the dock); the adapter, not linked, refused the first handshake. The sync at 16 s: `h-event detach`, then `event detach` 1 ms later. The adapter came back 13 s later; the Switch enumerated the S16 again and ran the full handshake; about 130 reports a second. At 38.4 s the Switch sent `21 21`; **the adapter answered `a0 21 01 00 ff 00 03 00 05 01 … 5c`** (the provisional reply: `… 08 00 1b 01 … c8`; the same layout, other version bytes and checksum). The second sync was not done: the capture had stopped (`stopped: time`, 30 s after the first configuration). Fix: a proxy capture now counts the 30 s from the last configuration. On the PC the S16 came on the bus a few seconds after the plug-in (the proxy waits for the host-port device first); the capture ran (102 entries), no crash record. |
| R4 again | Pass, on the dock, build `d0dda0c` (the 30 s from the last configuration). Both syncs worked: the Switch took the controller again each time, and the buttons worked. The Switch configured the S16 three times (0.8 s, 10.3 s, 28.5 s). Each time the adapter left (1.1 s, 20.0 s), the S16 left 1 ms later, and both came back (9.3 s, 27.5 s). After each return the Switch did a new handshake (`8005`, `8001`, `8002`, `8004`). The adapter's `21 21` reply was the same both times. The log got full at 45.4 s (32 KB, 8 entries lost), mostly from 331 rumble reports. No crash record. |
| R5 | Pass for the first sync (the R4 log): `h-event detach`, `event detach`, the new enumeration, `event attach` 13.5 s later, the Switch's enumeration and a new handshake (`8002`, `0330`). |
| R6 | Pass. The genuine Pro was awake: enumerated 0.2 s after the plug-in, 63 reports a second. The slow retry also ran: after the flash a device on the host port did not answer; the S16 tried each 2 to 3 s for about 40 minutes (927 tries, no stop) and connected at once when it answered. |
| R7 | Pass. The Adapter 2 with no link: "Wait for link", no new enumeration failure. After the sync: a detach, an attach 2 s later, the handshake at the first attempt with no resend, 135 reports a second, no gap over 50 ms. 86 IN packets with a bad CRC since the boot (the noisy link, not explained). |
| R8 | Pass. The second sync: a detach and an attach, the handshake at the first attempt, 139 reports a second. The owner felt the two pulses of the connection (the rumble twice). |
| R9 | Done. `added=off` (the owner's OK), no crash record, the default UF2 (`7cb3249`). The settings are the same as at R1, except `added` (now off, its default). R2 and R3 are not needed. |

### When it fails: what to read

- **No `event detach` after the `h-event detach` (R5):** the build is
  not the host-port build, or the proxy did not run (no `# the capture
  proxy` line).
- **The Switch does not take the controller after a sync (R4):** look
  at the time between `event detach` and `event attach`, and at the
  Switch's lines after `event attach` (`setup …`, `out 01 …`).
- **`stopped` in R7 in place of `waiting`:** write down the step; a
  stop after `80 02` is the old rule (a device that answered `80 02`).
- **No `Press a button` in R6:** the enumeration did not time out
  (another failure); write down the failure in `pad:host`.

## The host-port gates round (to do)

**Before the round: a play test** (owner, 2026-11-12, host-port build
`68ccd91`, relay boot on the Switch 1 dock). The genuine Pro over
Bluetooth on the 8BitDo USB Adapter 2, on the S16's host port, then the
Adapter 2 directly on the dock. Super Mario World, Yoshi's Island 2 and 3
(levels the owner knows well). Both played fine; the relay felt maybe
one or two frames later, not sure. The wired genuine Pro on the dock
still felt the best. The relay delay measure (D1 to D5) gives the number.

What it decides: whether the `host-port` feature goes into the default
build. The owner's decision of 2026-11-07
([decisions](decisions.md#2026-11-07), "The host port goes into the
default build") names six gates. This round measures gates 1 to 5 on
the PC, each time the default build against the host-port build of the
same commit, and the relay's added delay for the owner's Super Mario
All-Stars test. Gate 6 (132 MHz) is in the build; its open checks are
at the end.

What changed for it (2026-11-12):

- **Four timing builds** (`mise run uf2:host-port-gates`):
  `pad-rp-rp2040-m1-inject.uf2` and `-lights-time.uf2` (the default
  build's), `pad-rp-rp2040-m1-host-port-inject.uf2` and
  `-host-port-lights-time.uf2` (the same features with `host-port`).
  `mise run uf2` builds them too.
- **The lights-time bar shows the rates**: `a/b l/o` (2026-11-12: short, so it does not scroll; was `LED a/bus l/oHz`), and `*` at the end with unsaved changes (2026-11-12: the floppy icon hid the numbers). `a` and
  `b` are the lights' frame time as before (the most µs in the last
  second, since the boot); `l` is the lights' frames in the last second
  (40 at the normal 25 ms; more with turbo or a fast effect), `o` the
  OLED's (50 at 20 ms).
- **Gate 4, the way off**: `added` at off stops the host port. The host
  task does not take PIO0; no line sample, no frame clock. Off to merge
  or relay starts it with no restart; merge or relay to off restarts the
  pad in the same mode
  ([rust stack §10.3.3](design/rust-stack.md#1033-the-relay-m6-part-3-step-2a-2026-11-08)).
  So the port needs `added` at merge or relay in this round. Merge runs
  the port and the Switch handshake with no relay: the pad stays in
  XInput.
- **The relay delay**: `mise run pad:host-delay [reset]` (and `pad:host`)
  shows, for each copy of the controller's report, the time from its
  arrival on the host port to the IN endpoint (`to endpoint`) and to
  the PC's read (`to host`): copies, mean, p50, p99, max, and the
  buckets in µs. By design `to host` is 0 to 8 ms (the S16's Switch Pro
  endpoint has `bInterval` 8), about 4 ms in the mean.

**Sizes** (RP2040, release, `arm-none-eabi-size`, against `main`
`68ccd91`):

| Build | Flash (text) | RAM (bss) |
|---|---|---|
| default | 546,520 (+92) | 177,686 (+0) |
| host-port | 609,384 (+1,600) | 182,874 (+344) |

The host-port build is 62,864 bytes of flash and 5,188 bytes of RAM
over the default build. Core 1's largest frame does not change
(`mise run firmware`).

**Writes.** The steps set `added` with `pad:set --no-save`: RAM only, no
flash write (a flash or a power cycle loses it). Ask the owner first all
the same, as for every `pad:set`. Only S2 saves (`added=merge` for the
day, then `off` again): the owner's OK for each. **Never save on the
pad in this round** (the menu's Save, the unsaved prompt): it writes
the RAM `added` to the flash. The first run ended with `added=merge`
saved that way (owner, 2026-11-12).

**No wired genuine Pro** (owner, 2026-11-12): it charges over the cable
and draws too much power. The steps use the 8BitDo Pro 3 receiver, and
the 8BitDo USB Adapter 2 with the Pro over Bluetooth.

**The 8BitDo steps (A7 to A9, B4, B5, D1 to D5, S1) need the heads-up** to the
8bitdo-switch-investigation session (the Pro 3 receiver and the Adapter 2 are dongles).

### Before the round (host)

- `mise run check:changed`, `mise run firmware`,
  `mise run uf2:host-port-gates`, `mise run uf2:default`,
  `mise run uf2:host-port`.
- `mise run host:usbmon` (once for this boot of the PC).
- `cargo build -q -p padctl` (G2 times `target/debug/padctl`, not
  `cargo run`).
- `mise run pad:crash`, `mise run pad:get` (keep the output).
- The gamepadii session is not in a live test on the pad.
- On the desk: a USB keyboard, the 8BitDo Pro 3 with its receiver, the
  8BitDo USB Adapter 2 and the genuine Pro linked to it over Bluetooth. The S16 on the PC directly
  (no hub).
- Each `hwtest` below: `mise run hwtest LABEL --measure --skip keys
  --duration 60`. It resets the measure stats, captures usbmon for 60 s
  (about 3000 injected presses) and reads the stats. Write down from its
  report: the input pass mean and max, the injected presses' p50 and
  p99 (queued to taken), and the usbmon gaps over 1.5 ms.

### Steps

Gate 1 (core 0's input latency) and gate 3 (no cost with an empty
port), with the inject builds, in XInput (no key at plug-in):

| Step | What to do | What to expect |
|---|---|---|
| A1 | Flash `pad-rp-rp2040-m1-inject.uf2`. Nothing on the host port. `hwtest gates-default-inject`. | The baseline. As in M3 T2: pass mean about 6.5 µs, max under 300 µs; injected p50 about 0.6 ms, p99 under 1.8 ms; no gap over 1.5 ms. |
| A2 | The USB keyboard on the host port (the default build has no port). `hwtest gates-default-inject-kbd`. | The same as A1: the port is not wired in this build. |
| A3 | Flash `pad-rp-rp2040-m1-host-port-inject.uf2`. Nothing on the host port. `added` is off (saved). `mise run pad:host`. Then `hwtest gates-hp-inject-off`. | **Gate 4.** `pad:host`: `attached: no`, no attach, no `longest gap` and no `core 1 wait` line (no frame since the boot). The numbers as A1. |
| A4 | The keyboard on the host port. Wait 5 s. `mise run pad:host`. | **Gate 4.** Still no attach: the port is off. |
| A5 | Keyboard out. `mise run pad:set --no-save added=merge`. Wait 2 s. `mise run pad:host`. Then `hwtest gates-hp-inject-empty`. | **Gate 3.** No restart (the PC sees no re-plug). `pad:host`: no attach, no `longest gap` and no `core 1 wait` (the frame clock runs only with a device). The numbers as A1 (p50 ±0.1 ms, p99 at most +0.25 ms, pass max at most +50 µs). |
| A6 | The keyboard on the host port. `mise run pad:host` (it enumerates). `hwtest gates-hp-inject-kbd`. Press no key on the keyboard. | **Gate 1.** The keyboard enumerated. The numbers as A1. |
| A7 | Keyboard out. The Pro 3 receiver on the host port, the Pro 3 on and linked. `mise run pad:host`: `switch: streaming`, about 83/s. `hwtest gates-hp-inject-pro`. Move both sticks now and then. | **Gate 1.** The numbers as A1: no new tail (p99 and the pass max as A1). |
| A8 | `mise run pad:set --no-save added=off`. | **Gate 4.** The pad restarts in XInput (the PC sees a re-plug) within 2 s. `pad:host`: no attach, no `longest gap`, although the receiver is still on the port. The Controller → Device page shows no device. |
| A9 | The Controller menu (Fn held 3 s, Controller, Mode): pick Merge. Leave the menu. `mise run pad:host` after 2 s. Then the menu again: pick Off. | **Gate 4 from the menu.** Merge: no restart; the receiver enumerates and streams. Off: the pad restarts in XInput; `pad:host` shows no attach again. |

Gate 2 (core 1), with the lights-time builds, in XInput. The profile
uses the effect it has (write it down); press no key during a reading:

| Step | What to do | What to expect |
|---|---|---|
| B1 | Flash `pad-rp-rp2040-m1-lights-time.uf2`. Read the profile bar for 10 s. | The baseline: `a/b 40/50` (write down `a`, `b`, both rates). |
| B2 | Run `bash -c 'TIMEFORMAT=%R; for i in {1..10}; do time target/debug/padctl get global > /dev/null; done'`. | Ten times in seconds. Write down the largest. |
| B3 | Flash `pad-rp-rp2040-m1-host-port-lights-time.uf2`. `mise run pad:set --no-save added=merge`. Nothing on the port. Read the bar for 10 s. | As B1: the rates 40/50, `a` within 10 % of B1. |
| B4 | The Pro 3 receiver on the host port (`streaming` in `pad:host`). Read the bar for 10 s while you move the sticks. | **Gate 2.** The rates 40/50 Hz; `a` within 10 % of B1. |
| B5 | The Pro 3 still streams: the B2 loop again. Then `mise run pad:host`. | **Gate 2.** Each time at most twice B2's largest, none over 0.5 s; no `padctl: HostPort` timeout. Write down `core 1 wait` and `places` (earlier rounds: about 17 to 18 ms). |

The relay delay, with the host-port build (`pad-rp-rp2040-m1-host-port.uf2`),
on the PC (Linux reads the Switch Pro endpoint each 8 ms, as the Switch):

| Step | What to do | What to expect |
|---|---|---|
| D1 | Flash `pad-rp-rp2040-m1-host-port.uf2`. The Pro 3 receiver on the host port, the Pro 3 on and linked. `mise run pad:set --no-save added=relay`. | The pad restarts as a Switch Pro (the relay boot); the relay screen shows the live view. `pad:host`: `relay: active, fresh: copies`. |
| D2 | `mise run pad:host-delay reset`. Move both sticks and press buttons for 60 s (`evtest` on the S16's Pro Controller device, or a game). `mise run pad:host-delay`. | About 83 copies a second (about 5000). **To endpoint:** p50 ≤ 250 µs, max under 8 ms. **To host:** mean about 4 ms (2 to 6 ms), p99 ≤ 8 ms, max under 16 ms. Write down every line. |
| D3 | `mise run pad:host-delay reset`. Leave the Pro 3 untouched for 60 s. `mise run pad:host-delay`. | The same distribution: the controller streams with no input too. |
| D4 | Unplug the S16 (the RAM `added` goes). Plug it in again. The Adapter 2 on the host port in place of the receiver, the genuine Pro linked to it over Bluetooth. `mise run pad:set --no-save added=relay`. Then D2 again. | About 135 to 155 copies a second. The same limits as D2; to endpoint can wait for the IN buffer (the Adapter 2 is faster than 8 ms). |
| D5 | `mise run pad:set --no-save added=off`. | The pad restarts in XInput (its mode before the relay). `pad:host`: no attach, although the Adapter 2 is on the port (the port is off, and no session was carried). |

Gate 5 (the soak), with the host-port build:

| Step | What to do | What to expect |
|---|---|---|
| S1 | The Pro 3 receiver on the port, the Pro 3 on. `mise run pad:set --no-save added=merge`. Leave it streaming for 1 hour; play or move it now and then. Then `mise run pad:host` and `mise run pad:crash`. | `switch: streaming`; the attaches are still 1; no crash record. |
| S2 | The owner's OK: `mise run pad:set added=merge` (a save: the port then runs at each plug-in). Nothing on the port. A day of normal play on the host-port build. Then `mise run pad:crash`, and with the OK `mise run pad:set added=off`. | No crash record. |
| S3 | `mise run pad:crash`. Flash the default UF2 (`pad-rp-rp2040-m1.uf2`). `mise run pad:get`. | No crash record. The settings as before the round. |

### Pass criteria (the decision's gates)

1. **Gate 1:** A5, A6 and A7 against A1 in the same session: the pass
   mean within 1 µs, the pass max at most +50 µs, injected p50 within
   0.1 ms, p99 at most +0.25 ms, no usbmon gap over 1.5 ms that A1 does
   not have.
2. **Gate 2:** B3 to B5: the LED and OLED rates as B1 (40 and 50 Hz at
   the normal frames), the frame time `a` within 10 % of B1, and every
   `padctl get` within twice B2's largest, none over 0.5 s.
3. **Gate 3:** A5: no `longest gap` with an empty port (no frame clock),
   and the numbers of A1.
4. **Gate 4:** A3, A4, A8, A9: with off no attach, no frame, no `core 1
   wait`; merge starts the port with no restart; off restarts the pad.
5. **Gate 5:** S1 and S2 with no crash record.
6. **The relay delay** is a number for the owner, not a gate: D2 and D4
   give the delay that the relay adds. The design's figure: about 4 ms
   in the mean, 8 ms at most with a free buffer.

### Results (2026-11-12, `f7ebffe` and `c8d93d9`, on the PC, plain XInput for one boot)

**A measure bug:** the pass mean goes as a u16 of ns
(`pad-core/src/latency.rs`, page 0), so it stops at 65.53 µs. The
passes in 60 s give the loop's speed in its place.

| Step | Build, port | Passes in 60 s (µs a loop) | Pass mean, max | Injected p50 / p99 / max | Result |
|---|---|---|---|---|---|
| A1 | default inject, empty | 396,522 (151) | ≥65.5 µs (the cap), 872 µs | 0.96 / 1.73 / 2.01 ms | The baseline. |
| A2 | default inject, keyboard (not wired) | 396,575 (151) | ≥65.5, 901 µs | 0.96 / 1.79 / 2.45 ms | Pass. |
| A3, A4 | host-port inject, off, keyboard on the port | 892,551 (67) | 33.2, 667 µs | 0.77 / 1.54 / 1.90 ms | Pass (gate 4): no attach. The loop is twice as fast as the default build's. |
| A5 | host-port inject, merge, empty | 469,155 (128) | 65.2, 821 µs | 0.90 / 1.73 / 1.98 ms | Pass against A1; against A3 the empty port costs half of core 0's speed. |
| A6 | host-port inject, merge, keyboard | 169,462 (354) | ≥65.5, 843 µs | 1.09 / 1.86 / 2.09 ms | **Fail:** p50 +0.13 ms. Core 1 wait 90.6 ms. |
| A7 | host-port inject, merge, genuine Pro streaming | 193,984 (309) | ≥65.5, 977 µs | 1.09 / 1.92 / 2.16 ms | **Fail:** p50 +0.13 ms, pass max +105 µs. Longest frame gap 28 ms. |
| A8 | `added=off`, the Pro on the port | | | | Pass: a restart in XInput, no attach. |
| A9 | the menu: Merge, then Off | | | | Pass: Merge with no restart, the Pro enumerated; Off restarted. **Finding:** the Pro's handshake stopped at subcommand 03 (no reply): the Pro stayed powered through A8's restart. |
| B1, B2 | default lights-time | | | | `890/1711 41/51`. `padctl get`: 34 to 49 ms. |
| B3 | host-port lights-time, merge, empty | | | | **Fail:** `1400/2060 41/51`: the frame time +57 %. The rates hold. |
| B4 | the same, the genuine Pro on the port | | | | **Fail:** the Pro does not enumerate: 23 failed tries (setup stage, no answer), longest frame gap 55.9 ms; the OLED blinks the merge mark. |
| B5 | the same, while the Pro fails | | | | `padctl get`: 34 to 47 ms. Pass. No crash record. |
| B4 again | host-port lights-time, merge, the **Pro 3 receiver** streaming | | | | **Fail:** `1800/2601 41/51`: the frame time twice B1's; the rates hold. The receiver enumerated at once; longest frame gap 1.77 ms. So the genuine Pro's B4 failure was mostly the Pro (it charges over the cable). |
| B5 again | the same | | | | `padctl get`: 35 to 45 ms. Pass. Core 1 wait 57 ms. |
| A7 again | host-port inject, merge, the Pro 3 receiver | 200,115 (300) | ≥65.5, 973 µs | 1.09 / 1.86 / 2.21 ms | **Fail**, as with the genuine Pro: the load on core 1, not the device. Core 1 wait 100 ms; one detach in the test. |
| D1 | host-port, relay, the Pro 3 receiver | | | | Pass: a relay boot, fresh copies. |
| D2 | the same, sticks moving | | | | 2,068 copies in 38.6 s (53/s). To endpoint: mean 1.83 ms, max 2.5 ms. **To host: mean 6.3 ms**, p50 ≤ 8 ms, max 11.0 ms. |
| D3 | the same, untouched | | | | 3,163 copies in 60 s (53/s). To endpoint: mean 1.82 ms, max 2.7 ms. **To host: mean 5.9 ms**, max 10.9 ms. |
| D4 | host-port, relay, the **Adapter 2** with the Pro over Bluetooth (in place of the wired Pro) | | | | 15,282 copies in 170 s (90/s). To endpoint: mean 2.13 ms, p99 ≤ 8 ms, max 8.3 ms. **To host: mean 7.3 ms**, max 15.9 ms. |
| D5 | `added=off` | | | | Pass: a restart in XInput++ (the boot mode), no attach. No crash record. |
| End | the default UF2 (`2df7560`) | | | | `added` was `merge` **saved**: not a bug. The owner saved on the pad in the B steps, while merge was in RAM, because the unsaved mark hid the lights-time numbers. `added=off` saved again (the owner's OK). |

**The relay delay** (the number for the owner's Mario test): the S16
adds about 6 to 7 ms in the mean, up to 11 ms (the Pro 3 receiver) and
16 ms (the Adapter 2). Two parts: about 2 ms from the host port to the
IN endpoint (the design: ≤ 0.25 ms; core 1's load again), and 4 to 8 ms
of wait for the host's read (`bInterval` 8).

**What it shows:** core 0's loop slows with each load on core 1 (an
empty port with merge, a keyboard, a Pro), and core 1's frames and the
host port's frame clock get long gaps. Both cores run their code from
the flash through one XIP cache: the likely cause (not proven). Gate 1
and gate 2 fail; the host port does not go into the default build yet.

### Rerun (after the fixes of 2026-11-12)

The fixes ([rust stack §10.3.5](design/rust-stack.md#1035-the-xip-cache-and-the-code-in-ram-2026-11-12)):
core 0's input pass, the executor, the timers and the host port's 1 ms
paths run from RAM; the relay's report goes to core 0 before the record;
the measure page (version 3) carries a pass mean over 65.5 µs; the
lights-time bar shows `*` for unsaved changes. Build all four timing
UF2s and the host-port UF2 again from the merged commit. `mise run
uf2:host-port-gates` also runs `tools/ram-text.py`: it prints the code
in RAM and core 0's free stack. Never save on the pad.

| Steps | What to expect now |
|---|---|
| A1, A2 | The new baseline. Passes in 60 s about 900,000 to 1,200,000 (a loop of 50 to 67 µs, against 151 µs); the pass mean now shows (no cap), under 15 µs. Injected p50 under 0.9 ms. |
| A3 to A5 | Passes as A1 (within 10 %), also with merge and an empty port (A5; was 892k with off and 469k with merge). The pass max as A1 (+50 µs at most). |
| A6, A7 (keyboard, then the Pro 3 receiver) | **Gate 1:** passes within 10 % of A1, pass mean within 1 µs, pass max at most +50 µs, injected p50 within 0.1 ms, p99 at most +0.25 ms. Write down `core 1 wait` and `places` from `pad:host`. |
| A8, A9 (the receiver on the port) | As before (they passed). In A9, Merge after A8's restart: the receiver enumerates and streams (a powered Pro did not; it needs a replug, finding 6). |
| B1 | The new baseline: `a` lower than 890 µs (the composer's lines stay in the cache). |
| B3, B4 (the Pro 3 receiver) | **Gate 2:** `a` within 10 % of B1 (was +57 % and +100 %), the rates 40/50. |
| B5 | `padctl get` as B2. `core 1 wait` under 20 ms (was 57 to 100 ms). Over 20 ms: write down `places`, it names the task to fix. |
| D1 to D3 (the Pro 3 receiver) | **To endpoint:** p50 ≤ 250 µs, mean under 0.5 ms (was 1.8 ms). **To host:** mean about 4 ms (was 5.9 to 6.3). Copies about 83/s (was 53/s). |
| D4, D5 (the Adapter 2, the Pro over Bluetooth) | To endpoint mean under 2 ms (it waits for the IN buffer at times: faster than 8 ms); to host mean about 4 to 5 ms (was 7.3). |
| S1 to S3 | Not run yet: as written, with the Pro 3 receiver. |

### Rerun results (2026-11-12, `12fccce`, on the PC, plain XInput for one boot)

| Step | Build, port | Passes in 60 s | Pass mean, max | Injected p50 / p99 / max | Result |
|---|---|---|---|---|---|
| A1 | default inject, empty | 1,197,212 | 14.1, 119 µs | 0.64 / 1.09 / 1.78 ms | The new baseline (was 396,522 passes, p50 0.96 ms). The boot from RAM works. |
| A3 | host-port inject, off | 1,198,051 | 13.2, 79 µs | 0.58 / 1.09 / 1.09 ms | Pass. |
| A5 | merge, empty | 1,197,634 | 13.8, 84 µs | 0.58 / 1.09 / 2.75 ms | **Pass (gate 3).** |
| A6 | merge, keyboard | 1,196,233 | 13.9, 86 µs | 0.64 / 1.09 / 1.10 ms | **Pass (gate 1).** Core 1 wait 24.4 ms; longest frame gap 14.8 ms (likely the attach). |
| A7 | merge, the Pro 3 receiver streaming | 1,181,210 | 14.0, **210 µs** | 0.58 / 1.09 / 1.18 ms | Pass but for the pass max: +91 µs against A1 (limit +50). Core 1 wait 20.5 ms; longest frame gap 1.3 ms. |
| A8 | `added=off`, the keyboard on the port | | | | Pass: a restart, no attach. |
| A9 | | | | | Not run again (passed; its code did not change). |
| B1, B2 | default lights-time | | | | `600/1300 41/51` (was 890/1711). `padctl get`: 20 to 22 ms (was 34 to 49). |
| B3 | host-port lights-time, merge, empty | | | | **Pass:** `540/1400 41/51`. The 1400 came at the keyboard's unplug. |
| B4 | the same, the Pro 3 receiver streaming | | | | `700/1400 41/51`: +17 % against B1 (limit 10 %; was +100 %). Narrow fail. |
| B5 | the same | | | | **Pass:** `padctl get` 20 to 29 ms; core 1 wait 15.4 ms (was 57 to 100); longest frame gap 4.0 ms. |
| D1 | host-port, relay, the Pro 3 receiver | | | | Pass. |
| D2 | the same, sticks moving | | | | 3,524 copies in 42.3 s (83/s, was 53/s). To endpoint: mean 0.27 ms, max 0.43 ms (was 1.83). **To host: mean 5.0 ms, max 8.5 ms** (was 6.3 and 11.0). |
| D3 | the same, untouched | | | | 5,013 copies in 60 s (83/s). To endpoint mean 0.26 ms. **To host: mean 4.4 ms, max 8.5 ms.** |
| D4 | host-port, relay, the Adapter 2 with the Pro over Bluetooth | | | | 9,724 copies in 77.8 s (125/s: each read of the host). To endpoint: mean 3.7 ms, max 7.8 ms. **To host: mean 11.6 ms, max 15.7 ms** (was 7.3 and 15.9). **Finding:** the Adapter 2 sends faster than the host reads (8 ms), so each copy waits behind the one in the IN buffer: a queue of one report. The newest report must take the place of a copy that waits. |
| D5 | `added=off` | | | | Pass. No crash record. The default UF2 (`12fccce`): the settings as before the round. |

**What it shows:** the code in RAM fixed the most: core 0's loop is 3
times faster in every build, gate 3 passes, gate 1 passes but for one
pass max (A7), gate 2 passes but for B4's +17 %. The relay with the
Pro 3 adds 4.4 to 5 ms in the mean, 8.5 ms at most. With the Adapter 2
a queue of one report adds a full read: the next fix.

### Second rerun (after the fixes of 2026-11-12, part 2)

The fixes: latest wins on the relay's IN endpoint
([rust stack §10.3.3](design/rust-stack.md#1033-the-relay-m6-part-3-step-2a-2026-11-08));
the longest gap counts only the keep-alives that a device sees; the
host port's core 1 state takes no critical section; the LED frame runs
from RAM and the frame interrupt's lead is 10 µs
([rust stack §10.3.5](design/rust-stack.md#1035-the-xip-cache-and-the-code-in-ram-2026-11-12)).
Build all four timing UF2s and the host-port UF2 again from the merged
commit. Only the steps below; the others passed and their code did not
change. Never save on the pad. No wired genuine Pro: the Pro 3 receiver
and the Adapter 2 only (the heads-up to the 8bitdo-switch-investigation
session first).

| Step | What to do | What to expect now |
|---|---|---|
| A1 | As before: `pad-rp-rp2040-m1-inject.uf2`, nothing on the port, `hwtest gates-default-inject`. | The baseline of this commit. About 1,200,000 passes, pass mean about 14 µs, pass max about 120 µs. Write down the pass max. |
| A7 | As before: `pad-rp-rp2040-m1-host-port-inject.uf2`, `added=merge` (`--no-save`), the Pro 3 receiver streaming, `hwtest gates-hp-inject-pro`. Then `mise run pad:host`. | **Gate 1.** Pass max at most A1's +50 µs (was 210 µs). The other numbers as A1. `longest gap` under 2 ms (it counts only while the receiver is attached now). |
| B1 | As before: `pad-rp-rp2040-m1-lights-time.uf2`. Read the bar for 10 s. | The new baseline: `a` lower than 600 µs (the LED frame is in RAM now). Write down `a`. |
| B4 | As before: `pad-rp-rp2040-m1-host-port-lights-time.uf2`, `added=merge` (`--no-save`), the Pro 3 receiver streaming. Read the bar for 10 s while you move the sticks. Then `mise run pad:host`. | **Gate 2.** `a` within 10 % of this B1 (was +17 %); the rates 40/50. `longest gap` under 2 ms. |
| D2, D3 | As before: `pad-rp-rp2040-m1-host-port.uf2`, the Pro 3 receiver, `added=relay` (`--no-save`). `mise run pad:host-delay reset`, 60 s moving, `mise run pad:host-delay`; then 60 s untouched. | As the rerun: about 83 copies a second; to endpoint mean under 0.5 ms; to host mean 4 to 5 ms, max under 9 ms. `replaced`: few (the receiver is slower than the host's reads). |
| D4 | As before: unplug the S16, plug it in, the Adapter 2 with the Pro over Bluetooth on the port, `added=relay` (`--no-save`), then D2's 60 s. `mise run pad:host`. | **Latest wins.** To host: mean about 4 ms (was 11.6 ms), max under 9 ms. `replaced`: many (about the copies over 125 a second). To endpoint: mean as before. `longest gap` under 2 ms. No crash record. |
| S1 | The Pro 3 receiver on the port, the Pro 3 on. `mise run pad:set --no-save added=merge`. 1 hour streaming; play or move it now and then. Then `mise run pad:host` and `mise run pad:crash`. | **Gate 5.** `switch: streaming`; the attaches still 1; `longest gap` under 2 ms; no crash record. |
| S2 | The owner's OK: `mise run pad:set added=merge` (a save). Nothing on the port. A day of normal play on the host-port build. Then `mise run pad:crash`; with the OK `mise run pad:set added=off`. | **Gate 5.** No crash record. |
| S3 | `mise run pad:crash`. Flash the default UF2 (`pad-rp-rp2040-m1.uf2`). `mise run pad:get`. | No crash record. The settings as before the round. |

**When it fails:**

- **A7's pass max still over A1 + 50 µs:** run A7 again with the Pro 3
  idle (it still streams) and with no device; write down both. The cause
  is then not the host task's locks: tell the builder.
- **B4 over 10 %:** write down B3's `a` (an empty port) as well: B3 to
  B4 is the device's cost, B1 to B3 the build's.
- **D4's `replaced` is 0** with the Adapter 2: the chip has no working
  `EP_ABORT` (an RP2040 before B2; the marking on the chip names the
  revision). The relay then works as before the fix.
- **A `longest gap` over 3 ms with a device:** write down whether a save
  ran (core 1 pauses during a flash erase) and `core 1 wait`.

### Second rerun results (2026-11-12, `b08d700`, on the PC, plain XInput for one boot)

| Step | Build, port | Passes in 60 s | Pass mean, max | Injected p50 / p99 / max | Result |
|---|---|---|---|---|---|
| A1 | default inject, empty | 1,197,316 | 13.9, 91 µs | 0.58 / 1.09 / 3.52 ms | The baseline. |
| A7 | host-port inject, merge, the Pro 3 receiver streaming | 1,196,413 | 13.7, 83 µs | 0.58 / 1.08 / 1.08 ms | **Pass (gate 1).** Longest frame gap 1.26 ms; core 1 wait 13.1 ms. |
| B1 | default lights-time | | | | `188/328 41/51` (was 600/1300): the LED frame in RAM. |
| B4 | host-port lights-time, merge, the Pro 3 receiver streaming | | | | `210/356 41/51`: +12 % against B1 (limit 10 %), 22 µs. |
| B5 | the same | | | | **Pass:** `padctl get` 20 to 22 ms; core 1 wait 15.6 ms; longest frame gap 1.3 ms. |
| D1 to D3 | host-port, relay, the Pro 3 receiver | | | | 83 copies/s. To endpoint: mean 0.25 ms, max 0.47 ms. **To host: mean 4.1 to 4.5 ms, max 8.4 ms.** Replaced 0 (the receiver sends slower than the reads). |
| D4 | host-port, relay, the Adapter 2 with the Pro over Bluetooth | | | | 14,761 copies in 75.7 s (195/s); 5,377 replaced (latest wins works on the S16's chip); 9,383 read. To endpoint: mean 0.18 ms, max 0.44 ms. **To host: mean 2.5 ms, max 8.3 ms** (was 11.6 and 15.7). Longest frame gap 1.32 ms; core 1 wait 14.3 ms. |
| D5 | `added=off` | | | | Pass. No crash record. The default UF2 (`b08d700`): the settings as before the round. |

**What it shows:** gates 1, 3 and 4 pass. Gate 2 passes: the owner
accepted B4's +12 % (22 µs on a 188 µs frame; the rates hold). The relay adds 4.1 to
4.5 ms in the mean with the Pro 3 receiver and 2.5 ms with the
Adapter 2, 8.4 ms at most: the wait for the host's read (`bInterval`
8). The soak (gate 5) is next.

### The soak (2026-11-13, host-port build `03e12ad`)

| Step | Result |
|---|---|
| S3 | **Pass, ended early by the owner** (2026-11-13 17:13: "the soak is done"; gamepadii's tests follow). 14:03 to 17:00 on `280ec57` with `added=merge` and the Adapter 2: no crash (the pad answered the release flash's `Hello` at 17:00; a crash goes to BOOTSEL). 17:00 to 17:13 on `v2026.46` (`3cb063e`): no crash record; 1 attach, 0 failed; longest frame gap 1.31 ms; core 1 wait 14.29 ms; the receiver at `3109` (no controller linked) since the flash. The owner's play: "very stable". The day-long run did not happen; the owner's game tests on the release take its place. |
| S2 | **Stopped early, pass so far** (owner, 2026-11-13: the soak runs again on the final build, after the merge). 08:45 to 11:01 with `added=merge` saved: no crash record; 21 attaches, 20 detaches (the Pro 3's sleeps), no failed enumeration; longest frame gap 2.34 ms; core 1 wait 14.7 ms. |
| S1 | **Pass.** 07:22 to 08:23, `added=merge` in RAM, the Pro 3 receiver on the host port. At the end: `streaming`, no failed enumeration, longest frame gap 1.30 ms, core 1 wait 14.7 ms, no crash record. 9 attaches and 8 detaches: the receiver shows `2dc8:3109` while the Pro 3 sleeps, and comes back as `057e:2009` when it wakes (each a clean enumeration and handshake). |

### Gate 6 (132 MHz): what is still open

- **The flash's SPI clock: covered by the soak (owner, 2026-11-12).**
  boot2 divides by 2 (the built firmware's boot2 writes 2 to the SSI's
  `BAUDR`): 66 MHz at 132 MHz, 62.5 MHz in the default build. The
  default build has run at 62.5 MHz since the first build with no flash
  failure; the host-port build ran at 66 MHz for days of rounds with no
  crash record. The chip's part and `03h` rating are not read. A marginal
  flash gives crashes, so the soak (S1 to S3) checks it. An unexplained
  crash record in the soak: check the flash clock first (the `clk-144`
  build's boot2 code, ÷ 4, gives 33 MHz at 132 MHz).
- **The WS2812 timing.** The PIO program takes its divider from the
  clock at init. B1 to B4 show the colours; a logic analyser on GPIO 28
  would give the bit times (T0H 0.4 µs, T1H 0.8 µs, ±150 ns).
- **The I2C rate.** The I2C takes its divider from the clock at init.
  B3 and B4 show the OLED at 50 Hz with no cut transfer; a logic
  analyser on GPIO 0 and 1 would give the SCL rate.
- **The latency gate** at 132 MHz: A5 to A7.

### When it fails: what to read

- **A3 shows an attach or a `longest gap`:** `added` is not off in RAM
  (`pad:get`), or the build is not this commit's.
- **A5 restarts the pad:** a restart from off to merge is wrong; write
  down the mode after the restart.
- **A gate 1 tail (p99 or the pass max) only with the controller:**
  run A7 again with the Pro 3 idle, and write down `pad:host`'s
  `core 1 wait`: core 0 shares only the flash and the RAM with core 1.
- **The OLED rate under 50 in B4:** write down `core 1 wait` and
  `places` (the task that holds core 1).
- **No `relay delay` lines in D2:** the build has no `RelayDelay`
  capability (an old UF2).

## The bad CRC round (to do)

What it decides: why the Adapter 2 and the genuine Pro Controller give
IN packets with a bad CRC on the host port (R7: 86 since the boot; O3:
29 in about 20 s). The code drops each one and the device sends it
again, so no bad data goes to the relay. The model of the receive
programs points to the line's timing margin: the decoder reads each bit
late, at 0.65 to 0.81 of the bit at 132 MHz and at 0.59 to 0.73 at 144
MHz
([rust stack §10.3.7](design/rust-stack.md#1037-the-bad-crc-of-an-in-packet-2026-11-13)).
This round compares the clocks and the cables.

**Never the wired genuine Pro Controller** (owner, 2026-11-12). The
devices: the 8BitDo USB Adapter 2 with the genuine Pro linked over
Bluetooth, and the Pro 3 receiver with the Pro 3.

**The dongle steps need the heads-up** to the
8bitdo-switch-investigation session before the round (the manager
sends it). **No write to the settings:** `added` stays as it is (merge
or relay; the port must run). Run the round after the soak.

### Before the round (host)

- `mise run uf2:host-port` and `mise run uf2:host-port-144`, from the
  same commit.
- `mise run pad:crash`, `mise run pad:get` (keep the output).
- The gamepadii session is not in a live test on the pad.
- A short passive USB extension cable (USB-A, 0.5 to 1 m). A powered
  USB hub if there is one.

### Steps

"The rate" is the bad CRCs for each 10,000 reports: from two `mise run
pad:host` outputs 5 minutes apart, the change of `IN dropped: N with a
bad CRC` and of `reports`. Write down `bad packets` and `of the wrong
toggle` too.

| Step | What to do | What to expect |
|---|---|---|
| B1 | Flash `pad-rp-rp2040-m1-host-port.uf2` (132 MHz). The pad on the PC, no key. `mise run pad:hello`, `mise run pad:get`. | The settings are the same as before. |
| B2 | **The Adapter 2, direct.** Plug it into the host port, the genuine Pro on and linked. Wait for `streaming` (`mise run pad:host`). `mise run pad:host` now and 5 minutes later; move the sticks now and then. | `streaming`, about 135 reports a second. Write down the rate. |
| B3 | **The Pro 3 receiver, direct.** The same as B2 with the Pro 3 receiver and the Pro 3. | Write down the rate (the earlier rounds saw none). |
| B4 | **The Adapter 2 on the extension cable.** The same as B2, the cable between the host port and the Adapter 2. | Write down the rate. |
| B5 | **The Adapter 2 on the powered hub** (if there is one). The same as B2, the hub between the host port and the Adapter 2. | Write down the rate. The hub drives the line to the pad itself. |
| B6 | Flash `pad-rp-rp2040-m1-host-port-144.uf2` (144 MHz). `mise run pad:hello`. Do B2 and B3 again. | The pad boots at 144 MHz (`picotool info` names it). Write down both rates. |
| B7 | Flash `pad-rp-rp2040-m1-host-port.uf2` again. `mise run pad:crash`, `mise run pad:get`. | No crash record; the settings are the same as at B1. |

### What each result means

- **B6 cuts the Adapter 2's rate by half or more against B2:** the
  timing margin is the cause. The options go to the owner: 144 MHz for
  the host-port build, or a change of the receive program so that the
  decoder reads in the middle of the bit (first in the model,
  `pad-rp/host-tests/tests/pio_rx.rs`, then a round).
- **B6 is about the same as B2:** not the margin of the read. Then B4
  and B5 decide: a change with the cable or the hub points to the
  Adapter 2's edges or the line's noise (a logic analyser on D+ and D-
  at 100 MS/s or more shows the skew and the early SE0). No change: the
  device sends bad CRCs itself.
- **B5 (the hub) has no bad CRC:** the hub's driver gives clean edges;
  the Adapter 2's own driver is weak. A hub is then a workaround.
- **B3 has bad CRCs too:** not one device; check the S16's port (its
  cable to the board, the pull-downs).
- **`bad packets` grows with the bad CRCs:** the edges also move inside
  the SYNC or the PID; the same cause.

## The merge round (2026-11-13, the Switch part to do)

What it decides: the merge works on the S16 with a controller on the
host port, in the S16's own modes
([rust stack §10.3.8](design/rust-stack.md#1038-the-merge-m6-part-3-step-3-2026-11-13)).
Nothing in this round is tested on the S16 yet.

**Never the wired genuine Pro Controller** (owner, 2026-11-12). The
devices: the Pro 3 receiver with the Pro 3, and the 8BitDo USB Adapter
2 with the genuine Pro linked over Bluetooth. **The dongle steps need
the heads-up** to the 8bitdo-switch-investigation session (the manager
sends it).

**Settings writes** (`added=merge`, the profile's `added_*` fields)
need the owner's OK. Use `--no-save` where the step allows, and put the
saved settings back at the end (M12).

### Before the round (host)

- `mise run uf2:host-port`.
- `mise run pad:crash`, `mise run pad:get`, `mise run pad:config-backup`
  (keep the outputs).
- The gamepadii session is not in a live test on the pad.
- The latency check of `docs/process.md` ("Tests") with the merge on
  and the Pro 3 streaming, against the baseline of `b08d700`.

### Steps

| Step | What to do | What to expect |
|---|---|---|
| M1 | Flash the host-port UF2. The pad on the PC in XInput++ (R1 at plug-in). `mise run pad:hello`. | The settings are the same as before. |
| M2 | `padctl set global --no-save added=merge`. Plug the Pro 3 receiver into the host port, the Pro 3 on. | No restart. The sidebar shows `Pad+` and the battery. `mise run pad:host`: `streaming`. |
| M3 | `evtest` on the pad. Press each face button of the Pro 3, then the same place on the S16. Name each button with its layout and position ("Nintendo B, south"). | By position: Nintendo B (south) is BTN_SOUTH, Nintendo A (east) BTN_EAST, Nintendo Y (west) the Xbox X, Nintendo X (north) the Xbox Y. xpad names the Xbox X `BTN_NORTH` and the Xbox Y `BTN_WEST`: an old fault of its names, not of the pad. L, R, ZL, ZR, −, +, Home, Capture, L3, R3 as on the S16. Both together: one press. |
| M4 | The Pro 3's D-pad left and the S16's right at once. | The SOCD runs after the OR: the profile's SOCD decides (neutral gives neutral; last-wins gives the last press). |
| M5 | Move each Pro 3 stick slowly from the centre, then to each edge. | Nothing inside about 10 %, then the stick moves; the full range at the edges; up is up. |
| M6 | Menu, Controller: Sticks Swap, then Off; Dead zone 0 % and 50 %; Buttons Off. Check M3 and M5 after each. | Swap: the left stick is the right one. Off: no stick. The dead zone changes. Buttons Off: no Pro 3 button and no D-pad. Each change shows the unsaved mark. |
| M7 | Unplug the Pro 3 receiver while a stick and a button are held. | Within 0.1 s: no press, the sticks at the centre. The S16's keys work. |
| M8 | Hold Fn 3 s with the merge on. | The menu opens. The Pro 3 does not move the menu. |
| M9 | A macro key of the active profile. | No macro plays. |
| M10 | Restart in the Switch Pro mode (B1 at plug-in). `hid-nintendo` on the PC; `evtest` on its IMU device. Turn the Pro 3. Then `fftest` on the pad. | The IMU device moves with the Pro 3. The rumble effects buzz the Pro 3. Gyro Off and Rumble Off in the menu stop each. |
| M11 | XInput (B2 at plug-in): a rumble test (`tools/rumble.py`, or `fftest`). | The Pro 3 buzzes. |
| M12 | The Adapter 2 with the genuine Pro: M2, M3, M5 and M10 again. Then a Switch 1 in its dock in the Switch Pro mode: the buttons, the sticks, the gyro (a game with motion), the rumble. | As with the Pro 3. Write down what the Switch 1 does with the motion. |
| M13 | `padctl set global --no-save added=off`. `mise run pad:crash`, `mise run pad:get`. | The pad restarts in the same mode. No crash record; the settings are the same as at M1. |

### What each result means

- **M3 wrong by name, not by position:** `decode::logical` or the
  table in `switch_pro.rs` is wrong; the RE notes decide.
- **M5 moves inside the dead zone, or the range is short:** the Switch
  host's calibration (§10.3.2) or the dead zone's radius.
- **M10: the IMU device does not move:** the host did not turn the IMU
  on (subcommand `0x40`), or the gyro setting is off. The S16 sends its
  own IMU calibration in the SPI reads, not the controller's: a scale
  error on the PC points to it.
- **The latency check is worse than the baseline by more than one pass
  (1 ms):** the merge's code is in the flash; read `tools/ram-text.py
  --calls`.

### Results (2026-11-13)

Build `2bb9b6a` (host-port, with the Stats rows), the pad on the PC,
`added=merge` saved since S2. The 8bitdo-switch-investigation session
was not running, so no heads-up was sent.

| Step | Result |
|---|---|
| Latency check | **Finding, fixed.** The measuring build of `2bb9b6a` with the Pro 3 streaming: 1,194,149 passes, pass mean **21.5 µs** (over the 20 µs limit), max 82 µs, injected p50 ≤ 576 µs, p99 ≤ 1088 µs. With the port empty: mean 16.4 µs. Cause: core 0 copied the whole merge record at each pass. Fix `85cfdad` (`Reader::poll`: the seqlock's number first). After the fix, streaming: 1,197,154 passes, mean **16.6 µs**, max 75 µs, p50 ≤ 576 µs, p99 ≤ 1088 µs; one injected edge of 2,927 at 3.4 ms (armed after 1.4 ms), a single outlier. The 2.5 µs above the `b08d700` baseline is there with the port empty too. |
| M1 | Pass: the settings the same after the flash. |
| M2 | Pass: the Pro 3 streams at 83/s with no restart. |
| M3 | Pass: each button by position; both triggers at 255; Capture sends nothing in XInput (no such button). A press on both: one press. |
| M4 | Pass for profile 1 (SOCD last-wins): the last press wins after the OR. |
| M5 | Pass: the first value out of the centre 3,837 (11.7 %); the full range on all four axes; right positive, up negative (xpad). |
| M6 | Pass: Swap, Off, dead zone 50 % (first value 57 %), 5 % (9 %), 0 % (241), Buttons Off (the S16's keys still work). |
| M7 | Pass: at the unplug, the held button and the stick went to rest in the same report; the S16's keys work; the attach after the plug-in clean. |
| M8 | Pass: the menu opens; the Pro 3 does not move it. |
| M9 | Pass: profile 7, variant Scorpion: Fn + B1 plays no fireball. |
| M10 | Pass on the PC (`hid-nintendo`): the accelerometer at rest 0.97 g (3,990 of 4,096 per g): the IMU scale is right. Gyro peaks about 500 °/s; noise at rest about 2 °/s. The rumble buzzes both motors. Gyro Off: every motion value goes to zero, the accelerometer too (a game sees no gravity). Rumble Off: no buzz; the S16's own rumble light still blinks. |
| M10a | **Finding, fixed (`280ec57`; passed in the merge carry round).** After each restart with the Pro 3 receiver streaming (a mode change, `padctl restart`): a warm attach, then the receiver NAKs each data stage of GET_DESCRIPTOR at address 0, 11 to 12 tries over 25 s, until a replug. Seen 2 of 2 times. The relay carries the session across its own restart (§10.3.4); a restart with the merge does not. The Adapter 2 came back at once (enumerated 0.13 s after the warm attach). Likely fix: carry the session for every restart while a Switch Pro device streams. |
| M10b | **Finding.** Once, after a flash and a restart, the receiver enumerated as `057e:2009` and dropped at 1.3 s by itself, before the handshake, then came back as `2dc8:310b` (its XInput identity) with the Pro 3 linked. A replug fixed it. After the last flash the receiver went `310b` (0.6 s), `2009` (2.9 s), `3109` (5.4 s), then `2009` at 12.4 s and streamed with no replug: after it loses its host, it tries its identities for about 12 s. So M10b is likely this cycle, seen before its end; not a fault of the pad. |
| M11 | Pass: in XInput the Pro 3 buzzes both motors. |
| M12 | PC part pass with the Adapter 2 and the genuine Pro: 203 reports/s; the buttons by position, the D-pad, the full stick range; motion at rest 1.00 g, gyro peaks about 560 °/s, an offset of about 4.5 °/s at rest on one axis (the PC uses the S16's IMU calibration); the rumble buzzes. **The Switch 1 dock part: to do** (the Switch was not there). |
| M13 | Pass: no crash record; the settings the same as at M1; nothing unsaved. The `added=off` write skipped (owner: the soak keeps `added=merge`). |

## The merge carry round (2026-11-13)

What it decides: the fix of M10a. Each restart into the firmware now
carries the host port's session, not only the relay's
([rust stack §10.3.4](design/rust-stack.md#1034-the-carried-session-2026-11-09),
"Every restart carries"). Nothing in this round is tested on the S16
yet.

The devices: the Pro 3 receiver with the Pro 3, and the 8BitDo USB
Adapter 2 with the genuine Pro linked. **Never the wired genuine Pro
Controller.** The dongle steps need the heads-up to the
8bitdo-switch-investigation session. `added=merge` is saved already
(the soak); no step writes the settings. The mode picker's default
mode stays unsaved.

### Before the round (host)

- `mise run uf2:host-port`.
- `mise run pad:crash`, `mise run pad:get` (keep the outputs).
- The gamepadii session is not in a live test on the pad.

### Steps

Each restart step: the Pro 3 streams before it (`mise run pad:host`:
`streaming`). After it, run `mise run pad:host` within 2 s.

| Step | What to do | What to expect |
|---|---|---|
| MC1 | Flash the host-port UF2. Plug the Pro 3 receiver in, the Pro 3 on. Then replug the receiver once. | `streaming`. |
| MC2 | `padctl mode xinput --one-boot`, then `padctl restart`. | The Pro 3 moves the pad again within about 1 s, with no replug. The attach trace: `carry-saved` (`2009`), `attach (warm: a resume first)`, `adopted`, `first-report`. No failed first read, no `adopt-failed`. |
| MC3 | `padctl mode switch-pro --one-boot`, then `padctl restart`. `evtest` on the IMU device. | As MC2. The IMU device moves with the Pro 3. |
| MC4 | The quick settings' mode picker (<kbd>UP2</kbd>), then <kbd>R1</kbd> (XIn++). | As MC2. The default mode is unsaved: put it back with the picker, or restart with no save. |
| MC5 | Flash the host-port UF2 again (`mise run pad:flash`: it goes through BOOTSEL). | No carry (BOOTSEL and a flash carry nothing): a reset and the enumeration. The receiver may cycle its identities for about 12 s (M10b), then streams with no replug. |
| MC6 | The Adapter 2 with the genuine Pro: MC2 and MC4. | As MC2. |
| MC7 | `mise run pad:crash`, `mise run pad:get`. | No crash record; the settings the same as before the round. |

### What each result means

- **`adopt-failed` with `check`:** the device did not answer on the old
  address. Read the fault's fields in the trace. If it is `cold`, the
  driver reset the port: `keep_warm_session` did not run (no carry
  record, or the record was not valid).
- **No `carry-saved` in the trace:** the restart did not carry. Look at
  the defmt log for "the host port's session is carried over the
  restart". If it is not there, `host_port::can_carry` was false: the
  device did not stream, or the handshake did not end.
- **`adopted` but no `first-report` (`no-data`):** the receiver kept the
  address but sends no report in 300 ms. Then a reset and the
  enumeration follow; note the time to `streaming`.
- **MC5 does not stream after 15 s:** the identity cycle of M10b did not
  end. A replug is the workaround; it is not this fix.

### Results (2026-11-13)

Build `280ec57` (host-port), `added=merge` saved. The
8bitdo-switch-investigation session was not running (no heads-up).

| Step | Result |
|---|---|
| MC1 | Pass after one replug: after the flash the receiver stayed at `3109` for over 60 s with the Pro 3 linked; a replug gave `streaming`. |
| MC2 | **Pass: M10a fixed.** `carry-saved 2009`, `attach (warm: a resume first)` 0.347 s, `adopted 2009 on address 1: no reset, no enumeration` 0.548 s, `first-report` 0.550 s. No failed read, no replug. |
| MC3 | Pass: the same trace (adopted 0.548 s); the IMU device moves on all axes. |
| MC4 | Pass: the menu's mode picker (R1): the same trace (adopted 0.548 s); nothing unsaved. |
| MC5 | Seen at MC1, not repeated: a flash does not carry, and the receiver's identity cycle ended at `3109`, not streaming; a replug is needed. A limit of the receiver after a flash. |
| MC6 | Pass by the fallback: the Adapter 2 does not keep its address over a restart (`adopt-failed (check)`: no answer on address 1), then the reset and the enumeration: `enumerated 2009` at 0.821 s, streaming. MC4 with the Adapter 2 not repeated (the same path). |
| MC7 | Pass: no crash record; the settings the same as before the merge round. |

## The Stats memory round (2026-11-13)

What it decides: the Stats page's Memory group (2026-11-13,
[§6.8.3](design/screen.md#683-the-fn-keys-layers-the-menu-and-the-status-marks))
agrees with the build's numbers, and the stack marks are near the
build's estimates. Nothing in this round is tested on the S16 yet. No
step writes the settings, but S5 needs a save: do it with the owner's
OK, or skip it. Run it with the merge round (S6), on the same
host-port build.

### Before the round (host)

- `mise run uf2:host-port`.
- The build's numbers, from `pad-rp/target/thumbv6m-none-eabi/release/pad-rp`:
  `arm-none-eabi-nm` for `__flash_binary_end` (the program's end) and
  `__euninit` (the static RAM's end); `tools/ram-text.py` (core 0's
  stack and its deepest chain) and `tools/stack-frames.py` (core 1's
  deepest chain).
- The builder's numbers of `uf2:host-port` (2026-11-13): the program
  618 340 bytes (`604/1760 KB`); the static RAM 229 700 bytes
  (`224/256 KB`); core 0's stack 32 444 bytes, its deepest chain 19 492
  bytes; core 1's stack 32 768 bytes (32 736 scanned), its deepest
  chain with the margin 26 767 bytes. The default build: the program
  `541/1760 KB`, the RAM `205/256 KB`, core 0's stack 52 728 bytes
  (deepest chain 19 292), core 1's deepest chain 24 671 bytes.

### Steps

| Step | What to do | What to expect |
|---|---|---|
| SM1 | Flash the host-port UF2. Menu, Maintenance, Stats. Scroll to Memory. | `Firmware` and `RAM` as the build's numbers. `Storage` as the storage use of `mise run pad:info`. `Variants` and `Images` above 0 when the pad has variants or images. `Capture`: `empty`, or the saved log's size. |
| SM2 | Wait on the page for 1 s. | `Stack 0` and `Stack 1` show a value, not `?`. Each is at most its size. |
| SM3 | Compare the stacks with the build's estimates. | `Stack 0` below core 0's deepest chain plus about 1 KB (the interrupts); `Stack 1` below core 1's deepest chain. Much less is normal: the estimate is the worst chain. More than the estimate: the estimate misses a path; write it down. |
| SM4 | Leave the page, use the menu (the LEDs page, the Theme page), open the Stats page again. | The stack values stay the same or go up, never down. |
| SM5 | With the owner's OK: a save (a change in the menu, then save). Open the Stats page. | `Storage` changes with the save. `Stack 0` and `Stack 1` stay or go up. |
| SM6 | After the merge round's steps (the merge streams, M2 to M11), open the Stats page. | The stacks go up, if at all, and stay below their sizes. A value near the size is a finding. |
| SM7 | `mise run pad:crash`. | No crash record. |

### Results (2026-11-13)

Build `ee8437d` (host-port), the Pro 3 streaming with `added=merge`
since the boot (about 10 minutes): so SM6 is in SM1 to SM3. The build's
numbers: the program 616 908 bytes, the static RAM 229 636 bytes,
core 0's stack 32 508 bytes (deepest chain 19 492), core 1's deepest
chain 26 767 bytes.

| Step | Result |
|---|---|
| SM1 | Pass: the rows as the build's numbers (the owner). |
| SM2 | Pass: both stacks show a value after 1 s. |
| SM3 | Pass: `Stack 0` 15.9 KB (the estimate 19.0 KB plus the interrupts); `Stack 1` 16.5 KB (the estimate 26.1 KB). The real margin of core 1: about 15.5 KB. |
| SM4 | Pass (the owner: the values as expected). |
| SM5 | Skipped: no save in this round. |
| SM6 | Pass: in SM1 to SM3, with the merge streaming. |
| SM7 | Pass: no crash record. |

### What each result means

- **A stack value above its build estimate:** a path that
  `tools/stack-frames.py` or `tools/ram-text.py` does not see (a call
  through a pointer, an interrupt). Find it before a stack grows.
- **`Stack 1` near 32 KB:** core 1's stack is too small for this build.
- **`?` that stays:** the scan does not end; check `memory::step`.


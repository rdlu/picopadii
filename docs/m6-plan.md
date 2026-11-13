---
title: "M6 plan"
weight: 3
---

The plan for M6, **console authentication through relays**
([roadmap](roadmap.md)). Open, 2026-11-06. The wire protocols are in
[console authentication](design/console-auth.md) (§5.3). The hardware
rounds are in the [M6 rounds](m6-rounds.md).

## The order

The owner's order (2026-10-30, [decisions](decisions.md)):

1. **The PS3.** No signer and no host port: a wired DualShock 3 needs
   no authentication. So it comes before the host port.
2. **The Xbox 360.** The local XSM3 responder, then the relay to a
   wired 360 pad.
3. **An added controller** on the host port (owner, 2026-11-07:
   before the DS4 relay), Switch modes first. See part 3.
4. **The PS4**, with the owner's DualShock 4: the identity alone, then
   the DS4 as the relay signer, then the local signer.
5. **The Xbox One and Series**: the relay only.
6. **The PS5**, last and low priority.

## What exists

| Part | Status | Where |
|---|---|---|
| The XSM3 responder (Xbox 360, local signer) | Built 2026-11-04. Waits for the owner's console test | [§5.3, 4.4.1](design/console-auth.md#441-as-built-m6-2026-11-04); the [XSM3 round](m6-rounds.md#the-xsm3-responder-round-xbox-360-to-do) |
| Part 1: the PS3 mode | Built 2026-11-06. Not tested on a PS3 | [§5.4](design/ps3-notes.md); the [PS3 round](m6-rounds.md#the-ps3-round-to-do) |
| Part 2: the host port (PIO USB host) | Step 1 built 2026-11-06, desk round 2026-11-07 (three findings). Step 2 built 2026-11-07: the frame clock, the retries, the polls. Its round failed: core 1 stalls with a device attached. Step 2b built 2026-11-07: the cause (a livelock of the frame interrupt) and its fix. Every relay needs it | [§10.3.1](design/rust-stack.md#1031-the-choice-m6-2026-11-06); the [host port round](m6-rounds.md#the-host-port-round-at-the-desk-2026-11-07-partly-done-findings), the [step 2 round](m6-rounds.md#the-host-port-step-2-round-failed-core-1-stalls), the [step 2b round](m6-rounds.md#the-host-port-step-2b-round-partly-done-the-stall-is-fixed) |
| Part 3: an added controller (owner 2026-11-07) | Step 1 built 2026-11-07: the S16 runs the Switch Pro handshake on its host port and decodes the input (record only). Step 2a, the relay, built 2026-11-08 (not tested on the S16); the screen built 2026-11-08; step 3, the merge, built 2026-11-13 (not tested on the S16; [§10.3.8](design/rust-stack.md#1038-the-merge-m6-part-3-step-3-2026-11-13)) | [Part 3](#part-3-an-added-controller-step-1-built-2026-11-07); [§10.3.2](design/rust-stack.md#1032-the-switch-host-m6-part-3-step-1-2026-11-07); the [Switch host round](m6-rounds.md#the-switch-host-round-done-the-pro-3-streams-the-adapter-2-enumerates); [§10.3.3](design/rust-stack.md#1033-the-relay-m6-part-3-step-2a-2026-11-08); the [relay round](m6-rounds.md#the-relay-round-done-2026-11-09) |

## Part 1: the PS3 mode (built 2026-11-06, not tested on a console)

The pad is a wired DualShock 3, `054C:0268`. The design and the
sources are in [§5.4](design/ps3-notes.md).

**The goal.** A PS3 takes the pad as a wired DualShock 3:

- PS (Home, <kbd>A1</kbd>) works;
- every button works;
- the sticks are at the centre, or follow the D-pad mode;
- a pressure byte is a full press or none.

**What is built:**

- `pad-identity::ps3`: the descriptors, the 49-byte report, the
  feature reports (`Features`), the output report as rumble. Golden
  fixture: `tests/fixtures/ds3-gimx-lsusb.bin` (S2 and S4).
- `pad-config`: `InputMode::Ps3`, code 8, key `ps3`, name and short
  name `PS3`, `Host::Ps3`, the PlayStation button names. It is last in
  `MENU_ORDER`.
- `pad-proto`: `ps3: 8` in the CDDL; `usb::IDENTITIES` has
  `054C:0268`, with no vendor interface.
- `pad-client`: `Identity::Ps3`, verdict `Probe` (no passive mark: a
  program sends `Hello`).
- The firmware: the mode, the feature reports on EP0, the rumble from
  SET_REPORT, SOCD "off" as neutral.
- padctl (`mode ps3`, `default_mode=ps3`), the udev rule, hwtest's IDs,
  `crash.py` (from `usb.rs`).
- The virtual pad: `vpad ps3`, and `tools/vpad/tests/ps3.rs` through
  Linux's hid-sony (in `mise run vpad-test`).
- The guide: [the PS3 mode](guide/modes/ps3.md).

**No vendor interface.** The channel answers on EP0 only, as in the
HORI mode. A real pad has one interface, and the console sees the
interfaces (§5.4).

**No boot key** (the brief). The mode is in the menu (Input mode,
Default mode) and in padctl. The common keys of the S16 that no boot
key uses: B4 (a test keeps it free), L1, L3 and the direction keys.
S1, S2, A1 and A2 are in the BOOTSEL and panic combos, so a test
refuses them. The owner picks a key, if one is wanted.

**Unverified.** Every value is unverified until a PS3 takes the pad.
The list of values where the sources differ is in
[§5.4, what is unknown](design/ps3-notes.md#what-is-unknown).

**The exit test.** The [PS3 round](m6-rounds.md#the-ps3-round-to-do)
passes on the owner's console.

## Part 2: the host port (step 2 built 2026-11-07, not tested on the S16)

The owner's goal (2026-11-06): the host port works at the desk, with
no console. A USB keyboard, the DualShock 4 or a wired 360 pad on the
host port, and the pad reports what it sees; padctl reads it from the
PC. The PS4 relay with the DS4 comes next, on this base.

**The parts:**

| Part | Status |
|---|---|
| The stack: `rp-pio-usb-host` 0.1.0 (patched: `fixed` 1.28) and `embassy-usb-host` 0.1.0 | Built, in the `host-port` build only. [§10.3.1](design/rust-stack.md#1031-the-choice-m6-2026-11-06) has the choice and the costs |
| One task on core 1 owns the port; the clock at 120 MHz in that build | Built (`pad-rp/src/host_port.rs`) |
| The enumeration and the record: the counts, the last failure, the last device's ID, class, speed and interfaces | Built (`pad-rp/src/host_record.rs`); host tests on captures (`pad-rp/host-tests/tests/host_port.rs`) |
| The channel: `HostPort` (25), capability `HostPort` (16); `pad-client::host_port`; `padctl host`; `mise run pad:host` | Built. A wire change ([PROTOCOL.md](../crates/padii-proto/PROTOCOL.md)) |
| `mise run uf2:host-port`; `tools/build-uf2.sh` builds it with the others | Built |
| The hardware round | Partly done 2026-11-07: [the host port round](m6-rounds.md#the-host-port-round-at-the-desk-2026-11-07-partly-done-findings). The 8BitDo enumerated; three findings |
| Step 2: the frame clock (a timer interrupt on core 1 starts each USB frame), the busy stage (a NAKed stage is polled again, no new SETUP), the retries with a bus reset, the polls of the input endpoint, the reports and core 1's wait in the record | Built 2026-11-07, in the patched driver and `host_port.rs`; host tests. A wire change (fields 17 to 23). [§10.3.1](design/rust-stack.md#1031-the-choice-m6-2026-11-06) has the cause of the 15 ms gap and the choice. Round: [step 2](m6-rounds.md#the-host-port-step-2-round-failed-core-1-stalls) |
| Step 2b: the frame alarm is always ahead (the cause of the step 2 round's stalls: a livelock of the frame interrupt), the holder of the bus starts an overdue frame, one transaction for each poll, the host task's place marker | Built 2026-11-07; host tests with a model of core 1. No wire change. [§10.3.1](design/rust-stack.md#1031-the-choice-m6-2026-11-06), "The core 1 stall". Round: [step 2b](m6-rounds.md#the-host-port-step-2b-round-partly-done-the-stall-is-fixed) (to do) |
| The send: `HostSend` (26), capability `HostSend` (18): one OUT report that the PC chooses, on the first interrupt OUT endpoint of the polled interface; the record's log of the last 8 events with their times (fields 24 to 28); `padctl host send BYTES`, `padctl host --watch [SECONDS]`, `mise run pad:host-send`, `mise run pad:host-watch` | Built 2026-11-07 (owner's OK; a test for the 8BitDo project, and the first piece of the DS4 relay); host tests. A wire change. [§10.3.1](design/rust-stack.md#1031-the-choice-m6-2026-11-06), "The send". Round: [the send round](m6-rounds.md#the-host-port-send-round-partly-done-long-out-packets-fail) (to do) |
| The long-packet fix: one symbol stream for a token and its DATA packet (a gap of 3 bit times for each length), each transaction masked on core 1 after the frame guard, the send's answers apart (NAK, no answer, bad handshake), the dropped IN packets in the record (fields 29 and 30); the report rate in `padctl host --watch` | Built 2026-11-07; host tests with a model of the TX program and of core 1. A wire change. [§10.3.1](design/rust-stack.md#1031-the-choice-m6-2026-11-06), "The long OUT packets". Round: [the long-packet round](m6-rounds.md#the-host-port-long-packet-round-done-the-serial-read-is-the-gate) (to do) |
| The control transfer: `HostControl` (27), capability `HostControl` (19): one control transfer that the PC chooses, on the device's EP0, with its time in the log; `padctl host control`, `mise run pad:host-control`; `tools/host-switch.sh` for the round's Switch steps | Built 2026-11-07; host tests. A wire change. [§10.3.1](design/rust-stack.md#1031-the-choice-m6-2026-11-06), "The control transfer". Round: [the long-packet round](m6-rounds.md#the-host-port-long-packet-round-done-the-serial-read-is-the-gate) (to do) |
| Step 3: the DS4 relay (the DS4's feature reports, for the PS4) | Not started |

**Unverified:** the 15 ms gap's cause on the pad (step 2 records the
place markers at the longest wait), the frame clock's gap on the pad,
the keyboard with step 2, the S16's pull-downs and 5 V on the port.
The pins (D+ 23, D- 24) work: the 8BitDo enumerated.

## Part 3: an added controller (step 1 built 2026-11-07)

The owner's goal (2026-11-07): a controller or a dongle on the host
port adds its sticks, triggers, buttons, gyro and rumble to the S16.
The pad reads the controller and sends one merged report to the host.
It comes before the DS4 relay (owner, 2026-11-07). The Switch modes
come first, because the Switch Pro report has gyro and rumble
together; XInput has no gyro.

**Two uses** (owner, 2026-11-07, "it will simplify the setup a lot"):

- **Merge:** the controller's sticks, gyro and rumble join the S16's
  keys in one report.
- **Relay:** the S16 carries the controller alone to the host, for
  example the 8BitDo dongle to a PC as a Switch Pro with gyro and
  rumble. On its host port the S16 behaves like a Switch toward the
  dongle (its serial read included). The 8BitDo investigation gives
  the spec of the Switch's host behaviour, from the capture proxy and
  the desk rounds.

**Not a passthrough.** The RP2040 cannot be a USB hub, so the PC never
sees the controller as its own device. A second controller identity
next to the pad's own is not planned: the XInput modes allow only the
four interfaces of a real 360 pad (Windows fails a fifth).

**The data path (a proposal, to design):**

1. Core 1's host task reads the controller's reports (built: the
   polls, step 2).
2. A decoder for each controller type makes a neutral record: buttons,
   two sticks, two triggers, three gyro and three accel axes. First
   type: a Switch Pro controller (the 8BitDo dongle in Switch mode).
3. Core 1 gives the record to core 0 through a one-writer handoff, as
   for the zen state. Core 0 never waits for it.
4. Core 0 merges it with the S16's keys in `pad-core`. The output
   identity carries what it can: the Switch Pro and the Switch 2 Pro
   carry sticks, gyro and rumble.
5. Rumble from the host goes back to the controller as OUT reports
   (built: the send; the long-packet fix is built, not tested on the
   S16; see [the long-packet round](m6-rounds.md#the-host-port-long-packet-round-done-the-serial-read-is-the-gate)).

**What it needs first:**

- OUT packets up to 64 bytes (the send round's finding 1). The fix is
  built (2026-11-07); [the long-packet round](m6-rounds.md#the-host-port-long-packet-round-done-the-serial-read-is-the-gate) tests it.
- A controller that sends reports to the pad: the Switch Pro USB
  handshake (`80 02`, `80 04`, subcommands). The manual steps worked on
  the S16 with the Pro 3 receiver (2026-11-07); step 1 does them by
  itself.
- The settings: which keys and sticks map where, in the profile.

**Costs and limits:** the controller's own delay (its wireless link
and its poll interval, likely 4 to 10 ms) adds to the S16's 1 ms. The
S16's own keys stay the fast path.

### Step 1: the Switch host (built 2026-11-07, not tested on the S16)

| Part | Status |
|---|---|
| The handshake's state machine (`pad_identity::switch_pro::host`, pure, the caller gives the time): strings 1 to 3 (the serial read is the receivers' gate), `81 01`, `80 01`–`80 04`, the subcommands `02`, SPI `0x6020` and `0x603D`, `03 30`, `48 01`, `40 01`, `30 01`, `38 01`, the wait for the stream. 3 tries 200 ms apart for each needed step; at most 3 attempts for each enumeration | Built; host tests with a model of each 8BitDo receiver (`crates/pad-identity/tests/switch_host.rs`). The order replaced on 2026-11-09 (`hid-nintendo`) and on 2026-11-11 ([the Switch 1 order](#the-switch-1-order-built-2026-11-11-not-tested-on-the-s16)) |
| The decoder of the full report (`switch_pro::decode`): buttons, two 12-bit sticks with the SPI calibration or a default, three raw IMU samples, the battery and timer bytes; the IMU calibration recorded, not applied | Built; tests on the usbmon capture's bytes |
| The host task drives it after a `057e:2009` enumeration (`pad-rp/src/host_switch.rs`, `host_port.rs`); the rumble as report `0x10` each 50 ms while not neutral (since 2026-11-11: each 64 ms, neutral too) | Built; host tests (`pad-rp/host-tests/tests/host_switch.rs`) |
| The channel: `HostSwitch` (28), capability 20: the record, the rumble, the automatic handshake on or off; `padctl host`, `padctl host --watch`, `padctl host rumble`, `padctl host handshake`, `mise run pad:host-rumble` | Built. A wire change ([PROTOCOL.md](../crates/padii-proto/PROTOCOL.md)) |
| The root port's timing (for the Adapter 2): 100 ms of a stable attach, a 60 ms reset, 50 ms of recovery, a first 64-byte read of the device descriptor | Built; host tests of the first read. [§10.3.1](design/rust-stack.md#1031-the-choice-m6-2026-11-06), "The root port's timing" |
| The round | To do: [the Switch host round](m6-rounds.md#the-switch-host-round-done-the-pro-3-streams-the-adapter-2-enumerates) |

[§10.3.2](design/rust-stack.md#1032-the-switch-host-m6-part-3-step-1-2026-11-07)
has the design. Core 0 has no change.

### Step 2b: the user's view (built 2026-11-08, not tested on the S16)

The four parts of [the user's view](#the-users-view-the-screen-and-the-menu-proposal-2026-11-07),
as the owner accepted them (2026-11-08).

| Part | Status |
|---|---|
| The host mark in the sidebar's last row, in each state; the icon in the icon sidebar | Built; host tests of the mapping from the view, pad-screen tests of the fit (every theme, both bars, both sidebar styles) |
| The banners: "<product> linked", "Controller lost", "Relay on", "Relay off" | Built; host tests of the events and of their time; pad-screen tests of the fit |
| The relay screen: the dotted key map, the live view, the product, the battery, the rate | Built; pad-screen tests in every theme. Changed 2026-11-09 (owner): no key map; the live view and the product in the main part, a status column (link, battery, rate) on the right |
| The Controller entry: Mode (one edit of `added`), Device, Test (the buzz). Merge's rows not yet. Not in the default build | Built; host tests of the edit, the buzz and the lists with and without the port |
| `HostView` with the firmware and the live input | Built (`pad-rp/src/host_view.rs`) |
| The images | `overview-host-mark.png`, `overview-relay.png`, `overview-controller.png` |
| The round | To do: [the Controller screen round](m6-rounds.md#the-controller-screen-round-to-do) |
| The relay fixes (2026-11-09, after the relay round): the warm attach's resume (finding 1), the OLED's abort of a cut transfer and the screen's pace (finding 2), the new relay screen (finding 3) | Built; host tests (`oled_flush.rs`, pad-screen's relay tests). Round: [the relay fixes round](m6-rounds.md#the-relay-fixes-round-done-2026-11-09) |
| The relay improvements (2026-11-09, after the relay fixes round): the resume drives K and the attach trace (finding 1), the gyro bar at 360 dps with a peak hold and the live view in the controller's layout (finding 3) | Built; host tests (`pio_line.rs`, `host_trace.rs`, the gyro tests in `controller.rs`, pad-screen's live view tests). Round: [the relay improvements round](m6-rounds.md#the-relay-improvements-round-done-2026-11-09) |
| The session end (2026-11-09, after the relay improvements round, finding 1): before the relay's restart, `80 05`, a port reset and one descriptor read; the end note across the restart | Replaced by the carried session (the round's finding: the reset is the trigger). Round: [the session end round](m6-rounds.md#the-session-end-round-stopped-2026-11-09) |
| The carried session (2026-11-09, after the session end round): the relay's restart keeps the USB session; a resume and no reset after it, the device used at its old address with the carried toggles; the Switch host goes on with no handshake | Built; host tests (`carry.rs`, pad-identity's `a_carried_session_*`, padctl's `carried_session_trace`). Round: [the carried session round](m6-rounds.md#the-carried-session-round-stopped-2026-11-09) (stopped: the receiver lost its address) |
| The resume's EOP that the PIO times (2026-11-09, after the carried session round): the audit of the line through the restart; the old EOP held SE0 for about 4 to 7 µs | Built; host tests (`pio_line.rs`). Round: [the second try](m6-rounds.md#the-carried-session-round-second-try-done-2026-11-09) |

[§6.8.9](design/screen.md#689-the-added-controller-built-2026-11-08-not-tested-on-the-s16)
has the design. A pad-screen API change: gamepadii must know it.

### Step 2a: the relay (built 2026-11-08, not tested on the S16)

The owner's decisions (2026-11-07 and 2026-11-08): R2, an exact copy
of the full report in the S16's Switch Pro identity; Relay on restarts
the S16 as a Switch Pro for that boot, off goes back; the default is
off; no S16 keys in the copy; 132 MHz and 150 MHz.

| Part | Status |
|---|---|
| The global `added` (field 20: `off`, `merge`, `relay`; default `off`): the schema, the CDDL, `known_fields`, padctl `get`/`set global`, a golden fixture, `FIELDS.md`. Merge is stored; the merge runs since 2026-11-13 | Built. A wire change in every build |
| The seqlock handoffs (`pad-rp/src/relay.rs`): the report, the calibration, the rumble back | Built; host tests of a torn read and of a writer and a reader at full speed (`pad-rp/host-tests/tests/relay.rs`) |
| The device side (`pad_identity::switch_pro`): the copy with the S16's timer, the neutral report, the replies with the controller's state, the SPI reads with the controller's calibration; the S16's own MAC | Built; golden tests on the Pro 3's capture (`crates/pad-identity/tests/switch_relay.rs`) |
| Core 0 (`pad-rp/src/switch_pro.rs`): each report once, neutral after 100 ms, the calibration reads wait up to 800 ms, the rumble to core 1, a pause while a layer is open | Built |
| The mode: the one-boot restart, back through the hand-off (flags bits 4 to 7), the plug-in with relay saved | Built; host tests of the rules and of the hand-off |
| The Adapter 2's placeholder rule: a listen time of 1 s; an unprompted `81 01` is a placeholder, sent nothing; with no `81 01` after the serial read, from `80 02` on | Removed 2026-11-09 (a genuine Pro Controller sends an unprompted `81 01` too). Since 2026-11-11 the order of a Switch 1 ([below](#the-switch-1-order-built-2026-11-11-not-tested-on-the-s16)) |
| The frame clock only while the line shows a device | Built (a driver patch, `LINE_BUSY`) |
| The clock: 132 MHz (RP2040), 150 MHz (RP2350), in the host-port build | Built. The flash risk: [§10.3.1](design/rust-stack.md#1031-the-choice-m6-2026-11-06) |
| The record: `HostSwitchReply.relay` (field 27), the states `listen` and `placeholder`; `padctl host` prints it | Built. A wire change |
| The snapshot's `HostView` for step 2b (the screen) | Built; the screen and the menu are step 2b (built 2026-11-08) |
| The round | To do: [the relay round](m6-rounds.md#the-relay-round-done-2026-11-09) |

[§10.3.3](design/rust-stack.md#1033-the-relay-m6-part-3-step-2a-2026-11-08)
has the design.

### Step 2: the merge and the relay (design, for the owner's review)

Step 2 takes the decoded input of step 1 to core 0. It waits for the
owner's decisions at the end of this section. The Switch host round
passed (2026-11-07).

**The order (owner, 2026-11-07): the relay first, the merge after.**
The relay carries a controller alone to the host (for example the Pro
3 receiver to a PC as a Switch Pro with gyro and rumble). The merge
with the S16's keys comes in a later step on the same path.

**1. The handoff from core 1 to core 0.** Core 1 writes, core 0 reads,
and core 0 never waits.

| Option | How | For | Against |
|---|---|---|---|
| A. A seqlock record | Core 1 writes a sequence number (odd), the record (about 48 bytes: buttons, 4 stick axes, 3 accel and 3 gyro axes for each of 3 samples, the time), the number again (even). Core 0 reads the number, the record, the number; if they differ or are odd, it uses the last good copy | Core 0 never waits; one writer, as the zen state ([`zen.rs`](../pad-rp/src/zen.rs)); no lock | Core 1 can, in theory, write in a loop and core 0 never gets a good copy: not at 83 reports per second |
| B. Two buffers and an index byte | Core 1 writes the free buffer, then swaps the index | Simple | Core 0 can read a buffer while core 1 starts on it again after two reports in one pass (1 ms): not likely, but not excluded |
| C. The SIO FIFO | 8 words for each report | Hardware | Too small for a full record |

**Recommendation: A**, with a time stamp. Core 0 drops a record older
than 100 ms (see 6).

**2. Where the merge joins pad-core.** A new stage `merge` in
`pad_core::pipeline`, after `map_keys` and `directions`, before the
analog combine (`analog::combine`). The record goes in as a neutral
`Added` type in pad-core (no host types), and the stage:

- **Buttons.** The Switch Pro bits map to logical buttons
  (`pad_core::Buttons`) by position, as the S16's Switch Pro identity
  maps them back: B to `SOUTH`, A to `EAST`, Y to `WEST`, X to `NORTH`,
  L/R to `TL`/`TR`, ZL/ZR to `TL2`/`TR2`, minus/plus to
  `SELECT`/`START`, the stick clicks to `THUMBL`/`THUMBR`, home to
  `MODE`, capture to `MISC1`, the D-pad bits to the D-pad. The merge is
  an OR with the S16's keys. The SOCD of the D-pad runs after the OR
  (one D-pad). A profile option can turn the added buttons off.
- **Sticks.** The controller's sticks replace the S16's stick values
  when they are out of a dead zone (default 10 %); else the S16's keys
  win (its D-pad as a stick, its analog sticks). The calibrated values
  (`-32767..32767`) map to the frame's `u16` scale.
- **Gyro and accel.** The frame gets an `imu` part (three samples, raw).
  The Switch Pro identity sends it in bytes 13 to 48 of its full report
  as it came (the same units: both are Switch Pro reports). The Switch
  2 Pro identity sends its own IMU layout: the owner's Switch 2 capture
  must show the scale first. Without an added controller, zeros, as
  now.
- **Triggers.** The Switch Pro has digital ZL and ZR only: the
  triggers stay digital.

**3. The relay mode** (the controller alone to the host). Two options:

| Option | How | For | Against |
|---|---|---|---|
| R1. A merge with the S16's keys idle | The same path as the merge; a profile setting turns the S16's keys off | No new code path; the S16's keys can come back with a hotkey | The S16's own identity, not the controller's (the PC sees the S16) |
| R2. A copy of the full report | Core 0 sends the controller's report bytes as they came, with the S16's timer | The exact input, with no rounding | A second path in core 0; the identity must be Switch Pro; no S16 keys |

**Decided (owner, 2026-11-07): R2 for the relay** (the builder had recommended R1). The merge keeps R1's path for later.

*The builder's first recommendation: R1.* The PC always sees the S16's identity (the
RP2040 cannot be a hub). R1 has the same latency, and the S16's Fn key
still opens its menu.

**4. The settings** (a wire change; for the owner to accept):

| Setting | Where | Values | Default |
|---|---|---|---|
| `added` | global | `off`, `merge`, `relay` | `merge` (decided: `off`, owner 2026-11-08; built in step 2a) |
| `added_buttons` | profile | `on`, `off` | `on` |
| `added_sticks` | profile | `on`, `off`, `swap` (the controller's left stick to the S16's right) | `on` |
| `added_dead_zone` | profile | 0–50 % | 10 |
| `added_gyro` | profile | `on`, `off` | `on` |
| `added_rumble` | profile | `on`, `off` | `on` |

Each new field goes into the schema, the CDDL, `known_fields`, padctl's
`get`/`set`, a golden fixture and `FIELDS.md` (CLAUDE.md, "A new config
field"). The menu gets a page "Added controller" with `added` and the
state of the Switch host.

**5. The rumble back to the controller.** Core 0 already decodes the
host's rumble for the lights (the snapshot's feedback). Core 1's host
task reads it from the snapshot (core 1 already reads the snapshot each
frame) and gives it to the Switch host as 8 rumble bytes. In the S16's
Switch Pro modes the host's 8 rumble bytes can go out unchanged (to
check: the device side keeps the bytes, not only the levels). From XInput or HID, the two levels go through
`switch_pro::rumble_bytes`. The 50 ms resend of step 1 stays; a change
goes at the next poll. The channel's `HostSwitch` rumble wins while it
is not neutral (for the rounds).

**6. The latency, and a drop.**

- **Latency.** The controller's link and its 12 ms report period (83
  per second) come first. Then the host port's poll (at most one
  `bInterval` of the receiver), core 1's decode (a few µs), and
  the next core 0 pass (1 ms). The S16's own keys keep their 1 ms.
- **A drop** (a detach, no full report for 100 ms, or a handshake
  stop). Core 0 sees the record's time stamp grow old. After 100 ms it
  uses a neutral record: no buttons, the sticks at the centre, the IMU
  at zero. A button held on the controller at the drop thus releases.
  The S16's keys keep working. The OLED shows the state of the Switch
  host on the "Added controller" page.

**7. What is not in step 2.** Other controller types (XInput, the DS4,
HID gamepads): each needs its own decoder. A second added controller
(no hub). The DS4 relay for the PS4 (a separate part).

**The owner's decisions:**

1. The handoff: A (seqlock), recommended.
2. The merge stage's place and the button map above.
3. The relay: **R2, decided** (owner, 2026-11-07).
4. The settings and their defaults (a wire change).
5. The IMU in the Switch Pro identity as it came; the Switch 2 Pro after
   a capture.
6. The drop's 100 ms timeout.


### Step 3: the merge, updated (decided 2026-11-13)

**Built 2026-11-13** (builder): [rust stack §10.3.8](design/rust-stack.md#1038-the-merge-m6-part-3-step-3-2026-11-13).
Not tested on the S16: the [merge round](m6-rounds.md#the-merge-round-2026-11-13-the-switch-part-to-do)
decides.

What the relay and the gates rounds (2026-11-08 to 2026-11-12) changed
in step 2's design. Its open decisions are at the end.

**Already built, and the merge reuses it:**

| Part | Where | State |
|---|---|---|
| The handoff (option A, a seqlock) | `relay::REPORT` (`ReportBox`, `SeqLock`) | Built and measured: 0.25 ms from the host port to core 0. |
| The drop after 100 ms | `relay::FRESH_MS` | Built for the relay; the merge uses the same rule (a neutral record). |
| The controller's calibration | `relay::CalBox` | Read in the Switch host handshake. |
| The rumble back to the controller | `relay::RumbleBox` | Built for the relay. |
| The Switch host and its decode | `host_port`, `pad_identity::switch_pro::host` | Streams with the Pro 3 receiver and the Adapter 2. |
| `added=merge` | the global setting | Runs the port and the handshake; does nothing else yet. |
| Turning the port off | `host_port/power.rs` | Gate 4 passes. |

**What is new for the merge:**

1. **pad-core's `merge` stage** (step 2, item 2): the buttons by
   position, an OR with the S16's keys, the D-pad's SOCD after the OR;
   the sticks of the controller win out of the dead zone; the IMU as it
   came. It runs in core 0's pass, so **its code goes into `.ram_text`**,
   with a name on `tools/ram-text.py`'s list (design §10.3.5). The
   latency check (process, "Tests") shows its cost.
2. **The record for core 0**: the decoded input (about 48 bytes), not
   the raw report: core 1 decodes and calibrates once; core 0 only
   combines. A second seqlock next to `relay::REPORT`.
3. **The identities.** The merge works in every S16 mode. The IMU goes
   out only where the identity carries it: Switch Pro (as it came);
   Switch 2 Pro after a capture; the PS3 (the DualShock 3's axes) is
   an open question; XInput, HID and the keyboard have none.
4. **The settings** (step 2, item 4): five profile fields, a wire
   change. Menu rows on the Controller page.
5. **RAM.** The merge needs little: the record and a few counters.
   If it needs more, it shares the capture log's 32.9 KB (owner,
   2026-11-12: a capture boot does not merge).

**What the relay taught, for the merge:**

- **The latency is better than the relay's in the PC modes.** The relay
  waits for the host's read of the Switch Pro endpoint (`bInterval` 8:
  4 to 4.5 ms in the mean). The merge goes out in the S16's own mode,
  read each 1 ms in XInput, XInput++ and HID. So the merge adds about
  0.25 ms (the handoff) plus at most one core 0 pass (1 ms). In Switch
  Pro mode it waits for the 8 ms read as the relay does.
- **The newest input wins** at each step, as in the relay's IN endpoint
  (2026-11-12). Core 0 reads only the newest record.
- **Use the dongles for its rounds** (the Pro 3 receiver, the
  Adapter 2), not the wired genuine Pro (owner, 2026-11-12).
- A Pro that stays powered over a restart of the S16 may not answer a
  new handshake; a replug clears it (finding 6, 2026-11-12).

**The owner's decisions (taken 2026-11-13: the recommendations):**

1. Buttons: by position (B to South, A to East, Y to West, X to North,
   …); a press on either counts (OR); the SOCD runs after the OR on the
   one D-pad.
2. Sticks: the controller wins out of a 10 % dead zone; else the S16's
   own sticks or D-pad-as-stick.
3. All five profile settings: `added_buttons` on, `added_sticks` on
   (off, swap), `added_dead_zone` 10 %, `added_gyro` on, `added_rumble`
   on.
4. Motion in the PS3 mode: zeros for now; the DualShock 3's axes after
   a PS3 test.
5. Tournament mode (M9): the merge is allowed, with no macros; M9 may
   decide more.
6. Fn opens the menu during the merge, as in the relay.

The questions as they were:

1. The button map by position (step 2, item 2), and an OR with the
   S16's keys.
2. The sticks: the controller wins out of a 10 % dead zone; or a fixed
   choice per profile (`added_sticks`: on, off, swap).
3. The five profile settings and their defaults (step 2, item 4).
4. The IMU in the PS3 mode: send the controller's motion as the
   DualShock 3's axes, or zeros.
5. The macros stay off in the merge (decision of 2026-11-10); the
   tournament mode (M9) turns the merge off, or keeps it with the
   controller's buttons only.
6. The S16's Fn key opens the menu during the merge, as in the relay.

### The user's view: the screen and the menu (proposal, 2026-11-07)

**Accepted (owner, 2026-11-08): all four parts.** Relay switches the USB identity to Switch Pro for the boot by itself; the default mode is Off; the relay is an exact copy (no S16 keys added). See [decisions](decisions.md), 2026-11-08.

The owner asks (2026-11-07) where the added controller shows on the
OLED and in the menu, so that the user sees that it works. A proposal
for review; design §6.8 gets the result.

**A status mark.** One mark for the host port, in the sidebar (a text
row `Pad+` with a short value, or an icon in the icon sidebar: a small
gamepad with a link):

| State | Mark |
|---|---|
| No device | no mark |
| A device, not a controller (a keyboard) | `USB` |
| Handshake running | the mark blinks |
| Streaming, merge | `Pad+` and the battery (0–4 bars) |
| Streaming, relay | `RLY` and the battery |
| Stopped (no reply, a gate) | `Pad!` |

**Banners** (the existing banner, about 1 s): "Pro Controller linked"
(the product string), "Relay on", "Relay off", "Controller lost". No
banner over the game screen's splash (the BannerHold rule).

**The relay screen.** In relay mode the S16's keys are not in the
report, so the main screen changes: the key map goes dim (outlines
only), and the middle shows the relay: `RELAY`, the product, the
battery, the report rate, and a live view (two small circles with a
dot for each stick; a mark for each pressed button; one bar for the
gyro's size). The user sees at once that the controller's input goes
through. Fn still opens the menu; the menu has "Stop the relay".

**A menu entry: Controller** (after Rumble; the gamepad-with-link
icon). Its rows:

1. *Mode*: Off, Merge, Relay (a global setting, `added`).
2. *Device*: the product, the state, the battery, the firmware (read
   only; "none" when the port is empty).
3. *Test*: a live page with the sticks, the buttons and the gyro, and
   a rumble test (a short buzz on A).
4. *Merge* rows (in Merge only): Buttons on/off, Sticks on/off/swap,
   Gyro on/off, Rumble on/off: the per-profile settings of step 2.

**The LEDs.** None at first: the keys' LEDs keep the S16's own
effects. A later option can light the keys the controller presses.

**Decided (owner, 2026-11-07): the host port goes into the default build**, after the gates in [decisions](decisions.md) (2026-11-07). Before:
the host port is in the
`host-port` test build only today (the 120 MHz clock, the PIO, core 1's
time). A relay or merge for users needs the host port in the default
build, or a second release UF2. The costs: about 25–30 KB of flash,
the clock change, and core 1's time (the frame clock, about 3–4 %).

### The capture proxy (owner, 2026-11-07; after the long-packet fix)

The S16 between a Switch (device side) and the 8BitDo dongle (host
port), to learn what a real Switch does that a PC host does not
([decisions](decisions.md), 2026-11-07). What the log must hold, so
that one capture answers the question (from the 8BitDo session):

1. One clock: µs since the device side attached. The host port's
   enumeration of the dongle goes on the same clock.
2. Each packet in full (up to 64 bytes), with its direction and
   endpoint; each EP0 SETUP packet and its data stage.
3. The bus events: the dongle's detaches and enumerations; the
   Switch's suspend, resume and bus reset; the frame gaps if cheap.
4. The key check: whether the dongle ever sends a `0x30` report to
   the Switch, and when, from the Switch's first request.
5. Two captures if possible: the controller on at plug-in, and the
   controller turned on after plug-in.

The output for the PC: plain text lines, `t_us dir ep len hex`. The
device side shows the dongle's own descriptors and strings (read
before it attaches) and passes the class requests to the dongle. The
log survives the move from the Switch to the PC.

#### Stage 1, as built (2026-11-11)

Stage 1 is the S16 alone in Switch Pro mode, plugged into a Switch 1:
the log of what the Switch does to a Switch Pro Controller's device
side (decisions 2026-11-11). Stage 2 adds the dongle on the host port,
on the same clock ([below](#stage-2-the-proxy-owner-2026-11-11-built-not-tested-on-the-s16)).

- **Arm:** hold B1 + L3 at plug-in. B1 gives the Switch Pro; L3 arms
  the capture. Both keys wait for their release. A restart or a crash
  does not arm. `main` erases the log's flash before the USB starts.
- **The OLED:** `REC N` in place of the profile name (N entries), then
  `REC save N`, `REC saved N` or `REC fail`; `REC full N` when the log
  is full.
- **What goes in** (items 2 and 3 of the list above): each SETUP
  packet, each EP0 OUT data stage in full, each EP0 IN data stage's
  length, the status (`ack`, `stall`, `address`), a stopped data stage
  (`abort`); each packet on the other endpoints, its trailing zeros
  trimmed; the attach, the detach, the bus reset, suspend and resume.
  The first 4 `0x30` reports after each bus reset are in full; then a
  `skipped` event counts the run before the next entry. The clock is
  µs since the boot; `attach` marks the device side on the bus
  (item 1).
- **The stop:** 30 s after the first `SET_CONFIGURATION` (a proxy
  capture: the last one, 2026-11-12), a full log
  (32 KB), or 60 s after the boot with no configuration. Then the save
  (about 0.2 s of page programs).
- **On the PC:** `padctl capture get` prints the header and one line a
  entry, `t_us dir ep len hex`; `--out FILE` writes the text and the
  raw log (`FILE.bin`). `padctl capture clear` erases it.
- **Not in stage 1:** the frame gaps (the SOF count), the host's take
  of an IN packet (the time is when the pad arms it), the EP0 status
  stage's own packet. Item 5 (two captures) is two plug-ins: the second
  overwrites the first, so read it between them.

Code: `pad-rp/src/capture/` (the driver wrapper and the save),
`crates/pad-proto/src/capture.rs` (the format, the recorder, the
parser), `tools/padctl/src/capture.rs`. Flash: configuration
§7.2.3. The round: [the capture round](m6-rounds.md#the-capture-round-stage-1-2026-11-11-pass).

**The second step (built 2026-11-11, not tested on the S16):** the
capture runs in every device mode but learn mode. L3 with any boot key
arms it in that key's mode, L3 alone in the mode at plug-in, and the
arm marker (`padctl capture arm`, the menu's Maintenance → Capture)
arms the next plug-in. Each mode names its stream reports; a repeated
OUT packet is counted. Details: configuration §7.2.3 and decisions
2026-11-11. The round: [the capture round, every mode](m6-rounds.md#the-capture-round-every-mode-2026-11-11-pass) (passed).

#### Stage 2: the proxy (owner, 2026-11-11; built, not tested on the S16)

The S16 on a Switch 1 (its device side) with a Switch Pro device on its
host port: a genuine Pro Controller, or the 8BitDo USB Adapter 2 with
its controller. The S16 passes the reports between the two, and the
capture log keeps both sides on one clock. Two goals:

- **(a) The genuine Pro Controller's reply to `21 21`** (the MCU
  configuration). The S16's own reply was 34 zero bytes, and a Switch 1
  sent `21 21` again each 16 ms until the log was full (stage 1, K9).
  No record on main has the genuine reply: the host record keeps only
  the last report, and the attach trace keeps no report bytes. So the
  identity now has a **provisional** reply from joycontrol
  (`MCU_CONFIG_REPLY` in `pad_identity::switch_pro`: `01 00 FF 00 08 00
  1B 01`, zeros, and the CRC-8 `C8` at byte 48), tested. The round's
  first capture gives the genuine bytes, and the round compares them.
- **(b) What the Adapter 2 needs from a host.** On the S16's host port
  it sends `81 01`, answers no string read and never answers `80 02`
  (O6). On a real Switch it works. The proxy shows what the Switch sends
  it, in which order and with which times, and what it answers.

**What the proxy forwards (as it came):**

| Direction | What | How |
|---|---|---|
| Switch → device | Each OUT report on the device side's EP 1 OUT (`80 xx`, `01 …`, `10 …`), with its length (2, 49 or 10 bytes) | Core 0's OUT task puts it in a queue; core 1's host task sends it on the device's OUT endpoint after the next poll (the task wakes at once) |
| Device → Switch | Each IN report that the host port's poll gets (`81 xx`, `21 …`, `30 …`) | Core 1 puts it in a queue; core 0's input loop sends it at the next free IN packet, padded to 64 bytes |

Two queues of 8 reports, one for each direction (`pad-rp/src/proxy/`).
A full queue drops the oldest report and counts it (the defmt log at
the detach).

**What the S16 does itself (it cannot be transparent on the RP2040):**

- **The enumeration, on both sides.** The RP2040 is not a hub. Its host
  port enumerates the device first, in the order of a Switch 1
  (`host_enum.rs`). Its device side gives the Switch the S16's own
  Switch Pro descriptors and strings: those of a genuine Pro Controller
  (the tmk capture). The device's own descriptors go into the log (the
  device descriptor and the first 64 bytes of the configuration), so a
  difference shows.
- **The string reads on the host port.** The Switch reads strings 1 to
  3 after its enumeration. embassy-usb answers a string read inside its
  stack, with no wait, so the device side cannot pass it on. The host
  port reads strings 1 to 3 itself (`wLength` 0x40) after its
  enumeration, as the Switch does, and logs the result (the bytes, or a
  stall or a timeout).
- **EP0.** The Switch 1 sent no class request in stage 1 (no
  `SET_IDLE`, no `SET_REPORT`). The S16 answers EP0 as before and does
  not pass EP0 requests on.
- **The start.** The device side comes on the bus only when the host
  port has a configured device, at most 10 s after the boot
  (`proxy::READY_WAIT_MS`). So the device is there before the Switch's
  first request. The time between the device's configuration and the
  Switch's first OUT report is about 0.8 s longer than on a real Switch:
  the Switch's own enumeration of the S16 comes in between.
- **A detach on the host port** reaches the Switch (2026-11-12, finding
  T8): the device side leaves the bus (its USB pull-up off) and comes
  back when the host port has a configured device again, after at least
  0.5 s off (`proxy::leave_bus`, `queue::may_return`). The Switch then
  enumerates the S16 again and sends a new handshake, as with a real
  device. The queues are cleared at the detach. The log shows the
  host port's `h-event detach`, the device side's `event detach`, the
  new enumeration, then `event attach` and the Switch's enumeration.
  Before 2026-11-12 the device side stayed on the bus: the 8BitDo USB
  Adapter 2 detaches and attaches again at each link of its
  controller, and after the second sync in T8 the Switch got no new
  handshake (steady player lights, no input). The relay boot (no
  capture) keeps its device side on the bus: there the S16 is the
  Switch's controller itself (decisions 2026-11-12).
- **The timing.** Each report waits for the next poll on the other
  side: up to one `bInterval` (8 ms for the Pro Controller) and one input
  pass (1 ms). The OUT report goes after a poll of the device, or at
  once when the host task waits.
- **The packets.** At most 64 bytes, full speed. An IN report to the
  Switch is always 64 bytes (the Pro Controller's are).
- **No own replies.** The S16's Switch Pro state machine does not run,
  and the host port's handshake does not run. The rumble does not reach
  the S16's lights.

**The log** (configuration §7.2.3): each entry of the host port has bit
7 of its kind (`h-setup`, `h-out`, `h-in`, `h-event` in `padctl capture
get`), and the header has the flag `FLAG_PROXY`. The host port side has
its own stream filter (the device's `0x30` reports on IN 1: 4 in full
after each attach, then a count) and its own repeated-OUT filter. A
Switch 1 sends a rumble report each 64 ms with a new counter, so both
sides log each one: the log can be full before 30 s. Its start is the
point.

**The arming.** No new setting and no new boot key:

1. The host-port build.
2. The global `added` at `relay`, saved: the plug-in is then a Switch
   Pro (the relay boot). B1 with relay saved gives the same mode.
3. A capture armed at that plug-in: L3 (the key above X) held, or the
   arm marker.

All three: the proxy. A relay boot with no capture is the relay, as
before. A capture with `added` off is stage 1 (the S16 alone).

**The code:** `pad-rp/src/proxy/` (the queues, the start; the pure part
`queue.rs` with host tests), `pad-rp/src/host_port/proxy.rs` (the string
reads, the sends), `pad-rp/src/switch_pro.rs` (the device side's path),
`crates/pad-proto/src/capture.rs` (the host port entries). The round:
[the capture round, stage 2](m6-rounds.md#the-capture-round-stage-2-to-do).

### The Adapter 2's placeholder (input for the next step, 2026-11-07)

**Replaced.** The placeholder rule below was built on 2026-11-08 and
removed on 2026-11-09: a genuine wired Pro Controller sends the same
unprompted `81 01`, and the rule blocked it. Since 2026-11-11 every
`057e:2009` device gets the order of a Switch 1
([below](#the-switch-1-order-built-2026-11-11-not-tested-on-the-s16)).
Nothing here conflicts with it: the order does not depend on an
unprompted `81 01`, and the Switch sends `80 01` itself. The notes stay
as the record of the Linux tests.

From the 8BitDo session's Linux tests (not yet checked on the S16).
In forced Switch mode the Adapter 2 shows two kinds of `057e:2009`:

- **The placeholder** (the controller is not linked): about 3 ms
  after the setup it sends an unprompted `81 01 00 03` with the
  adapter's own MAC. It detaches about 0.63 s after the attach, even
  with no OUT report. An `80 02` makes it drop at once (or, on the
  S16, gets no reply). Each wake-up also has a short `057e` device of
  130–170 ms.
- **The linked device**: it stays attached for seconds to minutes and
  sends nothing unprompted. Then `80 02` gets `81 02` in 7 ms, and the
  whole handshake passes, `80 03` included.

The rule to try in the Switch host: after the setup, listen for
about 1 s. An unprompted `81 01` means a placeholder: send nothing,
let it drop, and wait for the next enumeration. A device that stays
attached and silent for 1–2 s gets the handshake, from `80 02` on.
Whether the Adapter 2 also needs the serial read is not known. The
controller may link
only after a few placeholder cycles that the host lets die. The Pro 3
receiver and the Ultimate dongle keep the current order: the serial
read, then `81 01`, then the handshake.

### The Switch 1 order (built 2026-11-11, not tested on the S16)

The host port talks to a Switch Pro device in the order and with the
times of a real Switch 1: the capture round, stage 1
([M6 rounds](m6-rounds.md#the-capture-round-stage-1-2026-11-11-pass)).
The order of `hid-nintendo` (2026-11-09) streamed with the Pro 3
receiver only. The Ultimate answered it and dropped about 3 s after
the serial read; the Adapter 2 left at `SET_CONFIGURATION`, or (linked)
did not answer `80 02`.

| Part | Status |
|---|---|
| The enumeration (every device): the first read of 18 bytes, the device descriptor 8 then 18 bytes on address 0, `SET_ADDRESS`, the configuration 9 then all, string 0 (`wLength` 0x82), `SET_CONFIGURATION`, the configuration again, the HID report descriptor, string 0 (`wLength` 0xFF). The S16's own code in place of `embassy-usb-host`'s `enumerate` (`pad-rp/src/host_enum.rs`, `host_port::enumerate`) | Built; host tests with the capture's SETUP packets (`pad-rp/host-tests/tests/host_enum.rs`) |
| The handshake (`057e:2009`): strings 1 to 3 (`wLength` 0x40), a pause of 1.5 s, `00 00` ×2, `80 05`, `00 00`, `80 01`, `80 02`, then the subcommands about 16 ms apart from `03 30` to `40 01`, a pause of 0.6 s, `48 01`, `21 21`, a rumble report, `30 01`. Each report has the capture's length, rumble bytes and counter. One table of steps with the gaps (`pad_identity::switch_pro::host::STEPS`). It replaces the order of `hid-nintendo` | Built; host tests: the host against the S16's replies of the capture, each report byte for byte and each gap to one poll (`the_switch_1_order` in `crates/pad-identity/tests/switch_host.rs`), and the models of the receivers |
| Ready: after `30 01`, with a full report in the last second (the controller streams from `03 30` on). Then a rumble report `0x10` each 64 ms, neutral too (the Switch's rate in the capture) | Built; host tests |
| The record: new step codes `0x0000` (the empty report) and `0x1000` (the rumble report); `0x8101`, `0x8003` and `0x0138` are gone; the state `status` (3) is not sent. padctl prints the new codes | Built. No wire format change |
| The round | Passed 2026-11-11, but not with the Adapter 2: [the Switch 1 order round](m6-rounds.md#the-switch-1-order-round-2026-11-11-pass-the-ultimate-streams-the-adapter-2-does-not) |

[§10.3.1](design/rust-stack.md#1031-the-choice-m6-2026-11-06) ("The
enumeration of a Switch 1") and
[§10.3.2](design/rust-stack.md#1032-the-switch-host-m6-part-3-step-1-2026-11-07)
have the design.

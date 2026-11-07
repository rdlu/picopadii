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
| Part 3: an added controller (idea, owner 2026-11-07) | Not designed. Next after the host port, before the DS4 relay (owner, 2026-11-07); Switch modes first | [Part 3](#part-3-an-added-controller-idea-2026-11-07) |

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
| The channel: `HostPort` (25), capability `HostPort` (16); `pad-client::host_port`; `padctl host`; `mise run pad:host` | Built. A wire change ([PROTOCOL.md](../crates/pad-proto/PROTOCOL.md)) |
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

## Part 3: an added controller (idea, 2026-11-07)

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
  handshake (`80 02`, `80 04`, subcommands), proven on the S16 with
  the 8BitDo dongle.
- The settings: which keys and sticks map where, in the profile.

**Costs and limits:** the controller's own delay (its wireless link
and its poll interval, likely 4 to 10 ms) adds to the S16's 1 ms. The
S16's own keys stay the fast path.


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

---
title: "PS3 notes"
weight: 3
---

## 5.4 The PS3 identity: a DualShock 3 on USB (M6 part 1, 2026-11-06)

The research and the design of the PS3 mode, the first part of M6
([M6 plan](../m6-plan.md); the order is the owner's, 2026-10-30, in the
[decisions](../decisions.md)). The pad is a wired **DualShock 3**,
`054C:0268`. The PS3 asks for no authentication from a wired pad, so
the mode needs no signer and no host port. No capture of our own
exists. **Every value here is unverified until a PS3 takes the pad**
(the round is in the [M6 rounds](../m6-rounds.md)).

### The sources

| # | Source | What it gives | Confidence |
|---|---|---|---|
| S1 | Linux, [`drivers/hid/hid-sony.c`](https://github.com/torvalds/linux/blob/master/drivers/hid/hid-sony.c) (master, and the tags v3.10 and v4.5; read 2026-11-06) | The input report (49 bytes, ID 1: `sixaxis_raw_event`), the button usages (`sixaxis_keymap`), the feature reports 0xF2 (17 bytes) and 0xF5 (8 bytes) that the driver reads before it takes a pad, the output report (`sixaxis_output_report`), and checks on a real pad's report descriptor (148 bytes, byte 83 is `0x75`) | High: it drives real pads. But it is a PC host, not the console |
| S2 | GIMX, [`GIMX-firmwares/EMUPS3`](https://github.com/matlo/GIMX-firmwares) (`Descriptors.c`, `emu.c`) and [`GIMX`](https://github.com/matlo/GIMX) (`shared/gimxcontroller/src/ds3.c`); GPLv3 | An adapter that a PS3 takes as a DualShock 3, in use since 2014: the descriptors, the strings, the replies to every feature report that the console reads ("Dualshock 3" arrays from a real pad), the default input report | **The best source**: it works on the console. We read the values; we take no code |
| S3 | vivid, [`isage/vivid`](https://github.com/isage/vivid) (MIT; `module/src/main.c`, `vivid-private.h`) | A PS Vita plugin that is a DualShock 3 for a PS TV: a second, independent set of the same replies and report layout | Medium (a PS TV, not a PS3) |
| S4 | `lsusb -v` of a real DualShock 3 (bbs.archlinux.org, topic 150236) | The device and configuration descriptors of a real pad | High for these bytes |
| S5 | GP2040-CE, `src/drivers/ps3` | Only the list of requests that a console sends: GET 0x01, 0xEF, 0xF2, 0xF5, 0xF7, 0xF8; SET 0xEF, 0xF4, 0xF5 | Quirks only (rule: never its values) |

psdevwiki returned 403 to the research; its DualShock 3 page is a
source to read later.

### What is known

**The device** (S4; the fixture
`crates/padii-identity/tests/fixtures/ds3-gimx-lsusb.bin`):

- USB 2.00, class 0, EP0 64 bytes, `054C:0268`, `bcdDevice` 1.00.
- The strings "Sony" and "PLAYSTATION(R)3 Controller" (S2). **No serial
  string** (`iSerialNumber` 0).
- One configuration: bus powered, 500 mA, no remote wakeup.
- **One HID interface**: `bcdHID` 1.11, a report descriptor of 148
  bytes; interrupt OUT `0x02`, then IN `0x81`, 64 bytes, 1 ms.
- The report descriptor is S2's. GP2040-CE has the same 148 bytes. S1's
  checks on a real pad's descriptor pass (the tests in
  `crates/padii-identity/tests/ps3.rs`).

**The input report, 49 bytes, report ID 1** (S1, S2, S3 agree):

| Byte | Field |
|---|---|
| 0 | report ID 1 |
| 1 | 0 (S1 drops a report whose byte 1 is 0xFF) |
| 2 | Select, L3, R3, Start, Up, Right, Down, Left (bit 0 first) |
| 3 | L2, R2, L1, R1, Triangle, Circle, Cross, Square |
| 4 | PS (bit 0) |
| 6–9 | left X, left Y, right X, right Y; 0x80 is the centre |
| 14–25 | the pressure of Up, Right, Down, Left, L2, R2, L1, R1, Triangle, Circle, Cross, Square |
| 29–40 | the status: plug, battery, connection, and constants (S2: `03 05 10 00 00 00 00 02 FF 77 01 80`) |
| 41–48 | the accelerometer and the gyro, 10 bits, big endian (S2 at rest: `02 00 02 00 01 90 02 00`) |

The D-pad is four bits, not a hat. So the four directions are four
buttons: the pad sends what the D-pad mode and the SOCD stage give, and
two opposite bits can be set when SOCD is off. The firmware makes SOCD
"off" into "neutral" for the PS3, as for the Switch identities
(§6, the `socd` stage).

**Pressure.** The S16 is digital. A pressure byte is 0xFF when its
button is pressed and 0 when it is not. L2 and R2 take the frame's
analog trigger when the button is not pressed, as the HID gamepad does.

**The feature reports.** The console reads and writes them on EP0 with
GET_REPORT and SET_REPORT, type 3 (feature). Every reply is 64 bytes,
cut to `wLength`: the start is S2's array, the rest is 0. An ID not in
this table stalls.

| ID | GET (pad to console) | SET (console to pad) |
|---|---|---|
| 0x01 | S2's constant reply (44 significant bytes) | — |
| 0xEF | S2's calibration reply; byte 7 is the selector of the last SET 0xEF (0xB0 before) | data byte 6 is the selector |
| 0xF2 | 17 bytes: `F2 FF FF 00`, the pad's Bluetooth address, `00 03 50 81 D8 01 8A` | — |
| 0xF4 | — | taken and dropped ("enable"; S1 and S2 send `42 0C 00 00`) |
| 0xF5 | `01 00` and the host's address | data bytes 2–7: the host's address (the console pairs the pad) |
| 0xF7 | S2's constant reply | — |
| 0xF8 | S2: `00 01 00 00`, then 0xEF's bytes with the selector at byte 7 | — |

- **The pad's address** comes from the flash's unique ID, as the Switch
  Pro's does (`switch_pro::address_from_uid`). So it is the same at each
  plug-in, and the console sees the same pad.
- **The state** (the host's address, the selector) is RAM in
  `padii_identity::ps3::Features`, on core 0's EP0 handler. No flash
  write. A bus reset keeps it; a power-on clears it, as on a real pad.

**The output report.** It comes as SET_REPORT type 2 on EP0, with no
report ID in front of the data (S1: `sixaxis_output_report`). Byte 2 is
the right (small) motor, on or off; byte 4 is the left (big) motor's
force; byte 9 is the LED mask (LED 1 is `0x02`). The firmware publishes
the rumble as two motor strengths (the left force, and 0xFF when the
right motor is on), so rumble shows as light. The LED mask is read and dropped. The
OUT endpoint `0x02` is read and dropped: no source shows that the
console uses it.

### No vendor interface: the channel on EP0

The identity has **one interface**, as a real pad. A second interface
(the channel's vendor interface) is a risk with no gain: the console
expects the device of S4, and on Windows the Xbox mode showed that a
host can fail a device with one interface too many (§8.11). So the
control channel answers on EP0 only: vendor requests to the device, as
in the Switch (HORI) identity. hid-sony on a PC stays bound.

**No passive mark.** The real pad has no serial, so the pad has none:
a serial string is a difference that the console can see. So
`padii-client`'s probe verdict for `054C:0268` is `Probe`, as for the
HORI ID: a program sends one `Hello`, and a real DualShock 3 stalls the
vendor request.

**The interface count.** The mode has one interface. The firmware's
embassy-usb build allows six (`max-interface-count-6`, for XInput++).
The XInput rule of four interfaces does not apply.

### The buttons

The PlayStation names go by position, as on every PlayStation pad:
South is Cross, East is Circle, West is Square, North is Triangle.
Home is PS. Select and Start are S1 and S2. Capture (A2) and C, GL and
GR have no DualShock 3 button: they send nothing. The OLED history
uses the DualShock 3 names of `Platform::Ps3`: the PlayStation names,
with `Select` and `Start` for S1 and S2 (`Platform::Ps` has the PS4
names, `Share` and `Options`). A2 keeps its logical name, `A2`. A
model has no labels for `Ps3`: `Labels::get` reads its `ps` labels.

### What is unknown

Each of these values is S2's, where S2 and S3 differ or where only one
source has it. A capture of a real DualShock 3 on a PS3 confirms or
replaces them:

- byte 4 of the 0x01 and 0xEF replies: S2 `0x07`, S3 `0x0B`;
- the calibration bytes 17–20 of 0xEF: S3 has other numbers;
- 0xF2 byte 16: S2 `0x8A`, S3 `0x8B`;
- all of 0xF7, and 0xF8 byte 1 (S2 `0x01`, S3 `0x02`);
- the status bytes 29–40 of the input report;
- whether the console needs the pad to send motion data that changes;
- whether the console sends rumble on SET_REPORT or on the OUT
  endpoint. The firmware takes SET_REPORT only.

**The PS button and pairing.** On a real pad, the console pairs the
pad on USB (SET 0xF5), and the user presses PS to start. The round
checks both.

### The tests

- `crates/padii-identity/tests/ps3.rs`: the descriptors against the
  fixture; S1's checks on the report descriptor; the report lengths;
  the neutral report against S2's default; the buttons, the D-pad, the
  pressures, the sticks and the triggers; each feature reply against S2
  and S3; SET 0xF5 and 0xEF; the output report.
- `tools/vpad/tests/ps3.rs` (layer 2): the virtual pad through Linux's
  hid-sony. hid-sony reads 0xF2 and 0xF5 before it makes the input
  device, so the device proves those replies to a real host. Every
  button, the D-pad and the L2 and R2 pressure reach evdev.
- `pad-rp/host-tests`: the mode's report is the identity's; the menu
  lists; SOCD "off" is neutral on the PS3.

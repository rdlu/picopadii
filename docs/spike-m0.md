---
title: "M0 spike"
weight: 23
---

The M0 spike checks that embassy-rp and embassy-usb can carry this
firmware. Exit test ([roadmap](roadmap.md)): the S16 works as XInput on
Linux and Windows; loop time, binary size, RAM and latency are recorded
against the C++ firmware; then a go or no-go for embassy.

**Outcome (2026-10-25):** the exit test passes, and the decision is
**go** for embassy ([decisions](decisions.md)). The XInput default keeps
the four interfaces; the smaller sets stay build options.

## What the spike has

- `pad-core`: the logical buttons (neutral names on the GP2040-CE bit
  positions), the frame, the eager debounce, and the `map` stage. Host
  tests, with a randomised bounce test for the debounce.
- `pad-identity`: the descriptor model with no USB stack types, and the
  XInput identity: descriptors, the 20-byte report, rumble and LED
  feedback. The descriptors equal, byte for byte, the descriptors of the
  S16 on GP2040-CE (read from sysfs on 2026-10-25, fixture
  `crates/pad-identity/tests/fixtures/xinput-s16-gp2040.bin`). Two
  smaller sets for the descriptor test below.
- `pad-rp`: the binary. Core 0 reads 20 GPIOs, debounces them, maps
  them, and writes one report each host poll. Core 1 drives 16 WS2812 LEDs on GPIO 28 from the
  snapshot (blue when idle, white when pressed, red for rumble).
- The screen (`pad-rp/src/screen.rs`, core 1): a smoke test of the OLED
  on I2C0 (GPIO 0 SDA, GPIO 1 SCL, 400 kHz). It looks for a display at
  0x3C, then 0x3D, tells an SSD1306 from an SH1106, and draws a frame
  each 50 ms, sending only the pages that changed. With no display the
  task ends and the rest runs as before. The result goes to the defmt
  log and to `screen::DETECTED` (layout in its doc comment), for the
  stats later. It adds 14.1 KB of flash and 1.5 KB of RAM (RP2040,
  default build). What it shows is under "Checks on hardware" below.
- BOOTSEL: hold **S1 + S2** (GPIO 16 + 17) at plug-in, or hold
  **S1 + S2 + A1** (GPIO 16 + 17 + 20) for 2 s while the pad runs.
- Debounce (design §9.5, §9.6 rule 1): a press shows on the first read
  that sees it; a release shows once the pin has read released for 5 ms
  with no pressed read in between. Bounces never end a press; only
  releases wait.
- `measure` feature: toggles GPIO 22 each time a report is queued, times
  each key edge and the input pass, and answers the measure stats
  request below.
- `inject` feature (implies `measure`): injected presses, timed the same
  way.
- `xinput-if0` and `xinput-if01` features: the smaller descriptor sets.
- Crashes with no probe: a panic or a HardFault leaves a crash record in
  RAM and restarts the pad ([below](#crash-record)). The `probe` feature
  keeps panic-probe instead, for a board with a debug probe.
- `panic-test` feature: hold **S1 + S2 + A2** (GPIO 16 + 17 + 21) for
  2 s to panic, to try the crash record.

The board data came from GP2040-CE's COSMOX config. **Verified on the
S16 on 2026-10-25:** the pin map (20 keys), the LED order, the OLED (an
SSD1306 at 0x3C on I2C0, GPIO 0 and 1), and the key positions on the
screen (`board::SCREEN_KEYS`; each circle fills for its key).

## Results (2026-10-25, the S16 on Linux, xpad)

| Item | picopadii M0 | GP2040-CE (fork v0.7.12-174) |
|---|---|---|
| Flash (text) | 31.5 KB (RP2040), 32.0 KB (RP2350); `inject` 35.0 KB | about 1.2 MB |
| RAM (data + bss) | 12.0 KB, of which 8 KB is the core 1 stack; `inject` 12.8 KB | |
| Descriptors | equal to the capture, byte for byte | the capture |
| Pin map (20 keys, xpad events) | 20 of 20 correct: the COSMOX data is right for the S16 | not checked (a profile was active) |
| LED order | correct (white under the pressed key) | |
| OLED | SSD1306 at 0x3C on I2C0 (GPIO 0, 1); key circles correct, but they look unbalanced; the LEDs stay instant with the screen on core 1 | |
| Input pass | mean 6.1 µs, max 203 µs; one scan each 50 µs | |
| Sending | on change (since `68e7387`) | on change |
| Key edge → host took the report | p50 ≤ 768 µs, p99 ≤ 2.24 ms (124 edges) | not measurable from the host |
| Injected press → host took the report | p50 ≤ 640 µs, p99 ≤ 1.6 ms, nearly even over 0–1.1 ms (620 presses) | |
| Round 3 (stats v2, reset before a 10 s capture) | key edge → taken mean 712 µs, p50 ≤ 704 µs, p99 ≤ 2.86 ms (95 edges); injected mean 622 µs, p50 ≤ 640 µs, p99 ≤ 1.15 ms (488); edge → armed mean 68–78 µs; 0 usbmon drops | |
| Crash record | survives a watchdog reset and BOOTSEL; read over USB (clears) and with picotool; crashes counted; xpad's request answered (no warning) | |
| Windows (owner's PC, 2026-10-25) | all three sets (4 interfaces, `if0`, `if01`): "Xbox 360 Controller for Windows", every input in `joy.cpl`, the browser tester sees an XInput pad and its rumble turns the LEDs red; no flicker or crash with the capabilities replies. Steam not tried. | |
| `if01` on Linux | xpad binds interface 0; all 11 buttons, the D-pad and both triggers give events | |

History of the latency numbers:

1. The first M0 loop armed a report each poll and waited until the host
   took it. Key edge → taken: 2.9–4.0 ms, mean 3.8 ms. A report held pins
   one poll old and waited one more poll, and this host took a report
   only each 2 ms: xpad sends its next request after a report comes in,
   and the next request waits for a later frame.
2. Send on change: the endpoint stays empty, so the host asks each 1 ms
   (NAK), and a change goes out at the next request. Key edge → taken is
   now spread over 0–1.1 ms, as expected for a 1 ms poll.

Known faults in the numbers: in round 2 the means and maxima showed
65535, from edges that waited seconds for a host that did not poll. Since
layout v2 such edges are skipped and counted, and `hwtest --measure`
resets the stats before the capture; round 3 has no 65535. The usbmon
"Whole ms" column is not useful: the host's completion times are not
aligned to the 1 ms frames (round 3: 44 %, min interval 1.25 ms).

Bugs found on the hardware:

- **EP0 hang after configuration.** The 64-byte EP0 buffer was too small
  for the 178-byte XInput security string (string 4), which the host
  reads after SET_CONFIGURATION. embassy-usb asserts, core 0 halts, and
  with no probe the panic is silent. Fixed in `c23d9c7` (256 bytes, a
  host test). Found by a bisect and usbmon.
- **The loop stopped without host polls,** so the LEDs and the hotkeys
  did not work with no program open. Fixed by send on change.

To do from this round: a way to see a panic with no probe (done: the
[crash record](#crash-record)); an answer to xpad's vendor request
`0xC1 0x01` (was a STALL; xpad logs a warning; done: [the XInput
capabilities](#the-xinput-capabilities-requests)); the hwtest usbmon
reader drops events at 1 kHz.

## Before a flash on the S16

The spike has no turbo, no hotkeys except BOOTSEL, and no settings;
the screen is a test page only. It does not write the flash outside its
own code, so the GP2040-CE settings stay in flash during M0, but keep a
backup anyway:

1. `gamepadii library pull`, and a full backup: `gamepadii backup`, a
   web-config backup, or `picotool save -r 0x101F8000 0x10200000
   old-config.bin` in BOOTSEL.
2. Know your way back. The S16 has a BOOTSEL button on the board, under
   the back plate (found 2026-10-25): hold it while you plug in. The key
   combos above are faster, but they depend on S1 and S2 being GPIO 16
   and 17, which is not verified. Then copy the GP2040-CE UF2 again.

The test pad is the S16, flashed with its BOOTSEL button. There is no
debug probe, so there are no defmt logs: the measurements come from the
host (usbmon, evtest) through `tools/hwtest`.

## How to build and flash

Since M1 the files are named `pad-rp-rp2040-m1*` and hold the M1
firmware ([M1 rounds](m1-rounds.md)); the names below are those of the
M0 rounds. The hardware round needs five UF2 files. One script builds them all into
`pad-rp/target/uf2/` (it needs `picotool`):

```sh
tools/build-uf2.sh
```

| File | Features | What it is for |
|---|---|---|
| `pad-rp-rp2040-m0.uf2` | (default) | The four interfaces of the capture. The checks below. |
| `pad-rp-rp2040-m0-measure.uf2` | `measure` | Self-timing of real key presses; GPIO 22 toggles. |
| `pad-rp-rp2040-m0-inject.uf2` | `inject` | Injected presses, plus all of `measure`. |
| `pad-rp-rp2040-m0-if0.uf2` | `xinput-if0` | The descriptor test, set 1. |
| `pad-rp-rp2040-m0-if01.uf2` | `xinput-if01` | The descriptor test, set 2. |
| `pad-rp-rp2040-m0-panic-test.uf2` | `panic-test` | S1 + S2 + A2 held for 2 s panics: the crash record test. |

On the S16: hold the BOOTSEL button while you plug in, then copy one
UF2 file to the `RPI-RP2` drive. The pad restarts into it.

One build by hand:

```sh
cd pad-rp
cargo build --release --features inject
picotool uf2 convert target/thumbv6m-none-eabi/release/pad-rp -t elf target/pad-rp-rp2040.uf2
# Pico with a debug probe: cargo run --release --features probe  (probe-rs, defmt logs)
```

## The XInput descriptor test

The goal is a pad that works on Windows (xusb22), Linux (xpad) and
Steam, not a copy of GP2040-CE ([design §5](design/platforms.md)). The
spike starts with the four interfaces of the GP2040-CE capture, then
tries smaller sets:

1. only interface 0 (the gamepad);
2. interface 0 and the security interface;
3. all four (the capture).

The plan was to keep the smallest set that passes on Linux and on
Windows. All three work on Windows, and set 2 on Linux too (set 1 is not
tried on Linux). M0 keeps the full set as the default anyway: Steam and
games are not tested with the smaller ones, and the full set costs
nothing ([decisions](decisions.md)).

The three sets are data in `pad-identity` (`DESCRIPTORS`,
`DESCRIPTORS_IF01`, `DESCRIPTORS_IF0`); a build feature picks one. In
set 2 the security interface is interface 1, not 3; its string is
string 4, as in the capture. The device descriptor is the same in all
three. Host tests: the full set equals the capture byte for byte; each
set parses as a valid configuration (wTotalLength, bNumInterfaces, the
interface numbers, bNumEndpoints, the string indexes).

## The XInput capabilities requests

At probe, Linux xpad sends `bmRequestType 0xC1, bRequest 0x01, wValue
0x0100, wIndex 0, wLength 20` and drops the reply
(`xpad_start_input` in `drivers/input/joystick/xpad.c`): some
third-party pads wait for it before they send reports (Linux commit
05e632944373, Vicki Pfau, 2023). `usb_control_msg_recv` wants exactly 20 bytes; anything
else logs `unable to receive magic message`. The M0 firmware stalled it
(`-32`, EPIPE).

The request is the XInput **input capabilities** request: the Windows
driver (xusb22) sends it, and `wValue 0x0000` (the rumble capabilities,
8 bytes), for `XInputGetCapabilities`. The reply has the input report
layout, each field a mask of what the pad can report (Santroller's notes,
santroller.github.io, "Xbox 360 - Controller Identification and
Capabilities"). A first-party wired pad stalls both, and xusb22 then
fills the capabilities itself (a USBlyzer capture in ViGEm's "Rogue
XInput Capabilities Bug – Part 2"); third-party pads answer them.
GP2040-CE does not answer: its XInput class driver accepts the request
and sends no data stage.

The firmware answers both (`pad_identity::xinput::capabilities`, in every
build), with the values `XInputGetCapabilities` is said to give for a
wired pad (on Windows, the pad works with them; the values themselves
were not read back):

| `wValue` | Reply |
|---|---|
| `0x0100` | `00 14 FF F7 FF FF C0 FF C0 FF C0 FF C0 FF 00 00 00 00 00 00`: every button of the report, full triggers, 10-bit sticks, no flags |
| `0x0000` | `00 08 00 FF FF 00 00 00`: both rumble motors |

Any other `wValue`, or a `wIndex` other than 0, stalls. The virtual pad
(`tools/vpad`) gives the same replies from the same data. On Linux the
warning goes away; on Windows, `XInputGetCapabilities` should show the
values above (to check in the hardware round).

## Self-timing and injected presses

Design §9.6, synthetic tests 1, 2 and 4, in the `measure` and `inject`
builds. There is no probe on the S16, so the results stay on the pad,
and the host reads them with the measure stats request below.

**What a write means.** The RP2040 USB driver's `write` waits until the
host has taken the report before, then arms the new report and returns.
So the moment a write returns is both *taken* for the report before and
*armed* for this one. The loop reads the pins right after a write
returns, so a report holds pins read about 1 ms before it is armed, and
the host takes it about 1 ms after that: about 2 ms from the read to the
host, not the 1 ms of design §9.6 rule 2.

**Self-timing (`measure`).** For each pass in which the debounced pins
change (a press or a release; several keys in one pass count once), the
firmware records:

- *edge*: the time of the pin read (the debounce adds no time to a
  press; a release is timed from the read that shows it);
- *armed*: the write of that report returned;
- *taken*: the next write returned.

It keeps edge → taken (count, mean, min, max, a histogram) and edge →
armed (mean, max). It also times one input pass: from the pin read to the
encoded report (read, debounce, map, snapshot, encode).

**Injected presses (`inject`).** A task presses a virtual button for
10 ms, every 20 ms plus a random 0–999 µs, so the presses fall evenly
over the host's 1 ms frame. The edge time is the moment of the injection.
The virtual button is **MISC1** (A2, Capture): it has no bit in the
XInput report, so the host and the games see nothing. The timing is the
same, since a report goes out at each poll whether it changed or not.
The real MISC1 key (GPIO 21) still works. The stats go in their own
slot.

### Measure stats request

Only in `measure` (and `inject`) builds. A vendor control IN request on
EP0 (the same `bRequest` with `wIndex` `0x43` is the [crash
record](#crash-record), in every build):

| Field | Value |
|---|---|
| `bmRequestType` | `0xC0` (device to host, vendor, device) |
| `bRequest` | `0x4D` (`'M'`; the control channel will use `0x47`) |
| `wValue` | `0` |
| `wIndex` | the page: `0` the summary, `1` to `4` the histograms |
| `wLength` | `64` |

Each page is 64 bytes. Any other `wValue` or `wIndex` stalls (but
`0x43`, above), and a build without `measure` stalls the request. All fields are
little-endian, with no padding. Times are in µs unless the name says
otherwise. Counters saturate, except the two that wrap; 16-bit time
fields saturate at 65535.

**Page 0, the summary** (`pad_core::latency::Stats::page`):

| Offset | Type | Field |
|---|---|---|
| 0 | u8 | `version`: 3. A new layout bumps it. |
| 1 | u8 | `flags`: bit 0 = an `inject` build. Other bits 0. |
| 2 | u8 | `interfaces`: the XInput set of this build, as bNumInterfaces (4, 2 or 1) |
| 3 | u8 | `pass_mean_shift`: the scale of `pass_mean` (version 3; 0 in version 2) |
| 4 | u16 | `debounce_us`: the debounce window (5000) |
| 6 | u16 | `bucket_us`: the histogram bucket width (64) |
| 8 | u32 | `uptime_ms`: time since boot, in ms (wraps) |
| 12 | u32 | `reports`: reports the host took (wraps) |
| 16 | u32 | `pass_count`: input passes timed |
| 20 | u16 | `pass_mean`: the mean input pass in **ns**, shifted right by `pass_mean_shift` |
| 22 | u16 | `pass_max_us` |
| 24 | 20 bytes | `keys`: the key edges, layout below |
| 44 | 20 bytes | `injected`: the injected presses, same layout (all 0 without `inject`) |

Each of the two edge blocks, offsets from the start of the block:

| Offset | Type | Field |
|---|---|---|
| 0 | u32 | `count`: edges timed |
| 4 | u16 | `skipped`: edges not timed, because edge → armed or armed → taken was over 20 ms (saturates) |
| 6 | u16 | `taken_mean` |
| 8 | u16 | `taken_min` |
| 10 | u16 | `taken_max` |
| 12 | u16 | `taken_p50`: the upper edge of the histogram bucket that holds the median, capped at `taken_max` (an upper bound, within 64 µs) |
| 14 | u16 | `taken_p99`: the same for the 99th percentile |
| 16 | u16 | `armed_mean` |
| 18 | u16 | `armed_max` |

`taken_*` is edge → taken, `armed_*` is edge → armed. With `count` 0,
all the fields of the block but `skipped` are 0.

**The pass mean** (version 3, 2026-11-12). The mean in ns is
`pass_mean << pass_mean_shift`. The firmware takes the smallest shift
for which the mean fits in 16 bits, so the value is at most
`2^shift - 1` ns below the true mean. Example: a mean of 150 µs is
150 000 ns; shift 2 gives 37 500 (`7C 92`), and 37 500 << 2 = 150 000.
A mean up to 65 535 ns has shift 0, as in version 2.

Changes from version 2: byte 3 is `pass_mean_shift` (it was reserved, 0).
In version 2, `pass_mean_ns` saturated at 65 535 ns: the host-port gates
round (2026-11-12) had longer means.

Changes from version 1: `pass_min_us` (offset 22) and the reserved u16
(offset 26) are gone, and each edge block has `skipped` at offset 4, so
the blocks start at 24 and 44 and are 20 bytes long.

**Skipped edges.** With no program reading the pad, the host does not
poll, so an armed report waits in the buffer for seconds. Its edge is
skipped when armed → taken is over 20 ms; so is an edge that waited over
20 ms to be armed behind such a report (it is taken at once when the
polls start). `pad_core::latency::STALE_US`.

**Pages 1 to 4, the edge → taken histograms:** 32 buckets each, u16
counts (saturating at 65535):

| `wIndex` | Histogram | Buckets |
|---|---|---|
| 1 | `keys` | 0–31 |
| 2 | `keys` | 32–63 |
| 3 | `injected` | 0–31 |
| 4 | `injected` | 32–63 |

Bucket `i` is the u16 at offset `2 × (i mod 32)` of its page. It counts
the times in `[64 i, 64 (i + 1))` µs; bucket 63 also counts everything
above, from 4032 µs. The histograms go to 4 ms, not 2: by the order
above, edge → taken is about 2 ms for a key edge and 2 to 3 ms for an
injected press.

The stats count from boot or from the last reset. The request copies
the stats in a short critical section, in the USB task, not in the input
path.

**Reset.** A vendor control OUT request with no data stage zeroes all
the stats (the build fields `flags`, `interfaces`, `debounce_us` stay):

| Field | Value |
|---|---|
| `bmRequestType` | `0x40` (host to device, vendor, device) |
| `bRequest` | `0x4D` |
| `wValue` | `1` |
| `wIndex` | `0` |
| `wLength` | `0` |

Only in `measure` builds; any other `wValue` or `wIndex`, or a data
stage, stalls, and a build without `measure` stalls it. An edge in flight
at the reset is counted after it.

Example with pyusb: `dev.ctrl_transfer(0xC0, 0x4D, 0, page, 64)`; the
reset: `dev.ctrl_transfer(0x40, 0x4D, 1, 0)`.

## Crash record

The S16 has no debug probe, so a panic (an `assert!` in embassy-usb, an
`unwrap!`) must leave a trace the host can read. In every build without
the `probe` feature, the panic handler and the HardFault handler write a
128-byte record to RAM and reset the chip with the watchdog. The pad
comes back as a pad, and `mise run pad:crash` prints the record.

**Where the record lives.** At `0x20040000`, the first 256 bytes of
SRAM4, in a NOLOAD section of `pad-rp/memory-rp2040.x` (`.crash`; the
link fails if it moves). It survives because:

- SRAM has no reset: a watchdog reset and the bootrom's reset into
  BOOTSEL keep its content. Only a power loss clears it, so **do not
  unplug the pad** between the crash and the read.
- No startup code writes it: cortex-m-rt zeroes `.bss` and copies
  `.data` in the 256 KB striped RAM, and the main stack starts below
  `0x20040000` and grows down. The RP2040 bootrom (`bootrom.ld` and
  `bootrom_main.c` in raspberrypi/pico-bootrom-rp2040) copies boot2 to
  the top 256 bytes of SRAM5 (`0x20041F00`) and runs its stack below
  that; in BOOTSEL it keeps its data and its stack in the USB RAM
  (`0x50100400`) and the flash bitmaps in the XIP SRAM. None of it is in
  SRAM4.

On the RP2350 the record is at `0x20080000`; its bootrom is not checked.

**Two ways to read it**, both in `pad:crash` (`tools/crash.py`):

1. The pad running (`045e:028e`): the crash record request below. It
   answers in every build, and reading it clears the record.
2. The pad in BOOTSEL (`2e8a:0003`): `picotool save -r 0x20040000
   0x20040080`. The bootrom's PICOBOOT READ copies straight from SRAM
   (`is_address_ram` in `usb_boot_device.h`), and picotool allows an SRAM
   range. The record stays.

**Crash loops.** A panic at each boot never gets to the request. The
record counts the crashes since it was last read; at the third, the
handler resets into BOOTSEL instead, and way 2 reads it. To leave
BOOTSEL, flash a UF2 or plug the pad in again.

A panic inside the handler skips to the reset. If both cores crash at
once, the record holds one of the two.

**Messages without a probe.** defmt's `assert!` and `panic!` lose the
file, the line and the message (the embassy crates use them when their
`defmt` feature is on), so the `defmt` features of the embassy crates
are on only in the `probe` build. The other builds get core's `assert!`
and `panic!`, whose text goes into the record. The cost is flash: the
default build is 44.6 KB of text (34.1 KB with `probe`).

**The crash record request.** A vendor control IN request on EP0, in
every build (the `measure` builds too):

| Field | Value |
|---|---|
| `bmRequestType` | `0xC0` (device to host, vendor, device) |
| `bRequest` | `0x4D` (as the measure stats request) |
| `wValue` | `0` |
| `wIndex` | `0x43` (`'C'`) |
| `wLength` | `128` |

The reply is the record as it is in RAM (`pad_core::crash::Record`),
little-endian, 128 bytes, all zero when there is no record:

| Offset | Type | Field |
|---|---|---|
| 0 | 4 bytes | `magic`: `PCRA` (`50 43 52 41`); anything else means no record |
| 4 | u8 | `version`: 1. A new layout bumps it. |
| 5 | u8 | `kind`: 1 a panic, 2 a HardFault |
| 6 | u8 | `count`: the crashes since the record was last read (saturating); the other fields are of the last one |
| 7 | u8 | `len`: the bytes of `message` in use (at most 108) |
| 8 | u32 | `pc`: HardFault, the stacked PC; 0 for a panic |
| 12 | u32 | `lr`: HardFault, the stacked LR; 0 for a panic |
| 16 | u32 | `uptime_ms`: from boot to the crash (wraps) |
| 20 | 108 bytes | `message`: UTF-8, `file:line: message` for a panic, cut at 108 bytes on a character boundary; the file keeps its last three path parts (`embassy-usb-0.6.0/src/lib.rs`) |

For a HardFault, `llvm-addr2line -e <the ELF of that build> -f -C <pc>`
finds the function; `tools/build-uf2.sh` keeps the ELF next to each UF2.

**The test (`panic-test` build).** Hold S1 + S2 + A2 for 2 s: the pad
panics with `panic-test` and restarts (the pad leaves the bus for a
moment), and `mise run pad:crash` prints `kind: panic`, `count: 1` and
`src/main.rs:<line>: panic-test`. A second `pad:crash` prints `no crash
record`.

## The hardware round, step by step

The commands are mise tasks (`mise.toml`; `mise tasks` lists them).
Backups go to `~/.local/share/picopadii/backups`, reports to
`~/.local/share/picopadii/hwtest`.

| Step | Pad state | Command |
|---|---|---|
| 1. Full flash backup (read-only) | BOOTSEL | `mise run pad:backup` |
| 2. usbmon access (once per boot) | running | `mise run host:usbmon` |
| 3. Baseline on GP2040-CE | running | `mise run hwtest gp2040` |
| 4. Build the UF2 files | any | `mise run uf2` |
| 5. Flash the inject build | BOOTSEL | `mise run pad:flash pad-rp/target/uf2/pad-rp-rp2040-m0-inject.uf2` |
| 6. The round on this firmware | running | `mise run hwtest picopadii-m0-inject --measure` |
| 7. Optional: the smaller XInput sets | BOOTSEL, then running | `pad:flash` with `-if0` or `-if01`, then `hwtest` |
| 8. Put GP2040-CE back | BOOTSEL | `mise run pad:restore <backup.bin>` |

BOOTSEL on the S16: hold the button under the back plate while you plug
in the cable. `pad:flash` and `pad:restore` ask before they write.

**Round 2: the crash record, xpad's request, the clean stats.** The pad
must stay plugged in from step 3 to step 6 (a power loss clears the
record). `pad:crash` prints the `setfacl` command if it has no access to
the pad.

| Step | Pad state | Command or action | Expected |
|---|---|---|---|
| 1. Build the UF2 files | any | `mise run uf2` | `pad-rp-rp2040-m0-panic-test.uf2` among them |
| 2. Flash the panic-test build | BOOTSEL | `mise run pad:flash pad-rp/target/uf2/pad-rp-rp2040-m0-panic-test.uf2` | the pad works as before |
| 3. xpad's request | running | `journalctl -k -b \| grep -i 'magic message'` | nothing since this plug-in |
| 4. No record yet | running | `mise run pad:crash` | `no crash record` |
| 5. A panic | running | hold S1 + S2 + A2 for 2 s, then `mise run pad:crash` | `kind: panic`, `crashes: 1`, `src/main.rs:<line>: panic-test`; a second `pad:crash` says `no crash record` |
| 6. The BOOTSEL way | running, then BOOTSEL | hold S1 + S2 + A2 for 2 s, then S1 + S2 + A1 for 2 s, then `mise run pad:crash` | the same record, read with picotool |
| 7. Flash the inject build | BOOTSEL | `mise run pad:flash pad-rp/target/uf2/pad-rp-rp2040-m0-inject.uf2` | |
| 8. Skipped edges | running | leave the pad 30 s with no program open, then `mise run hwtest picopadii-m0-inject --measure` | `skipped` above 0 for the injected presses; no mean or max at 65535 |
| 9. Reset | running | `python3 -c 'import usb.core; usb.core.find(idVendor=0x045e, idProduct=0x028e).ctrl_transfer(0x40, 0x4D, 1, 0)'`, then the measure request again | the counts start again from 0 |
| 10. Windows, optional | running | an XInput tester that shows `XInputGetCapabilities` | the values of [the capabilities table](#the-xinput-capabilities-requests); the pad works |

Step 8 needs the hwtest decoder for layout version 2.

## Checks on hardware

1. `lsusb` shows `045e:028e`, and the sysfs `descriptors` file equals the
   fixture.
2. `evtest` on the xpad device: each key gives its button or direction.
3. The LEDs: blue, and white under a pressed key. `fftest` rumble turns
   them red.
4. Reports per second with usbmon: about 1000.
5. Latency: the synthetic tests of [design §9.6](design/hard-parts.md#96-measuring-input-latency).
   Report rate and jitter with usbmon, for this firmware and for
   GP2040-CE on the same S16. Self-timing (the `measure` build, with key
   presses) and injected presses (the `inject` build), read with the
   measure stats request.
6. Windows: the pad works in the Game Controllers panel.
7. Both BOOTSEL ways work.
8. Screen. Line 1: `picopadii M0`, the controller (`SSD1306` or
   `SH1106`) and its address (`0x3C` or `0x3D`). Line 2: `XInput`,
   `USB on` once the host has configured the pad (`USB --` before),
   `s` and the status byte read at detection, then a frame number that
   counts up 20 times a second, and a spinner at the right end: if the
   number and the spinner stop, the screen task (or core 1) has stopped.
   Below, one circle per key, filled while the key is pressed. Write
   down the controller, the address and the status byte. Look for: the
   picture shifted by 2 pixels or a line of noise at one edge (the
   controller guess or the SH1106 column offset is wrong); the picture
   upside down or mirrored; a circle that fills for the wrong key or
   sits in the wrong place (the layout table); the LEDs keeping their
   pace while the screen draws. A blank screen with the rest working
   means no display answered; then a probe log says
   `screen: no display`.

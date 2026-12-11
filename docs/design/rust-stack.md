---
title: "The Rust stack"
weight: 10
---

## 10. The Rust stack

Versions were read from crates.io on 2026-10-18. The short form: the
device side is ready; the host side is young; nothing exists for console
protocols, so we write them.

### 10.1 Runtime and HAL

| Choice | Crate | Version | Why |
|---|---|---|---|
| HAL + async runtime | `embassy-rp`, `embassy-executor`, `embassy-sync`, `embassy-time` | 0.10 / 0.10 / 0.9 / 0.5, from embassy's git main since 2026-12-11 (0.10 / 0.10 / 0.8 / 0.5 of 2026-03 before) | RP2040 and RP2350 (Cortex-M33) in one HAL, PIO programs for WS2812, rotary encoders and PWM, ADC with DMA, multicore with `spawn_core1` and `pause_core1`, a flash driver that already handles the "run from RAM, pause the other core" dance. |
| Alternative | `rp2040-hal` 0.12, `rp235x-hal` 0.4 | 2026-02 | Only if we want RTIC or the RISC-V cores. We do not. |

Decision for the draft: embassy-rp. Core 0 runs a thread executor with
the input loop as one task that wakes each 1 ms (or on the USB IN
endpoint); core 1 runs a second executor for the services. The RISC-V
(Hazard3) cores of the RP2350 have no embassy support; we ignore them.

Open issue to watch: a lost timer alarm on the RP2350A with embassy-rp
0.10.0 (embassy issue 6528). Not checked again on git main.

**embassy from git main** (2026-12-11; [decisions](../decisions.md),
2026-12-11). `pad-rp/Cargo.toml` takes every embassy crate from one
commit of embassy's git main (`8b3dfe71`, `[patch.crates-io]`):
embassy-rp, embassy-executor, embassy-time, embassy-sync, embassy-usb,
embassy-usb-driver and embassy-futures. The owner wants the latest
version of each dependency. embassy-usb 0.7 and embassy-usb-driver 0.3
are on crates.io, but no embassy-rp release has a driver for 0.3 yet.
Go back to crates.io at the first embassy-rp release that has it. Git
main needs Rust 1.100 (§10.8).

**The patched embassy-rp, until 2026-12-11.** `pad-rp/vendor/embassy-rp`
was 0.10.0 with two changes in `src/usb.rs`. embassy-rp's git main has
both, in its own form, so the copy is gone:

1. **EP0** (2026-11-02). In 0.10.0 the EP0 control pipe waits for ever
   in a data or status stage when the host gives up the transfer (a
   cancelled URB, or a process that ends). Then EP0 stops, also for
   standard requests, until a re-plug; the other endpoints still work.
   The patch ended the waiting stage at a new SETUP. On git main the
   USB interrupt ends it at a new SETUP, a bus reset or a suspend.
2. **Remote wakeup** (2026-11-03). In 0.10.0 `Bus::remote_wakeup`
   returns `Unsupported`. The patch set SIE_CTRL.RESUME ("Device:
   Remote wakeup", the USB registers of the RP2040 and RP2350
   datasheets), and the controller drives the resume signal (§5,
   "Remote wakeup"). Git main sets the same bit.

**What else changed with git main** (2026-12-11):

- embassy-sync 0.9 has no `ThreadModeRawMutex`. Core 1's locks use the
  core 1 lock (`pad-rp/src/core1_lock.rs`): a flag, with no critical
  section, as before. It checks that the caller is core 1 in thread
  mode. A blocking `CriticalSectionRawMutex` now has a flag too: a lock
  inside the same lock panics.
- embassy-rp's IN write waits while the endpoint is halted, and arms
  the packet inside a critical section. The input loop does not write
  to a halted endpoint (`pad-rp/src/report_in.rs`): the 1 ms pass
  never waits for a `CLEAR_FEATURE`.
- A halt change on an IN endpoint writes the whole buffer control: a
  `SET_FEATURE` or a `CLEAR_FEATURE(ENDPOINT_HALT)` drops an armed
  report, also when the endpoint was not halted. 0.10 with our patch
  kept it at a clear. The capture wrapper tells the input loop of each
  halt change and each enable change on `0x81`. The loop then sends
  its state again and does not count the dropped report as taken
  (`report_in.rs`; host test `report_in.rs`).
- The USB interrupt continues a transfer of more than one packet
  (`InXfer::service`, `OutXfer::service`). These run from RAM
  (§10.3.5).
- The I2C driver is async from `I2c::new` and has its own timeout of
  1 s. The OLED keeps its 50 ms timeout and its bus recovery.
- The PIO: `PioWs2812::write_slice`, and `clock_divider_x256` in place
  of a `fixed` number. The dividers have the same bits.

**embedded-graphics is patched** (2026-12-11): `vendor/embedded-graphics`
(0.8.2) and `vendor/embedded-graphics-core` (0.4.1), at the root of the
repository, ask for `az` 1.2 in place of ~1.2.0. The releases (and
embedded-graphics' master) ask for ~1.2.0, so cargo cannot take `az` 1.3
and `fixed` 1.31. az 1.2 to 1.3 is a semver-compatible update. The
source is not changed. Both workspaces use the copies through
`[patch.crates-io]` (`Cargo.toml` and `pad-rp/Cargo.toml`). The copies
are at the root, not in `pad-rp/vendor`, because the host crates use
them too; the root workspace excludes `vendor`. `crates/padii-screen/Cargo.toml` still asks for the crates.io
release, so gamepadii's git dependency on padii-screen is not changed.
Remove the patch when an embedded-graphics release accepts az 1.3.

### 10.2 USB device

`embassy-usb` 0.7 (from git main since 2026-12-11, §10.1; 0.6 of 2026-03
before) can express everything the identities need:

- a device class of our choice with no IAD (XInput is class 0xFF, Xbox
  One is 0xFF/0x47/0xD0),
- several interfaces per device, each with raw class descriptors (the
  XInput 0x21 descriptor) and interrupt or bulk endpoints,
- several HID interfaces, each with a `RequestHandler` for GET_REPORT
  and SET_REPORT (the PS4 0xF0–0xF3 feature reports),
- a global `Handler` that receives every vendor and class control
  request the stack does not consume (XInput's security requests, the
  Xbox One vendor request 0x20, our control channel),
- string descriptors by index through the same handler (the 0xEE
  Microsoft OS 1.0 string),
- MS OS 2.0 descriptors and WebUSB (for the config identity),
- remote wake-up.

The pad has no device qualifier since 0.7. A full-speed device stalls
`GET_DESCRIPTOR(DEVICE_QUALIFIER)` (USB 2.0 §9.6.2), and embassy-usb
has no way to answer it but its `high-speed` feature for a high-speed
device. 0.6 answered with 10 bytes for every identity.

Descriptors are built at run time, so the identity for this boot is a
plain `match`.

**What a host sees of 0.7** (2026-12-11, from the embassy-usb source).
The device, configuration, string and BOS descriptors do not change.
These answers do:

- `GET_DESCRIPTOR(DEVICE_QUALIFIER)` stalls in every identity. 0.6 sent
  `0A 06`, the device's `bcdUSB`, class, subclass, protocol and
  `bMaxPacketSize0`, then `01 00`. A host asks for it from a device
  with `bcdUSB` 0x0200 (Windows at each enumeration). The stall is the
  answer that USB 2.0 asks for, and vpad gives it too
  (`tools/vpad/src/ep0.rs`).
- `SET_FEATURE` and `CLEAR_FEATURE(ENDPOINT_HALT)` stall on EP0, on an
  endpoint that is not in the interface's active alternate setting,
  before `SET_CONFIGURATION`, with `wLength` other than 0, or with a
  reserved bit set in `wIndex`. 0.6 accepted each one.
- `GET_STATUS` of an endpoint stalls in the same cases, and also with
  `wValue` other than 0 or `wLength` other than 2. On EP0 it stalls
  before `SET_ADDRESS`, and answers `00 00` after it.
- `GET_STATUS`, `GET_INTERFACE` and `SET_INTERFACE` to an interface
  stall before `SET_CONFIGURATION`. 0.6 answered them after
  `SET_ADDRESS`. (A `wIndex` above 255 stalled in 0.6 too.)
- `SET_INTERFACE` clears the halt of each endpoint of the interface
  and aborts a transfer that waits on it. As in 0.6, it also enables
  the endpoints again, and that drops an armed IN report (§10.1).
- `SET_ADDRESS` with address 0 is accepted in the Default and the
  Address states (USB 2.0 §9.4.6). 0.6 stalled it.
- `SET_FEATURE` and `CLEAR_FEATURE` of `DEVICE_REMOTE_WAKEUP` stall
  when the configuration does not set its remote-wakeup bit (USB 2.0
  §9.4.1): every identity but XInput, XInput++ and the Switch Pro.
- `GET_STATUS` of the device sets the self-powered bit of the
  configuration: the Switch 2 Pro answers `01 00` (`00 00` before).
- `SET_CONFIGURATION` clears the halt of each endpoint and starts its
  data toggle at DATA0, also when the configuration does not change
  (USB 2.0 §9.1.1.5). It also aborts an IN transfer that waits.
- `GET_DESCRIPTOR` of the device or of the configuration with an index
  other than 0 stalls (USB 2.0 §9.4.3; the pad has one configuration).
- A control read with `wLength` 0 gets only the status stage.

No Rust project emulates XInput, GIP, Switch Pro or the DualShock 4 on a
microcontroller. We write them from the wire facts (descriptors, report
layouts, timing rules) with captures from a GP2040-CE pad as the test
values.

**The capture's driver wrapper** (2026-11-11, `pad-rp/src/capture/`).
embassy-usb answers the standard requests (`GET_DESCRIPTOR`,
`SET_ADDRESS`, `SET_CONFIGURATION`) inside the stack, so a `Handler`
never sees them. The capture log needs each one, so `main` builds the
USB device on `capture::driver::Driver`, a thin wrapper of the
embassy-rp driver (`usb::UsbDriver`). It implements the
`embassy_usb_driver` traits. The bus tells the log each SETUP packet
(`Event::Setup`), each data stage, each status (`ack`, `stall`, the
address), each bus event and the attach. The endpoints tell it each
packet. It changes nothing that passes. With no capture armed, each
call costs one atomic load; with one, a short lock and a copy of at
most 72 bytes into the RAM log. No patch of embassy: the wrapper also
works with another driver (stage 2).

Since driver 0.3 (2026-12-11) the control pipe is part of the bus, and
a driver call moves a whole transfer or stage, not one packet. The
wrapper cuts each one into packets of the endpoint's size, as the wire
has them. So the log keeps one entry for each packet, and a capture
reads as before. Two things are different. The log notes an IN data
stage before the driver sends it. A status stage that the host gives
up logs `ack`, because the driver does not tell the wrapper.

### 10.3 USB host (the risk of §9.1)

Three ways, in order of preference for this plan:

1. **`rp-pio-usb-host` 0.1.0 (2026-08) + the embassy host stack.** Pure
   Rust, PIO programs from Pico-PIO-USB, implements the embassy host
   driver trait. Full and low speed, hubs. Needs one whole PIO block and
   a system clock of at least 96 MHz. It is two months old, has one
   author, and no shipped product uses it with an embassy-usb device on
   the native port at the same time. The embassy host stack itself moved
   from `embassy-usb-host` 0.1.0 (2026-05) into `embassy-usb` `main`,
   with a HID host class, a report descriptor parser, and a GIP (Xbox
   One) host class merged in 2026-04. We would pin a git revision until
   embassy-usb 0.7. (Since 2026-12-11 the host port uses that stack,
   `embassy_usb::host`; §10.3.1.)
2. **FFI to Pico-PIO-USB and TinyUSB host (C).** What GP2040-CE uses. It
   is proven, it costs a C toolchain in the build and a polling shim, and
   it keeps the "host task on one core only" rule by construction.
3. **Swap the ports.** Native controller as host, PIO as device. Rejected:
   the console-facing port must be the reliable one.

The plan takes option 1 for the host port spike, if PlayStation or Xbox
leave the parked list (§5), and keeps option 2 as
the fallback. Nothing before that phase depends on the choice, and by
then the embassy host stack will have had a release or two.

#### 10.3.1 The choice (M6, 2026-11-06)

Option 1, built behind the `host-port` Cargo feature (a test build:
`mise run uf2:host-port`). The default build has no host port. Since
release 2026.46 (owner, 2026-11-13) the default UF2 is built with
`host-port`; `-no-port` is the build without it.

| Part | Crate | Read on 2026-11-06 |
|---|---|---|
| The PIO driver | `rp-pio-usb-host` 0.1.0 | MIT (Grzegorz Nosek, 2026), one author, 23 commits, 3 stars. It implements `embassy-usb-driver` 0.2.2's host traits and depends on `embassy-rp` 0.10, the version we use. Its PIO programs come from Pico-PIO-USB. |
| The host stack | `embassy-usb-host` 0.1.0 | MIT or Apache-2.0, the embassy project. It enumerates a device (`BusHandle::enumerate`), and has HID, hub and GIP (Xbox One) classes for the relays. It depends on `embassy-usb` 0.6, the version we use. |

**Why these.** Both are pure Rust, both fit our embassy versions with
no other change, and the enumeration is already written. Option 2
(Pico-PIO-USB and TinyUSB through FFI) stays the fallback: it adds a C
toolchain and a polling shim to the build.

**Since 2026-12-11** the host stack is `embassy_usb::host` of
embassy-usb 0.7 (§10.1), not `embassy-usb-host` 0.1.0. The firmware
uses only its bus layer (`bus`, `BusController`, `BusHandle`,
`BusState`): since 2026-11-11 the enumeration is the S16's own code
(`pad-rp/src/host_enum.rs`). The PIO driver implements the host traits
of embassy-usb-driver 0.3 (the patch below).

**The patch.** `pad-rp/vendor/rp-pio-usb-host` is 0.1.0 without the
`defmt` features that it turns on in the embassy crates (its code has
no defmt). With them, embassy's asserts would lose the file and the
line in the crash record. `[patch.crates-io]` in `pad-rp/Cargo.toml`
uses it. From 2026-11-06 to 2026-12-11 the copy also asked for `fixed`
1.28 in place of 1.31: fixed 1.31 needs `az` 1.3, and
`embedded-graphics` 0.8.2 asked for `az` ~1.2. Since 2026-12-11 the
copy builds on embassy's git main (embassy-usb-driver 0.3, embassy-sync
0.9, `pio` 0.4). It has no `fixed` now: a PIO clock divider is a 16.8
number in a `u32` (`clock_divider_x256`). It uses embassy-rp's PAC
(`unstable-pac`), not its own `rp-pac`. Each change is marked
"picopadii patch (2026-12-11)".

Since step 2 (2026-11-07) the vendored copy also has a source patch
(`src/bus.rs`, `src/embassy.rs`, `src/tx_driver.rs`, each change marked
"picopadii patch"; the new files `src/line.rs` and `src/fault.rs`): the
frame clock, the staged control transfers, the reset without the bus
lock, the warm attach's resume and the fault record (below). So a new release does not replace it
until these changes are upstream; send them as a pull request after the
owner's OK.

**What the driver costs.** Read in its source (`src/bus.rs`,
`src/embassy.rs`):

- one whole PIO block (three state machines, all 32 instructions) and
  two GPIOs next to each other. PIO0 on the RP2040; the WS2812 chain
  stays on PIO1 (§9.3);
- a transfer is a busy loop that runs from RAM (`.data.ram_func`). A
  control transfer sends its SETUP, then polls each stage up to 400
  times (`DATA_TOTAL_CAP`, `STATUS_POLL_ATTEMPTS`) with no wait between
  two polls. Each poll is a token and up to 8 µs of wait for the reply.
  A normal descriptor read takes the core for about 0.1–1 ms; a device
  that NAKs a stage to the limit, for about 10 ms (0.1.0; since step 2,
  at most 64 polls for each call, about 1 ms: see the busy stage below);
- a packet longer than 8 FIFO words (about 30 bytes on the wire) is
  sent inside a critical section: interrupts off on that core, and the
  hardware spinlock, which core 0 also takes. A 64-byte full-speed
  packet is about 50 µs. The enumeration sends only 8-byte SETUP
  packets and empty packets, so it has none;
- a keep-alive each 1 ms (`Bus::idle_task`): a start-of-frame packet
  for a full-speed device, an EOP for a low-speed one. A full-speed
  device with no frame for 3 ms suspends (USB 2.0 §7.1.7.6).

**The core: core 1** (owner's rule, CLAUDE.md: nothing blocks the 1 ms
input path). The busy loops above would stop core 0's input loop, which
scans the keys each 50 µs. On core 1 they delay only the lights, the
OLED and the config service, which run each 25–50 ms. One task owns the
port (`pad-rp/src/host_port/`): it makes the bus on core 1 (the PIO
interrupt is then core 1's), and runs the keep-alives, the attach and
detach events and the enumeration. A relay on core 0 sends it messages
(console authentication §7). Step 1 ran the keep-alive on core 1's
thread executor, after the other core 1 tasks, and the record kept the
longest gap between two 1 ms ticks (`longest_gap_us`). The round
measured 15 ms; step 2 moved the keep-alive to the frame clock (below).

**The clock: 132 MHz (RP2040) and 150 MHz (RP2350) in the host-port
build** (owner, 2026-11-08; 120 MHz before). The driver runs its
PIO programs at 48 MHz (send) and 96 MHz (receive), with dividers from
`clk_sys`. It needs 96 MHz or more, and a divider with few fraction
bits (its README: "120 MHz is a good value"). The default 125 MHz gives
1.302 and 2.604 (a 0.1 % error, and a jitter of one PIO cycle);
120 MHz gives 1.25 and 2.5, exact in the 16.8 divider. The PLL: 12 MHz
× 120 = 1440 MHz VCO, ÷ 6 ÷ 2 (`host_port::hal_config`; the same VCO as
the USB PLL). What changes at 120 MHz:

- the CPU is 4 % slower on both cores;
- the USB device, the ADC (both on the 48 MHz USB PLL) and the timer
  (from the 12 MHz crystal) do not change;
- the WS2812 program and the I2C take their dividers from `clk_sys`
  when they start, so they keep their rates;
- the flash's SPI clock (boot2's divider 2; see the correction below)
  is 60 MHz, not 62.5 MHz.

**Now (owner, 2026-11-07 and 2026-11-08):** 132 MHz on the RP2040
(12 × 132 = 1584 MHz VCO, ÷ 6 ÷ 2; exact dividers 2.75 and 1.375;
inside the 133 MHz rating) and 150 MHz on the RP2350 (1500 MHz VCO, ÷ 5
÷ 2, the chip's default; exact dividers 3.125 and 1.5625). See
[decisions](../decisions.md), 2026-11-07. The checks of 2026-11-08:

- the driver's PIO dividers are exact at both clocks (see the
  correction below: exact, but fractional);
- the WS2812 program and the I2C (400 kHz) compute their dividers at
  init: the WS2812 from `clk_sys_freq`, the I2C from `clk_peri_freq`
  (`clk_peri` runs from `clk_sys` in `ClockConfig::crystal`);
- the USB device, the ADC and the timer do not change;
- **a risk: the flash.** On the RP2040, boot2 (`boot2-generic-03h`)
  reads with command `03h` at `clk_sys` ÷ 2 (corrected 2026-11-09; this
  page said ÷ 4): 66 MHz at 132 MHz, 62.5 MHz at 125 MHz. The S16's
  flash chip is not known. Many chips allow `03h` at 50 to 55 MHz only,
  so every build of this pad runs its flash above that, with no fault
  seen.
- the RP2350's boot ROM sets its own flash clock; 150 MHz is the clock
  that its default build already runs.

The default build stays at 125 MHz until the host port goes into it. 96 MHz (exact dividers 1 and 2)
was not taken: the CPU would be 23 % slower. 192 MHz (also exact)
needs 1.15 V on the RP2040.

**The corrections of 2026-11-09.**

1. **boot2's divider is 2, not 4.** The source of
   `boot2_generic_03h.S` has `PICO_FLASH_SPI_CLKDIV` 4, but
   `rp2040-boot2` 0.3.0 assembles its blobs with
   `-DPICO_FLASH_SPI_CLKDIV=2` (its `build.rs`). The bytes of the
   firmware's `.boot2` show it: `movs r1, #2` before the store to
   `BAUDR`. A host test checks it (`pio_clock.rs`). So an XIP cache miss
   at 132 MHz takes about 1.5 µs, not 2.9 µs (§10.3.4, point 4).
2. **"Exact" is not "whole".** 2.75 and 1.375 are exact in the 16.8
   divider (no rate error), but fractional: the PIO cycles are 3, 3, 3,
   2 clk_sys cycles long, a jitter of one clk_sys cycle (7.6 ns) for
   each PIO cycle. USB 2.0 Table 7-9 gives a full-speed source a jitter
   of ±3.5 ns (TDJ1) and ±4 ns (TDJ2). But the send program changes the
   line only at the start of a bit, and each bit is 4 PIO cycles. At a
   clock that is a multiple of 12 MHz, four PIO cycles are always the
   same whole number of clk_sys cycles (132 MHz: 11). So, by the model
   of the divider (a first-order accumulator), the line has no jitter
   from the divider at 132 MHz. The receive side is the same with 8
   cycles a bit. The model is from the datasheet's "jitter of one
   clk_sys cycle", not measured (how sure: medium). The genuine Pro
   Controller's failures (below) gave the suspicion; the 144 MHz test
   build decides it.

**The candidates** (2026-11-09, for the owner's decision). The dividers
(send 48 MHz, receive 96 MHz, the resume's EOP at 6 MHz) in 16.8 fixed
point, and the length of each full-speed bit in clk_sys cycles by the
accumulator model. "Worst edge" is the largest error of an edge 1 to 7
bits after another, against the ideal 12 Mbit/s (TDJ1: ±3.5 ns).
`pad-rp/host-tests/tests/pio_clock.rs` checks every value.

| clk_sys | Send | Receive | EOP | Bit (clk_sys) | Worst edge | RP2040 | RP2350 |
|---|---|---|---|---|---|---|---|
| 96 MHz | 2 | 1 | 16 | 8 | 0 | 1.10 V; CPU 23 % slower | in rating |
| 120 MHz | 2.5 | 1.25 | 20 | 10 | 0 | 1.10 V | in rating |
| 125 MHz | 2.605 (rounded) | 1.301 (rounded) | 20.832 (rounded) | 10 or 11 | 7.3 ns | the default | — |
| 132 MHz | 2.75 | 1.375 | 22 | 11 | 0 | 1.10 V; the host-port build | in rating |
| 144 MHz | 3 | 1.5 | 24 | 12 | 0 | 1.15 V; the test build | in rating |
| 150 MHz | 3.125 | 1.5625 | 25 | 12 or 13 | 3.3 ns | — | the default; the host-port build |
| 192 MHz | 4 | 2 | 32 | 16 | 0 | 1.15 V | over the 150 MHz rating |

Only 96 and 192 MHz make every divider a whole number. 144 MHz has a
whole send divider and a receive divider of 1.5 (cycles of 1 and 2
clk_sys). **The RP2350 at 150 MHz** has the bits of 12 and 13 cycles:
3.3 ns, inside ±3.5 ns with no margin. Its options in its rating (150
MHz; VCO 750 to 1600 MHz, the same PLL): 144 MHz (1440 MHz ÷ 5 ÷ 2), 132
MHz (1584 MHz ÷ 6 ÷ 2) or 120 MHz. 192 MHz is over its rating. The
RP2350 does not change now.

**The 144 MHz test build** (`clk-144`, owner's go 2026-11-09: "yes" to
a test build first; the final clock is the owner's decision after the
test). `mise run uf2:host-port-144` makes
`pad-rp-rp2040-m1-host-port-144.uf2`; its binary info description ends
with `test build: clk_sys 144 MHz, flash SPI 36 MHz`. The default and
the host-port builds do not change.

- **The PLL:** 12 MHz × 120 = 1440 MHz VCO, ÷ 5 ÷ 2
  (`host_port::hal_config`). 144 MHz needs a VCO of 144 × 5 × 2, 144 ×
  3 × 3 (1296 MHz) or 144 × 6 (864 MHz) in 750 to 1600 MHz (RP2040
  datasheet §2.18). The highest VCO gives the lowest jitter (pico-sdk's
  `vcocalc.py` picks it the same way).
- **The voltage: 1.15 V.** The RP2040 datasheet (§2.15.3.1, as
  embassy-rp cites it) gives 1.10 V up to 133 MHz and 1.15 V for the
  clocks above, to 200 MHz; embassy-rp's `ClockConfig::system_freq`
  does the same. 144 MHz at 1.10 V is common, but not in the datasheet.
  The 132 MHz build keeps 1.10 V.
- **The flash: `clk_sys` ÷ 4 = 36 MHz.** ÷ 2 would give 72 MHz, faster
  than any build ran. ÷ 4 is far below the 66 MHz that runs now, and
  inside the `03h` rating of all common chips (50 MHz and more). The
  divider must be even (the SSI ignores bit 0), so ÷ 3 cannot be used.
  The cost: an XIP cache miss takes about 2.7 µs (96 SPI clocks), not
  1.5 µs. Each send and receive of the driver runs from RAM
  (`.data.ram_func`), and a token and its DATA packet go in one PIO
  stream, so the line's timing does not change. Code from the flash on
  both cores is slower after a miss (the input pass, the OLED, the
  lights); the latency gate does not use this build.
  `pad-rp/src/boot2.rs` takes the generic `03h` blob, writes 4 in place
  of its divider and computes the CRC that the boot ROM checks again, at
  compile time; `embassy-rp/boot2-none` leaves this boot2 the only one.
  embassy-rp's flash driver runs the boot2 in flash again after an erase
  or a program, so the divider holds then too.
- **What else uses the clock:** the WS2812 program and the I2C compute
  their dividers at init (as at 132 MHz); the timer, the USB device and
  the ADC do not use `clk_sys`; the input loop's pace and the frame
  clock use the timer; no code counts CPU cycles for a delay; the
  resume's EOP is 24 cycles of the 6 MHz clock, 1.333 µs. The CPU is 9
  % faster than at 132 MHz.
- **If the test shows no change:** the divider is not the cause, as the
  model says. The other suspects for the genuine Pro Controller stay:
  the GPIO's drive strength and slew rate on D+ and D- (the edge rate),
  its charging current at the plug-in, and a timing it needs. A logic
  analyser on the line is the next step.

The round: "The 144 MHz round" in the
[M6 rounds](../m6-rounds.md). It stopped on 2026-11-09: the clock is
not the cause.

**The pins.** D+ on GPIO 23, D- on GPIO 24 (the board file's reserved
pins, from GP2040-CE's S16 config: `USB_PERIPHERAL_PIN_DPLUS 23`,
order D+ D-; not checked). `pad-rp/src/board.rs` checks at build time
that the board reserves both. The driver uses the RP2040's internal
pull-downs (about 50 kΩ): the S16's pull-downs on the port are not
checked. Not checked either: whether the S16 switches the port's 5 V
(GP2040-CE's config names no 5 V pin, so its default is no switch;
§10.3.3, "The receiver after a software restart").

**What it does.** Step 1 (2026-11-06): it enumerates each device that
is plugged in (the device descriptor, the configuration descriptor,
then `SET_CONFIGURATION`: `embassy-usb-host`'s `enumerate` sends it)
and keeps a record: the counts, the last failure, the last device's
ID, class, speed and interfaces (`pad-rp/src/host_record.rs`, pure and
tested on the host). The channel answers `HostPort` with it (`padctl
host`; `crates/padii-proto/PROTOCOL.md`). Step 2 (2026-11-07): the frame
clock, the retries, and the polls of the input endpoint (below).

**The 15 ms gap: the cause** (step 2, from the round of 2026-11-07,
build `fff1bdec141f`). The record's `longest_gap_us` was 15.06 ms, then
15.16 ms, with no device on the port (H2). These are the facts:

- With no device, the driver's keep-alive (`Bus::keepalive` in 0.1.0)
  sends nothing (it returns while `attached` is false). So the 15 ms is
  not a frame on the wire. It is the time between two runs of the
  record's 1 ms task on core 1's thread executor: the executor's delay.
  The driver's keep-alive task waits in the same way, so its frames are
  as late when a device is attached.
- Core 1's tasks share one cooperative executor. A task that computes
  for 14 ms without an `await` delays every other task by 14 ms.
- **Not a flash step.** Core 1 stops while core 0 erases or programs the
  flash (the SIO FIFO pause; interrupts off on core 1). A sector erase
  is about 45 ms, a page program under 1 ms (`storage.rs`). No step of
  the round wrote the flash (H1 and H2 only read), and 15 ms fits
  neither.
- **Not the OLED or the lights, by the old measurements.** The longest
  part of the main screen's draw is 2.5 ms on the pad (maintenance
  round 6); the lights' frame time is at most about 0.9 ms
  (`lights-time` build). The I2C and WS2812 writes wait in interrupts
  and DMA, not in busy loops.
- **The config service, by a measurement on the host.** It serves a
  channel request in one step with no `await`: the decode, the request,
  the reply's encode, then the Hello and the channel's publish. The
  host tests' channel, in a release build on the PC, takes 1.4 µs for a
  `HostPort` request, 2.2 µs for `GetSection` of the global section and
  6.9 µs for `GetSection` of the model data. Maintenance round 6 found a
  factor of about 3400 between the PC and the pad for flash-heavy code
  (1.19 µs against about 4 ms). At that factor the pad needs about 5,
  7 and 23 ms. The round's padctl calls (`pad:hello`, `pad:get`,
  `pad:host`) are such requests, and the gap grew a little from the
  first read to the second. So the config service's request is the
  likely cause. The index build at boot (a decode of each profile
  between the reads) is the next suspect.
- This is not proven on the pad. So step 2 also measures it: the frame
  interrupt measures the time since the 1 ms task last ran
  (`longest_wait_us`), and at the longest wait it copies the place
  markers of core 1's tasks (§6.5.1) into the record (`late_places`).
  The task whose marker is not at its `WAIT` part holds core 1. The next
  round reads it with `padctl host`.

**The keep-alive: the choice** (step 2). Whatever holds core 1's
executor, the keep-alive must not wait for it. The options:

| Option | For | Against |
|---|---|---|
| The keep-alive task in an interrupt executor on core 1 (the step 1 plan) | Little new code | embassy-time's alarm interrupt runs on core 0. A wake from core 0 must pend core 1's software interrupt through the SIO FIFO, which the flash pause also uses. The frame time is then the alarm's time plus two interrupts, not a fixed grid. The transfers' busy loops would run in that interrupt too, and hold the other core 1 tasks the same way |
| A frame clock: a hardware alarm of the timer, its interrupt on core 1 only (chosen) | A fixed 1 ms grid with no executor in the path; no cross-core wake; the transfers stay in thread mode | A source patch of the vendored driver: the transfers must start the frame themselves when they hold the bus |
| SOF from a PIO program | No CPU at all | The driver's three state machines use all 32 instructions of PIO0; the SOF must not collide with a transaction, which only the CPU knows |

How the frame clock works (`pad-rp/src/host_port/clock.rs` and the patched
driver):

- The timer's alarm 1 (embassy's time driver has alarm 0) interrupts
  core 1 10 µs before each frame start (`LEAD_US`; 30 µs until
  2026-11-12, §10.3.5). Only core 1's NVIC enables that
  interrupt; core 0 never takes it. The interrupt waits for the frame's
  time in a busy loop, then sends the SOF (at low speed, the EOP) and
  sets the alarm for the next frame. The grid is fixed: frame n starts at
  t0 + n ms; a missed frame advances the frame number.
- A transfer holds the bus lock in thread mode. Before each transaction
  it starts the next frame itself if the frame is less than 100 µs away
  (200 µs at low speed): it waits for the frame's time and sends the
  SOF. So no frame start falls inside a transaction, and no transaction
  runs over a frame start. The interrupt then finds the bus lock taken,
  and looks again each 20 µs, at most 4 times and until 50 µs past the
  frame's time; then it goes to the next frame on the grid
  (`host_record::frame_alarm`, tested on the host). Since step 2b, the
  holder starts an overdue frame when it releases the lock. Near a frame
  start no transaction runs, so the interrupt never cuts one.
- A root-port reset releases the bus lock while it waits for its 15 ms
  of SE0; the frame clock keeps its grid and sends no keep-alive during
  the SE0.
- **Only with a device** (2026-11-08, M6 part 3 step 2a). The driver
  samples the line each 1 ms in thread mode for the attach and detach
  events. The 1 ms watch task (`watch_executor`) starts the frame
  interrupt when a sample shows a device (in the 100 ms debounce,
  before the attach event and its reset), and stops it when the line is
  empty again (the alarm disarmed, the interrupt disabled; `inte` stays,
  as the time driver shares it). The thread-mode samples take the bus
  lock, and its release starts a frame that is due, so the grid stays
  current while the clock is off. An empty port costs no interrupt.
- **The expected gap:** 1.000 ms, with a jitter of the timer's 1 µs
  plus the SOF's start (a few µs). A frame is late only when core 1 has
  its interrupts off: a long packet in the driver (about 50 µs, inside a
  transfer, so far from a frame start), a short critical section, or a
  flash step of core 0 (core 1 is paused: up to 45 ms for an erase, only
  during a save). Two frames 2 ms apart show a frame that a lock missed.
- **The cost:** about 1000 interrupts each second, each about 10 µs of
  wait (30 µs until 2026-11-12) and a few µs of work: about 1–2 % of
  core 1. Nothing on core 0.
  At most 1 + 4 runs for each frame (step 2b).

**The keyboard's timeout** (finding 2). Two causes in the driver can
explain it, and step 2 fixes both:

- **Late and irregular frames.** In 0.1.0 a SOF went out only when the
  keep-alive task ran, 1 ms after its last run plus the executor's
  delay: the interval was never 1.000 ms. A full-speed device with no
  crystal tunes its clock from the SOF interval (USB 2.0 §7.1.11: ±0.25 %
  at full speed). Irregular frames prevent the tuning, so the device
  cannot answer. The 8BitDo, which enumerated, can have a crystal.
- **A busy device got a new SETUP.** In 0.1.0 a control transfer polled
  a stage that the device NAKed for at most 64 polls (about 0.6 ms),
  then sent the SETUP again. A new SETUP restarts the request (USB 2.0
  §8.5.3), so a device that takes 1 ms or more to prepare its first
  descriptor never completed it. USB 2.0 §9.2.6.4 allows 500 ms.
  The patch keeps the stage: after 64 polls with NAKs it waits a frame
  (the lock is free meanwhile) and polls the same stage again, until
  the pipe's timeout (500 ms with a data stage, 50 ms without). A stage
  with no answer at all still sends the SETUP again. Each call holds
  core 1 for at most about 1 ms.

The timing checks against USB 2.0 §9.2.6 and §7.1.7.5, in the driver
and the stack: the reset is 15 ms of SE0 (≥ 10 ms); the recovery after
it is 15 frames (≥ 10 ms); `SET_ADDRESS` has 2 ms of recovery (§9.2.6.3);
the first `GET_DESCRIPTOR` asks for 8 bytes with a packet size of 64
(full speed) or 8 (low speed), and its data stage ends at 8 bytes. All
agree.

**The retries** (finding 3). In step 1 a failed enumeration was final
until a replug. The record's "attached: no" after it was correct: the
driver reports a detach only after about 60 frames with no device on
the line, so the keyboard probably took its pull-up away (a device that
gets no configuration can do that; not checked). Step 2 tries again while the device
stays: at most 4 tries for each attach, each retry after a back-off of
250, 500, then 1000 ms and a bus reset (`host_record::Tries`, tested on
the host). A detach ends the back-off. A failure that a retry cannot
change (`disconnected`, `too-large`, `no-pipe`) stops at once. Then the
session waits for the detach: `attached` follows the line. The record
counts the retries (`retries`); `failures` counts each failed try. The
worst case of an attach: 4 tries of up to about 5.5 s each (the stack
tries the first descriptor 11 times with the 500 ms timeout) and 1.75 s
of back-off.

**The polls** (finding 4). After the enumeration (the configuration is
set), the host task finds the input endpoint in the configuration
descriptor (`host_record::input_endpoint`, tested on the host on the
360, DS3, Switch Pro and HID-spec keyboard captures): the first
interrupt IN endpoint of the first interface at alternate setting 0
that is HID (class 3) or the 360 pad's input interface (`ff/5d/01`).
It polls that endpoint at its `bInterval` and keeps the count and the
last report (64 bytes at most) in the record. Since step 2b each poll is
one IN transaction (`PioPipe::poll_in`, a patch); after a report, a NAK
or no answer alike, the host task waits `bInterval` on its own timer
(`host_record::poll_wait_us`: at least one frame). A failed poll stops the polls and sets `last_failure`;
the session then waits for the detach. A boot keyboard stays in report
protocol (no `SET_PROTOCOL`). Nothing goes to the pad's USB device or to
the input pipeline: this is the base of the DS4 relay (console
authentication §2.6).

**Sizes** (RP2040, release, against `main` `71e2a2d`): the host-port
build has 492,076 bytes in the flash (+4,944) and 121,224 bytes of RAM
(+280); the default build has 469,424 bytes (+636: the channel encodes
the longer `HostPortReply` in every build) and the same RAM (117,640).

**The core 1 stall: the cause** (step 2b, from the step 2 round of
2026-11-07, build `df91ad8a3bfa`). With a device on the port, the stall
watch reset the pad twice, after 72 s and 150 s. Every place marker was
at its wait part, so no executor task held core 1. The cause is a
livelock of the frame interrupt, in the step 2 rule of
`host_record::frame_alarm`:

- While a transfer holds the bus lock at a frame's time, the interrupt
  looked again after 5 µs. One run of the interrupt is about as long
  (its code is in the flash), so the next alarm was often in the past at
  once, and `arm` pended the interrupt at once. A pended interrupt runs
  again before thread mode gets one instruction (a tail-chain). So the
  holder could not release the lock, and the interrupt gave the frame up
  50 µs past its time, with the alarm at the frame's time + 970 µs.
- At that alarm, the frame time is 970 µs in the past. When thread mode
  held the lock again at that moment (a poll, or the line-state sample
  of the detach watch: each about 1 ms apart with a device attached),
  the rule gave the same time + 970 µs again: in the past. `arm` pended
  the interrupt again, for ever. Thread mode, the executor and the
  heartbeat stopped; core 0 saw no heartbeat for 2 s.
- Why only with a device: with no device, the only holder is the
  line-state sample, and its next sample comes 1 ms after its release,
  after the give-up alarm. The first half (a give-up) did happen: it is
  the likely cause of the 2.1 ms `longest gap` with no device.
- How sure: high for the mechanism. It is in the code (the rule gives
  an alarm in the past for a late interrupt with the bus held: a host
  test now checks the opposite), and a model of core 1 in the host tests
  (`pad-rp/host-tests/tests/frame_clock.rs`) stops thread mode for good
  with the step 2 rule and two holds. Not measured on the pad: the
  length of one run of the interrupt, and so how often the first half
  happens.

Checked and not the cause: the driver's busy loops (each loop has a
time limit: 8 µs for a reply, 50 µs for a send, 64 or 400 polls for a
stage); the awaits (every NAK path waits a timer of at least one frame;
the bus lock is never held across an await, so no task waits for it);
a critical section across a transfer (only a send of more than 8 FIFO
words, about 50 µs, and the polls send none); the wrap of the timer's
low word (all differences are wrapping and signed); the heartbeat (a
core 1 task: it stopped because thread mode stopped, so the watch was
right).

**The fix** (step 2b):

- `frame_alarm` gives an alarm that is always ahead: a look again after
  20 µs (`RETRY_US`), at most 4 times for a frame (`MAX_RETRIES`) and
  only until 50 µs past the frame; else `LEAD_US` before the first frame on
  the grid whose alarm time is still ahead. So the interrupt runs at
  most 1 + 4 times in a frame, and between two looks the holder has
  about three quarters of the core. Host tests: every offset, held or
  not, gives an alarm ahead, also across the wrap.
- The patched driver takes the bus lock of thread mode through a guard
  that starts an overdue frame when the lock goes (`Held`,
  `frame_due(0)`: no wait). A frame that the interrupt gave up is late by
  the rest of the holder's step only.
- Each poll is one transaction, then a wait on the host task's timer
  (`poll_wait_us`). A device that NAKs for ever costs one transaction of
  about 10–20 µs each `bInterval`: about 1–2 % of core 1 at 1 ms.
- The host task has a place marker (`stall::HOST`, design §6.5.1): its
  part (wait, enumeration, back-off, reset, poll, poll wait, detach wait)
  and its poll count. The stall watch's crash message shows it as
  `h=PPNNNN` (the part, then the count) in the host-port build. Only in
  the crash message: `padctl host`'s `places` stay four words, so the
  wire does not change.

The model (`frame_clock.rs`) also runs the new rule for 3 s against
holds of 3 to 120 µs at random offsets: thread mode never waits more than
one run of the interrupt, and no frame is more than about 0.2 ms late.

**The send** (2026-11-07, owner: a test for the 8BitDo project, and the
first piece of the DS4 relay, which must also send OUT reports). The
channel's `HostSend` carries up to 64 bytes that the PC chooses. The
firmware has no message of its own: it does not look at the bytes.

- **The endpoint.** After the enumeration, the host task also finds the
  first interrupt OUT endpoint of the polled interface, at alternate
  setting 0 (`host_record::output_endpoint`; host tests on the Switch
  Pro, Switch 2 Pro, DS3 and 360 captures, and on a Switch Pro
  configuration made by hand from the USB 2.0 layout). The record keeps
  it (`out_endpoint`). No DS4 capture is in the fixtures yet.
- **The hand-off.** The config service gives the bytes to the host task
  through a `SendBox` (pure, host-tested) and waits for the reply with
  an await (`channel::HostLink`). A refusal comes back at once:
  `no-device` (no polled device), `no-out-endpoint`, `too-large` (more
  than the endpoint's `wMaxPacketSize`), `busy`. When the polls stop (a
  failed poll or the detach), the box ends a send that is not done, so
  each accepted send gets a reply.
- **The send.** The host task takes the bytes in its wait between two
  polls: a queued send ends that wait early, and the next poll still
  waits for its `bInterval`. Each try is one OUT transaction
  (`PioPipe::send_out`, a patch like `poll_in`), through the bus lock's
  guard (`Held`). After a NAK or no answer the task waits `bInterval` on
  its timer (`poll_wait_us`) and tries again, at most `send_tries` times:
  about 100 ms (12 tries at 8 ms, 100 at 1 ms). Then the result is
  `nak-timeout`. A STALL handshake gives `stall`; the pad does not clear
  the halt (no `CLEAR_FEATURE`), so the next sends stall too until a
  replug. The polls wait while a send runs. Nothing runs on core 0.
- **The log.** The record keeps the last 8 events with their time in ms
  since the boot (`log`, `events`): each attach, enumeration (with the
  ID) and detach (with the ID, if it had one), the first report after an
  attach, and each send that went on the bus (with its result). It
  also keeps the time of the last report (`last_report_ms`) and the
  count of the sends. More reports with their times do not fit: the
  largest `HostPortReply` is 468 of the frame's 504 bytes.
  `padctl host --watch` reads the record each 200 ms and prints the
  changes.

**The long OUT packets: the cause** (from the send round of
2026-11-07: OUT packets up to 8 bytes went out, longer ones never got
an ACK). The driver sent the token and then the DATA packet with CPU
code between the two. The time between the token's end and the DATA
packet's start was about 100 + 7N CPU cycles at 120 MHz, plus the PIO's
lead-in, with N the 32-bit words that the code put in the TX FIFO before
the start (from the disassembly of the release build). The FIFO has 8
words of 16 bit times. A DATA packet of 8 bytes or less is 4 to 5 words:
a gap of about 15 to 16 bit times. 7 words: about 17.5. 8 words: about
18. A longer packet also called the `critical_section` acquire in the
flash before the start: more time. The device's turn-around timeout is
16 to 18 bit times (USB 2.0 §7.1.19.1): after it, the device does not
wait for the DATA packet. This agrees with the round: 3 to 8 bytes
worked, 9 bytes and more did not. A SETUP (8 bytes, 7 words) was on
the edge too, but the driver sends it again with no record. Upstream
has the same code; step 2b only added the frame guard. How sure: high
for the mechanism (the cycle count and the round's pattern agree); the
gap on the pad's wire is not measured. Pico-PIO-USB sends the token and
the DATA packet from one buffer with DMA, so it has no gap of this kind.

**The long OUT packets: the fix** (2026-11-07). Three options:

1. DMA for the TX FIFO, as Pico-PIO-USB. Not chosen: the driver has no
   DMA channel, and the CPU must catch the handshake packet anyway.
2. A faster CPU feed with the same two streams. Not chosen: the gap
   stays a function of the code, and an interrupt between the two can
   still make it too long.
3. One symbol stream for the token and its DATA packet, with an idle
   time between them that the PIO plays (chosen). The gap is the same
   for each length.

- **One stream.** `encoding::build_token_data` encodes the token, 3 bit
  times of J (`INTER_PACKET_IDLE_BITS` = 2, plus the EOP's J), then the
  DATA packet, into one buffer. The TX program plays the buffer with no
  CPU step between the packets. The gap is 3 bit times for each length
  (the inter-packet delay of USB 2.0 §7.1.18.1 is at least 2). Host
  tests run a model of the TX program on each length from 0 to 64
  bytes: the gap, the CRC16, and the release of the bus only at the end
  (`pad-rp/host-tests/tests/pio_usb.rs`).
- **A masked transaction.** Each whole transaction (OUT, SETUP and IN)
  runs with core 1's interrupts off, after the frame guard: a PRIMASK
  mask in inline assembly (`ram::irq_save`), not `critical_section`. So
  core 0 never waits on spinlock 31, and no interrupt of core 1 (the
  frame clock, the PIO, the executor) comes between a packet and its
  handshake packet. The longest masked time is about 65 to 70 µs at full
  speed (a 64-byte DATA packet is under 60 µs). The frame guard (100 µs
  before the frame start) makes sure that the frame clock is not due in
  that time. The `frame_clock.rs` tests model the masked time: the
  frames stay on the grid and the frame clock waits at most the masked
  time.
- **The TX feed.** `tx_driver::transmit` uses the same mask in place of
  `critical_section` for a buffer of more than 8 words.
  `TX_WAIT_TIMEOUT_US` is 150 µs (it was too short for the longest
  stream).
- **The answers apart.** `Handshake { Ack, Nak, NoAnswer, Bad(pid) }`
  comes back from each OUT try. The send's reply counts NAKs, no answers
  and bad handshakes apart (`naks`, `no_answers`, `bad_handshakes`,
  `bad_pid`); the last answer picks the result (`nak-timeout`,
  `no-answer`, `bad-handshake`). Before, `naks` counted the no answers
  too.
- **Long IN packets.** The receive path takes 64 bytes and more. A
  report of 64 bytes could still go: a core 1 interrupt during the
  receive (now masked), or a data toggle that does not agree (the
  driver ACKs it and drops it as a repeat). The record now counts both
  drops since the boot (`in_bad_crc`, `in_toggle_drops`, `HostPortReply`
  fields 29 and 30).
- **Core 0** is not changed: the mask is on core 1 only.

**The control transfer** (2026-11-07, for the dongle's drop: on Linux
the dongle in Switch mode drops about 2.8 s after Linux reads its string
descriptors; our host reads no strings, and the dongle stays). The
channel's `HostControl` carries one control transfer that the PC
chooses: the SETUP fields and, for an OUT, at most 64 data bytes. An IN
reads at most 255 bytes. The firmware does not look at the request.

- **The hand-off.** As the send: a `ControlBox` (pure, host-tested), an
  await in the config service (`HostLink::submit_control`,
  `poll_control`). A refusal at once: `bad-request` (an IN over 255,
  data with an IN, OUT data over 64 or not `wLength` long),
  `no-device`, `busy`.
- **The transfer.** The host task runs it in its wait between two polls,
  on the device's EP0 (a control pipe with `bMaxPacketSize0`). The
  driver takes the bus lock through the guard for each transaction; a
  busy stage is polled again after a frame, until 500 ms (50 ms with no
  data stage). Then `timeout`. A STALL gives `stall`. The polls wait
  meanwhile. Nothing runs on core 0.
- **The log.** Each transfer that went on the bus goes into the host
  port log with its time, its result and its `wValue` (event kind
  `control`, `HostEvent` fields 5 and 6). The round compares a drop with
  these times.

**Sizes** (RP2040, release, `arm-none-eabi-size -A`, against `main`
`ebfeac7`): the host-port build has 499,392 bytes in the flash (+4,156)
and 121,736 bytes of RAM (+504: the log in the record and in its copies,
the send box); the default build has 471,584 bytes (+712: the channel
decodes `HostSend` and encodes the longer `HostPortReply` in every
build) and the same RAM (117,640).

**Sizes after the long-packet fix and the control transfer** (RP2040,
release, flash = text + data, against `main` `4129958`): the host-port
build has 504,496 bytes in the flash (+4,372) and 123,428 bytes of RAM
(+668: the control box, the control transfer's IN buffer in the host
task); the default build has 473,488 bytes (+1,176: the channel decodes
`HostControl` in every build) and the same RAM (118,664). The largest
`HostPortReply` is 466 of 504 bytes (an event has the fields of its
kind only); the largest `HostControlReply` is 270.

**Not supported by the driver:** a low-speed device behind a hub,
isochronous endpoints, high speed.

**The root port's timing** (2026-11-07, for the 8BitDo USB Adapter 2:
it enumerates on Linux, and on the S16 it detached 30 to 80 ms after the
attach). The patched driver and the host task now do what Linux does
on a root port:

| Step | Before | Now | Source |
|---|---|---|---|
| A stable attach before the reset (T_ATTDB) | 15 frames | 100 frames; a frame with no device before the attach starts the count again | USB 2.0 §7.1.7.3, table 7-14 |
| The reset (SE0) | 15 ms | 60 ms (a root port: at least 50 ms, T_DRSTR) | USB 2.0 §7.1.7.5 |
| The recovery after the reset | 15 frames | 50 frames | T_RSTRCY is at least 10 ms; Linux waits about 50 ms |
| The first request | `embassy-usb-host` reads 8 bytes of the device descriptor | a 64-byte read of the device descriptor on address 0, then a second reset, then the enumeration (since 2026-11-11: an 18-byte read, as a Switch 1) | Linux; USB 2.0 §9.1.2 |

The first read (`host_port::attach::first_read`) takes the short reply of 18
bytes or the first packet; `host_record::first_descriptor` checks it
and gives `bMaxPacketSize0` (host tests on the captures of both 8BitDo
receivers and on a keyboard descriptor). A failure there goes to the
same retries as an enumeration failure. The detach debounce is now 100
frames (was 60), so a detach shows after about 100 ms.

**The genuine Pro Controller's plug-in** (2026-11-09). Three plug-ins of
a wired Pro Controller failed for seconds (the carried session round's
C6 and C7, and one more); a later plug-in enumerated in 0.13 s. The 8BitDo
receivers enumerate each time. The trace: `enumeration 2641 ms into the
try: timeout; GET_DESCRIPTOR device on address 1, setup stage,
no-answer, 255 SETUPs` (after SET_ADDRESS), then `first-read 506 ms:
timeout; GET_DESCRIPTOR device on address 0, status stage, no-answer`.
The evidence:

- The status stage of a control read is right: an OUT with a
  zero-length DATA1 (USB 2.0 §8.5.3), from `bMaxPacketSize0` 64. No
  wrong PID or toggle.
- In both failures the IN tokens of the transfer got answers (the data
  stage on address 0 worked), and the packets that got no answer were
  the host's token-and-DATA pairs (a SETUP, a status OUT). The driver
  sent the DATA packet 3 bit times after the token's EOP: the least that
  USB 2.0 §7.1.18.1 allows.
- `embassy-usb-host` waits 2 ms after SET_ADDRESS (§9.2.6.3); Linux
  waits 10 ms ("some device hardware wants it", `hub_port_init`).
- A status stage with no answer went on with OUT tries for the whole
  500 ms of the transfer, with no new SETUP.

The cause is not known (how sure: low). The Pro Controller's charging
current at the plug-in (the port's 5 V is the PC's VBUS through the
S16) can explain a device that does not answer for seconds; it cannot be
tested without a meter. The changes, each safe for the receivers:

| Change | Before | Now | Source |
|---|---|---|---|
| The idle between a token and its DATA packet | 1 + 2 = 3 bit times | 1 + 4 = 5 bit times | §7.1.18.1 (at least 2); a device waits 16 (§7.1.19.1) |
| The wait after SET_ADDRESS | 2 ms | 10 ms (the driver) + 2 ms (the host stack) | Linux `hub_port_init` |
| A status stage of a control read with no answer and no NAK | OUT tries until the transfer's time ends | a new SETUP, as for a data stage with no answer | §8.5.3: a device takes a SETUP at any time |
| The enumeration tries of one attach | 4; back-off 250, 500, 1000 ms | 6; back-off 250, 500, 1000, 2000, 2000 ms (about 6 s) | the failures lasted seconds |

The round "The Pro Controller round (to do)" in the
[M6 rounds](../m6-rounds.md) plugs it in ten times.

**The enumeration of a Switch 1** (2026-11-11). The capture round,
stage 1 ([M6 rounds](../m6-rounds.md#the-capture-round-stage-1-2026-11-11-pass))
logged what a Switch 1 does to the S16 in Switch Pro mode. The 8BitDo
USB Adapter 2 left at the S16's `SET_CONFIGURATION` (2026-11-09): the
S16 read no string and no HID report descriptor before it. The root
port now does its own enumeration (`pad-rp/src/host_enum.rs`, the table
`ENUMERATION`; `host_port::attach::enumerate` runs it on EP0) in place of
`embassy-usb-host`'s `enumerate`:

| Step | The Switch 1 (capture) | The S16 before | The S16 now |
|---|---|---|---|
| The first read, address 0 | device, `wLength` 18 | device, `wLength` 64 | device, `wLength` 18 |
| Between | a suspend of about 150 ms, a reset | a reset | a reset |
| The device descriptor, address 0 | 8 bytes, then 18 | 8 bytes | 8 bytes, then 18 |
| `SET_ADDRESS` | address 3, then 10.8 ms | address 1, then 10 + 2 ms | address 1, then 10 ms (the driver) |
| The device descriptor, new address | none | 18 bytes | none |
| The configuration | 9 bytes, then 41 | 9 bytes, then all | 9 bytes, then all |
| String 0 | `wLength` 0x82 | none | `wLength` 0x82 |
| `SET_CONFIGURATION` | 1 | the value | the value |
| After it | the configuration again, the HID report descriptor (`wLength` 0xCB), string 0 (`wLength` 0xFF) | none | the same; the HID report descriptor's `wLength` comes from the HID descriptor |
| Strings 1, 2, 3 | language 0x0409, `wLength` 0x40 | `wLength` 0xFF, Switch Pro devices only | `wLength` 0x40, Switch Pro devices only (the handshake's first steps) |

Every device gets this order, not only `057e:2009`: the device ID is
known only after the device descriptor. String 0, the second
configuration read and the HID report descriptor are optional: a
failure is logged and the enumeration goes on (a device with no strings
stalls string 0). A device with no HID interface gets no HID report
read. A HID report descriptor longer than 256 bytes is read in part.
Host tests: `pad-rp/host-tests/tests/host_enum.rs`, with the SETUP
packets of the capture as the golden bytes.

What the S16 cannot copy: the Switch's suspend between the two resets
(the frame clock does not stop for it), its wait of about 200 ms after
the second reset (the driver's recovery is 50 frames), and its address
(3; the S16 gives 1, the address that the carried session expects).
The S16 also polls the IN endpoint from the end of the enumeration;
the capture cannot show when the Switch starts its polls.

#### 10.3.2 The Switch host (M6 part 3 step 1, 2026-11-07)

The S16 runs the Switch Pro USB handshake on its host port by itself
and decodes the controller's input. Step 1 records the input only.
Nothing goes to core 0 or into the S16's own reports (the step 2
design is in [M6 part 3](../m6-plan.md#part-3-an-added-controller-step-1-built-2026-11-07)).

**Which devices.** A device with the ID `057e:2009` gets the
handshake after its enumeration (`pad-rp/src/host_switch.rs`): a Pro
Controller, and the 8BitDo receivers in Switch mode. Every other device
stays a plain HID device with polls only.

**The parts:**

- **The state machine** (`padii_identity::switch_pro::host::Host`, in a
  shared crate, pure). The caller gives the time and the bytes; it
  makes no USB call. It says what to do next (`Host::next`): a string
  read on EP0, or an OUT report as long as the Switch sends it (2, 49
  or 10 bytes). It reads each input report (`Host::input`). Tested on
  the host against the capture of a Switch 1 (each report byte for
  byte, each time to one poll), and with a model of each 8BitDo
  receiver (`crates/padii-identity/tests/switch_host.rs`).
- **The decoder** (`switch_pro::decode`). A full report (`0x30`) gives
  the timer byte, the battery and connection byte, the buttons (bytes 3
  to 5), the two sticks (12 bits for each axis), and three IMU samples
  (accel and gyro, raw `i16`). The sticks use the controller's SPI
  calibration (`0x603D`) when it is valid, else a default (centre
  `0x800`, `0x600` to each end), into `-32767..32767`. The IMU
  calibration (`0x6020`) is recorded, not applied.
- **The glue** (`host_switch::SwitchHost`, in a static of the host
  task). It starts a new handshake at each enumeration, keeps the
  rumble across the attaches, and makes the channel's record.
- **The host task** (`host_port/switch_steps.rs`). After each poll it asks the
  state machine for at most 4 steps: a string read goes on EP0 (logged
  as a control transfer), an OUT report goes on the OUT endpoint with
  the send's NAK retries.

**The handshake** (since 2026-11-11 the order and the times of a
Switch 1: the capture round, stage 1,
[M6 rounds](../m6-rounds.md#the-capture-round-stage-1-2026-11-11-pass)).
Each step is a row of the table `STEPS`: the action, the reply it waits
for, the tries, whether it is needed, and the gap: the least time from
the step before's first send, the capture's time to the ms.

| # | Step | Gap (ms) | Reply | Needed |
|---|---|---|---|---|
| 1 | Strings 1, 2, 3 (`wLength` 0x40; the serial read is the 8BitDo receivers' gate) | 0 | the string | no |
| 2 | `00 00`, `00 00`, `80 05`, `00 00` (2 bytes each) | 1524, 8, 9, 8 | none | no |
| 3 | `80 01` (status: the MAC) | 8 | `81 01` | no |
| 4 | `80 02` (handshake) | 31 | `81 02` | yes |
| 5 | `03 30` (full report mode) | 16 | ack | yes |
| 6 | `80 04` (no timeout) | 16 | none | no |
| 7 | `48 00` (counter 6: the Switch skips 5 values here) | 24 | ack | no |
| 8 | `02` (device info) | 8 | ack | yes |
| 9 | `08 00`, SPI `0x6000` (16), SPI `0x6050` (13) | 16 each | ack, data | no |
| 10 | `01 04` with a console's pairing data (a made-up Bluetooth address, the class, "Nintendo Switch") | 17 | ack | no |
| 11 | `03 30`, `04` | 15, 16 | ack | no |
| 12 | SPI `0x6080` (24), `0x6098` (18), `0x8010` (24), `0x603D` (25), `0x6020` (24) | 16, 16, 16, 15, 16 | data | no |
| 13 | `40 01` (IMU on) | 24 | ack | no |
| 14 | `48 01` (vibration on), after the pause with the stream | 585 | ack | no |
| 15 | `21 21` (MCU configuration), 1 try | 15 | ack | no |
| 16 | Rumble report `0x10` (10 bytes; a weak pulse of the left actuator, `00 01 40 72`) | 8 | none | no |
| 17 | `30 01` (player light 1) | 8 | ack | no |
| 17b | Rumble report `0x10`: the right actuator's strong pulse (`81 00 63 ad`), the buzz a player feels | 56 | none | no |
| 18 | The wait for a full report | 0 | `0x30` in the last 1 s | yes |

The subcommand reports are 49 bytes, with the capture's rumble bytes
(zeros up to `40 01`, neutral for `48 01` and `21 21`, the left
actuator neutral for `30 01`) and the capture's counter. The
controller streams from step 5 on; the host is ready (`streaming`, and
the relay gets the reports) after step 17, when a full report came in
the last second. The host learns the stick calibration (`0x603D`), the
IMU calibration (`0x6020`) and the device info as before; it does not
use the other reads. Not in the order: `80 03` (3 Mbit/s) and the
second `80 02` of `hid-nintendo`, and the home light `38`.

The Switch sends `21 21` again and again in the capture, because the
S16's own device side answers it with zeros (a device side finding).
The host sends it once and needs no reply.

A step that needs a reply waits 200 ms and has 3 tries (except `21
21`). An optional step that fails is skipped. A needed step that fails
stops the attempt (`no-reply`); no full report in 1 s stops it with
`no-stream`. After a stop, the host tries again after 1 s, at most 3
attempts for each enumeration. A full report that comes later still
starts the stream. A re-enumeration starts a new handshake from step 1.

**A device that does not answer yet** (2026-11-12, the stage 2 capture
round, T8 and the desk tests; decisions 2026-11-12). The 8BitDo USB
Adapter 2 with no linked controller answers the enumeration and
(sometimes) strings 1 to 3, and sends `81 01` by itself. It takes no
OUT report (each try gets a NAK, then the send's 100 ms window ends)
until a controller links; then it detaches and attaches again. A Switch
1 does not reset it: in T8 it sent each first command once and sent
nothing more for 19 s. Before, the S16 stopped at `80 02` after 3
attempts (`stopped: no-reply`). Now, in the first commands (the steps
up to `80 02`, `host::FIRST_COMMANDS`):

- an OUT report that the device does not take, or a needed step with no
  reply after its tries, puts the host in `waiting` at that step;
- the step goes again each 1 s (`host::WAIT_RETRY_MS`), one try; a report
  of the device makes the next try go at once; the step's reply ends
  the wait and the handshake goes on;
- no attempt limit, no bus reset, no new enumeration: the wait ends
  with the reply or with the detach. The adapter's new attach after a
  sync gets a new handshake from step 1.

After `80 02` the rule is as before (a stop, 3 attempts). The channel's
state is `waiting` (code 11) with the step; the menu's Device page and
the relay screen show "Wait for link".

**A device that does not answer its enumeration** (2026-11-12). A
genuine Pro Controller that sleeps on USB does not answer before a
button press (the desk test after T6). The enumeration's tries
(`host_record::Tries`) gave up after 6 tries (about 6 s). Now a timeout
does not give up: after the 6 tries, each next try comes 2 s
(`ASLEEP_RETRY_MS`) after the last, with a bus reset, while the device
stays attached. The other failures give up as before. The Device page
and the relay screen show "Press a button" after a timeout, until the
device enumerates or goes.

**The order of `hid-nintendo`** (2026-11-09 to 2026-11-11). The strings,
then a wait of up to 200 ms for the unprompted `81 01`, `80 02`, `80
03`, `80 02`, `80 04`, `02`, SPI `0x603D` and `0x6020`, `40 01`, `03
30`, `48 01`, `30 01`, `38 01`, with no pause. The Pro 3 receiver
streamed with it. The Ultimate answered and never streamed, and
dropped about 3 s after the serial read; the Adapter 2 left at
`SET_CONFIGURATION`, or (linked) did not answer `80 02`. The Switch 1's
order replaced it (one table; the old one is in the git history and in
the decisions of 2026-11-09).

**The rumble.** The channel's `HostSwitch` sets 8 rumble bytes. While
the controller streams, the host sends them as report `0x10` (10 bytes)
each 64 ms, neutral too, as the Switch does in the capture; a change
goes at once. (Before 2026-11-11: each 50 ms while not neutral, and one
neutral report.) `padctl host rumble LEFT RIGHT` makes the bytes from
amplitude steps 0 to 100 (`switch_pro::rumble_bytes`: one fixed
frequency for each actuator, and the step in the amplitude bits).

**The record and the channel.** `HostSwitch` (request 28, capability
20) reads the record and can set the rumble and turn the automatic
handshake off or on. The reply (fields 0 to 26, at most 250 of 504
bytes) has the state and the stop, the step code, the attempts, the
MAC, the device info, the product string, the full-report count, the
rate and the gaps over 50 ms, the decoded input, both calibrations,
and the rumble counts ([PROTOCOL.md](../../crates/padii-proto/PROTOCOL.md)).
A separate request, because `HostPortReply` is already 466 bytes.

**The Ultimate receiver** with the order of `hid-nintendo` stopped at
its gate: it never streamed, and it detached about 3.1 s after the
serial read. The record then said `stopped: no-stream` at step `3000`,
then `detached`. The attempts are bounded; nothing crashes. With the
Switch's order, the first report goes 1.5 s after the serial read and
`03 30` about 1.6 s after it: inside those 3 s. Whether it streams now
is for the round.

**The MAC order.** The receivers send the MAC in display order in `81
01` and reversed in the device info. Our device side does the
opposite. To check against a real Switch (a finding for the device
side, not changed here).

**Core 0.** No change in step 1. The Switch host runs in the host task
on core 1; the channel reads it on the same core (a critical-section
mutex). Step 2a's relay hands its reports to core 0 (§10.3.3).

**No listen time and no placeholder rule** (2026-11-09; they came
2026-11-08 from the 8BitDo session's Linux tests). The rule was: the
host sends nothing for 1 s after the enumeration, and an unprompted `81
01` in that time is the Adapter 2's placeholder, which then gets
nothing until its detach. A genuine wired Pro Controller sends an
unprompted `81 01 00 03 <MAC>` at the attach too (the owner's desk
test), so the rule blocked it; the Ultimate too. Now the handshake
starts at the enumeration, and an unprompted `81 01` gives the MAC
(since 2026-11-11 the host also sends `80 01`, as the Switch does). The
Adapter 2's placeholder gets the handshake and stops at `80 02`
(`no-reply`) or detaches; on Linux an
`80 02` makes it detach at once. The wire keeps the states `listen` and
`placeholder` (9 and 10) for older firmware; the pad does not send them.

**The genuine Pro Controller's stop** (2026-11-09). With the automatic
handshake, a wired Pro Controller streamed 1269 to 1597 full reports
(about 18 to 23 s) and stopped; in a carried session it gave
`adopt-failed (poll): bad-packet` at 10.4 s. The cause is on the S16's
side (how sure: high for the mechanism, medium that it is the only
cause):

- A poll's reply that the driver's receiver ended with more than 68
  bytes (SYNC, PID, 64 bytes, CRC16: no EOP in time) was `Babble`, and
  **one** `Babble` ended the polls of the device for good (`host_port::serve::poll`
  returns at a poll error; the session waits for the detach). From
  outside, the controller "stopped". A bad CRC16 or a wrong PID was
  already dropped and polled again; an overflow was not.
- Why the Pro Controller and with the automatic handshake: the
  handshake turns the IMU on (`40 01`). The IMU bytes are then not zero.
  Zero bytes are all transitions on the line (NRZI), which keeps the
  receiver in step; data with long runs of ones has fewer transitions
  and more stuff bits. The start with `80 02`, `80 04` alone sent zeros
  in the IMU bytes and streamed for 90 s and more. The Pro 3 receiver
  streams the IMU for minutes: its clock or its signal is likely better
  than the Pro Controller's (the Pro Controller's failed plug-ins point
  the same way).
- The fix (driver patch): an overflow on a poll is a bad packet. The
  host does not ACK it, so the device sends the same data again (USB 2.0
  §8.6.4), and the polls go on. A reply with a PID that does not belong
  there is counted the same way. `HostPortReply` field 31,
  `in_bad_packets`, counts both since the boot; `padctl host` and the
  watch show it next to `in_bad_crc` and `in_toggle_drops`.

The rumble keepalive is not the cause: the manual start streamed for
90 s with and without a neutral rumble once a second, and `hid-nintendo`
sends a rumble only when one is queued. The subcommand pacing is not
either: `hid-nintendo` sends each step as soon as the reply of the step
before comes (the capture: 16 to 24 ms apart, one poll), as this host
does; its rate limit applies only after the init.

**Sizes** (RP2040, release, flash = text + rodata + data, against `main`
`e9b1c15`): the host-port build has 517,596 bytes in the flash
(+12,732: the state machine, the decoder, the glue and the timing) and
122,668 bytes of RAM (+264: the Switch host's static); the default build
has 476,812 bytes (+2,940: the channel decodes `HostSwitch` and encodes
its reply in every build) and the same RAM. **A trap:** an async function
that returns a `Result` in a `Service::run` arm made that function three
times larger (88 KB) on the RP2040; the arms check the host task before
the wait.

#### 10.3.3 The relay (M6 part 3 step 2a, 2026-11-08)

The owner's decisions (2026-11-07 and 2026-11-08, R2): the relay sends
an exact copy of the controller's full report, as the S16's Switch Pro
identity. Relay on restarts the S16 as a Switch Pro for that boot; off
goes back to the mode before. No S16 key goes into the copy.

**The setting.** The global `added` (field 20): `off` (the default),
`merge`, `relay`. Merge: §10.3.8 (2026-11-13). A build with no
host port treats every value as `off` (`relay::effective`).

**The handoffs** (`pad-rp/src/relay.rs`, pure, host tests in
`pad-rp/host-tests/tests/relay.rs`). Seqlocks of `AtomicU32` words, one
writer each (option A of the step 2 design). A write makes the
sequence number odd, writes the words, and makes it even. A read reads
the number, the words, and the number again; an odd or a changed
number is a torn read, and the reader drops it. Core 0 never waits.

| Box | Writer → reader | What |
|---|---|---|
| `REPORT` | core 1 → core 0 | The last full report (64 bytes), its time, a flag; cleared at a detach |
| `CAL` | core 1 → core 0 | The controller's calibration: SPI `0x6020` (24 bytes), `0x603D` (18 bytes), and "the handshake is past its SPI reads" |
| `RUMBLE` | core 0 → core 1 | The host's last rumble bytes (report `0x10` or `0x01`), with a count |
| `ADDED` | core 1 (`main` once) → both | The setting |

**Core 0** (`pad-rp/src/switch_pro.rs`, the device side in
`padii_identity::switch_pro`). The relay runs when `added` is relay in a
Switch Pro boot.

- **Each report once.** A new report of the controller goes once, at
  the next pass. Bytes 2 to 63 go as they came; byte 1, the timer, is
  the identity's own: one count for each report it sends, the `0x21`
  replies too. So the host sees no jump of the timer and no IMU sample
  twice.
- **Fresh means younger than 100 ms.** With no fresh report, a neutral
  report at the identity's refresh time: no button, both sticks at the
  centre that the controller's calibration declares (else `0x800`), the
  IMU at zero, battery `0x81`.
- **The replies** (`0x21`) carry the state bytes 2 to 12 of the latest
  fresh report (or neutral ones).
- **The SPI reads** give the controller's calibration at `0x6020` to
  `0x6037` and `0x603D` to `0x604E`; other addresses give the S16's own
  image. The reply is read when it goes. While the calibration is not
  known, a read that covers it waits, at most 800 ms
  (`relay::CAL_WAIT_MS`; `hid-nintendo` waits 1 s for each reply): the
  relay boot is often faster than the controller's handshake. The user
  calibration (`0x8010`) is the S16's (none), so the host uses the
  factory calibration.
- **The MAC** is the S16's own, in the device info and in `81 01`. The
  host sees one Pro Controller with one address, whichever controller
  is on the port.
- **The rumble.** Each report `0x10` or `0x01` of the host puts its 8
  rumble bytes in `RUMBLE` (neutral when the host turned the vibration
  off). Core 1 sends them to the controller as report `0x10`, with the
  50 ms resend of step 1. The channel's `HostSwitch` rumble wins while it
  is not neutral.
- **A layer open** (the Fn menu): neutral reports (owner: "Fn opens the
  menu, which stops the relay"). The copies go on when it closes.

**Core 1** (`host_port/serve.rs`, `host_switch.rs`). Each full report of a
streaming controller goes into `REPORT`, in every boot (a copy of 64
bytes). The calibration goes into `CAL` once for each attach, when the
handshake is past its SPI reads. The host task reads `RUMBLE` after each
poll.

**The mode.** `relay::restart_for` after each served request of the
channel, on a change of `added` only:

- relay on in a boot that is not a Switch Pro: a restart as a Switch
  Pro, with the mode to go back to in the hand-off (flags bits 4 to 7,
  the mode code + 1; `handoff.rs`);
- relay on in a Switch Pro boot: no restart, the relay starts;
- relay off (off or merge) in a relay boot: a restart in the mode to go
  back to;
- at plug-in with relay saved and no boot key: a Switch Pro, back to
  the plug-in mode. A boot key wins; the relay then waits;
- off while the host port runs (2026-11-12, gate 4): a restart in this
  boot's mode, or in the mode to go back to. The restart carries no
  session: the port does not run after it (`relay::carries`).

**The way off** (2026-11-12, host-port gate 4 of the decision
2026-11-07; `pad-rp/src/host_port/power.rs`). With `added` at off the
host port costs nothing on core 1. The host task waits before it takes
PIO0 and GPIO 23 and 24: no PIO program runs, the driver samples no
line, the 1 ms task of the frame clock does not run, and the frame
interrupt stays off. `main` says at the boot if the port runs
(`relay::port_runs`: merge and relay). Off to merge or relay starts the
task with no restart (the config service, after the change). Merge or
relay to off restarts the pad (`relay::restart_for` with `port_on`):
the driver's bus is in a static and its task never ends, so only a
reset stops the PIO programs. A carry record counts only for a port that
runs from the boot. While the port is off, `HostSend` and `HostControl`
answer `no-device`, and `HostPort` shows no attach. The Controller
menu's Mode page applies it the same way: Off is the way off.

The restart is the existing one (`restart::restart`). Since 2026-11-09
it comes when the channel is quiet: no served request for 300 ms
(`relay::RESTART_QUIET_MS`), at most 2 s after the change
(`relay::RESTART_MAX_MS`). Before, it came 100 ms after the request
that changed `added`, and cut the rest of the client's write: padctl's
`set` failed (os error 108) after its `Apply`, although the change
applied. A restart for another reason keeps the mode to go back to while the
relay stays on (`relay::carry_back`). A profile with its own mode shows
a pending mode in a relay boot.

**The EP0 hang of the relay boot** (2026-11-09; round of build
`bad6ba74665a`). In the relay boot the PC enumerated the S16 as a Pro
Controller. After `SET_CONFIGURATION` every EP0 request timed out:
usbhid's `SET_IDLE` and report descriptor read (`-110`), and the
channel. The keys, the LEDs and the Fn menu worked. It happened with no
controller on the host port too.

- **The cause** (from the code; not measured on the S16). The input
  task waited for its next pass with an `embassy_time::Ticker` of 50 µs
  (`profile::SCAN_US`). A late `Ticker::next` returns at once, with no
  wait. When the mean pass is longer than 50 µs, the ticker never
  catches up, and the input task never gives core 0's executor back.
  The USB task (EP0), the OUT endpoint's task, the storage task and the
  stall watch then stop; the input pass goes on. The relay made the
  pass longer: from `SET_CONFIGURATION` on (the report endpoint is
  enabled), each pass read both seqlocks and decoded the 64-byte report
  bit by bit, before it knew whether a report could go. The host-port
  build adds to it: core 1's host task shares the 16 KB XIP cache, and
  boot2 reads the flash with command `03h`. The M3 rounds measured a
  pass mean of 14 µs to 29 µs in the default build, so the margin was
  small. The timeline fits: enumeration works (the pass skips the
  identity while the endpoint is off), and EP0 stops at the first
  request after `SET_CONFIGURATION`. The SPI hold is not the cause:
  usbhid fails before hid-nintendo sends a subcommand.
- **The fix.** The input loop waits with a new `Timer::at` at each pass
  (`pace.rs`). A new timer always waits once, also for a time in the
  past, so the other tasks run between two passes, however long a pass
  is. A late loop starts the next pass at once and drops the ticks that
  it missed. The relay reads its seqlocks only when a reply waits or
  the host streams, and decodes the report four bytes at a time.
- **The tests.** `pad-rp/host-tests/tests/pace.rs` runs both waits on
  embassy-time's mock clock with a 60 µs pass: the ticker runs all the
  passes in one turn of the executor, the pace one pass in each turn.

**The receiver after a software restart** (2026-11-09; the relay round,
finding 1). The Pro 3 receiver stayed plugged in while the pad
restarted (`added` on or off). Its enumeration timed out 4 times in
about 8 s. Then it detached by itself, came back as `2dc8:310b`, and
stayed there: no Switch mode. At a power-up and at a replug it
enumerated at once.

- **The port's power cannot be switched.** GP2040-CE's S16 config
  (`configs/Haute42COSMOX/BoardConfig.h`) sets `USB_PERIPHERAL_PIN_DPLUS
  23` and no `USB_PERIPHERAL_PIN_5V`, so its default `-1` applies: no
  5 V switch. The board file reserves only GPIO 23 and 24. So the port's
  VBUS is most likely the PC's VBUS, and a watchdog reset does not cut
  it (not checked on the PCB). A VBUS cycle before the restart is not
  possible.
- **What the receiver sees.** It was a configured `057e:2009` that
  streamed. The watchdog reset stops the frames at once. The line stays
  idle for about 0.3 s (the boot and the 100 ms attach debounce), so
  the receiver suspends (USB 2.0 §7.1.7.6: 3 ms of idle). Then the host
  task's 60 ms reset and the first descriptor read come, as at a
  plug-in. The reads time out.
- **Why it stays at `310b`.** Not the serial read: the host task reads
  no string of a `310b` device on any path (`SwitchHost` starts only for
  `057e:2009`; `embassy-usb-host`'s `enumerate` reads no string), and at
  a power-up the receiver switches anyway. The Ultimate dongle also
  parked in `2dc8:3106` after a failed Switch session (the Switch host
  round, W8). So the 8BitDo receivers park in their own identity after
  a failed session, until they lose power. The fix must make the first
  session after the restart work.
- **The likely cause** (from the timeline; not measured): the receiver
  in suspend does not take the reset as a wake. Its USB stops for about
  8 s, then its firmware restarts its USB. A resume is the other way to
  wake a suspended device (USB 2.0 §7.1.7.7).
- **The fix: a resume first for a warm attach.** The patched driver
  marks a device that is on the line at its first sample after the
  boot, with no empty sample before the attach (a warm attach). That
  attach starts with a resume: K for 25 ms (T_DRSMDN ≥ 20 ms), a
  low-speed EOP (SE0 for about 1 µs, in a critical section: T_LEOPR ≥
  670 ns, below T_DETRST 2.5 µs), then 100 frames with SOFs (T_RSMRCY ≥
  10 ms). Then the usual 60 ms reset and the first read. A plug-in after
  the boot gets no resume. `rp_pio_usb_host::warm_resumes()` counts
  them; the attach's log line shows the count.
- **Not taken:** a longer reset (the 60 ms reset already wakes a
  device that follows the spec, and it did not); to keep the session
  through the restart (the watchdog reset stops the PIO and both
  cores); a reset of the port before the restart (the restart can come
  from either core, and the host task owns the PIO). Since 2026-11-09
  the relay's restart ended the session first, with a port reset in it
  ("The session end" below); later the same day the session goes across
  the restart with no reset ([§10.3.4](#1034-the-carried-session-2026-11-09)).
- **How sure: low.** The resume is the spec's wake, and a cheap test.
  If the round still shows the timeouts, the next step is a
  measurement: the line during the restart (a logic analyser on D+ and
  D-), or a capture of a PC's warm reboot with the receiver plugged
  in. The last way is a hardware change: a 5 V switch on a free GPIO.

**The resume drove SE0, not K (found 2026-11-09, after the relay fixes
round).** The round still gave 4 failed enumerations after each
restart, the last error a timeout, and the first `310b` at about 9 s
(a power-up: under 1 s).

- **The cause** (from the datasheet and the code; how sure: high that
  the old resume drove SE0, not known whether a true K ends the 8 s).
  The TX program has `.side_set 2` with no enable bit, so bits 12:11 of
  each instruction are its side-set, also of an instruction that the
  CPU runs with `exec`. "If side-set and an OUT or SET write to the same
  pin simultaneously, the side-set data is used" (RP2040 datasheet
  §3.5.1; the RP2350's PIO is the same). The resume ran `set pins,
  K` (`0xE001`/`0xE002`) with side-set 0: the pins went to SE0, not K.
  So the "resume" was a reset of 25 ms in front of the usual reset, and
  the device saw no resume.
- **The fix.** The pins are still inputs when the resume starts: `set
  pins, K side K`, then `set pindirs, 0b11 side K`. Both write K, so the
  first driven state is K. The end (`set pins, 0 side 0`) was correct.
  The encodings are in `src/line.rs` (pure); a host test models the
  priority of side-set and checks that the old words drove SE0 and the
  new ones drive K, at both speeds.
- **Other causes, and why the fix does not take them** (USB 2.0):
  - The reset recovery: 50 ms after the reset (T_RSTRCY ≥ 10 ms,
    §7.1.7.5), and each retry is a full reset. Not short.
  - A device that kept its old address: possible if it did not see the
    reset as a reset (§9.1.2: the default state after a reset). The
    trace tests it (below).
  - A long SE0 as a "disconnect": a device cannot see a disconnect on a
    powered bus; SE0 over 2.5 µs is a reset (§7.1.7.5). Not a cause.
  - The hub's part (§11.10): the S16 has no hub; the port is the root.
  - The receiver's own timer: it drops its radio link and changes its
    identity about 8 s after it loses the host. Possible, and not ours
    to change. If the true K does not help, this is the likely cause.
- **The attach trace** (`HostSwitchReply` field 28, `padctl host` shows
  it). The log keeps only the last 8 events and the early boot fills
  it, so the trace keeps its own record from the boot:
  - the first line sample (`Empty`, `Full`, `Low`) and the empty samples
    before the first attach;
  - the resumes (`warm_resumes()`);
  - each step, with its time from the boot: an attach (warm or not), a
    failed first read or enumeration with its try's time, the
    enumerated device (its `idProduct`), a detach, the old-address
    probe;
  - for a failed control transfer, the patched driver's fault record
    (`src/fault.rs`): the address, the request, the descriptor type, the
    stage (setup, data or status), the answer (no answer, NAK, STALL, a
    bad PID with its byte, a bad CRC, a wrong toggle, an overflow) and
    the SETUPs that the transfer sent.
  - At most 8 steps; the steps after them only count (`dropped`). The
    largest reply is 496 bytes of 504.
- **The old-address probe.** When a warm attach's first read at
  address 0 gets no answer at its SETUP, the host task reads the device
  descriptor once at address 1 (the address that the last boot gave),
  with a 50 ms timeout. An answer at address 1: the device did not take
  the reset. NAKs at 0: the device is there and busy. No answer at
  either: its USB is off; then the next step is the capture of D+ and
  D-.
- **Cost.** Host-port build: +5.8 KB of flash, +80 bytes of RAM
  (against `75f96d9`). Nothing new on core 0's input path: the trace is
  in the host task (core 1), behind a critical section.

**The session end (2026-11-09; owner: "let's try ending the session
before the restart"; replaced the same day by the carried session,
[§10.3.4](#1034-the-carried-session-2026-11-09): the build has no
session end now).** The relay improvements round showed where the
8 s comes from. With no session, the receiver answered 130 ms after the
warm attach (G1). In a session (`057e:2009`, streaming), it took each
SETUP at address 0 and NAKed each data stage, until it detached by
itself at about 8.2 to 8.5 s (G2, G5). So the receiver keeps its
session state through the restart, and drops it only on its own timer.
The relay's restart now ends the session first, so that the receiver
is idle at the warm attach, as at G1.

- **The order** (`relay::restart_step`, pure). First the quiet channel
  (300 ms, at most 2 s after the change). Then, when the host task polls
  a Switch Pro device (`host_port::can_end`), the config service asks for
  the end and waits for it, at most 1 s (`relay::END_MAX_MS`). Then the
  restart. With no such device (an idle `310b` receiver, another device,
  an empty port) the restart comes at once, as before. The menu and the
  channel take the same path: both change `added`, and the config
  service's next pass acts. Once the end is asked, the host task has
  stopped: a change back of `added` still restarts, in this boot's mode
  (`relay::restart_after_change`).
- **The end** (`host_port.rs`, `session_end.rs`), between two polls:
  1. The end command, `80 05`, padded to 64 bytes on the OUT endpoint,
     as the handshake's messages (at most about 100 ms of tries).
  2. The polls look for its `81 xx` reply for 100 ms.
  3. A port reset: SE0 for 60 ms, then 50 frames (the driver's
     `bus_reset`).
  4. One read of the device descriptor on address 0, 300 ms at most. An
     answer means that the device is idle and serves again; NAKs until
     the limit mean that it still holds its session.
  5. The steps go into the end note. The task stops; the frame interrupt
     keeps the SOFs until the restart. The config service restarts.
- **Why `80 05`.** dekuNukem's `USB-HID-Notes.md`: `80 04` "forces the
  Joy-Con or Pro Controller to only talk over USB HID without any
  timeouts"; `80 05` "allows the Joy-Con or Pro Controller to time out
  and talk Bluetooth again". The handshake sends `80 04`, so `80 05` is
  the host's own way to let the controller go. It does not touch the
  radio link. How sure: low that the 8BitDo receiver takes it as the end
  of its session; it answers the whole handshake, so it parses the `80`
  commands.
- **The fallback** (a compile-time constant, `session_end::END_COMMAND`;
  no config field and no padctl knob): `80 06`, which the notes call
  "possibly resets?" (a UART command to the radio chip). It can break
  the Pro 3's radio link (G2: about 6 s to link again), so it is not the
  first choice.
- **Not taken:**
  - A port reset alone. G2's four retries were full resets (60 ms SE0,
    then frames), and the receiver NAKed the data stage after each one.
    The end keeps the reset after the command: the restart's bus goes
    the same way, and the read after it shows the receiver's state
    before the restart.
  - Subcommand `06` (set HCI state: `00` disconnect, `01` reboot and
    reconnect, `02` pair, `04` HOME mode;
    `bluetooth_hid_subcommands_notes.md`). Each option changes the
    controller's power or radio state, so the Pro 3 can lose its link.
  - Subcommand `30` with the lights off: it changes the lights only.
  - A detach that the device sees. A device sees a disconnect only as
    the loss of VBUS (USB 2.0 §7.1.7.3), and the S16's port cannot
    switch VBUS. SE0 for longer than 2.5 µs is a reset (§7.1.7.5), not a
    disconnect; idle for 3 ms is a suspend (§7.1.7.6), which the restart
    already gives. No way without a hardware change.
- **The end note** (`restart.rs`, `session_end.rs`). Up to three steps
  (the command, its reply, the read after the reset) as CBOR, with a
  magic and a CRC-32, in 96 bytes of the `.handoff` region after the
  hand-off record (2612 + 96 of 2816 bytes). The watchdog reset keeps
  it. The host task of the next boot reads it once, clears it, and puts
  its steps first in the attach trace. A power cut leaves any bytes: the
  CRC fails, and no step shows.
- **The trace steps** (new codes of `HostStepKind`, open codes):
  `end-command` (6; `value` the command, `8005`; a failure and the last
  answer when the device did not take it), `end-reply` (7; `value` the
  reply's first two bytes) and `end-reset` (8; `value` the `idProduct`
  when the device answered, else the failure and the fault, as a failed
  first read). Their `time_ms` is of the boot before the restart.
  `padctl host` marks them "(the boot before)".
- **Core 1 and the input path.** The end runs in the host task (core 1);
  core 0 does not wait for it. The config service waits on its timer,
  not in a busy loop. The task's place marker for the end is `0C`.
- **How sure: low** that `80 05` makes the receiver idle. The round
  ("The session end round") shows it: an `end-reset` with `310b` or
  `2009` means that the receiver serves again before the restart; a
  NAK timeout means that it does not. Then the next tries are the
  fallback `80 06`, or a longer wait (the receiver's own timer is about
  8 s, too long for a restart).
- **Cost** (release, against `ee7f179`): the RP2040 host-port build
  547,492 bytes of flash (+5,368; the note's CBOR) and 121,248 bytes of
  RAM (+192, with the note's 96 in `.handoff`); the default build
  489,684 (−704) and 118,436 (+16). Core 1's largest frame stays 11,532
  bytes.

**The record.** `HostSwitchReply` field 27 (`HostRelay`): the setting,
active, fresh, the age of the last report, the copies, the neutral
reports, the rumble changes and the last rumble. `padctl host` prints
it. The snapshot has `HostView` (the state none, device, linking,
streaming or stopped; the product; the battery; the rate; the setting;
relay and fresh) for the screen of step 2b.

**Latency** (to measure in the round). The controller's link and its
report period (about 8 to 12 ms) come first. Then the host port's poll
(at most one `bInterval`), the handoff (the next core 0 pass, 1 ms),
and the S16's IN endpoint (`bInterval` 8 ms, the capture's).

**The relay delay** (2026-11-12; `pad-rp/src/relay_delay.rs`). The
host-port build times each copy, with no feature: one timer read for
each copy on each core, and a seqlock write of 25 words on core 0.

- The host task notes the timer's low word (µs) when a full report
  comes in; it goes into `REPORT` with the report (a third time word).
- **To endpoint:** core 0 gives the copy to its IN endpoint
  (`switch_pro::next_report`; the input loop arms it at once).
- **To host:** the input loop sees the IN packet taken
  (`switch_pro::taken`), at most one pass (50 µs) late.
- A neutral report or a `0x21` reply in flight is no copy: its take is
  not timed.

Core 0 keeps a histogram of each (padii-proto's `Delays`: the count, the
sum, the longest, 8 buckets with the edges 250, 500, 1000, 2000, 4000,
8000 and 16000 µs) and writes it to a seqlock after each change. The
channel's `RelayDelay` (34, capability 25) reads it; `reset` asks core
0 to start again (a request number, so core 1 never writes core 0's
counts). `padctl host` and `padctl host delay` show the copies, the
mean, p50 and p99 (the upper edge of their bucket), the longest and the
buckets. `HostSwitchReply` had no room (496 of 504 bytes).

**How stale a copy can be, by design.** Three clocks meet: the
controller's report period (the Pro 3 receiver about 12 ms, 83/s; the
genuine Pro about 16 ms, 63/s on the S16; the Adapter 2 about 7 ms,
135 to 155/s), the host port's poll (the device's `bInterval`, plus the
poll's own time), and the S16's IN endpoint (`bInterval` 8 ms: the
console or the PC reads at most one report each 8 ms).

- **To endpoint:** a new copy goes at the next core 0 pass when the IN
  buffer is free: some µs. The buffer is busy while the copy before
  waits for the host's read: then up to 8 ms. With a controller slower
  than 8 ms (the Pro 3, the genuine Pro), the copy before is nearly
  always taken: expect p50 under 250 µs. A controller faster than 8 ms
  (the Adapter 2) often finds the buffer busy: up to 8 ms. Each report
  goes at most once; the picker sends the newest, so a report between
  two reads is dropped, never sent late. Since 2026-11-12 a newer copy
  also takes the place of the one that waits in the buffer ("Latest
  wins" below).
- **To host:** to endpoint, then the wait for the host's next read: 0
  to 8 ms, about 4 ms in the mean when the two clocks drift. The
  worst case is about 16 ms (a busy buffer, then a full poll).
- **The added delay.** A controller on the console directly also waits
  for the console's poll (its `bInterval`, 8 ms for a Pro Controller).
  In the relay the host port's poll takes that place (the same
  `bInterval`, USB 2.0 §5.7.4), and the console's poll of the S16 comes
  on top. So to host is about the delay that the relay adds: about 4 ms
  in the mean, 8 ms at most when the buffer is free. A report older than
  100 ms is not sent (`FRESH_MS`): neutral reports.
- **The lever, if the round shows too much:** a 1 ms `bInterval` on the
  S16's Switch Pro IN endpoint (decision 4 of the M4 plan names it as
  the alternative). The Switch then reads each 1 ms, and to host drops
  to about 0.5 ms in the mean. Not done: the capture's 8 ms is what the
  Switch knows, and the round decides. What it would change and the
  console test: [§10.3.5](#1035-the-xip-cache-and-the-code-in-ram-2026-11-12).

**Latest wins** (2026-11-12, the gates rerun's D4). With the 8BitDo USB
Adapter 2 the rerun measured 125 copies a second (one for each read of
the host), to endpoint 3.7 ms in the mean (7.8 ms at most) and to host
11.6 ms (15.7 ms at most). To host is to endpoint plus 8 ms: each copy
went into the IN buffer at once after the host's read, the moment the
buffer was free, and waited there for the next read 8 ms later. Newer
reports came in that time, but the buffer was the queue: one report,
not replaced. `REPORT` itself holds only the newest report (a seqlock);
the picker always took the newest. With the Pro 3 receiver (83/s,
slower than the reads) the buffer is nearly always free: to host 4.4 to
5.0 ms.

- **The rule** (`relay::replaces`, pure, host tests in
  `pad-rp/host-tests/tests/relay.rs`). While a full report (`0x30`: a
  copy or a neutral report) waits on the IN endpoint, a newer copy takes
  its place. A subcommand reply (`0x21`) or a USB reply (`0x81`) never
  gives its place, and no copy goes in while a reply waits to go next:
  the host waits for those. The copy keeps the timer byte of the one it
  replaces (`switch_pro::relay_copy`), so the host sees no gap in the
  timer. A replaced copy never reaches the host: the controller's report
  in it is dropped, as the picker drops a report between two reads.
- **The revoke** (`usb::revoke_in`). The RP2040's `EP_ABORT` takes an
  armed buffer back: the endpoint NAKs, `EP_ABORT_DONE` says when the
  buffer control is safe to change (at once on an idle endpoint; after
  the transaction that runs, at most about 50 µs). If the host took the
  report in the meantime, `AVAILABLE` is off and nothing is replaced.
  Else the buffer control gets the PID before the armed one, the driver's
  `write` arms the newer copy with the armed one's PID, and the abort
  ends. The endpoint NAKs for some µs only. `EP_ABORT` works from the
  RP2040 B2 on (erratum RP2040-E2; TinyUSB checks the same); on an older
  chip the relay keeps the old way (`usb::can_revoke`).
- **The count.** `RelayDelayReply` field 3, `replaced`: the copies that
  a newer one replaced (each in `to endpoint`, none in `to host`).
  `padctl host delay` prints it.
- **Expect** with the Adapter 2: to host about 4 ms in the mean (the age
  of the newest report at the host's read, 0 to about 7 ms), 8 ms at
  most; to endpoint as before for the copies that replace. With the Pro
  3 no change (few replacements).

**Sizes** (release, text, against `main` `c7d95fc`): the RP2040 default
build 479,176 bytes (+992) and 118,268 bytes of RAM (+96); the RP2350
default build 479,316 (+1,076) and 120,468 (+96); the RP2040 host-port
build 524,536 (+5,572) and 120,820 (+276). The largest frame of core 1
stays 11,532 bytes (`tools/stack-frames.py`, limit 16,384).

#### 10.3.4 The carried session (2026-11-09)

The owner's decision (2026-11-09): "go with the no reset approach".
The session end round showed that the port reset itself is the
trigger: the read after the reset before the restart got the
data-stage NAKs already. So the relay's restart now keeps the USB
session of the device on the host port: no reset and no enumeration
after the restart. The session end (`80 05`, the reset, the end note)
is gone from the build.

- **What the spec gives** (USB 2.0). A device suspends after 3 ms of
  idle bus, and keeps its address and its configuration (§7.1.7.6,
  §9.1.1.6). The restart's idle bus (about 0.3 to 0.5 s) suspends it. A
  resume (K for at least 20 ms, then a low-speed EOP, then SOFs in 3 ms)
  wakes it in the state that it had (§7.1.7.7). A suspend does not
  change the data toggles: they change only with a transaction (§8.6).
- **Before the restart** (`host_port/adopt.rs`, `carry.rs`). The restart's
  order is the same as for the session end (`relay::restart_step`): the
  quiet channel, then the carry when the host task polls a
  `057e:2009` device that streams (`host_port::can_carry`), then the
  restart, at most 1 s later (`relay::CARRY_MAX_MS`). Between two polls
  the task stops. No transfer runs then, so the data toggles of its IN
  and OUT pipes are final. It writes the carry record and waits. The
  frame interrupt keeps the SOFs until the watchdog reset. A device that
  does not stream (an idle `310b` receiver, a handshake that did not
  end, another device) gets no carry: the restart goes at once, and the
  next boot attaches it as before.
- **The carry record** (184 bytes in the hand-off region, after the
  hand-off record: 2612 + 184 of 2816 bytes; in place of the end note's
  96). A magic, a version and a CRC-32. The address, the speed, the
  device descriptor's fields, the configuration descriptor (64 bytes of
  room; a Pro Controller's is 41), the toggle of the next IN and OUT
  transaction, and what the Switch host learned: the MAC, the device
  info, the IMU and stick calibrations, the product string and the
  4-bit report counter. The configuration value is not in it: a poll of
  an endpoint other than EP0 works only in the configured state
  (§9.1.1.5), so the first poll checks it.
- **When it counts.** Only in a boot that came from a restart with a
  valid hand-off record (`restart::pending`, at the boot). Not after a
  power-up (any bytes; the CRC tells, and the hand-off record fails too)
  or a crash (no hand-off record). The host task reads it once at its
  start and clears it.
- **After the restart.** The task tells the driver to keep the next warm
  attach (`rp_pio_usb_host::keep_warm_session`). That attach gets the
  resume of "The resume drove SE0, not K" (K for 25 ms, the low-speed
  EOP, then 100 frames with SOFs) and no reset. Then the check: one read
  of the device descriptor on the old address, 200 ms for each stage
  (`carry::CHECK_MS`). A standard request that changes no state
  (§9.4.3). The decision (`carry::decide`):

  | The check | Then |
  |---|---|
  | The carried descriptor's fields | Adopt: poll at once |
  | NAKs until the limit | On trial: adopt; a first input report must come in 300 ms (`carry::DATA_MS`). A device at address 0 never answers the old address, so a NAK shows that the device kept it. |
  | Another descriptor | `other-device`: reset, enumerate |
  | No answer, a STALL, a bad packet | `check`: reset, enumerate |
  | (before the check) not a warm attach | `cold`: the driver reset it already |
  | (before the check) another speed | `speed`: reset, enumerate |

  An adopted session uses the carried address, endpoints and toggles
  (`PioPipe::set_data_toggle`, a driver patch). The record shows the
  device as after an enumeration. A failed poll of an adopted session
  (`poll`), or no report on trial (`no-data`): a reset and the
  enumeration, with the retries of before.
- **The Switch host** (`Host::resume` in `padii-identity`). It goes on
  with what the host before it learned, in the last step of the
  handshake: the wait for the first full report. So the calibration goes
  to core 0 at once, and the relay boot's SPI reads do not wait. No `80
  04` again: the device kept its state, and the USB-only mode of `80 04`
  is a state (dekuNukem `USB-HID-Notes.md`: "without any timeouts"). No
  `80 05` before the restart: it ends that mode. With no full report in
  1 s (`STREAM_MS`), the handshake stops and runs again after the
  back-off, on the same USB session. A neutral rumble goes once with
  the first report: it stops a rumble that ran at the restart; the
  host's next rumble follows through the relay.
- **The toggles.** They are saved exact. A wrong one costs one packet
  each way, and then they agree again (§8.6.4): the receiver of a packet
  with the wrong toggle ACKs it and drops it, and the sender moves on
  after the ACK. For IN, the driver drops such a packet and counts it
  (`in_toggle_drops`); the trace's `first-report` step shows the count.
  Not taken: SET_CONFIGURATION (it resets the toggles, but some devices
  take it as a new session) and CLEAR_FEATURE(ENDPOINT_HALT) (it resets
  one toggle, and some devices do it badly). Neither is needed.
- **The trace** (new codes of `HostStepKind`): `carry-saved` (9; the
  boot before; `value` the `idProduct`, `addr` the address), `adopted`
  (10), `adopt-failed` (11; `value` the reason: `cold`, `speed`,
  `check`, `other-device`, `no-pipe`, `no-data`, `poll`; a failed check
  has the fault's fields) and `first-report` (12; `value` the IN toggle
  drops). The attach's time, the adopt's time and the first report's
  time show the restart's timing. Steps 6 to 8 (the session end) stay
  in the protocol; no build sends them.
- **Core 1 and the input path.** All of it runs in the host task, on
  core 1. Core 0 does not wait for it. The task's place markers: `0C`
  the carry, `0D` the adopt's check.
- **Cost** (release, against `09df640`): the RP2040 host-port build
  547,936 bytes of flash (+452) and 122,180 bytes of RAM (+932: the
  record's 88 more than the end note, and the host task's future, a
  static); the default build 489,792 (+100) and 118,436 (+0). Core 1's
  largest frame stays 11,532 bytes.
- **How sure: medium.** The spec says that the device keeps its session
  through a suspend and a resume. Not known: whether the 8BitDo receiver
  answers at once after the resume, or NAKs as after the reset. The
  round ("The carried session round") shows it in the trace.

**Every restart carries (2026-11-13, finding M10a of the merge round).**
With `added=merge`, a mode change (`padctl mode X --one-boot`, then
`padctl restart`) lost the Pro 3 receiver: a warm attach, then NAKs on
each data stage at address 0, until a replug. The Adapter 2 came back at
once. The cause: only the relay's restart asked for the carry
(`relay::restart_step`). The menu's restart and the channel's
`After::Restart` went to `restart::restart` with no carry. So the next
boot reset a device that was in a Switch session, as before 2026-11-09.

- **The fix.** Before each restart into the firmware, the config service
  runs `State::carry_first`: the carry when the host port has a session
  to carry and runs after the restart (`relay::carries`), then the
  restart, at most `relay::CARRY_MAX_MS` later (`relay::carry_step`).
  There is no quiet wait: the channel's reply went already, and the menu
  has no client. The relay's restart uses the same step after its quiet
  wait. A carry that the relay's restart asked first is not asked again.
- **Any mode after the restart.** The host port talks Switch Pro to the
  device in each mode of the pad. So the Switch host's state, the
  address and the toggles do not depend on the next boot's mode. The
  carry record has no mode in it. The merge's record starts again with
  the first report of the adopted session.
- **What does not carry.** BOOTSEL (the hotkey, the menu, the channel,
  a flash): the ROM's bootloader runs, with no frames on the host port,
  and the boot after it has no hand-off record. The factory reset
  (`restart::reboot`: no hand-off record), a crash and a power-up carry
  nothing either. Then the next boot resets and enumerates, as before.
- **A proxy boot does not adopt** (`host_port::run`): the proxy runs no
  handshake of its own, and an adopt starts the Switch host's. The
  restart into a capture boot can now carry, so the boot drops the
  record there.
- **The decision table does not change.** Another device, a failed check,
  another speed or a cold attach: a reset and the enumeration. The
  receiver's identity cycle after it loses its host (M10b: `310b`,
  `2009`, `3109`, `2009` for about 12 s) comes only when the carry is
  not used; then the enumeration's retries take it as before.
- **Core 0.** Nothing changes on core 0. The carry's ask, its wait and
  the restart run in the config service and the host task, on core 1.

**The reset in the restart (an audit, 2026-11-09, after the carried
session round).** C2 failed: after the restart the receiver gave no
answer on address 1, and on address 0 it NAKed the data stage as after a
port reset. So it saw a reset (SE0 for more than 2.5 µs, USB 2.0
§7.1.7.5) or a disconnect. No logic analyser was available. The audit
reads the code, the binary and the datasheets, for each moment from the
last SOF of the old boot to the check on the old address.

1. **The old boot's last moments.** After the carry, no code drives the
   pins: no `begin_reset`, no `release_bus`. The frame interrupt sends
   SOFs until the watchdog reset. embassy-rp's `trigger_reset` sets the
   PSM's WDSEL to all blocks but ROSC and XOSC. So the RESETS block
   resets, and PIO0, IO_BANK0 and PADS_BANK0 go into reset together: the
   output enable goes off, FUNCSEL goes to null, the pad pull-down comes
   on (the reset values of the RP2040 datasheet). A SOF cut in the middle
   ends in J from the device's 1.5 kΩ pull-up: a bad packet, not SE0. A
   suspended device keeps its pull-up (USB 2.0 §7.1.7.6). The board's own
   15 kΩ pull-downs are not known (the board file: not checked); with
   them or with the internal ones (about 50 kΩ), D+ stays high. How sure:
   high. Not a cause.
2. **The bootrom and boot2.** The flash boot uses the QSPI bank only:
   the QSPI pads and the SSI (`boot2_generic_03h.S` writes the SSI
   registers only). GPIO 23 and 24 are in bank 0. How sure: high. Not a
   cause.
3. **The new boot's init.** embassy-rp's `clocks::init` resets all
   blocks but the QSPI, the PLLs, USB and SYSCFG: IO_BANK0, PADS_BANK0
   and PIO0 go to their reset state again (inputs, pull-down). The pins
   stay inputs until the host task. `make_pio_pin` turns the pad's pulls
   off for some instructions, then `Bus::new` turns the pull-down on
   again. The TX `set_speed` runs `set_config`, whose `jmp` to the origin
   has side-set 0, and starts the state machine at slot 0 (side-set 0):
   the output levels are SE0, but the pins are inputs, so nothing drives
   the line. Then `set pindirs, 0`. The RX state machines drive no pin.
   The only write that makes the pins outputs before the resume is
   `drive(K)`, after `set_pins(K)` (tested since 2026-11-09). How sure:
   high (the code). Not a cause. A hardening: `set_speed` now releases
   the pins first. A call with driven pins would hold SE0 until its last
   instruction, through code from the flash.
4. **The resume's end: the finding.** The EOP ran in
   `TxDriver::end_resume`, from the flash, in an embassy-rp critical
   section: the SE0 `exec`, a wait to the next tick of the 1 µs timer,
   then the J `exec` (`release_reset`). In the binary of `588d96d`
   (host-port, RP2040), the SE0 store is at `0x10018574`, the timer loop
   at `0x10018578`, and the J store at `0x10018580`. The XIP cache has
   8-byte lines. The lines at `0x10018578` and `0x10018580` hold code
   that runs once in a boot, after 25 ms of K in which both cores run
   other code: a miss is near certain. A miss with boot2 03h (the SSI at
   132 / 2 = 66 MHz; corrected 2026-11-09, this point said ÷ 4, §10.3.1)
   takes 8 + 24 + 64 = 96 clocks, about 1.5 µs, and more when core 0
   has a miss in progress. So the SE0 was the timer's up to 1 µs and one
   or two misses: about 2.5 to 4 µs (this point said 4 to 7 µs). More
   than 2.5 µs of SE0 may be a reset (USB 2.0 §7.1.7.5). Also, at its
   best (1 µs) it was shorter than the 1.25 µs of a low-speed EOP that a
   source drives (T_LEOPT, table 7-8). How sure: medium that the SE0 was
   longer than 2.5 µs (the binary and the datasheet; not measured; high
   before the correction). Medium-high that
   it is the cause: the receiver's reset threshold is not known, but the
   result fits. At G1 of the relay improvements round the same long SE0
   came, and the port reset came after it anyway, so nothing showed.
5. **A SOF before the resume.** The attach marks the device attached;
   the frame interrupt could send a SOF before the resume's K, while the
   bus lock is free for some µs. A SOF is not a reset, but it wakes the
   suspended device (any bus activity, §7.1.7.7) before its resume. How
   sure: low that it matters. Now a warm attach gets no keep-alive until
   the end of its resume.
6. **The time between.** From the watchdog reset to the resume's K
   (about 0.42 s), the pins are inputs with the pull-downs, and the
   device's pull-up gives J. The device suspends after 3 ms of idle bus
   (§7.1.7.6) and keeps its address and configuration (§9.1.1.6). No SE0
   in this time. How sure: high.

- **The fix: the PIO times the EOP** (`line::resume_end`, run by
  `TxDriver::end_resume`). The steps: stop the TX state machine (the pins
  keep K, driven), empty its FIFOs and restart it, set the low-speed
  clock divider (6 MHz), `exec` a `jmp` to the EOP slot with the side-set
  of K (the line stays K), start it. The state machine runs slot 0, `irq
  0 side 0b00 [7]`: SE0 for 8 cycles, 1.333 µs at 6 MHz, 2 low-speed bit
  times. Then slot 1, `out pc, 2 side J`, drives J and waits for a FIFO
  word. The CPU waits until `SMx_ADDR` is 1 (at most 20 µs), then sets
  the bus's divider again. No CPU step comes between SE0 and J, so a
  flash fetch or an interrupt cannot make the SE0 longer. The function
  is in RAM (`.data.ram_func`), with this core's interrupts off for about
  2 µs and no spinlock: core 0 does not wait for it. The SE0 at 125 MHz
  (divider 20.832) is 1333 ns ± 64 ns; at 132 MHz (22) and 150 MHz (25)
  1333 ns. All are in T_LEOPT (1.25 to 1.5 µs) and below 2.5 µs.
- **The tests** (`pad-rp/host-tests/tests/pio_line.rs`, a model from
  the datasheet): each CPU step before the start keeps K; the PIO alone
  drives SE0 for the EOP slot's 8 cycles, then J; no CPU write to the
  pins after the start; the EOP's SE0 at 125, 132 and 150 MHz; the
  dividers and the JMP encoding by hand.
- **Not changed:** the resume's K start stays in the flash. A miss there
  makes the K longer only (K for at least 20 ms, T_DRSMDN).
- **Cost** (release, against `6db3493`): the RP2040 host-port build
  548,156 bytes of flash (+220) and 122,188 bytes of RAM (+8: the two
  dividers). The default build does not change.
- **How sure: medium-high** that the second try adopts the session. If
  it still fails with `setup stage, no-answer` on address 1, the cause
  is not in the line's states that the code makes; then a logic analyser
  on D+ and D- through the restart, or the identity change below.

**If the reset cannot be avoided: a new identity with no restart (a
design note, not built).** The restart exists because the USB device
cannot change its identity in a boot. The other way: core 0 takes down
the embassy-usb device and builds it again with the new identity. The
pad's device pull-up goes off (the PC sees a detach), a pause of about
100 ms follows, then the new device's pull-up comes on (the PC sees a new
device, as at a replug). Core 1 does not restart, so the host task and
its session on the host port never stop: no suspend, no resume, no
carry.

- **What assumes one identity in a boot now:**
  - embassy-usb 0.6: `Builder` takes the descriptor and control buffers
    from `StaticCell`s (`CONFIG_DESC`, `BOS_DESC`, `MSOS_DESC`,
    `CONTROL_BUF`, `REQUESTS`); a `StaticCell` gives its value once.
    `UsbDevice::run` never returns (`usb_task`).
  - embassy-rp's USB driver: `Driver::new` takes the `USB` peripheral
    for ever, and `Bus::disable` does nothing (`restart.rs`). The
    pull-up off and a clean endpoint RAM need a reset of USBCTRL (the
    RESETS block) and a driver that can be dropped: a patch to the
    vendored embassy-rp.
  - The class tasks own their endpoints and never end: `input_task`
    (the IN endpoint, the pins and the ADC), `feedback_task`,
    `link::vendor_in`/`vendor_out`, `switch2_pro::commands`. An embassy
    task with a pool of one cannot be spawned again while it runs. They
    must end on a signal and give their parts back, or run in one future
    (a `select` with the device) that core 0 drops.
  - The mode is set once (`mode::set_active`), with the identities' own
    state: `switch_pro::init`, `switch2_pro::init`, the XSM3 responder.
    The boot decides the mode (`relay::plug_in`, the boot keys, the
    hand-off record); the relay's `back` mode goes through the hand-off
    record.
  - The wake and USB counters are "from power-on" (§5); a rebuild must
    keep them or count the rebuild as a plug-in.
- **What does not change:** the input pipeline, the config and its
  storage (no hand-off record is needed: RAM keeps the profile and the
  unsaved changes), core 1's tasks, the host port.
- **Size: large.** Some hundred lines in `main.rs` (the device part
  becomes a loop: build, run until a mode change, take down), the class
  tasks (an end signal each), `mode.rs` and `relay.rs` (a mode change
  without the hand-off), and a patch to embassy-rp's USB driver. A
  hardware round for each mode (the PC, the Switch, a PS and an Xbox
  must take the detach and the new device). The 1 ms input path stops
  for the change (about 100 ms), as it does for a restart now.

#### 10.3.5 The XIP cache and the code in RAM (2026-11-12)

The host-port gates round (2026-11-12) failed gates 1 and 2. Core 0's
loop got slower with each load on core 1, in passes of the input loop
in 60 s (inject builds, plain XInput): the default build 396k (151 µs a
loop), the host-port build with `added` off 892k (67 µs), with merge and
an empty port 469k, with a USB keyboard 169k, with a Pro 3 receiver
streaming 200k. The lights' frame time went from 890 µs to 1400 µs with
an empty port and 1800 µs with a Pro 3 streaming, and the relay's copy
took about 2 ms from the host port to the IN endpoint
([M6 rounds](../m6-rounds.md#the-host-port-gates-round-to-do)).

**The cause: the flash reads, one bit at a time** (from the build, the
linker map and the chip's data; the next round confirms it).

- **The read is slow.** The RP2040 build uses embassy-rp's
  `boot2-generic-03h` (`pad-rp/Cargo.toml`): the XIP interface reads
  with command 03h on one data line, at `clk_sys` ÷ 2. A miss of the
  XIP cache fills one 8-byte line: 8 bits of command, 24 of address and
  64 of data, at least 96 SPI clocks. That is about 1.5 µs at 66 MHz, or
  some 190 cycles of the core, for 4 Thumb instructions. A hit takes one
  cycle.
- **The cache is shared and small.** The RP2040 has one XIP cache of
  16 KB (2 ways, 8-byte lines) for both cores (RP2040 datasheet §2.6.3).
- **Core 0's hot code** (the release host-port inject build, `main`
  `1e37626`, read with `arm-none-eabi-objdump`): the input task's poll
  is 12,376 bytes, and with what it calls (the report encode, the
  pipeline, the EP write, the timer queue, the critical section,
  `memcpy`, the u64 division of `elapsed().as_secs()` at each pass) about
  20 KB. **Core 1's** code that runs in each second is many times larger
  than 16 KB: the lights' task poll (9.5 KB) and the LED composer, the
  OLED's draw (the screen task's closure 13 KB, the menu 10 KB, the
  padii-screen functions), the config service (19 KB), the host task.
  So core 1 evicts core 0's lines, and each pass of core 0 loads them
  again at 1.5 µs a line. A pass that loads 40 lines costs 60 µs: the
  pass mean of the round was 33 µs (off) to at least 65 µs (the v2
  cap), against 6.5 µs in M3 T2.
- **Why more load on core 1 costs more.** With `added` off, core 1 runs
  the LEDs at 40 Hz and the OLED at 50 Hz. Merge adds two 1 ms tasks
  (the line sample and `watch_executor`); a device adds the frame
  interrupt each 1 ms and the polls. Each run of core 1 evicts lines.
  Core 0 also takes the time driver's interrupt for core 1's timers
  (alarm 0 is enabled on core 0's NVIC), so each 1 ms timer of core 1
  runs `TIMER_IRQ_0` and the timer queue on core 0, from the flash.
- **The same cause on core 1.** The lights' frame (B3: +57 % with an
  empty port) has no frame interrupt in it: only the 1 ms tasks between
  two frames, which evict the composer's lines. The frame interrupt and
  its `frame_due` are about 580 bytes: up to 72 cold lines, about 100 µs,
  against its lead of 30 µs (`LEAD_US`).
- **Not the critical sections.** The host-port driver's transactions
  take no critical section (`ram::irq_save`, the vendored driver), and
  core 1's locks hold copies only. But a copy from the flash with a cold
  cache is slow too: each critical section of core 1 (spinlock 31, both
  cores) holds core 0 for longer than its few instructions.
- **Not proven: the default build's 151 µs against 67 µs with off.**
  Both builds run the same tasks then. The placement differs (the
  functions' addresses decide which of them share a cache set) and the
  clock (125 against 132 MHz, 62.5 against 66 MHz on the flash). The
  code in RAM removes both from core 0's pass.

**The fix: the hot paths run from RAM** (`pad-rp/src/ram_text.rs`;
`memory-rp2040.x`, `.ram_text`). The linker puts these functions in RAM,
with their load image in the flash after the binary info header, and
`main` copies them before the executor starts (an entry of our own in
place of `embassy_executor::main`):

- core 0: the input task, the report encode, the IN endpoint's write,
  the pipeline and the self-timing, the Switch Pro identity and the
  relay's handoff, `USBCTRL_IRQ`;
- both cores: the executor's poll and run loop, the timer queue and the
  time driver's interrupt (`TIMER_IRQ_0`), the critical section, the
  wakers and signals, `memcpy`, `memset`, `memcmp`, the divisions (the
  RP2040 has no divide instruction; the SIO divider is not used by the
  compiler's calls), the 64-bit shifts and products;
- core 1's host port: the frame interrupt (`TIMER_IRQ_1`) and the frame
  start (`frame_due`, the SOF encode), the host task's poll with the 1 ms
  `watch_executor` and the line sample, the Switch host's decode of a
  report.

A section goes to RAM by its name (`.text.` and the symbol, v0
mangling, with the crate and the path in it). A rename moves a function
back to the flash with no linker error, so `tools/ram-text.py` (in
`mise run firmware`, `mise run uf2:*` and `tools/build-uf2.sh`) fails
when one of the hot functions is not in RAM. It also checks core 0's
stack, which loses the room: the RAM from the end of `.uninit` to the
top, against core 0's deepest task chain, an interrupt and the margin.
`--calls` lists the calls from RAM into the flash. The calls between the
flash and RAM go through the linker's long-branch thunks (12 bytes, a
few cycles); `tools/stack-frames.py` follows them.

Also: the input loop's 5 s count compares ticks (`Duration`) in place of
`elapsed().as_secs()`, a u64 division at each pass.

The RP2350 build has no `.ram_text`: the S16 has an RP2040, and only the
RP2040 was measured.

**Cost** (release, `arm-none-eabi-size -A`):

| Build | `.ram_text` | Core 0's stack (free after the deepest chain) |
|---|---|---|
| default | 21,604 | 59,296 (40,100) |
| host-port | 32,136 | 40,628 (21,232) |
| host-port with `inject` | 33,728 | 38,148 (18,752) |

The flash grows by the thunks only (some hundred bytes): the code moves,
it is not copied twice.

**The other way, not taken: a faster flash read.** A boot2 with a quad
read (`EBh`, as the W25Q080's) costs about a quarter of the clocks for a
line. It needs the S16's flash chip to support it, and the chip is not
known (the decision of 2026-11-12 on gate 6). The code in RAM needs
nothing from the chip.

**The relay's copy** (finding 4). The host task stamps the arrival, then
did the record, the capture, the proxy and the Switch host's decode
before it put the report in `REPORT`. Core 0 could send the copy only
after all of that, run from the flash. The relay delay's `to endpoint`
was 1.8 to 2.1 ms in the mean with a narrow spread (max 2.5 ms with the
Pro 3 receiver), so a fixed time between the stamp and the arm, not a
wait for the IN buffer. Now the decode and the put come first, and the
decode, the put, core 0's pick and arm and the timer queue are in RAM.
Expect `to endpoint` p50 at or under 250 µs (the next pass of core 0).

**Core 1's waits** (finding 3: 57 to 100 ms between two runs of the
1 ms `watch_executor`; 17 to 18 ms in the step 2 rounds). The round has
no `places` for them, so the task that held core 1 is not known. Every
task of core 1 ran slower by the same cause, by as much as the cache
misses of its code: a step of 17 ms that runs 3 to 6 times slower gives
the round's figures. The code in RAM gives the cache to core 1's large
tasks (the LEDs, the OLED, the config service) alone. If the waits stay
over 20 ms in the rerun, `places` names the task, and that task needs a
yield.

**A Pro Controller that stays powered through a restart** (finding 6).
The host port already resets the bus at its start: a device on the line
at the first sample (a warm attach) gets a resume and then a 60 ms
reset, unless it is a carried session (`wait_for_device_event` and
`reset_port` in the vendored driver; `RESET_SE0_US`). So the A9 Pro had
a reset, enumerated, and still stopped at `03 30`. A bus reset resets
the USB device, not the controller's own state from its last session
(the `80 04` of the last handshake, its report mode). The S16 cannot
cut the port's VBUS: its board file reserves only GPIO 23 and 24 for
the port, and GP2040-CE's `Haute42COSMOX` config has no 5 V enable pin
for it (checked 2026-11-12). Not changed: the rounds use the Pro 3
receiver and the Adapter 2 (owner, 2026-11-12), and the rerun checks
them across a restart. A replug of the controller is the way out.

**The read interval of the S16's Switch Pro identity** (finding 7; the
owner decides). The identity declares `bInterval` 8 on its report IN
endpoint, as the genuine Pro Controller (the capture). The host reads
at most once each 8 ms, so each relayed copy waits 0 to 8 ms in the IN
buffer: about 4 ms in the mean (the round: 4 to 5 ms of the 6 to 7 ms
added).

- **What 1 ms would change.** The console reads each 1 ms, so a copy
  waits 0 to 1 ms: about 0.5 ms in the mean. The relay would add about
  1 ms in all (with the RAM fix), in place of about 4 to 5 ms. The pad's
  own reports in Switch Pro mode would go out each 1 ms too, and the
  refresh rule (`REFRESH_US`, 6 ms with 8) becomes 0: a report at each
  poll, 8 times as many reports on the bus. Core 0 arms one each pass at
  most; the encode is in RAM.
- **What could break on a Switch.** The Switch's driver may assume the
  genuine timing: 8 ms reads, a report each 8 ms or more, the IMU's
  three samples 5 ms apart in each report. With 1 ms reads and the
  relay's one copy per controller report, most reads get a NAK: no
  change for the Switch in the data, but a different rhythm on the bus.
  A console can also refuse a device whose descriptor differs from the
  product it claims (`057e:2009`), or treat it as another product. No
  capture shows a Switch with a 1 ms Pro Controller. The pad's own
  Switch Pro mode would change for every user, not only in the relay.
- **The console test that decides.** On a Switch 1 (dock and handheld
  with a USB-C hub) and a Switch 2: a build with `bInterval` 1 in the
  Switch Pro identity only. Check: the handshake ends and the pad plays
  (the controller test of the Switch's settings: sticks, gyro); a usbmon
  or Beagle capture shows the Switch's read rhythm (1 ms or still 8 ms);
  10 minutes of play with no disconnect; the relay delay's `to host`
  mean near 0.5 ms (the Switch reads each 1 ms) or near 4 ms (it keeps
  8 ms). Then the owner's Super Mario test against the wired Pro. The
  default stays 8 until that test passes.

**The rerun's open items** (2026-11-12, after the rerun at `12fccce`;
[M6 rounds](../m6-rounds.md#rerun-results-2026-11-12-12fccce-on-the-pc-plain-xinput-for-one-boot)).
The code in RAM fixed the most. Four items stayed open: D4 (the relay
queue, in §10.3.3, "Latest wins"), the frame gaps, A7's pass max and
B4's LED frame. From the code and the builds; no measure on the S16
yet.

- **The frame gaps (4 to 15 ms): mostly the measure, not the bus.** The
  driver noted a gap between any two frame starts, also with no device
  on the port. With an empty port the frame clock is off; then only the
  thread-mode line samples start frames (`Held`'s drop), as late as
  core 1's executor: the rerun had core 1 waits of 15 to 24 ms. The
  frame interrupt reported that gap at its first run, after the next
  attach (`take_longest_gap`), and the record keeps the longest since
  the boot. So the 14.8 ms of A6 (the keyboard) is the attach path: a
  gap of the empty port before it, not one that the keyboard saw. B5's
  4.0 ms (the Pro 3 attached in B4 after the keyboard's unplug in B3)
  and D4's 4.85 ms (the Adapter 2 detaches and attaches at each link)
  fit the same cause. In steady state, A7 had 1.3 ms. **The fix:** the
  driver counts a gap only between two frames in a row that both sent a
  keep-alive (a device attached, no reset, no resume): the gaps that a
  device sees (`HostPortReply` field 16, same field, this meaning now).
  Real gaps that stay: core 1 paused by a flash erase of a save (up to
  45 ms, §10.3.1; no save in the round), and a critical section on core
  1 at the frame's time (now shorter, next item).
- **A7's pass max (210 µs against 119): core 1's critical sections.**
  Core 0's code is in RAM (`tools/ram-text.py --calls`: from core 0's
  pass only `defmt` and the panics go to the flash). Its interrupts are
  in RAM but two small ones that `main` enables on core 0 for the LEDs
  (`DMA_IRQ_0` and `PIO1_IRQ_0`, some 40 bytes each, a few cold lines at
  40 frames a second): not 90 µs.
  But each input pass takes a critical section (`snapshot::publish`),
  and embassy-rp's critical section is hardware spinlock 31 on both
  cores, with the interrupts of the core off. The host task held one at
  each report of a streaming device and around each Switch step (the
  record, the Switch host, the trace: `blocking_mutex` with
  `CriticalSectionRawMutex`), and ran from the flash in it, with a cold
  cache after its own 9 KB of poll code: some 60 lines, about 90 µs.
  Core 0 then waited at its next critical section. The keyboard (no
  reports) did not show it (A6: 86 µs). **The fix:** the state that only
  core 1's thread mode uses (the record, the Switch host, the trace, the
  send, the control transfer) takes a `ThreadModeRawMutex`: no spinlock,
  no interrupt off. `QUEUED` (core 0 signals it in a proxy boot) keeps
  the critical section. The frame interrupt no longer waits for those
  either.
- **B4's LED frame (700 µs against 600): the composer's cache misses
  and the frame interrupt.** The LED frame time (`a`) is the most of a
  second: with a device it nearly always has one frame interrupt in it,
  and with a device streaming the host task's code evicts the
  composer's lines between two frames. **The fix:** (1) the frame's
  input and the composer are one function that the linker puts in RAM
  (`lights::State::frame`, with `padii_lights`' colour and motion
  functions and `snapshot::read`): 5.4 KB of RAM; the task's poll (the
  config apply, the waits) stays in the flash. (2) The frame interrupt
  comes 10 µs before the frame in place of 30 µs (`LEAD_US`): its busy
  wait took 30 µs of core 1 in each 1 ms and of each LED frame that it
  met. In RAM the entry needs no 30 µs; an entry late by a critical
  section only makes that SOF a few µs late. Both builds get the frame
  in RAM, so B1 drops too; the gate compares B4 with B1 of the same
  commit.

**Cost** (release, RP2040, `tools/ram-text.py`, after the four fixes):

| Build | `.ram_text` | Core 0's stack free after the deepest chain |
|---|---|---|
| default | 27,644 (+6,040) | 34,292 |
| default with `inject` | 29,220 | 31,852 |
| host-port | 38,720 (+6,584) | 14,992 |
| host-port with `inject` | 40,224 (+6,496) | 12,608 |

Flash (text) and RAM (bss): the default build 547,684 and 177,462, the
host-port build 610,220 and 182,538.

Core 1's deepest chain (host-port): 26,631 bytes of 32,768, 6,137 free
(`tools/stack-frames.py`).

**Since embassy's git main (2026-12-11; §10.1).** embassy-rp's USB
interrupt now continues a transfer itself, and the lock of an
embassy-sync blocking mutex is a call. So these go to `.ram_text` too:

- `InXfer::service` and `OutXfer::service`, the arm of an IN or OUT
  packet, the data PID, the halt mark, the IN transfer's guard, and
  embassy-rp's `write_transfer`;
- embassy-sync 0.9's waker (`CriticalSectionWaker`; `AtomicWaker`
  before) and `CriticalSectionRawMutex::lock`;
- the core 1 lock (`core1_lock`).

`tools/ram-text.py` checks `InXfer::service` and the lock. The double
buffer code of embassy-rp stays in the flash: no endpoint of the pad
has two buffers. The capture wrapper logs an IN transfer from the
flash (`log_in`), and only while a capture records.

`BusController::wait_for_device_event` (the host stack) stays in the
flash. Its pattern of 2026-11-12 named the crate with 15 letters
(`embassy_usb_host` has 16), so it never matched. The host-port rounds
ran with it in the flash. In RAM it takes 2.4 KB from core 0's stack.

| Build (release, RP2040) | `.ram_text` before / after | Core 0's stack free before / after |
|---|---|---|
| default (host port) | 40,308 / 44,048 | 12,032 / 6,860 |
| `-no-port` | 28,132 / 31,624 | 32,524 / 28,020 |
| host port with `inject` | 41,748 / 45,644 | 9,752 / 4,268 |

"Before" is `main` at `292a766` (embassy-rp 0.10.0, patched). Core 1's
deepest chain does not change (host port: 26,855 bytes, 5,913 free).

#### 10.3.6 The host port's files (2026-11-13)

`pad-rp/src/host_port/mod.rs` came near the module limit (1500 lines)
before the merge (M6 part 3). It is now one file for each part, in the
same directory. The code did not change.

| File | What it has |
|---|---|
| `mod.rs` | The task (`run`), the state that the parts share (the record, the Switch host, the trace, the `QUEUED` signal), the screen's view. |
| `clock.rs` | The frame clock (the alarm's interrupt, the 1 ms line watch) and the system clock (`hal_config`); §10.3.1. |
| `attach.rs` | The attach and detach events, the first read, the enumeration and its retries; §10.3.1. |
| `serve.rs` | The polls of a configured device and the relay's report; §10.3.3. |
| `switch_steps.rs` | The Switch host's steps after each poll; §10.3.2. |
| `link.rs` | The channel's send, control transfer and record (`reply`). |
| `adopt.rs` | The carried session: the carry and the adopt; §10.3.4. |
| `proxy.rs`, `power.rs` | The capture proxy and the way off (no change). |

**The code in RAM** (§10.3.5) did not change: the linker script names
the functions by their path, so the line watch's pattern is now
`host_port5clock14watch_executor`. The release build (RP2040,
host-port) before and after: `.text` 464,104 and `.ram_text` 38,720
bytes, the same; `.rodata` 97,416 and 97,536 (the panic locations name
more files). `tools/ram-text.py --calls` shows the same functions in RAM
and the same calls into the flash.

#### 10.3.7 The bad CRC of an IN packet (2026-11-13)

The stage 2 rounds counted IN packets with a bad CRC on two devices:
29 in about 20 s on the genuine wired Pro Controller (O3), and 86 since
the boot on the 8BitDo USB Adapter 2 (R7). The Pro 3 receiver and the
Ultimate showed no such count. This section has what the code and a
model show. The cause is not certain: the round below decides it.

**What the count is.** `in_bad_crc` (`HostPortReply`, `padctl host`,
"IN dropped") counts the polls of the input endpoint only
(`bus.rs`, `in_once`). It counts a reply with a DATA0 or DATA1 PID that
the receive loop did not take as good data (`rx_driver.rs`, `receive`):

- the running CRC16 at the EOP is not the residue (`0xB001`), or
- the packet has fewer than 4 bytes, or
- no byte and no EOP came for 7 µs after a byte (the drain timeout).

A bad CRC in a control transfer is not in this count: the transfer
polls again, and a transfer that fails can show `bad-crc` as its fault
in the trace.

**What the driver does with it: it drops it.** The host sends no ACK.
`in_once` copies nothing and returns `Ok(None)`, as for a NAK. The data
toggle does not change. The poll (`host_port::serve::poll`) gets no
report: nothing goes to the relay, the Switch host's decode, the capture
or the record. The device did not get an ACK, so it sends the same data
again at the next poll (USB 2.0 §8.6.4). The cost is one `bInterval` of
delay for that report. A wrong PID or more than 68 bytes is
`in_bad_packets`, also dropped.

**What it is not** (the code, the release ELF, `tests/pio_rx.rs`):

| Candidate | Finding |
|---|---|
| The CRC16 check | Correct. The table and the running CRC16 give the CRC catalogue's CRC-16/USB values (check `0xB4C8`, residue `0xB001`) and the captures' bytes. Each one-bit error and each lost last byte fails. |
| The fractional divider (1.375 at 132 MHz) | Not alone. The model of the two receive programs reads every packet (64 bytes of IMU-like data, all zeros, all ones, a short one) at every phase, at 96, 120, 132 and 144 MHz, with a clean line and a device clock off by ±2500 ppm. 8 PIO cycles are always 11 clk_sys cycles. |
| A late start of the receive | No. `start_receive` after the device's SOP: in the SYNC's first K the packet is still good; later the decoder loses SYNC bits and the PID is wrong, a bad packet. Never a bad CRC. |
| A packet over 64 bytes | No. The buffer has 68 bytes (SYNC, PID, 64, CRC16). More bytes are an overflow: `in_bad_packets`. |
| Bit stuffing | No. The decoder drops the bit after six ones with no check. The model reads all-ones packets. A stuff error of the device is not found, but the host cannot make one. |
| Core 1 late | No. The whole IN transaction runs with core 1's interrupts off, after the frame guard (`in_reply`). The receive loop and the CRC table are in RAM, with no call into the flash (the disassembly). The RX FIFO holds 8 bytes, about 5 µs. |
| The EOP before the last byte | No. The decoder pushes the last byte at least about 1 bit time before the detector raises the EOP, and the loop reads the FIFO before it reads the EOP flag (3 instructions apart). |

**The likely cause: the line's timing margin.** The receive programs
come from Pico-PIO-USB. The edge detector (SM1, 96 MHz) follows only
the K-to-J edges of D- (`pin_went_high`); at a J-to-K edge it keeps its
8-cycle step. The decoder (SM2) reads D+ about 3 clk_sys cycles after
each trigger. So each bit is read late in the bit:

| clk_sys | The decoder's reads, as a part of the bit | D+ edge early by this much reads a wrong bit |
|---|---|---|
| 96 MHz | 0.78 to 0.87 | 13 ns |
| 120 MHz | 0.60 to 0.78 | 17 ns |
| 132 MHz | 0.65 to 0.81 | 17 ns |
| 144 MHz | 0.59 to 0.73 | 22 ns |

A second way: the detector finds the EOP from one read of D+ and one of
D- (`in pins`, then `jmp pin`). At a J-to-K or K-to-J edge, if D+ and
D- do not change at the same time, the two reads can see a short SE0:
the packet ends early. Both ways give a bad CRC on a long packet: its
payload is most of its bits. A constant skew loses all packets or none;
a count of a few in a thousand needs a jitter of the edges. With a
random jitter of each edge of each line (the model's survey,
`cargo test --release -p pad-rp-host-tests --test pio_rx -- --ignored
--nocapture`), the packets that are not good:

| Jitter | 120 MHz | 132 MHz | 144 MHz |
|---|---|---|---|
| ±8 ns | 0 | 0 | 0 |
| ±10 ns | 14 % | 14 % | 0 |
| ±12 ns | 52 % | 32 % | 14 % |

(Of 1200 to 1440 packets; 80 to 95 % of the lost ones are bad CRCs, the
rest bad packets and no replies.) A uniform jitter is a coarse model of
a real line: the numbers show the order, not the rate. USB 2.0 gives a
full-speed source ±3.5 ns of jitter (TDJ1), and the cable and the pins'
thresholds add skew. Why only two devices: their edges (the Adapter 2's
driver, the genuine Pro's cable) are worse than those of the Pro 3
receiver and the Ultimate. This is not measured.

**The residual risk of the CRC16.** An early EOP just after two zero
bytes at the start of a payload gives a good packet of no bytes (the
CRC16 of no bytes is `00 00`); the host ACKs it and the report is lost.
The Switch Pro reports start with a report ID (`21`, `30`, `81`), so
this cannot happen there. Other bytes pass the CRC16 at a rate of about
1 in 65,536 early EOPs.

**The round that decides it** ([M6 rounds](../m6-rounds.md), "The bad
CRC round"): the Adapter 2 and the Pro 3 receiver, at 132 and at 144
MHz (the `clk-144` build), with and without a short USB extension
cable. If 144 MHz cuts the rate by half or more, the margin is the
cause. Then the fix is the clock (the owner's decision) or a receive
program that reads in the middle of the bit (the model checks it before
a round). If the rate does not change with the clock, the cause is on
the device's side or in the line's noise: a logic analyser on D+ and D-
decides.

#### 10.3.8 The merge (M6 part 3 step 3, 2026-11-13)

With the global `added` at `merge`, the added controller's input joins
the S16's keys in the S16's own mode. The owner's six decisions are in
the [M6 plan](../m6-plan.md#step-3-the-merge-updated-decided-2026-11-13).
The host-port build only: the default build has no merge.

**The path of one report.**

| Step | Core | Where | What |
|---|---|---|---|
| 1 | 1 | `host_port/serve.rs` | A full report (`0x30`) of a streaming controller: the Switch host decodes it (§10.3.2). |
| 2 | 1 | `merge::added_of`, `decode::logical` | The buttons by position; the calibrated sticks of the Switch host. Once for each report. |
| 3 | 1 | `merge::RECORD.put` | The record: 14 words in a `SeqLock` (the relay's type): buttons, D-pad and a valid bit, two words of sticks, the 36 IMU bytes as they came, the time in µs. |
| 4 | 0 | `input_task`, `merge::Reader` | At each pass, the newest record. A torn read keeps the last good copy. A record 100 ms old or older is no input (the relay's `FRESH_MS`). |
| 5 | 0 | `Pipeline::map_keys` | The buttons and the D-pad OR into the keys, before turbo, the direction stages and the SOCD. |
| 6 | 0 | `Merge::sticks` | After the analog sticks: a controller stick out of its dead zone takes that stick's place (padii-core's `merge.rs`). |
| 7 | 0 | `switch_pro::next_report` | The Switch Pro mode only: `Source::Merge` puts the IMU bytes into the full report, when the host turned the IMU on and the profile's gyro is on. |

A detach clears the record (`attach.rs`, `relay_reset`). Core 0 never
waits for core 1, and core 1 never waits for core 0.

**A restart with the merge** (2026-11-13, finding M10a). A mode change,
`padctl restart` or the menu's restart carries the session of a
streaming controller, as the relay's restart does (§10.3.4, "Every
restart carries"). The controller streams again in the next boot's mode
with no reset and no enumeration.

**The sticks after the analog combine** (builder, a change from step 2's
text, which put the stage before it). A board's analog sticks
(`sticks.rs`; the COSMOX has none) write the frame after `map_keys`, so
after the D-pad-as-stick stages too. A stage before them would lose the
controller's sticks on a board with analog sticks. After them, the
controller wins out of its dead zone on every board, as decision 2 says.

**The rumble back.** Core 0 puts the host's rumble into
`relay::RUMBLE` while the merge runs: in the Switch Pro mode the host's
8 bytes (as in the relay), in XInput, the Switch 2 Pro and the PS3 the
two levels as `switch_pro::rumble_bytes` steps (`merge::host_rumble`).
Core 1 sends them with the next subcommand (`switch_steps.rs`); with the
profile's `added_rumble` off it sends neutral bytes
(`merge::for_controller`).

**The macros.** None plays while the merge runs (decision 2026-11-10).
Core 0 checks `macros_play` at each pass, so a change of `added` from
the menu or the PC counts with no restart.

**A capture boot does not merge** (owner, 2026-11-12):
`merge::set_capture_boot` at the boot. The merge does not use the
capture log's RAM: it needs only its record (56 bytes) and the reader's
copy on core 0's stack.

**The motion in the other modes.** XInput, HID and the keyboard have no
motion. The Switch 2 Pro and the PS3 get zeros for now (decision 4):
the Switch 2 Pro's motion layout is not known from a capture yet.

**The settings** are the profile's fields 20 to 24 (`padii-config`,
`AddedSettings`; `FIELDS.md`). The runtime (`config::Runtime`) holds
padii-core's part (`merge::Setup`) and the gyro and rumble bits. Learn
mode does not merge.

**The cost.** The default build: the stage is behind
`cfg!(feature = "host-port")` in `input_task`, so its pass has no merge
code; `Merge::keys` would be one `Option` test, and nothing sets the
input. `.ram_text` grows by 496 bytes: `SwitchPro::state` and
`spi::read_with` are now functions (they were inlined), with the same
code. The host-port build: `.ram_text` +1,608 bytes (padii-core's
`merge`, `pad_rp::merge`, `decode::logical`); core 0's stack has 12,952
bytes free (14,992 before). `tools/ram-text.py` checks `decode::logical`
and `merge::position` in RAM.

### 10.4 Config transport

- One framing for both transports, ours, in `padii-proto` (§8.2). On EP0
  it rides on vendor control transfers; on the config identity, on the
  bulk endpoints. `postcard-rpc` was the first choice for the bulk side;
  it needs postcard, so it does not fit the CBOR decision of §8.4.
- Host side: the gamepadii usbfs transport for EP0 on Linux; `nusb`
  (pure Rust, no libusb) for the config identity on Linux, Windows and
  macOS; WebUSB from WebAssembly for a browser page.
- No IP stack: embassy-usb has CDC-NCM but no RNDIS, and NCM is not
  dependable on Windows 10. This confirms the decision of §8.

### 10.5 Storage and codec

- `sequential-storage` 8 (2026-10; 8.0.2 in `crates/padii-store`, M2): a
  key-value map over flash with wear levelling, CRC, power-fail safety,
  on `embedded-storage-async`. It
  replaces the hand-written two-slot design of §7.2 with less code and
  the same guarantees. Keys: one per config section, so a profile save
  rewrites one small record, not 27 KB.
- `minicbor` 2.3 with `minicbor-derive` 0.19 (no_std, no alloc,
  derive; licence BlueOak-1.0.0) for the record payloads and the
  channel messages (§8.4), with `heapless` 0.9 for the bounded strings
  and maps. minicbor has no `heapless` support, so `padii-config` encodes
  those types by hand (`WireText`, `KeyMap`). minicbor-derive 0.19.5
  loses the next field after an unknown `index_only` enum code in an
  `Option` field; `padii-config` decodes its enum fields with its own
  `lenient` function (a test covers it).
- No protobuf crate in the firmware: the GP2040-CE import is in
  gamepadii (§7.3).
- embassy-rp `Flash`: erase and program run from RAM, pause core 1 by
  themselves, and must be called from core 0 (checked in 0.10: core 1
  is paused through the SIO FIFO interrupt and spins with interrupts
  off; core 0 runs the step in a critical section; a call from core 1
  returns `InvalidCore`). So the `storage` service
  of §6.5 sends the bytes to core 0, which writes at the end of a
  pipeline pass. This inverts the direction described in §9.4; the
  effect is the same.

### 10.6 Peripherals

| Need | Crate | Status |
|---|---|---|
| WS2812 chain | `embassy_rp::pio_programs::ws2812` with DMA, `smart-leds` 0.4 | ready; colour order configurable |
| SSD1306 / SH1106 OLED | `embedded-graphics` 0.8 and our own driver (`pad-rp/src/screen.rs`: one page-write path for both, init bytes and the SH1106 column offset apart, only the changed columns sent; embassy-rp async I2C); `padii-screen` draws | the M1 main screen on the S16; `ssd1306` 0.10 was not used: it covers one of the two controllers and adds `display-interface` |
| ADC sticks | embassy-rp `Adc::read_many_multichannel` (DMA round-robin) | ready |
| PWM (buzzer, player LEDs, rumble) | embassy-rp `pwm` | ready |
| Rotary encoder | `pio_programs::rotary_encoder` | ready |
| PCF8575, ADS1115 | `pcf857x` 0.5, `ads1x1x` 0.3 | ready, out of scope now |
| ADS1256, ADS1219 | none | out of scope |

### 10.7 Cryptography

Only two identities need it, and both are optional for us:

- PS4 "keys" mode signs with RSA-2048 PSS. The key material is not
  public, and PS5 needs a dongle anyway. The pure Rust `rsa` crate is
  `no_std` with `alloc`; mbedTLS takes about 3.4 s for this on a Cortex
  M0+, and the Rust crate is expected to be slower. If we ever build it,
  it runs on core 1 with CRT and is measured first. Not in the plan.
- Xbox 360 XSM3 for the real console: 3DES, SHA-1 and a custom cipher,
  with an LGPL reference. The tier 3 entry stays optional; passthrough to
  a real 360 pad covers the console with no cryptography on the pad.

`sha2`, `hmac`, `aes` and `cmac` from RustCrypto are `no_std` and fine
for CRC-style and Switch 2 Pro needs later.

### 10.8 Tooling and tests

- Rust 1.99 everywhere (decided 2026-10-25): `rust-toolchain.toml` pins
  it, and every crate in the workspace declares `rust-version = "1.99"`.
  gamepadii uses the same version; the two projects raise it together.
  **Except the firmware since 2026-12-11:** embassy's git main (§10.1)
  needs Rust 1.100 (`core::mem::DropGuard`). `pad-rp/rust-toolchain.toml`
  pins 1.100 for `pad-rp/` only, and `pad-rp` declares
  `rust-version = "1.100"`. The root workspace, the shared crates among
  it, stays at 1.99 with gamepadii.
- `probe-rs` 0.32 (RP2040 and RP2350), `defmt` 1.2 with RTT, `panic-probe`.
- UF2: `elf2uf2-rs` 2.2 as the cargo runner, `picotool` 2.3.1 for
  loading and for the binary info; `rp-binary-info` embeds the metadata
  (§10.11).
- `flip-link` for stack overflow protection on the RP2040; MSPLIM on the
  RP2350.
- Host tests: `cargo test` on the library crates, with property tests
  for SOCD and the pipeline; `insta` snapshots of report bytes.
- On-target tests: `embedded-test` 0.7 through probe-rs, for the flash,
  the PIO and the USB timing.
- Logs with no probe: the `Log` message of the control channel (§8.3),
  and `embassy-usb-logger` in the config identity.

### 10.9 Size and memory

No published numbers exist for an embassy-usb HID device. The expected
flash footprint for executor + USB + HID + defmt is tens of KB, against
1.2 MB today. RAM is the real budget: 264 KB on the RP2040 must hold the
USB buffers, the 100-LED frame, the 1 KB OLED buffer, the config
records, and the host stack. No `alloc` is needed for the plan; `rsa`
would be the only exception.

Since 2026-11-12 the RP2040 build also keeps its hot code in RAM
(`.ram_text`, 21.6 KB in the default build, 32.1 KB with the host
port; [§10.3.5](#1035-the-xip-cache-and-the-code-in-ram-2026-11-12)).
That RAM comes from core 0's stack; `tools/ram-text.py` checks that
core 0's deepest chain still fits.

#### 10.9.1 Core 1's stack (2026-11-10)

Core 1's stack is 32 KB, a static (`CORE1_STACK` in `main.rs`).
embassy-rp puts a stack guard (an MPU region of 32 bytes) at its
bottom. A store into the guard is a HardFault. A frame that jumps over
the guard writes into the statics below it and gives no fault.

**The rule.** A large record (a macros record of 1.6 KB, a profile
record of 0.5 KB, a section buffer of 1 KB) is never a value that a
function on core 1 returns or moves. A function writes it in place, into
a static or a caller's `&mut`. Each move of a value through a `Result`,
an `Option` or a closure capture can put one more copy on the stack.

**Round M** (2026-11-10). A `padctl macros put` reset the S16 with a
HardFault in `__aeabi_memcpy4`, in `decode_section::<MacrosRecord>`.
The chain on core 1 was 33.7 KB of direct calls in the host-port build:

| Part | Bytes |
|---|---|
| Core 1's entry and the executor: the closure with the boot config, moved three times | 5 600 |
| The config service's task, `Service::run` | 13 464 |
| `apply_macros`, `checked`, `decode_section`: the record copied by value | 14 160 |
| minicbor | 464 |

The 5 KB frame of `decode_section` started above the guard and ended
about 460 bytes below it (by the frame sizes). Its second copy of the
record (1 576 bytes, upward from sp + 216) wrote into the top of
`.data` below the stack (the host port's CRC table, in RAM), then into
the guard: the fault. Core 0 has no such guard, and its tasks do not
decode macros.

The fix: `padii_config::decode_macros_into` decodes into the channel
service's record (in its static), `Service::change` writes the overlay
entry in place (it moved a 1 KB `Change`), and core 1 gets the boot
config by a reference to a static (`config_service::Boot`). The chain
is now 24.6 KB.

**The gate.** `tools/stack-frames.py` adds the frames of the deepest
chain of direct calls (`bl`) from core 1's entry and from each task
that `main.rs` spawns on core 1. It adds the deepest interrupt handler
and a margin of 1 KB for calls through a pointer, which the graph does
not see. The sum must fit core 1's stack. `mise run firmware`, `mise
run uf2`, `mise run uf2:host-port` and `mise run check:changed` (the
default and the host-port build) run it.

Still by value, below the margin: `decode_section::<ProfileRecord>`
(1.5 KB frame) in a profile switch and an `Apply`, and the `Apply`
loop's buffers in `Service::run` (9 KB frame).

**Room for the variants** (2026-11-11). Before the variants' channel
work, core 1 had 185 bytes free in the host-port build (857 in the
default build). The deepest chain was a profile switch from the
channel: the config service's task (7 KB), `Service::run` (12 KB),
`Service::switch` (3.2 KB), `refresh_profile`, `read_slot`,
`profile_from` and the profile decode. An async function's poll gets
the temporaries of every async function that it inlines, also of the
branches that do not run. So the sync work with large values is now in
functions that are not inlined (`#[inline(never)]`), and these frames
are on the stack only during their call:

- `Apply`: `apply_check` (pass 1) and `apply_sections` (pass 2).
- A switch: `switch_to`; the index: `slot_info_of`; `Revert`:
  `revert_to`; `Save`: `over_newer`; `SetProfileMeta`: `set_meta` (no
  longer async: it does not read the flash).
- The reply frame of a request (`reply_frame`), the menu's view
  (`publish_layer`) and the snapshot's config view (`publish`).

Now core 1 has 6625 bytes free in the host-port build and 8729 in the
default build. The behaviour does not change.

### 10.10 What we write ourselves

1. Every identity (XInput, HID, keyboard, Switch, PS3, PS4/PS5, Xbox
   One, later Switch Pro): descriptors, encoders, decoders, state
   machines.
2. The authentication relays for PS4/PS5 and Xbox One, on top of the
   embassy HID host and GIP host classes.
3. The pipeline, the lights composer, the screens: written from the
   design, with captures and console tests as the oracle.
4. The board file format and its `build.rs`.
5. The framing of the control channel (§8.2), one implementation for EP0
   and for the config identity.
6. Possibly an SH1106 driver; possibly fixes in `rp-pio-usb-host`.

### 10.11 The binary info of a UF2 file

Each image has the RP binary info (owner, 2026-11-03), so
`picotool info -a <file>.uf2` names the program without a pad.
gamepadii's firmware store reads it before a flash. It compares the
version with the pad's `Hello.build_id`, and refuses a file for another
board or chip. `pad-rp/src/build_info.rs` makes the entries;
`rp-binary-info` (the `binary-info` feature of embassy-rp) gives the
header and the entry types.

The entries (tag `RP` for all), as `picotool info -a` shows them:

| picotool label | ID | Value | Example |
|---|---|---|---|
| `name` | `ID_RP_PROGRAM_NAME` | always `picopadii` | `picopadii` |
| `version` | `ID_RP_PROGRAM_VERSION_STRING` | the build ID: the same const as `Hello.build_id` | `440046f32434`, `440046f32434+` |
| `build date` | `ID_RP_PROGRAM_BUILD_DATE_STRING` | the date of the build's commit, `YYYY-MM-DD`; `unknown` without git | `2026-11-03` |
| `web site` | `ID_RP_PROGRAM_URL` | the repository | `https://github.com/rdlu/picopadii` |
| `description` | `ID_RP_PROGRAM_DESCRIPTION` | for people only; tools do not parse it | `The picopadii firmware for the Haute42 COSMOX, model Haute42 S16` |
| `features` | `ID_RP_PROGRAM_FEATURE` | the target entry (below) | `board=haute42-cosmox model=haute42-s16 chip=rp2040` |
| `pico_board` | `ID_RP_PICO_BOARD` | the board ID, the same as `board=` | `haute42-cosmox` |
| `binary end` | `ID_RP_BINARY_END` | the end of the image in flash | `0x100660b8` |

**The target entry** is the contract with gamepadii:

- The image has one `ID_RP_PROGRAM_FEATURE` entry, and it is the
  target entry.
- The text is `board=<board> model=<model> chip=<chip>`: three
  `key=value` tokens, in this order, one space between them. A later
  version can add a token at the end. A reader ignores a key that it
  does not know.
- `board` is `Board.id` and `model` is `Model.id` of `padii-boards`: the
  same text as `Hello.board` and `Hello.model_id`. `chip` is `rp2040`
  or `rp2350`, the chip of the image (not the board file's chip: the
  RP2350 test build uses the COSMOX board).
- Each value has only `a`–`z`, `0`–`9` and `-`.
- A regex for the text: `^board=([a-z0-9-]+) model=([a-z0-9-]+) chip=(rp2040|rp2350)( .*)?$`.

picotool breaks a long value onto more lines at a space. A reader of
picotool's text joins those lines with one space. A reader of the UF2
bytes reads the entry's string directly.

**Why the commit date.** A build date of the build's time makes two
builds of one commit different files. The commit date keeps them the
same, so a compare of two UF2 files stays useful. The build ID already
names the source. A tree with changes (`+`) has the date of its commit.

**The placement.** On the RP2040, picotool looks for the binary info
header in the first 256 bytes after boot2. The header (`.boot_info`)
comes right after the vector table, at `0x100001C0`, and
`memory-rp2040.x` asserts that it ends below `0x10000200`. On the
RP2350, the header is in `.start_block` after the image definition (at
`0x10000114`); the bootrom still finds the image definition, and
picotool shows both. On both chips the entries (`.bi_entries`) follow
the code, and the image still ends below the settings storage.

**The checks.** A host test (`pad-rp/host-tests/tests/build_info.rs`)
checks each entry's text and the target entry's form.
`tools/check-binary-info.py` reads a file with `picotool info -a`. It
checks the name, the version against the tree's build ID, the date, the
target entry and the chip. `mise run uf2`, `mise run uf2:default` and
`mise run firmware` run it (`firmware` checks only the form of the
version: a docs change after the build makes the tree dirty).

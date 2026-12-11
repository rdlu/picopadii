---
title: "The hard parts"
weight: 9
---

## 9. The hard parts

### 9.1 Console authentication through the host port (parked)

Today: Pico-PIO-USB (C) gives a full-speed host port on three PIO state
machines; TinyUSB host runs on top; the auth code is a state machine per
console that forwards 56-byte chunks to a dongle and polls it.

The protocols themselves are documented in the C++ (§3 of the USB
survey): PS4 is five `SET 0xF0` pages, a 500 ms wait, nineteen `GET 0xF1`
pages; Xbox One is a relay of GIP auth packets with ACKs; the dongles are
found by VID:PID or by a HID usage page. A Rust port of the state
machines is normal work. The USB host stack is the risk; §10 weighs the
options. Because authentication is low priority, the design only has to
leave room for it: the host port's PIO block and pins stay reserved in
the board file, core 0 keeps a slot for a host task, and the `Identity`
trait has the `tick` and `control` hooks the relays need. No code for it
is written while PlayStation and Xbox are parked (§5).

**Since M6 (2026-11-06).** The host port is built in a test build
(the `host-port` feature): `rp-pio-usb-host` and `embassy-usb-host`
(`embassy_usb::host` of embassy-usb 0.7 since 2026-12-11), one
task on core 1, the system clock at 120 MHz. The choice, the costs and
the reasons are in [§10.3.1](rust-stack.md#1031-the-choice-m6-2026-11-06).
It enumerates a device and reports it (`padctl host`); the relays come
next. Step 2 (2026-11-07): the frame clock (a timer interrupt on core 1
starts each USB frame), the retries of an enumeration, and the polls of
the device's input endpoint, with the reports in the record.

### 9.2 Timing rules that consoles check

- PS4: a report counter and a time field must advance; if nothing
  changes for 5 ms the counter is bumped and a report is sent anyway.
- Switch Pro: at most one report each 5 ms.
- Xbox One: ANNOUNCE about 500 ms after reset, ACK wait 2 s, keep-alive
  15 s, chunks of 58 bytes.
- XInput: the OUT endpoint must stay armed for rumble and LED packets.
- PS3: Linux's `hid-sony` reads the feature reports 0xF2 (17 bytes)
  and 0xF5 (8 bytes) before it takes a pad (§5.4).

These become unit tests with a fake clock.

### 9.3 Dual role on one chip

The native USB controller is the device (the console-facing port). The
host port is PIO. On the RP2040 that is PIO0 for the host and PIO1 for the
WS2812 chain, with DMA (as built, 2026-11-06). On the RP2350 there are three PIO blocks, which
removes the contention.

### 9.4 Flash writes with two cores

A flash erase or program stops XIP, so no code may run from flash on
either core during the write. The embassy-rp flash driver runs the
operation from RAM, pauses core 1 by itself, and must be called from
core 0 (§10.5). Our plan: the `storage` service on core 1 serialises the
record and hands the bytes to core 0 through a queue; core 0 writes at
the end of a pipeline pass. Built in M2 (`pad-rp/src/storage.rs`): the
queue is a one-save slot; a core 0 task does the save, and the flash
driver does one step per call (one sector erase, or one 256-byte page
program) and yields between steps, so the input loop runs between them.
A save is up to four erases when a full page is collected (configuration
§7.2), but the input stops for one step at a time: one erase (about
45 ms for a 4 KB sector) at most. Today the fork stops it for eight
sectors at once. Since M2 part D, core 1's config service encodes
the sections and decodes them on a profile switch; core 0's task only
moves bytes between the flash and the slot, and the input loop starts
its pace again after each flash step (`pace.rs`; until 2026-11-09 a
ticker, §10.3.3). A save
happens only when the user or a hotkey asks, never on a timer. The
image region's writes (configuration §7.2.1, 2026-11-06) use the same
slot, task and steps: one erase and up to 10 page programs. During
the PS4/PS5 authentication window, we delay saves as today.

### 9.5 Pin debounce and the GPIO path

Reading all GPIOs in one register read, then per-pin debounce timestamps
on the changed bits only (today's method), costs a few microseconds. Keep
it. On the RP2350B the bank is 48 bits: use the two-register read.

### 9.6 Measuring input latency

Decided 2026-10-25. Low latency is the main promise of this firmware, so
it is measured, not assumed. Synthetic tests come first; an external
tester comes before a public announcement.

**Where the delay comes from:**

```
 key pressed ─► firmware sees it ─► report ready ─► host polls it ─► driver ─► game
             (a)                (b)              (c)              (d)
```

- (a) detection: the pin read interval and the debounce;
- (b) the pipeline: microseconds;
- (c) the wait for the host's poll: up to 1 ms at full speed
  (`bInterval` 1);
- (d) the host: the OS, the driver, the game. The same for every
  firmware, and not ours to control.

A fair comparison with GP2040-CE measures a + b + c on the same pad, the
same input mode and the same host.

**Synthetic tests (now, no extra hardware):**

1. **Self-timing.** With a build feature, the firmware records three
   times for each key edge: detected, report armed, report taken by the
   host (the IN transfer completes). They go out through the event ring
   (§8.5), or the defmt log on a board with a probe. This finds
   regressions in every build.
2. **Injected presses.** In a test build, the firmware itself makes a
   virtual key press at a random moment in the 1 ms frame, and times it
   until the host takes the report. Thousands of presses give the
   distribution of b + c (mean, p99, worst case) with no wiring. Part (a)
   is the pin read interval, measured on its own.
3. **Report rate and jitter.** usbmon on the PC timestamps each report:
   reports per second, gaps, jitter. The same method works for
   GP2040-CE, so this part compares the two firmwares directly.
4. **Pipeline cost.** The time of one pipeline pass on the chip (the
   RP2040 timer, or the cycle counter on the RP2350), and host
   benchmarks of the `padii-core` stages.
5. **The virtual pad** ([how we work](../process.md)) adds the Linux
   driver path, with no board.

**External tester (before a public announcement).** One spare RP2040
board (a plain Pico, no debugger) does both ends with one clock: it
pulls a key's GPIO low through a transistor or an optocoupler and keeps
the time, and it is the USB host of the pad (PIO USB), polling each 1 ms
as a PC does. The time from the press to the report that shows it is
the true a + b + c. The same tester measures GP2040-CE and this firmware
on the same S16. Tool: `tools/latency` (to build). These are the numbers
for a public comparison.

A second Pico that pulses a pin while usbmon timestamps the reports does
not work: the two clocks are not synchronised. The tester above avoids
that.

**Send on change** (decided 2026-10-25, after the M0 round). The input
loop scans the keys each 50 µs and never waits for the host. It arms a
report only when the state changes and the IN buffer is free; between
changes the endpoint is empty and the host gets a NAK each poll. So a
change goes out at the next poll: on the S16 with a 1 ms poll, key edge →
taken is spread over 0–1.1 ms. The first M0 loop (a report each poll,
waiting for the host) gave a mean of 3.8 ms on the same pad. This replaces
rule 2 below for interrupt endpoints; prediction of the poll time is not
needed.

**Design rules for low latency:**

1. **Eager debounce.** A press is reported on its first edge; bounces
   are ignored after it. Debounce adds no delay to a press, only to a
   release.
2. **Sample late.** The M0 spike reads the pins and then waits up to
   1 ms for the host's poll, so a report can be almost 1 ms old. Better:
   learn where in the 1 ms frame the host polls (from the start-of-frame
   timing), then read the pins and arm the report just before. Expected
   gain: about 0.5 ms on average. Do it after M0, and keep it only if the
   measurements show the gain.
3. **Nothing blocks the input path** (§6.1): no flash write, no sleep.

Each milestone records its latency numbers in the docs, so a regression
shows.

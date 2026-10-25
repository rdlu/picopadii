---
title: "The hard parts"
weight: 8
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

### 9.2 Timing rules that consoles check

- PS4: a report counter and a time field must advance; if nothing
  changes for 5 ms the counter is bumped and a report is sent anyway.
- Switch Pro: at most one report each 5 ms.
- Xbox One: ANNOUNCE about 500 ms after reset, ACK wait 2 s, keep-alive
  15 s, chunks of 58 bytes.
- XInput: the OUT endpoint must stay armed for rumble and LED packets.
- PS3: Linux's `hid-sony` quirk on report 0xF2.

These become unit tests with a fake clock.

### 9.3 Dual role on one chip

The native USB controller is the device (the console-facing port). The
host port is PIO. On the RP2040 that is PIO0 for the host and PIO1 for the
WS2812 chain, with DMA. On the RP2350 there are three PIO blocks, which
removes the contention.

### 9.4 Flash writes with two cores

A flash erase or program stops XIP, so no code may run from flash on
either core during the write. The embassy-rp flash driver runs the
operation from RAM, pauses core 1 by itself, and must be called from
core 0 (§10.5). Our plan: the `storage` service on core 1 serialises the
record and hands the bytes to core 0 through a queue; core 0 writes at
the end of a pipeline pass. The pause is one erase (about 45 ms for a
4 KB sector) and the programming of a few hundred bytes. The input report
stops for that time; today it also does, for eight sectors. A save
happens only when the user or a hotkey asks, never on a timer. During
the PS4/PS5 authentication window, we delay saves as today.

### 9.5 Pin debounce and the GPIO path

Reading all GPIOs in one register read, then per-pin debounce timestamps
on the changed bits only (today's method), costs a few microseconds. Keep
it. On the RP2350B the bank is 48 bits: use the two-register read.

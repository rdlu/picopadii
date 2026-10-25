---
title: "M0 spike"
weight: 4
---

The M0 spike checks that embassy-rp and embassy-usb can carry this
firmware. Exit test ([roadmap](roadmap.md)): the S16 works as XInput on
Linux and Windows; loop time, binary size, RAM and latency are recorded
against the C++ firmware; then a go or no-go for embassy.

## What the spike has

- `pad-core`: the logical buttons (neutral names on the GP2040-CE bit
  positions), the frame, and the `map` stage. Host tests.
- `pad-identity`: the descriptor model with no USB stack types, and the
  XInput identity: descriptors, the 20-byte report, rumble and LED
  feedback. The descriptors equal, byte for byte, the descriptors of the
  S16 on GP2040-CE (read from sysfs on 2026-10-25, fixture
  `crates/pad-identity/tests/fixtures/xinput-s16-gp2040.bin`).
- `pad-rp`: the binary. Core 0 reads 20 GPIOs, maps them, and writes one
  report each host poll. Core 1 drives 16 WS2812 LEDs on GPIO 28 from the
  snapshot (blue when idle, white when pressed, red for rumble).
- BOOTSEL: hold **S1 + S2** (GPIO 16 + 17) at plug-in, or hold
  **S1 + S2 + A1** (GPIO 16 + 17 + 20) for 2 s while the pad runs.
- `measure` feature: toggles GPIO 22 each time a report is queued.

The pin map and the LED order are GP2040-CE data for the COSMOX board,
**not verified** on the S16.

## Results so far (2026-10-25, build only)

| Item | picopadii M0 | GP2040-CE |
|---|---|---|
| Flash (text) | 31.0 KB (RP2040), 31.5 KB (RP2350) | about 1.2 MB |
| RAM (data + bss) | 11.8 KB, of which 8 KB is the core 1 stack | |
| Host tests | 11 pass | |
| Loop time | to measure | |
| Report rate and jitter (usbmon) | to measure | to measure, same method |
| Press-to-report latency (synthetic, b + c) | to measure | |

## Before a flash on the S16

The spike has no OLED, no turbo, no hotkeys except BOOTSEL, and no
settings. It does not write the flash outside its own code, so the
GP2040-CE settings stay in flash during M0, but keep a backup anyway:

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

```sh
cd pad-rp
cargo build --release
picotool uf2 convert target/thumbv6m-none-eabi/release/pad-rp -t elf target/pad-rp-rp2040.uf2
# Pico with a debug probe: cargo run --release  (probe-rs, defmt logs)
# S16: BOOTSEL, then copy target/pad-rp-rp2040.uf2 to the RPI-RP2 drive
```

## The XInput descriptor test

The goal is a pad that works on Windows (xusb22), Linux (xpad) and
Steam, not a copy of GP2040-CE ([design §5](design/platforms.md)). The
spike starts with the four interfaces of the GP2040-CE capture, then
tries smaller sets:

1. only interface 0 (the gamepad);
2. interface 0 and the security interface;
3. all four (the capture).

M0 keeps the smallest set that passes on Linux and on Windows. Then the
host test checks the chosen set, and the capture stays a reference.

## Checks on hardware

1. `lsusb` shows `045e:028e`, and the sysfs `descriptors` file equals the
   fixture.
2. `evtest` on the xpad device: each key gives its button or direction.
3. The LEDs: blue, and white under a pressed key. `fftest` rumble turns
   them red.
4. Reports per second with usbmon: about 1000.
5. Latency: the synthetic tests of [design §9.6](design/hard-parts.md#96-measuring-input-latency).
   Report rate and jitter with usbmon, for this firmware and for
   GP2040-CE on the same S16. Self-timing and injected presses come with
   the event ring.
6. Windows: the pad works in the Game Controllers panel.
7. Both BOOTSEL ways work.

---
title: "M4 rounds"
weight: 5
---

The hardware rounds of M4 ([plan](m4-plan.md)), on the S16. The M3
rounds are in the [M3 rounds](m3-rounds.md) page. The manager flashes
from the PC (`mise run pad:flash`, through the channel).

## The Switch Pro round (not run yet)

Build: the commit that merges the Switch Pro wiring (2026-10-30). M4
part A ([as built](m4-plan.md#as-built-part-a-the-pad-rp-wiring-2026-10-30)):
the Switch Pro is the sixth input mode, `057E:2009`, code 5. A wire
change: gamepadii needs the new commit. The storage is not changed.

### Size (RP2040, release, `llvm-size -A`)

| Section | Before (main, c311efb) | Now | Change |
|---|---|---|---|
| `.text` | 304 356 | 307 452 | +3 096 |
| `.rodata` | 60 468 | 61 008 | +540 |
| `.data` | 3 024 | 3 080 | +56 |
| `.bss` | 102 212 | 102 316 | +104 |

The text: the identity's state machine and SPI image, and its glue.
The bss: the `SwitchPro` state and the longer `LAST_REPORT` (64 bytes,
from 20). The stack frames do not change (`tools/stack-frames.py`).

### Before the round (host)

- `mise run vpad-test` (needs `mise run host:vpad`): the new
  `switch_pro` test puts the identity through hid-nintendo, which does
  the handshake of a real Pro Controller first. Not run yet.

### Steps

1. Flash the build. Pick the Switch Pro mode: `padctl mode switch-pro`,
   or the menu's Input mode (`Switch Pro`). It has no boot key
   (provisional). The sidebar shows `SwPro`.
2. Linux first: `lsusb` shows `057e:2009` with the serial `PADP`.
   `dmesg` shows `hid-nintendo` with "using factory cal", no error.
   `evtest`: each button, the D-pad, the sticks at rest. `fftest`: the
   LEDs show the rumble. `padctl hello` still reaches the pad (EP0).
3. Switch 1, docked: the pad shows as a Pro Controller. System
   Settings → Controllers and Sensors → Test Input Devices: each
   button, the D-pad. Calibrate Control Sticks: both sticks at the
   centre. The left-stick D-pad mode: full deflection in each
   direction.
4. Rumble: Controllers → Find Controllers, then a game with rumble.
   The LEDs show it.
5. The player lights: the console's player number. The pad keeps it
   (`Snapshot::player_lights`); the OLED shows it later.
6. Unplug and plug in again; console sleep and wake; the dock and the
   console's own USB-C port.
7. Switch 2: the same steps 3 and 4.
8. Back to the default mode (`padctl mode xinput`, or the menu).

### What the round decides

- **The serial mark.** Does the console take a Pro Controller with the
  serial `PADP`? If not: the capture's `000000000001`
  (`switch_pro::CAPTURE_SERIAL`), and pad-client probes the Switch Pro.
- **The poll rate.** 8 ms first. Is the input late? Then 1 ms.
- **The start of the stream.** Does the console take the reports that
  start after `80 04`, or does it want them only after `03 30`?
- **The pairing and MCU replies.** Does the console accept them, or
  show an error?
- **The channel on EP0.** The console sends no vendor request, so it
  must not see the channel; padctl must reach the pad on Linux.
- **No vendor interface.** The console takes one interface, as a real
  Pro Controller has.

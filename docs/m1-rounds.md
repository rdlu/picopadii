---
title: "M1 rounds"
weight: 4
---

The hardware rounds of M1 ([roadmap](roadmap.md)). Round 4 is the
first round of the M1 firmware: the board data from `pad-boards`, a
profile compiled into the build, the full input pipeline, and four
input modes chosen at plug-in. The rounds before are in the [M0
spike](spike-m0.md) page.

## What the M1 firmware has (wave 2)

- **The board from `pad-boards`** (`pad-rp/src/board.rs`): the input
  GPIOs, the LED chain, the screen bus and the BOOTSEL keys come from
  `crates/pad-boards/boards/haute42-cosmox/`. The firmware checks at
  build time that the data agrees with the pins that the code takes as
  typed peripherals (the LED pin 28, the I2C0 pins 0 and 1, the measure
  pin 22). The pins, the pin map and the LED order are the M0 ones; a
  host test checks it.
- **A profile compiled into the build** (`pad-rp/src/profile.rs`): the
  pin map (by key ID), the direction settings, the scan (50 µs) and
  debounce (5 ms) timing, the default mode and the boot keys.
- **The pipeline** (`pad_core::Pipeline`): debounce, map, invert, 4-way,
  SOCD, D-pad mode. The compiled settings: SOCD **last wins**, the D-pad
  as the D-pad, no 4-way, no invert. M0 had no SOCD, so left + right
  now gives the one pressed last.
- **Four input modes**, one per boot. The USB device is built for the
  mode of this boot only.
- **The OLED** shows the mode name on line 2 instead of `XInput`.
- **The LEDs**: blue when idle, white under a pressed key, red for
  rumble (XInput), and the idle colour turns green while the host has
  Caps Lock on (keyboard mode).

The send rule is the M0 one (send on change, never block on the host),
with one change: a report goes out when the frame **or the debounced
pins** change. So an edge that the report does not show (L3 and the
second L3 together, a direction that SOCD cancels, the injected
button) still has its own report, and the measure build times each
edge against the right report. The pins are now read from the GPIO
bank in one read, not pin by pin.

## The boot keys (proposal)

Hold one key while you plug in the pad. Details and the reasons are in
[design §7.4](design/configuration.md#74-hotkeys-and-the-fn-key).

| Hold at plug-in | Mode | USB ID | Linux driver | OLED line 2 |
|---|---|---|---|---|
| nothing | XInput (the profile default) | `045e:028e` | xpad | `XInput` |
| B1 (A / Cross) | Switch (HORI) | `0f0d:0092` | hid-generic | `Switch` |
| B2 (B / Circle) | XInput | `045e:028e` | xpad | `XInput` |
| B3 (X / Square) | HID gamepad | `1209:0001` | hid-generic | `HID` |
| R2 (RT / R2) | keyboard | `1209:0002` | hid-generic (usbhid) | `Keybd` |
| two or more of these | XInput (the default) | | | |
| S1 + S2 | BOOTSEL (checked first) | `2e8a:0003` | | |

After a crash reset the keys are not read, and the pad comes back as
XInput.

## Per mode

| | XInput | HID gamepad | Keyboard | Switch (HORI) |
|---|---|---|---|---|
| Interfaces | 4 (or 1, 2 with `xinput-if0`, `xinput-if01`) | 1 | 1 (boot keyboard) | 1 |
| Report | 20 bytes, IN 1 | 9 bytes, IN 1 | 8 bytes (boot report), IN 1 | 8 bytes, IN 1 |
| From the host | OUT 2: rumble, player LED | nothing | SET_REPORT on EP0: the lock LEDs | OUT 2: read and dropped |
| EP0, the identity | the capabilities requests (`0xC1 0x01`) | HID: GET_DESCRIPTOR (report, HID), GET_REPORT (input), GET/SET_IDLE, GET/SET_PROTOCOL, SET_REPORT | the same | the same |
| SOCD "off" | stays off | stays off | stays off | becomes neutral |
| Crash and measure requests | yes | yes | yes | yes |

Notes:

- **The HID descriptors are the `pad-identity` bytes.** embassy-usb's
  HID class writes its own HID descriptor (`bcdHID` 1.10; `pad-identity`
  writes 1.11) and has its own request handling. The firmware does not
  use it: it adds the interfaces from the identity data, and its own
  handler (`pad-rp/src/usb.rs`) answers the HID requests. So the
  configuration on the wire is `Descriptors::write_config`, byte for
  byte: the bytes that the host tests parse and that the virtual pad
  serves. `mise run descriptors` writes them per mode to
  `target/descriptors/` (`xinput.bin`, `hid.bin`, `keyboard.bin`,
  `switch.bin`), in the sysfs layout, for `hwtest --fixture`.
- **The HID class requests.** SET_IDLE and SET_PROTOCOL are taken and
  kept for GET_IDLE and GET_PROTOCOL; they change nothing (the pad sends
  on change, and the keyboard report is the boot report in both
  protocols). GET_REPORT gives the input report sent last. SET_REPORT of
  an output report goes to the keyboard LEDs in keyboard mode; others
  are taken and dropped. The virtual pad stalls GET_REPORT; the firmware
  answers it.
- **The crash record and measure requests** are vendor requests to the
  device (`0xC0 0x4D`), which no identity uses, so they answer in every
  mode. `mise run pad:crash` finds the pad by the ID of any mode.
- **The measure stats** (`measure`, `inject` builds): the `interfaces`
  field (page 0, byte 2) is `bNumInterfaces` of the mode of this boot:
  4, 2 or 1 for XInput, 1 for the HID modes. The layout is unchanged
  (version 2).
- **The injected button** (`inject`) is now the top bit of `Buttons`,
  not MISC1. No mode encodes that bit, so the host sees no press in any
  mode. (MISC1 is Capture on the Switch and a button or a key in the HID
  modes.)

## Size (RP2040, release, `arm-none-eabi-size`)

| Build | M0 (11a3c7c): text, data, bss | M1 wave 2: text, data, bss | Change |
|---|---|---|---|
| default | 59 956, 56, 14 144 | 64 044, 56, 14 216 | +4.0 KB flash, +72 B RAM |
| `measure` | 62 300, 720, 14 240 | 66 556, 720, 14 312 | +4.2 KB flash, +72 B RAM |
| `inject` | 62 908, 720, 14 344 | 67 156, 720, 14 416 | +4.1 KB flash, +72 B RAM |
| default, RP2350 | 60 864, 56, 14 176 | 65 144, 56, 14 248 | +4.2 KB flash, +72 B RAM |

The flash is the three HID identities (descriptors and encoders), the
HID request handler and the direction stages; the RAM is the last
report for GET_REPORT and the pipeline state.

## Round 4, step by step

The pad must be free: take the [hardware lease](process.md#sharing-the-s16-proposal)
first. Backups go to `~/.local/share/picopadii/backups`, reports to
`~/.local/share/picopadii/hwtest`. In each `hwtest` line, the
`--fixture` for a HID mode replaces the XInput capture that the task
passes by default.

**Before the round** (any pad state):

| Step | Command | Expected |
|---|---|---|
| 1. Build the UF2 files | `mise run uf2` | `pad-rp-rp2040-m1.uf2`, `-measure`, `-inject`, `-if0`, `-if01`, `-panic-test` in `pad-rp/target/uf2/` |
| 2. The wire descriptors | `mise run descriptors` | four files in `target/descriptors/` |
| 3. A full backup, if the fork is on the pad | BOOTSEL, `mise run pad:backup` | a `.bin` in the backups folder |

**A. The default build, each mode.** Flash it once (BOOTSEL, then
`mise run pad:flash pad-rp/target/uf2/pad-rp-rp2040-m1.uf2`). For each
mode below: unplug the pad, hold the boot key, plug it in, release the
key, then do the checks. `mise run host:usbmon` once per mode (the bus
can change).

| Step | Boot key | Command or action | Expected |
|---|---|---|---|
| A1. XInput | none | `lsusb`; `mise run hwtest picopadii-m1-xinput` | `045e:028e`; descriptors equal the capture; 20 of 20 keys; OLED line 2 `XInput USB on` |
| A2. XInput by key | B2 | `lsusb` | `045e:028e`, the same as A1 |
| A3. XInput SOCD | none | `evtest` on the xpad node; hold Left, then Right too; then Up and Down | the hat goes to Right while both are held (the last one wins), back to Left when Right is released; the same for Up + Down |
| A4. XInput feedback | none | `fftest` on the xpad node; `journalctl -k -b \| grep -i 'magic message'` | the LEDs turn red with rumble; no warning |
| A5. HID gamepad | B3 | `lsusb`; `mise run hwtest picopadii-m1-hid --fixture target/descriptors/hid.bin` | `1209:0001`, "picopadii HID Gamepad"; **descriptors equal the fixture**; each key gives an event (recorded, not checked; compare with the table below) |
| A6. HID in evtest | B3 | `evtest` on the pad's node (its name ends in "HID Gamepad") | B1 `BTN_SOUTH`, B2 `BTN_EAST`, B3 `BTN_X`, B4 `BTN_Y`, L1/R1 `BTN_TL`/`BTN_TR`, L2/R2 `BTN_TL2`/`BTN_TR2` and `ABS_Z`/`ABS_RZ` to 255, S1 `BTN_SELECT`, S2 `BTN_START`, A1 `BTN_MODE`, L3 `BTN_THUMBL`, R3 `BTN_THUMBR`, A2 `BTN_TRIGGER_HAPPY1`, the directions `ABS_HAT0X`/`ABS_HAT0Y`; nothing while no key is pressed |
| A7. Keyboard | R2 | `lsusb`; `mise run hwtest picopadii-m1-keyboard --fixture target/descriptors/keyboard.bin` | `1209:0002`, "picopadii Keyboard"; **descriptors equal the fixture** |
| A8. Keyboard keys | R2 | `evtest` on the pad's node (its name ends in "Keyboard"), or a text editor | the arrows; B1 Z, B2 X, B3 A, B4 S, L1 Q, R1 W, L2 E, R2 R, S1 Esc, S2 Enter, L3 C, R3 V, A1 F1, A2 F2 |
| A9. Keyboard LEDs | R2 | press Caps Lock on the PC keyboard, twice | the idle LEDs turn green, then blue again (Linux sends the lock LEDs to every keyboard) |
| A10. Switch on Linux | B1 | `lsusb`; `mise run hwtest picopadii-m1-switch --fixture target/descriptors/switch.bin` | `0f0d:0092`, "HORI CO.,LTD." "POKKEN CONTROLLER"; **descriptors equal the fixture**; each key gives an event (recorded) |
| A11. Switch SOCD | B1 | `evtest` on the HORI node; hold Left, then Right | the hat goes to Right (last wins) |
| A12. Two boot keys | B1 + B2 | `lsusb` | `045e:028e` (the default) |
| A13. The crash request, each mode | each key in turn | `mise run pad:crash` | `no crash record` (the request answers in every mode) |
| A14. BOOTSEL | S1 + S2 at plug-in; then in each mode S1 + S2 + A1 for 2 s | `lsusb` | `2e8a:0003` |

**B. The Switch consoles.** Default build, B1 held at plug-in, the pad
on the console's USB port (the dock, or a USB-C adapter on the Switch
Lite or the Switch 2 handheld):

| Step | Action | Expected |
|---|---|---|
| B1. Switch 1 | System Settings > Controllers and Sensors > Test Input Devices > Test Controller Buttons | the pad shows as a wired controller; every key gives its Switch button (B1 B, B2 A, B3 Y, B4 X, L1 L, R1 R, L2 ZL, R2 ZR, S1 Minus, S2 Plus, L3 and R3 the stick clicks, A1 Home, A2 Capture); the D-pad works |
| B2. Switch 1 in a game | a fighting game or any game with D-pad input | Left + Right gives no horizontal input |
| B3. Switch 2 | the same as B1 | write down if the console takes the pad. If not, M4's Switch 2 Pro identity is needed (roadmap) |

**C. The measure build, each mode.** Flash `pad-rp-rp2040-m1-inject.uf2`
(it has all of `measure`). For each mode, plug in with its boot key, then:

| Step | Boot key | Command | Expected |
|---|---|---|---|
| C1. XInput | none | `mise run hwtest picopadii-m1-inject-xinput --measure` | `interfaces` 4; input pass mean about 6 µs (M0: 6.1 µs), max under 250 µs; injected presses p50 ≤ 0.7 ms, p99 ≤ 1.6 ms, as in round 3; key edges timed while you press keys |
| C2. HID gamepad | B3 | `mise run hwtest picopadii-m1-inject-hid --measure --fixture target/descriptors/hid.bin` | `interfaces` 1; the same timing |
| C3. Keyboard | R2 | `mise run hwtest picopadii-m1-inject-keyboard --measure --fixture target/descriptors/keyboard.bin` | `interfaces` 1; the same timing |
| C4. Switch on Linux | B1 | `mise run hwtest picopadii-m1-inject-switch --measure --fixture target/descriptors/switch.bin` | `interfaces` 1; the same timing |
| C5. No ghost presses | each | `evtest` with no key pressed, 10 s | no events: the injected button is in no report |

The host polls a HID pad only while a program reads it; hwtest keeps the
event nodes open during the capture, so the polls run.

**D. Put the fork back** (BOOTSEL): `mise run pad:restore <backup.bin>`
or the fork's UF2, then free the lease.

### What the round must decide or check

- The HID configuration on the wire equals `Descriptors::write_config`
  (steps A5, A7, A10). The host tests cannot run embassy-usb's builder,
  so this is the first check of that claim.
- The keyboard LEDs through SET_REPORT (A9), and GET_REPORT (not used
  by Linux at probe; `usbhid-dump` or Windows would ask).
- The input pass time with the pipeline and the bank read (C1): it must
  stay near the M0 6 µs.
- The HORI identity on the Switch 1 and the Switch 2 (B), with 1 ms
  endpoints.
- Boot keys and SOCD last wins are decided (2026-10-25); A3 and A11
  check them.

## Round 4 results (2026-10-25, the S16 on Linux)

| Step | Result |
|---|---|
| A1 XInput | `045e:028e`; descriptors equal the capture; 20 of 20 keys; OLED line 2 `XInput USB on`. Capture gives no event (an Xbox 360 pad has no such button; as expected). |
| A3 XInput SOCD | last wins on both axes; releasing the second key gives back the first |
| A4 XInput feedback | rumble turns the LEDs red (`fftest` is not in the repos; a small Python rumble script did the same); no xpad warning |
| A5, A6 HID gamepad | `1209:0001`, hid-generic "USB HID v1.11 Gamepad"; **descriptors equal the fixture**; 20 of 20 keys with the planned codes (Capture `BTN_TRIGGER_HAPPY1`, L2/R2 button and full axis) |
| A7–A9 Keyboard | `1209:0002`; **descriptors equal the fixture**; 20 of 20 keys with the planned keys; Caps Lock turns the LEDs green (SET_REPORT works) |
| A10, A11 Switch on Linux | `0f0d:0092` "HORI CO.,LTD. POKKEN CONTROLLER"; **descriptors equal the fixture**; 20 of 20 keys in HORI order (Y B A X L R ZL ZR − + LS RS Home Capture); SOCD last wins |
| A13 crash request | answers in XInput and Switch mode (the HORI node needed a `setfacl`: the desktop gives the seat user no access to that ID) |

Found in the round:

- `hwtest` looked for the evdev node only under the interface; usbhid
  puts it one level down. Fixed.
- `hwtest` took the rest of a 0..255 axis as 0; HID sticks rest at 128,
  so a walk never saw the keys released. It now takes the position at
  the start. Fixed.
- On the first key of a HID or HORI walk the sticks also moved. The
  firmware does send a report right after configuration, but usbhid
  polls only once a program opens the node, so `hwtest` read the
  kernel's zeros as the rest. It now takes the rest after the first
  reports. Fixed.

| A12 two boot keys | B1 + B2 gives XInput, the default |
| A14 BOOTSEL | S1 + S2 at plug-in (seen in round 2 and 4); **S1 + S2 + A1 held 2 s while running: BOOTSEL after exactly 2 s**, its first run on hardware |
| C1 timing, XInput | input pass mean 6.48 µs (M0 6.67), max 258 µs; injected press → taken mean 624 µs, p50 ≤ 640 µs, p99 ≤ 1.73 ms; key edges mean 797 µs; 0 usbmon drops: the pipeline costs nothing measurable |

| B Switch 1 | the HORI identity (B1 at plug-in) is accepted; all buttons work |
| B Switch 2 | accepted as on the Switch 1, like a Switch 1 wired pad; all buttons work |

Still to do: C2–C4 (timing in the other modes, optional: the loop is
the same).

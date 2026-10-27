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

## The boot keys (decided 2026-10-25)

Hold one key while you plug in the pad. Details and the reasons are in
[design §7.4](design/configuration.md#74-hotkeys-and-the-fn-key).

| Hold at plug-in | Mode | USB ID | Linux driver | OLED sidebar (round 5) |
|---|---|---|---|---|
| nothing | XInput (the profile default) | `045e:028e` | xpad | `XInput` |
| B1 (A / Cross) | Switch (HORI) | `0f0d:0092` | hid-generic | `Switch` |
| B2 (B / Circle) | XInput | `045e:028e` | xpad | `XInput` |
| B3 (X / Square) | HID gamepad | `1209:0001` | hid-generic | `HID` |
| R2 (RT / R2) | keyboard | `1209:0002` | hid-generic (usbhid) | `Kbd` (round 4: `Keybd`) |
| R3 (round 6) | learn | `1209:0003` | hid-generic (usbhid) | `Learn` |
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

## Round 5: the main screen

The OLED shows pad-screen's main screen ([design §6.8.1](design/screen.md#681-the-main-screen))
in place of the M0 smoke test. Nothing else changes; the USB side is
the round 4 firmware.

### What the firmware does

- **Core 1's screen task** draws the main screen each 20 ms (50 Hz) in
  the default theme, Modern B with the text sidebar (the only theme in
  the build: each theme's fonts cost flash). It draws into pad-screen's
  `FrameBuffer` and sends, per page, only the columns from the first
  changed one to the last: a key press is a few columns, not a 3 ms
  page. The SSD1306 and SH1106 detection and `screen::DETECTED` are as
  before.
- **At boot**, for one second: `picopadii` and the display found
  (`SSD1306 0x3C`).
- **The bar:** `P1 Default` (profile 1, `profile::PROFILE_NAME`; never
  `*` yet: nothing can change in RAM). At its right end, small: `USB`
  once the host has configured the pad, `no USB` before. The main
  screen has no slot for it; it stays because the rounds check it.
- **The key map:** the S16's keys at the model file's positions, filled
  while pressed (the debounced pins).
- **The sidebar:** the mode (`XInput`, `HID`, `Kbd`, `Switch`), `SOCD:L`
  (last wins), `DPAD`, `LED 37%`. The LED line is fixed: the lights have
  no brightness setting yet, and 37% is the white of a pressed key (96
  of 255).
- **The history:** the D-pad after SOCD as arrows, the other keys by
  the plate label of the mode's platform: the Xbox labels in XInput,
  HID and keyboard mode (A, B, X, Y, LB, RB, LT, RT, Back, Start,
  Guide), the Switch labels in Switch mode (B, A, Y, X, L, R, ZL, ZR,
  Minus, Plus, Home, Capture). A key with no label shows its name (L3,
  R3, L3B, and A2 outside the Switch). Keys within 50 ms join with `+`;
  a held entry has a frame; a released one fades after 2 s; an entry
  after a 0.5 s pause has a wider gap.
- **Short presses.** The history and the key map run at the screen's
  rate. So that a tap shorter than a frame still shows, core 0 keeps a
  sticky mask of the pins and the directions pressed since the screen's
  last read (`snapshot::take`): two ORs per pass, in the lock it
  already took. A tap shows for one frame; the combine window has the
  resolution of a frame (20 ms), so two keys 5 ms apart may land in two
  frames and two entries.
- **The cost to core 0:** the pass writes the post-SOCD D-pad and the
  two sticky masks into the snapshot, in place (it used to copy the
  whole snapshot out and back). No drawing, no formatting.
- `probe` builds log the draw and flush times each 5 s (`screen: draw
  mean … max … us, flush mean … max … us`).

### Size (RP2040, release, `arm-none-eabi-size`)

| Build | Round 4 (c480772): text, data, bss | Round 5: text, data, bss | Change |
|---|---|---|---|
| default | 64 060, 56, 14 216 | 75 688, 56, 15 880 | +11.4 KB flash, +1.6 KB RAM |
| `measure` | 66 556, 720, 14 312 | 78 012, 720, 15 976 | +11.2 KB flash, +1.6 KB RAM |
| `inject` | 67 164, 720, 14 416 | 78 656, 720, 16 080 | +11.2 KB flash, +1.6 KB RAM |
| default, RP2350 | 65 152, 56, 14 248 | 77 080, 56, 15 912 | +11.7 KB flash, +1.6 KB RAM |

The flash is pad-screen (the Modern B fonts, the key shapes, the
layout and the history) and the formatting it uses; the RAM is the
second frame buffer (what the display shows), the layout and the
history.

### Round 5, step by step

Take the hardware lease. `mise run uf2`, then BOOTSEL and
`mise run pad:flash pad-rp/target/uf2/pad-rp-rp2040-m1.uf2`.

| Step | Action | Expected |
|---|---|---|
| E1. Splash | plug in, no key held | for about a second: `picopadii`, then `SSD1306 0x3C` under it |
| E2. Main screen | wait | top: `P1 Default`, a rule, `USB` at the right end (`no USB` for a moment before the host configures the pad); left: the 20 keys as outlines, laid out as on the pad; right: `XInput`, `SOCD:L`, `DPAD`, `LED 37%`; bottom: a rule, an empty history |
| E3. The key map | press each key | its shape fills while it is held, and only its own; a quick tap still flashes |
| E4. A button | press and hold B1, then release | the history gets `A` in a frame while held; the frame goes on release; the entry disappears about 2 s later |
| E5. Combos | press B1 and B2 together (within a game frame); then Down and B1 together | `A+B`, then `↓+A` (if a pair splits into two entries now and then, write down how often: the combine window has the screen's 20 ms resolution) |
| E6. Directions | Down, Down-Right, Right in a roll (a quarter circle) | `↓ ↘ →` as three entries |
| E7. SOCD | hold Left, then Right too | the history shows `←`, then `→` (last wins), and the key map shows both keys filled |
| E8. Pause gap | press A, wait 1 s, press A | the second `A` is further from the first than the entries of E6 are from each other |
| E9. Overflow | press keys fast, more than a line holds | the newest entry is on the right; the oldest drop off the left |
| E10. Fading | stop | every entry is gone 2 s after its release |
| E11. HID | plug in with B3 | sidebar `HID`; the history labels as in E4 (Xbox) |
| E12. Keyboard | plug in with R2 | sidebar `Kbd`; Xbox labels |
| E13. Switch | plug in with B1 | sidebar `Switch`, `SOCD:L`; B1 shows `B`, B2 `A`, B3 `Y`, B4 `X`, L2 `ZL`, S1 `Minus`, A1 `Home`, A2 `Capture` |
| E14. Labels, Xbox | XInput: each key once | B1 `A`, B2 `B`, B3 `X`, B4 `Y`, L1 `LB`, R1 `RB`, L2 `LT`, R2 `RT`, S1 `Back`, S2 `Start`, A1 `Guide`, A2 `A2`, L3 `L3`, R3 `R3`, the second L3 `L3B`; the four directions and the second Up as arrows |
| E15. Still a pad | XInput: `mise run hwtest picopadii-m1-xinput` | 20 of 20 keys, as in round 4 |
| E16. The pass time | flash `pad-rp-rp2040-m1-inject.uf2`; `mise run hwtest picopadii-m1-inject-xinput --measure` | input pass mean about 6.5 µs as in round 4 (the screen must not move it); injected presses as in round 4 |
| E17. Look | — | whether the screen flickers, whether the text is readable at arm's length, whether 50 Hz looks smooth in the history |

With a probe (`cargo run --release --features probe`), write down the
draw and flush times the log prints, idle and while pressing keys.

## Round 5 results (2026-10-25)

| Item | Result |
|---|---|
| Main screen | works: the key map, the sidebar, the history with combos |
| Combos | with a 16 ms window, keys pressed together joined only when pressed very precisely (two framed entries otherwise); with 50 ms (`59157ad`) they join at a normal pace |

## Round 6: the learn mode and the wizard

A fifth input mode, **learn**, and the learn wizard that reads it
([design §6.7](design/boards-and-models.md#67-boards-models-and-profiles-pad-boards),
"Learn mode and the wizard today"). The other modes are the round 5
firmware.

### What the firmware does

- **The boot key is R3** (decided 2026-10-25): hold it at plug-in. Two boot keys
  held still give the default (XInput); after a crash the keys are not
  read.
- **The learn identity**, `1209:0003` "picopadii Learn": one HID
  interface, IN 1, 1 ms. The report is 6 bytes, no report ID: bit *n*
  is GPIO *n* (byte *n* / 8, bit *n* % 8), 1 = pressed, 48 bits for the
  RP2350B's GPIOs. It is the debounced pin sample: the pipeline runs
  with an empty pin map, so there is no map, no SOCD and no D-pad. A
  report goes out when the debounced pins change, as in the other
  modes.
- **On Linux** hid-generic binds; hid-input gives GPIO 0–15 the codes
  `BTN_GAMEPAD` + *n* (0x130–0x13F) and GPIO 16–47 `BTN_TRIGGER_HAPPY1`
  + *n* − 16 (0x2C0–0x2DF), so `evtest` shows every pin. The wizard
  reads hidraw.
- **The OLED:** the main screen, `Learn` in the sidebar, the key map as
  usual, and every key by name in the history (the D-pad keys too:
  `left`, `up2`, …; the face buttons by their Xbox labels).
- **The LEDs** as in the other modes (white under a pressed key).
- **The cost to core 0** in the other modes: the pin map is chosen once
  before the loop (a pointer in place of a constant address), and the
  encoder takes the debounced sample as one more argument. Nothing per
  pass. Step F9 checks it.
- `measure` and `inject` builds: in learn mode the injected button is
  in no report (the report has no buttons), so the injected presses
  time nothing; use another mode for timing.

### The wizard

`mise run learn` (the TUI in `tools/learn`, the logic in
`crates/pad-learn`). Options after `--`: `--base s16` starts from the
S16 file, `--out FILE` (default `target/learn/<id>.toml`), `--help` for
the rest. It finds the pad by VID:PID under `/sys/class/hidraw`; the
header line says which node, or why it cannot open it.

One key at a time: press it; the wizard shows its GPIO and proposes the
board's name (Enter takes it); then it proposes a cell on the grid
(the base file's, when there is one); the arrows move it, `s` switches
large and small, Enter places it. `u` drops the last key, Esc the one
being named or placed. It refuses two pins in one press, a key pressed
twice, and a pin that the board file does not have, and it notes a key
that bounces and pins held at the start. `d` shows the summary: the
keys against the base file, the board inputs never pressed, the
bounces, and `pad-boards`' checks of the file. `w` writes it.

### Size (RP2040, release, `arm-none-eabi-size`)

| Build | Round 5 (e22ed31): text, data, bss | Round 6: text, data, bss | Change |
|---|---|---|---|
| default | 75 940, 56, 15 880 | 76 348, 56, 15 888 | +408 B flash, +8 B RAM |
| `measure` | 78 264, 720, 15 976 | 78 656, 720, 15 984 | +392 B flash, +8 B RAM |
| `inject` | 78 908, 720, 16 080 | 79 284, 720, 16 088 | +376 B flash, +8 B RAM |
| default, RP2350 | 77 332, 56, 15 912 | 77 692, 56, 15 920 | +360 B flash, +8 B RAM |

The flash is the learn identity (descriptors, encoder) and the fifth
mode's arms; the RAM is the mode's name and pin map choice.

### Round 6, step by step

Take the hardware lease. `mise run uf2`, then BOOTSEL and
`mise run pad:flash pad-rp/target/uf2/pad-rp-rp2040-m1.uf2`.

| Step | Action | Expected |
|---|---|---|
| F1. Learn mode | unplug; hold R3; plug in; release | `lsusb`: `1209:0003` "picopadii Learn"; OLED sidebar `Learn` |
| F2. The descriptors | `mise run descriptors`; `mise run hwtest picopadii-m1-learn --fixture target/descriptors/learn.bin --skip keys` | **descriptors equal the fixture** (`learn.bin`) |
| F3. evdev | `evtest` on the node whose name ends in "picopadii Learn"; press each key | one key code per key: GPIO 0–15 0x130 + *n*, 16–47 0x2C0 + *n* − 16 (for example B1, GPIO 6: 0x136 `BTN_TL`; S1, GPIO 16: 0x2C0 `BTN_TRIGGER_HAPPY1`); two keys give two codes; nothing while no key is pressed |
| F4. The screen | press keys | the key map fills; the history shows each key by name (`left`, `up2`, `l3b`, `A`, `LB`, …) |
| F5. hidraw access | `mise run learn -- --base s16` | the header names `/dev/hidrawN (1209:0003)`; if it says "permission denied", run the `pkexec setfacl -m u:$USER:rw /dev/hidrawN` line it shows (lost at unplug), and wait a second |
| F6. The wizard | press the 20 keys in any order; Enter, Enter for each (the names and cells the S16 file proposes) | each key shows its GPIO and the right name; no "two pins", no bounce note; try two keys at once once: refused; a key twice: "learned already" |
| F7. The summary | `d` | "Against the base `haute42-s16`: the same keys on the same GPIOs"; never pressed: none; pins not on the board: none; bounces: none (write down any); the checks: "the file is good" |
| F8. The file | `w`; then `diff crates/pad-boards/boards/haute42-cosmox/models/s16.toml target/learn/haute42-s16.toml` | the same 20 keys in the same order, sizes, LEDs and labels; the comments, `status` (keys and positions `measured`), the plate (252 × 168) and the positions (snapped to the 12 mm grid) differ. To compare the keys alone: `grep -E '^name' <file> \| sort` on both |
| F9. The pass time, other modes | flash `pad-rp-rp2040-m1-inject.uf2`; `mise run hwtest picopadii-m1-inject-xinput --measure` | input pass mean about 6.5 µs as in rounds 4 and 5 |
| F10. Other modes unchanged | B3 at plug-in; then R2 | `HID` and `Kbd` as in round 5; the boot keys B1, B2, B3, R2 as before; R3 + B3 gives XInput (two boot keys) |

The file the wizard wrote is the measurement of the S16 keys. The
manager decides whether it replaces `s16.toml` (the positions on the
grid are coarser than the GP2040-CE layout, so probably only the
statuses change: keys `measured`).

## Round 6 results (2026-10-25)

| Item | Result |
|---|---|
| Learn mode (R3 at plug-in) | `1209:0003`; the wizard found the pad through hidraw (with the uaccess rule) |
| Keys | the wizard's file has the same 20 keys on the same GPIOs, sizes and LEDs as `s16.toml`: keys are now `measured` |
| Positions | not used: the 12 mm grid is too coarse for the S16, and placing by eye squeezed the layout (keys touch on the screen). `s16.toml` keeps its positions, which draw right on the OLED. To do: a finer grid (3 mm) and a "keys touch" warning in the wizard; real positions from a ruler or a photo |

## Next round: the history names the host's actions

The OLED history now shows the **action the host receives**, named for
the mode's platform, not the physical key (owner, 2026-10-25;
[design §6.8.1](design/screen.md#681-the-main-screen)). The key map is
unchanged: it shows the physical keys.

- **Core 0** publishes the buttons after the map (what the identity
  encodes) with a sticky latch like the pins: one more store and OR in
  the lock it already takes. The `measure` build's virtual button is
  added after the publish, so it never shows.
- **XInput, HID, keyboard:** the Xbox names (`A B X Y LB RB LT RT Back
  Start LS RS Guide`, and `A2`). The keyboard shows the Xbox names, not
  the keys it types. The S16's L3 and L3B both show `LS`.
- **Switch:** `B A Y X L R ZL ZR (-) (+) LS RS Home Capture`, by
  position.
- **Learn:** no map, so the history names the keys (`B1`, `L1`, `L3B`,
  `UP2`, …) and has no arrows: round 6's F4 showed plate labels for
  the keys that have one (`A`, `LB`); now every key shows its input
  name.

Size (RP2040, release, `arm-none-eabi-size`), against 919b993:

| Build | Before: text, data, bss | After: text, data, bss | Change |
|---|---|---|---|
| default | 77 304, 56, 15 888 | 78 116, 56, 15 904 | +812 B flash, +16 B RAM |
| `measure` | 79 612, 720, 15 984 | 80 432, 720, 16 000 | +820 B flash, +16 B RAM |
| `inject` | 80 240, 720, 16 088 | 81 068, 720, 16 104 | +828 B flash, +16 B RAM |
| default, RP2350 | 78 580, 56, 15 920 | 79 376, 56, 15 936 | +796 B flash, +16 B RAM |

The flash is mostly the four name tables (the PS and neutral ones
included: the table is chosen at run time); the RAM the two button
words in the snapshot.

To check in the round: in XInput, L3 and L3B both give `LS`; Back +
Start pressed together give `Back+Start`; a short tap still shows; in
Switch mode B1 gives `B` and S2 gives `(+)`; in learn mode each key
shows its name; the input pass mean stays about 6.5 µs (`inject`
build, `hwtest --measure`).

## Round 7 results (2026-10-25, the Tiny8 build)

| Item | Result |
|---|---|
| Tiny8 theme, inverted bar, icon sidebar | reads well on the panel |
| Jumbo Up key | drawn one size bigger, matches the real button |
| History action names | both L3 keys show `LS` in XInput; Switch mode shows the Switch names |

## Next round: the Turbo key (GPIO 14)

The S16 has a small key printed Turbo at the left end of the small-key
row, above Left. GP2040-CE reads it on GPIO 14, but the board file had
no GPIO 14 input, so the firmware never pulled the pin up or read it:
M0's "20 of 20" and round 6's wizard missed it. Now the board file has
input 20, `turbo`, on GPIO 14, and the S16 file a small key at (30, 30)
mm with no LED and no label. It is not a common key (the S13 file leaves
it out), and the board's `inputs` and the S16's `keys` are `unverified`
until this round.

The firmware: the pin gets its pull-up and is read with the others.
Since M2 part E it is the S16's Fn key (`fn_key = "turbo"`): in the game
modes it never reaches the host, a tap does nothing visible (the tap is
Turbo, and there is no turbo engine yet), and the key map draws it when
held. In learn mode there is no Fn key: it is bit 14 of the report and
`TURBO` in the history.

| Step | Action | Expected |
|---|---|---|
| T1. Learn mode | unplug; hold R3; plug in; release; press Turbo | the key map lights the small key above Left; the history shows `TURBO`; `evtest`: 0x13E (`BTN_THUMBR`, 0x130 + 14) |
| T2. The wizard | `mise run learn -- --base s16`; press Turbo; Enter, Enter | GPIO 14, name `turbo`; then press the other 20 keys: "the same keys on the same GPIOs", never pressed: none |
| T3. Game modes | XInput (no key at plug-in); tap Turbo; then hold it 2 s | no button in `evtest`/`jstest`; the key map draws Turbo held; the history shows nothing; nothing opens before 5 s |
| T4. Every COSMOX case | (if an S13 or another case is at hand) T1 there | whether GPIO 14 is on every model: then `turbo` joins `common_keys` |

If T1 and T2 pass: set `inputs = "verified"` in `board.toml` and
`keys = "measured"` in `s16.toml` again (and the tests in
`crates/pad-boards/tests/s16.rs` that pin them). If GPIO 14 gives
nothing: find the pin with the wizard (any pin it reports that the board
does not have), and the Fn key falls back to S1 + S2 held for 1 s
(configuration §7.4).

Then, on the same flash, the system layer (M2 part E; configuration
§7.4, "As built"). Only after T1–T3 pass: the layer needs the Fn key.
The default UF2 (`pad-rp-rp2040-m1.uf2`), XInput, `evtest` open, a game
key held where a step says so.

| Step | Action | Expected |
|---|---|---|
| L1. Long hold | hold Turbo alone 5 s | at 5 s the OLED shows the which-key view (labels at the keys, P1 underlined); `evtest` shows nothing at any time |
| L2. Fn + Start | close (S2); hold Turbo, press S2 | the layer opens at once; release both: nothing reaches the host |
| L3. Start first | hold S2, then press Turbo | no layer; Start reaches the host as usual |
| L4. Neutral | hold B1 (A); open the layer with Turbo + S2 | `evtest`: A goes up when the layer opens; nothing while it is open; close with S2 while B1 is still held: A does not come back until B1 is released and pressed again |
| L5. Shift layer | hold Turbo, press B1, release | B1 sends its own button (the factory shift layer is empty); no layer |
| L6. Cycle keys | open; Left (SOCD) | banner "SOCD / <next>" 1.5 s; the layer closes; the floppy icon in the bar; SOCD works the new way |
| L7. Brightness | open; R2 (Bri−) a few times, L2 (Bri+); Right (LEDs) twice | the LEDs dim, brighten, go off and come back; banners say the value |
| L8. Colour, effect | open; B1 (Col−); open; thumb Up (Efx) | "LED colour: not yet"; "LED effect: Pressed only"; nothing else changes |
| L9. Save | open; A2 | "Save: done"; the floppy goes; unplug, plug in: the change is still there |
| L10. Favourites | change SOCD (L6, no save); open; R1 (P3) | the prompt "Unsaved changes / A2: save / P3 again: discard"; R1 again: switches to P3, the change gone; repeat with A2: saved, then switched; with B1: back to the keys |
| L11. Picker | open; extra Up (Mode) | B1 Switch, B2 XInput (underlined), B3 HID, R2 Kbd; B2: "Default mode: XInput", layer closes |
| L12. Restart | open; Mode; B3 (HID) | the pad leaves the bus and comes back as the HID gamepad (`lsusb`: `1209:0001`) within about 2 s; keys held through it send nothing until released; the profile and any unsaved change are kept (floppy) |
| L13. Default mode | after L12: A2 in the layer; unplug, plug in with no key | the pad starts in HID; set XInput back the same way |
| L14. Power cut | after a restart (L12), unplug and plug in | the saved default mode, not the restart's |
| L15. Menu | open; A1; Down, Up, thumb Up, extra Up; S1; A1; S2 | the list (Theme, Default mode, LEDs, BOOTSEL, with icons); the frame moves and wraps around; S1 back to the keys; A1 the list again; S2 closes |
| L16. BOOTSEL | hold S1 + S2 + A1 2 s | BOOTSEL, as before (the S16 has a Fn key, so S1 + S2 is no combo) |

Then the menu (M2 part G; configuration §7.4, "As built (M2 part G)";
screen §6.8.3). The same UF2.

| Step | Action | Expected |
|---|---|---|
| G1. Theme | open; A1; A1 (Theme); Right a few times; press B1 and Down | the whole screen redraws in each theme, the line "◀ Tiny8 7/8 ▶ A1 keep"; the pressed keys show in the key map; `evtest` shows nothing |
| G2. Theme back | in G1: S1 | the list in the old theme; no floppy |
| G3. Theme keep | Theme; Right; A1 | the list in the new theme, the floppy in its bar; S2: the main screen in it; A2 in the layer saves it (plug in again: kept) |
| G4. Bar settings | with an inverted bar or the icon sidebar set from gamepadii (or after G3 on Tiny8) | the preview keeps them in every theme |
| G5. Default mode | Default mode; Left, Right; A1 on HID | "Running now: XInput"; the line "◀ HID ▶ A1 next plug-in"; no re-enumeration (`lsusb`); A2, unplug, plug in: HID; set XInput back |
| G6. LEDs | LEDs; Up, Down; Left/Right | the LEDs change at once in 10 % steps (0: off); the line "◀ Pressed ▶ ▲▼ 60% A1 keep"; Left/Right: From profile and Pressed only |
| G7. LEDs back | in G6: S1, then again with S2 | the LEDs go back to the old brightness at once; no floppy |
| G8. LEDs keep | LEDs; Up twice; A1 | the list shows the new level; the floppy; the sidebar's `LED` line after S2 |
| G9. BOOTSEL, let go | BOOTSEL; hold A1 1 s, let go | the bar fills, then empties; nothing else |
| G10. BOOTSEL | BOOTSEL; hold A1 2 s | the pad goes to BOOTSEL (`picotool info`), as with the hotkey |
| G11. Reading | each page in each theme (G1) | log any text that is cut or hard to read, and how the frame of the list reads |

Log anything that leaks into `evtest`, a label that is hard to read,
and the restart time.

## Round 8 results (2026-10-26, M2 parts A, B, D, E, H)

The S16 now belongs to picopadii (owner). First flash over the fork:
the storage was formatted, and the factory default runs.

| Step | Result |
|---|---|
| T1. Turbo in learn mode | the history shows `TURBO`: GPIO 14 is the Turbo key. The board's inputs are `verified` (21), the S16's keys `measured` again |
| T3. Turbo in XInput | nothing in `evtest`. The key map does **not** draw Turbo held (expected it to): to fix, the Fn key should show while held |
| L1. Long hold | the layer opens at 5 s; Bri− and LEDs off work |

Changes from the owner's feedback (2026-10-26): adjust keys (brightness
±, colour ±, the SOCD, D-pad and LED effect cycles) keep the layer open;
the go keys (P1–P4, the mode picker, save) close it; the layer closes
by itself after 10 s with no key. The keep-open setting then also keeps
it open after the go keys.

| L2. Fn + Start | pass |
| L3. Start first | pass |
| L4. Neutral | `evtest` correct (A up while the layer is open and after the close, until released and pressed again); the OLED shows A down: to check whether the key map (physical key, by design) or the history (should follow the host) |
| L6. SOCD cycle | pass |
| L9. Save | pass, kept over a replug |
| L4 (OLED) | the key map shows B1 held: by design (the map shows the physical keys); the history is right |
| L10. Unsaved prompt | pass |
| L11. Mode picker | pass |
| L12. Restart into HID | pass |
| L13. Default mode saved | pass |
| L14. Back to XInput | pass |
| L16. BOOTSEL hotkey | pass (used to flash the part G build) |
| G1. Theme picker | works, but not obvious that the screen is a preview: the bar should say so. Fix: during the preview the profile bar shows "Theme: Mac" (the theme's name) in place of the profile name |
| G3. Theme keep | pass |
| G5. Default mode | works; the page reads badly (the choice is the smallest text) |
| G6. LEDs | works; the page reads badly |
| G7. LEDs back | works; the page reads badly |

Owner (2026-10-26): the main menu list "looks beautiful"; the submenus
become classic full-screen lists in the same style, not a main-screen
preview with the choice on the history line. The theme list draws each
name in its own font, and the whole page redraws in the highlighted
theme as the preview. LEDs: two rows (effect, brightness bar).

## Next round: the entry points, the layers, the menu pages

What changed since round 8 (configuration §7.4, "As built (round 8)";
screen §6.8.3): the Fn key's entry points (Fn held 3 s or Fn + Home: the
menu; Fn + Start: the quick settings; Fn + Select: the user layer, to be
defined; Fn + Capture: the profiles, P1–P4), the fixed keys (Start
confirms, Home exits, Back goes back, Capture saves), the adjust keys
keep a layer open, a layer closes 10 s after the last key, each layer
has a badge, and the menu's entries are full-screen pages. The Fn key
shows on the key map while held (T3). The default UF2
(`pad-rp-rp2040-m1.uf2`), XInput, `evtest` open.

### Size (RP2040, release, `arm-none-eabi-size`)

| Build | Round 8 (4686d5a): text, data, bss | Now: text, data, bss | Change |
|---|---|---|---|
| default | 261 624, 0, 60 176 | 266 380, 0, 60 240 | +4 756 text, +64 bss |

### Step by step

| Step | Action | Expected |
|---|---|---|
| N1. Fn on the key map | hold Turbo 1 s, let go | the key map draws Turbo held while it is down; `evtest` shows nothing |
| N2. Long hold | hold Turbo alone 3 s | at 3 s the menu: "≡ Menu", Theme, Default mode, LEDs, BOOTSEL; `evtest` nothing |
| N3. Fn + Home | hold Turbo, press A1 | the menu at once; Back (S1): closed |
| N4. Fn + Start | hold Turbo, press S2; let both go | "Quick settings" with the gauge badge, no P1–P4; the menu does **not** open from that Start; press S2 again: the menu; Back: the quick settings again |
| N5. Fn + Select | hold Turbo, press S1 | "User layer", the person badge, "to be defined"; only the fixed keys do something |
| N6. Fn + Capture | hold Turbo, press A2 | "Profiles", the list badge, P1–P4 (P1 underlined); R1: switches to P3, closes |
| N7. Adjust keys | Fn + Start; Left, R2, Right twice | each shows its banner and the layer stays open; Home: closed |
| N8. Go keys | Fn + Start; A2 | "Save: done", the layer closes; again with keep-open on (gamepadii): it stays |
| N9. Idle | Fn + Start; touch nothing 10 s | the layer closes by itself; same from the menu's LEDs page with a changed level: the LEDs go back |
| N10. Hotkey from a layer | Fn + Select open; hold S1 + S2 + A1 2 s | BOOTSEL; nothing else happens on the screen before |
| N11. Fn + hotkey | hold Turbo, then S1 + S2 + A1 together 2 s | no layer opens; BOOTSEL at 2 s |
| N12. Fn + key | hold Turbo, press B1 | B1's Fn + key action (the factory map is empty: its own button); no layer |
| N13. Theme list | menu; Start on Theme; Down through all eight | each name in its own font, the page in that theme, the scroll mark moves, a check on the configured one; Start keeps (floppy), Back drops |
| N14. Default mode | menu; Default mode | XInput tagged "now" and checked; "applies at next plug-in"; Start on HID: the check moves after reopening, no re-enumeration |
| N15. LEDs | menu; LEDs; Down; Right twice; Up; Right | the frame moves between "Effect" and "Brightness"; the LEDs follow the level at once; Start keeps both; again with Back: the LEDs go back |
| N16. BOOTSEL page | menu; BOOTSEL; hold Start 1 s, let go; then 2 s | the bar fills and empties; at 2 s BOOTSEL |
| N17. Reading | N4–N16 in Modern B and Tiny8 (and the others if time) | log any text cut or hard to read, and where the badge sits |

Log anything that reaches `evtest` while a layer is open.

### Results (2026-10-26)

First flash: the pad went to BOOTSEL right after boot. The crash record
(`picotool save -r`) showed embassy-usb's "interface list full": XInput
has 5 interfaces with the channel, embassy-usb allowed 4 (fixed:
`max-interface-count-6`). Linux: 5 interfaces, xpad on interface 0
only, the vendor interface ff/70/02 unbound.

| Step | Result |
|---|---|
| N1. Fn on the key map | pass: Turbo shows while held; `evtest` quiet (T3 fixed) |
| N2. Long hold | opens at 5 s, not 3: the global saved in round 8 (L9) holds 5000, because a save writes every field (`resolve.rs`), so a new factory default never reaches a saved pad. Fix: a save writes only the fields that differ from the defaults |
| N3. Fn + Home | pass |
| N4. Fn + Start | pass. Owner: with the layer's name in the bar, the icon goes left of the title in every layer; no badge at the bottom right |
| N5. Fn + Select | pass (the same note) |
| N6. Fn + Capture | works; owner: more profiles, P1–P4 alone at the bottom looks odd. Fix: P1–P16 on the 16 keys that are not the special four |
| N7. Adjust keys | pass |
| N8. Go keys | pass |
| N9. Idle | pass |
| N10. Hotkey from a layer | pass |
| N13. Theme list | pass. Owner: menu navigation should also confirm with A and the big Up, and go back with B, L3 and R3 |
| N14. Default mode | pass. Owner: the main menu should also hold everything in the quick settings (a full menu for people used to menus) |
| N15. LEDs | works, but changing the effect changes the page's font: a bug |
| N11. Fn + hotkey | pass |
| N16. BOOTSEL page | pass |

Owner decision on N13: the big Up is not a confirm key (some models,
e.g. the S12 Pro, have no second Up), so it stays Up on every model;
confirm is A and Start, back is B, L3, R3 and Back. N15: the page took
its font from the shown effect's name.

## Next round: the layer icons, P1–P16, the full menu, sparse saves

What changed since round 9 (configuration §7.1 "Sparse saves", §7.4
"As built (round 9)"; screen §6.8.3): each layer's icon left of its
title (no badge), the profiles layer P1–P16 on the 16 keys that are not
Start, Back, Home, Capture or Fn (empty slots dotted), the menu with
Profiles, Input mode, SOCD, D-pad, LEDs, Theme, Default mode, Save,
BOOTSEL, the menu keys (A confirms; B, L3, R3 back), the LEDs page font
fixed, a save writes only what differs from the defaults, and a stack
frame check in `mise run firmware`. The default UF2
(`pad-rp-rp2040-m1.uf2`), XInput, `evtest` open.

The S16 keeps its Fn hold of 5000 ms: the round 8 save stored it, and a
stored value is a setting (no migration). Step R2 sets it back.

### Size (RP2040, release, `arm-none-eabi-size`)

| Build | Round 9 (de06a01): text, data, bss | Now: text, data, bss | Change |
|---|---|---|---|
| default | 266 940, 0, 84 824 | 272 180, 0, 84 832 | +5 240 text, +8 bss |

The largest stack frame (`tools/stack-frames.py`): 16 292 B, the config
service task's future at spawn, unchanged since round 9; the limit is
16 384 B (half of core 1's 32 KB).

### Step by step

| Step | Action | Expected |
|---|---|---|
| R1. Icons | Fn + Start, Fn + Select, Fn + Capture; in the quick settings, Up2 (the picker) | the gauge, the person, the list left of the title in the bar; nothing at the bottom right |
| R2. Hold back to 3 s | with gamepadii (or `hwtest`), set `fn_hold_ms` 3000, Save; replug; hold Turbo | the menu at 3 s; the stored global has no `fn_hold_ms` (GetSection still reads 3000) |
| R3. Sparse save | Fn + Start, Bri+, A2; replug | the brightness kept; the rest from the defaults |
| R4. Profiles layer | Fn + Capture | P1 underlined on B3; P2–P16 dotted (only slot 0 holds a profile); P16 on the second L3 |
| R5. Empty slot | Fn + Capture, B1 (P5) | the banner "P5: empty", the layer stays |
| R6. A second profile | with gamepadii, write slot 3; Fn + Capture | P4 (L1) drawn plain; L1 switches to it and closes |
| R7. Menu list | hold Turbo 3 s; Down through all | nine entries, the list scrolls, the values at the right where they fit |
| R8. Menu keys | in the menu: B1 on Theme, B2; B1 on SOCD, L3; R3 on the list | B1 opens like Start; B2, L3, R3 go back like Back; the big Up moves up |
| R9. Profiles page | menu, Profiles; Down to P4; B1 | the names, `empty` tags, a check on P1; switches to P4 |
| R10. Input mode page | menu, Input mode; Down to HID; Start | the pad restarts as HID; back with the picker or the page |
| R11. SOCD, D-pad | menu, SOCD, Up priority, Start; D-pad, Left stick, Start | the banner-free change, the unsaved icon; `evtest` shows the new behaviour |
| R12. Save entry | menu, Save, Start | "Save: done", the menu stays |
| R13. LEDs font (N15) | menu, LEDs; Left/Right on the effect | the page's font stays the same |
| R14. Dotted labels | R4 in Modern B and Tiny8 | do the empty slots read as dim, or should they be left out? Result: garbled; now a short dash |
| R15. Reading | R1–R13 in Modern B and Tiny8 (and others if time) | log any text cut or hard to read |

### Results (2026-10-27)

| Step | Result |
|---|---|
| R1. Layer icon | pass (left of the title) |
| R14. Empty slots | dotted text looked garbled; now a short dash (0d4cec9) |
| R2. Quick settings | pass |
| R5. Empty slot | pass |

`pad:flash` from XInput with no key press works (padctl: Hello, Restart
into BOOTSEL, picotool), first used to flash e6ecef9.
| R6. Menu list | pass |
| R7. Menu keys | pass |
| R8. LEDs font | pass |
| R9. SOCD page | pass |
| R4. Profiles layer | pass |
| R10. Input mode page | works; the floppy showed after coming back to XInput (R9's SOCD change was still unsaved then: to recheck after a save) |
| R12. Save entry | pass |
| R3. Sparse save | pass |
| R15. Reading | pass |
| R10 (recheck) | pass after the hand-off fix: HID and back to XInput leaves nothing unsaved |

Owner (2026-10-27): the menu's Theme page should also set the inverted bar.

## Next round: the Theme page's rows, unsaved against the flash, the stack

What changed since round 10 (configuration §7.1 and §7.4 "As built
(round 11)"; screen §6.8.3): the menu's Theme page is three rows
(Theme, Bar, Sidebar) in the LEDs page's style, the whole page drawn in
the chosen look; a part of the config is unsaved only while it differs
from the flash (a change and its undo leave no floppy); a switch to a
slot with channel writes waiting takes them into the RAM config; the
channel's state is a static, so the config service's spawn frame on core
1 is 1 724 B (was 16 292 B, 92 B under the limit). The default UF2
(`pad-rp-rp2040-m1.uf2`), XInput, `evtest` open.

### Size (RP2040, release, `arm-none-eabi-size`)

| Build | Round 10 (251673d): text, data, bss | Now: text, data, bss | Change |
|---|---|---|---|
| default | 272 032, 0, 84 832 | 276 772, 0, 85 848 | +4 740 text, +1 016 bss |

The bss: the channel's state (17 304 B) is a static now, and the config
service's task storage shrank to 4 920 B; the reply buffer no longer
shares the future's space with other states (+2 KB), the baseline copies
add about 350 B. The largest stack frame (`tools/stack-frames.py`):
6 540 B, the main task (core 0); the config service's spawn frame
1 724 B.

### Step by step

| Step | Action | Expected |
|---|---|---|
| T1. Theme page | menu, Theme | three rows: `Theme ◀ Modern B ▶`, `Bar ◀ Theme ▶`, `Sidebar ◀ Theme ▶`; the Theme row framed; `Start keep · Back` |
| T2. Rows | Down, Down, Down; Up | the frame moves Theme, Bar, Sidebar, Theme; Up goes back (both Up keys) |
| T3. Live theme | on Theme, Right through all, Left | the whole page redraws in each theme; the name in its own font; DOS, Commodore, Arcade with Tiny8 labels |
| T4. Live bar | on Bar, Right: Normal, Inverted, Theme | the bar normal, inverted, then the theme's own; the labels do not move or change font |
| T5. Sidebar | on Sidebar, Right: Text, Icons | the gamepad before `Icons`; in Tiny8 also before `Theme` |
| T6. Back drops | change all three, Back (and once B, once Home) | the menu (or the main screen) in the old look, no floppy |
| T7. Keep | Tiny8, Inverted, Text; A | the menu and the main screen in Tiny8, the bar inverted, the text sidebar; the floppy |
| T8. Not set kept | Theme page, all three back to Modern B, Theme, Theme; Start | no floppy (the flash's again); after a save, `padctl` GetSection global has no `inverted_bar`, no `sidebar` |
| U1. Undo is clean | menu, SOCD, Up priority, Start; SOCD, the old mode, Start | the floppy, then none |
| U2. Save, then change | Save; LEDs brightness +10 %, keep; back to the saved value | none after the save; the floppy; none again |
| U3. Hand-off | change SOCD (floppy); Input mode HID; back to XInput | the floppy across both restarts; SOCD back, floppy gone |
| S1. Stack | none: the build prints the frames | config service spawn 1 724 B; boot and the menu as before |

## Next round: turbo, Fn + key, the zen mode

What changed since round 11 (configuration §7.4 "As built (round 12)";
screen §6.8.3): the turbo engine; Fn + a key toggles that key's turbo
in the active profile (unsaved until A2, the banner "Turbo / B1: on");
the turbo keys have the inner ring on the key map; a quick Fn tap
(under 300 ms) cycles zen (name and mode only, LEDs at a tenth), off
(OLED and LEDs dark) and normal. Not saved: a replug starts normal.
The default UF2 (`pad-rp-rp2040-m1.uf2`), XInput, `evtest` open (and a
turbo tester, e.g. a 60 fps game's input display, if at hand).

### Size (RP2040, release, `arm-none-eabi-size`)

| Build | Round 11 (88db292): text, data, bss | Now: text, data, bss | Change |
|---|---|---|---|
| default | 276 772, 0, 85 848 | 282 344, 0, 87 128 | +5 572 text, +1 280 bss |

The bss: the turbo phases in the input task (48 × 4 B and the masks),
the profiles' turbo sets (8 B each), the zen byte. The largest stack
frame: 6 948 B, the main task (core 0); the config service's 2 868 B.

### Step by step

| Step | Action | Expected |
|---|---|---|
| Z1. Toggle on | hold Turbo (Fn), press B1, let go of both | the banner "Turbo / B1: on"; the floppy; B1 on the key map has an inner ring; `evtest` shows nothing for B1 during the toggle |
| Z2. Turbo runs | hold B1 2 s | `evtest`: BTN_SOUTH 1/0 about 10 times a second, the first press at once; the key map: B1 filled with a dark ring; the history one "A" entry |
| Z3. Release | let go of B1 mid-way | BTN_SOUTH 0 at once |
| Z4. Two keys | Fn + B2; hold B1 and B2 | each pulses on its own phase |
| Z5. Directions | Fn + Left; hold Right, then also Left; then let go of Left | ABS_HAT0X goes -1, 0, -1, … (never +1) while Left is held; +1 again when Left is let go |
| Z6. Plain again | Fn + B1 | "Turbo / B1: off"; B1 plain; with Z1's toggle undone and nothing else changed, no floppy |
| Z7. Special keys | Fn + Start, Fn + Select, Fn + Home, Fn + Capture | each opens its layer as before; no turbo banner |
| Z8. Save | Fn + B1 on, Fn + Capture, A2 (save), Home; replug | B1 still turbo after the replug (ring on the key map) |
| Z9. Layer | hold B1 (turbo), Fn + Start | the report neutral at once (no more pulses); after the close, B1 waits for its release, then pulses again |
| Z10. Zen | tap Turbo (quick) | only the profile name and the gamepad with "XInput", centred; the LEDs much dimmer; the pad still plays (`evtest`) |
| Z11. Off | tap Turbo again | the OLED blank, the LEDs off; the pad still plays |
| Z12. Normal | tap Turbo again | the main screen and the LEDs as before |
| Z13. Slow tap | hold Turbo about 1 s, let go | nothing (no zen step, no menu) |
| Z14. Layers from zen | in zen: Fn + Start; Home; in off: hold Turbo 3 s; Home | the layer and the menu as usual (LEDs normal while open); back to zen / off after the close |
| Z15. Toggle in zen | in zen: Fn + B2 | the banner over the zen screen |
| Z16. Replug | in zen or off, replug | normal |
| Z17. Reading | Z1, Z2, Z10 in Modern B and Tiny8 | the ring readable on large and small keys; the zen text centred |

### Results (2026-10-27)

| Step | Result |
|---|---|
| Z1–Z9 | pass (about 10 presses a second; directions never give the opposite) |

Owner: the history shows a held turbo key as one entry; it should show
the count, `A×12`, counting up while held (`A×99+` at most).

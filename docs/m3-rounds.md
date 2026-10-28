---
title: "M3 rounds"
weight: 5
---

The hardware rounds of M3 ([plan](m3-plan.md)), on the S16. The M2
rounds are in the [M2 rounds](m2-rounds.md) page. The manager flashes
from the PC (`mise run pad:flash`, through the channel).

## Round 18: the lights run pad-lights

Build: *(the commit of the round; the manager fills it in)*. M3 parts
C, D and E ([as built](m3-plan.md#as-built-wave-2-parts-c-d-and-e)):
the lights task runs `pad-lights` with the resolved LED choice, a held
turbo key blinks, and rumble shows on the LEDs as the profile's
`rumble_leds` asks. No wire change; the storage is not changed.

### Size (RP2040, release, `arm-none-eabi-size -A`)

| Section | Before (main, 0bd5aaa) | Now | Change |
|---|---|---|---|
| `.text` | 247 452 | 255 524 | +8 072 |
| `.rodata` | 51 064 | 52 052 | +988 |
| `.data` | 2 048 | 2 744 | +696 |
| `.bss` | 87 412 | 91 908 | +4 496 |

The text: `pad-lights` (the effects, the colour sets) and the lights'
input. The bss: the lights' static (the `Layout`, the `Theme`, the
ripples, each key's action: about 3.7 KB) and the `LightsConfig` hand-over
(about 0.7 KB; it is in `.data` too, as its empty value has non-zero
bytes). The stack: the lights task's frame on core 1 is 7 012 B (the
check's limit is 16 384 B); the config service's is 3 012 B (was
2 996 B).

### What the manager needs

- **UF2 files** (`mise run uf2`): `pad-rp-rp2040-m1.uf2` (the default),
  `pad-rp-rp2040-m1-lights-time.uf2` (the frame time on the OLED) and
  `pad-rp-rp2040-m1-inject.uf2` (the input timing).
- **A custom preset.** padctl cannot write one (it has no preset
  command). gamepadii writes presets (sections `0x30`–`0x3F`, since M2
  part H). Ask the gamepadii session to write one, set a profile's
  `leds` to it, and save.
- **A profile's `rumble_leds`.** padctl has no profile `get` or `set`.
  gamepadii must write field 12 (`[2, rgb]` for a colour); its vendored
  `pad-config` must be at 6296ba5 or later. Without it, only `Dim` (the
  default) can be tested; R4 waits.
- **Rumble from the PC**: Linux, the pad in XInput (B2 held at plug-in,
  or the default). `fftest /dev/input/eventN` (pacman package
  `linuxconsole`; `N` from `evtest` or `/proc/bus/input/devices`, the
  "Microsoft X-Box 360 pad"). Effect 4 ("Strong rumble") sends about
  128 to the left motor for about 5 s; effect 5 ("Weak rumble") about
  192 to the right motor. The xpad driver passes the magnitude's high
  byte.

### Step by step

The default UF2 for steps L1 to R4, then the `lights-time` UF2 for T1,
then the `inject` UF2 for T2. The S16's Fn key is the Turbo key. The
default brightness is 37 %.

| Step | What to do | What to expect |
|---|---|---|
| L1. Pressed, as before | plug in (factory LEDs: "From profile", no profile choice); press keys | idle blue, white under each pressed key, the same colours as M2 |
| L2. Each built-in effect | Fn held 3 s (menu), LEDs; Left/Right through the list, without A1 | the lights change at once to each effect (the preview): Static all idle blue; Rainbow moves left to right in about 4 s; Chase one blue key at a time, about 5 per second, left to right; Ripple a white ring from each pressed key |
| L3. Colour sets | in the same list, stop on Four Colours, Symbols, Grape, Glacier, Brick, Jewels | Four Colours: B1 yellow, B2 red, B3 green, B4 blue, the rest light grey; a pressed key a lighter tint. A shell (Grape, Glacier): every key one colour. Note any colour that looks wrong on the LEDs |
| L4. Back and Start | Back on an effect; open LEDs again, pick Rainbow, A1 | Back: the lights return to the setting before. A1: Rainbow stays; the unsaved icon shows |
| L5. The effect key | Fn + Start (quick settings), then Up (`Efx`) a few times | each press: the next setting in the menu's order; the banner "LED effect / Static" (and so on); the lights follow |
| L6. Brightness and zen | Bright+ and Bright− in the quick settings; then a Fn tap (zen), another (off), another (normal) | the lights scale with the brightness on every effect; zen shows a tenth; off is dark; normal is back |
| L7. Profile switch | set the global LEDs to "From profile"; give two profiles different `leds` (gamepadii); switch between them (Fn + Capture, the slot key) | the lights change to each profile's choice at the switch |
| L8. Custom preset | gamepadii writes a preset to a slot, sets a profile's `leds` to it, saves; switch to that profile | the preset's colours and animation; a key it does not name is dark; then gamepadii changes one colour and applies: the lights change without a switch |
| L9. Caps Lock (keyboard) | plug in with R2 held (keyboard mode); press Caps Lock on the PC keyboard | no key turns green (the default keymap has no Caps Lock key; M2 turned the whole idle colour green). Note it for proposal 6 |
| D1. Turbo blink | LEDs: Pressed. Fn + B1 (turbo on B1); hold B1 for 3 s | B1's LED blinks white and dark, about 10 times a second (the default rate), as the report pulses |
| D2. Turbo at 30/s | menu, Turbo, the rate to 30; hold B1 | a fast, even flicker (30 times a second), not a slow beat |
| D3. Turbo with another effect | Rainbow; hold B1 with turbo | B1 dark in each off half, the rainbow's colour in the on half (no white: only Pressed shows a press) |
| R1. Rumble Dim | XInput, Pressed, the default `rumble_leds`; `fftest`, effect 4, then effect 5 | effect 4: every LED at about half its brightness for the 5 s; effect 5: at about a quarter; then the lights are normal again. No red |
| R2. Rumble with another effect | Rainbow; effect 4 | the rainbow, darker, still moving |
| R3. Rumble in zen | zen (a Fn tap); effect 4 | the zen lights, about half as bright |
| R4. Rumble Colour | gamepadii sets the profile's `rumble_leds` to colour `0x40C0B0` (the teal) and applies; effect 4, then effect 5 | effect 4: every key halfway to teal; effect 5: three quarters of the way; then normal. With `off` (gamepadii `[0]`): no change at all |
| T1. Frame time | flash `pad-rp-rp2040-m1-lights-time.uf2`; on the main screen, run each effect for 10 s (L2's list), press several keys during Ripple | the profile bar shows `LED <a>/<b>us` (for example `LED 640/910us`): `a` the most in the last second, `b` the most since boot. Write down `a` for each effect and the final `b`. Exit test 4 wants both under 2 000 |
| T2. Input loop unchanged | flash `pad-rp-rp2040-m1-inject.uf2`; Rainbow (the menu, A1); `mise run hwtest picopadii-m3-inject-xinput --measure`; then the same with Ripple while you press keys | input pass mean about 6.5 µs and max as in M1 (6.48 µs, 258 µs); injected press to taken p50 ≤ 0.64 ms, p99 ≤ 1.73 ms; no usbmon drops |

T2's numbers are from M1 (round 5): the M2 rounds did not time the
input loop. If a value is off, run T2 on main's inject UF2 too, to get
an M2 baseline.

### Round 18 results

*(The manager fills them in.)*

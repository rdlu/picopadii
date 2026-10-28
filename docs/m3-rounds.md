---
title: "M3 rounds"
weight: 5
---

The hardware rounds of M3 ([plan](m3-plan.md)), on the S16. The M2
rounds are in the [M2 rounds](m2-rounds.md) page. The manager flashes
from the PC (`mise run pad:flash`, through the channel).

## Round 18: the lights run pad-lights

Build: cb14be7 (2026-10-28). M3 parts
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
- **The LED settings from padctl** (owner, 2026-10-28: the round does
  not wait for gamepadii's LED support). L7, L8 and R4 use the padctl
  tasks (`tools/padctl/README.md`). A profile slot is 0-based: the
  screen's P1 is slot 0, P2 slot 1. `pad:set`, `pad:set-profile`,
  `pad:preset-put` and `pad:preset-clear` save to the pad's config
  storage: ask the owner's OK for them with the round's OK. The reads
  need no OK.
- **Before L1**, note the start state: `mise run pad:get`,
  `mise run pad:get-profile 0`, `mise run pad:get-profile 1` and
  `mise run pad:presets`. If slot 1 holds no profile, L7 makes one with
  `--new`. If `pad:presets` lists slot 0, use a free slot in L8 instead
  of 0 (in each L8 command and in `custom:0`).
- **After R4**, put the settings back (in this order: the pad refuses to
  clear a preset that a profile still names):
  `mise run pad:set-profile 0 leds=default rumble_leds=default`,
  `mise run pad:set-profile 1 leds=default`, then
  `mise run pad:preset-clear 0`, and `mise run pad:set leds=default`
  if `pad:get` showed `leds` at the default before L1. A profile that L7
  made with `--new` stays (the factory profile).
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
| L7. Profile switch | `mise run pad:set leds=from-profile`; `mise run pad:set-profile 0 leds=rainbow`; `mise run pad:set-profile 1 leds=four-colours` (if `pad:get-profile 1` says the slot holds no profile: `mise run pad:set-profile --new 1 leds=four-colours`); switch between P1 and P2 (Fn + Capture, the slot key) | each command ends with "saved to flash" and the read back marks the changed line `*`. P1: Rainbow; P2: Four Colours. The lights change at the switch |
| L8. Custom preset | `mise run pad:preset-put 0 name=Round18 effect=static colours=b1:#FF0000,b2:#00FF00,b3:#0000FF,b4:#FFFF00`; `mise run pad:set-profile 1 leds=custom:0`; switch to P2. Then, on P2: `mise run pad:preset-put 0 colours=b1:#FFFFFF,b2:#00FF00,b3:#0000FF,b4:#FFFF00`; then `mise run pad:preset-put 0 effect=chase speed=80`; then `mise run pad:preset-clear 0` | B1 red, B2 green, B3 blue, B4 yellow, every other key dark. The second put: B1 turns white at once, with no switch. The third: the four keys at a quarter of their colours; the chase's head moves one key about 8 times a second and shows each key's full colour (a dark key stays dark). The clear is refused: `error 216 at profile[1].leds` and the hint to change that field first; the lights do not change |
| L9. Caps Lock (keyboard) | plug in with R2 held (keyboard mode); press Caps Lock on the PC keyboard | no key turns green (the default keymap has no Caps Lock key; M2 turned the whole idle colour green). Note it for proposal 6 |
| D1. Turbo blink | LEDs: Pressed. Fn + B1 (turbo on B1); hold B1 for 3 s | B1's LED blinks white and dark, about 10 times a second (the default rate), as the report pulses |
| D2. Turbo at 30/s | menu, Turbo, the rate to 30; hold B1 | a fast, even flicker (30 times a second), not a slow beat |
| D3. Turbo with another effect | Rainbow; hold B1 with turbo | B1 dark in each off half, the rainbow's colour in the on half (no white: only Pressed shows a press) |
| R1. Rumble Dim | XInput, Pressed, the default `rumble_leds`; `fftest`, effect 4, then effect 5 | effect 4: every LED at about half its brightness for the 5 s; effect 5: at about a quarter; then the lights are normal again. No red |
| R2. Rumble with another effect | Rainbow; effect 4 | the rainbow, darker, still moving |
| R3. Rumble in zen | zen (a Fn tap); effect 4 | the zen lights, about half as bright |
| R4. Rumble Colour | on P1 (slot 0), Pressed: `mise run pad:set-profile 0 rumble_leds=colour` (the teal `#40C0B0`); `fftest` effect 4, then effect 5. Then `mise run pad:set-profile 0 rumble_leds=off`; effect 4 again | the read back shows `rumble_leds colour:#40C0B0 set (default dim)`. Effect 4: every key halfway to teal; effect 5: three quarters of the way; then normal. With `off`: no change at all |
| T1. Frame time | flash `pad-rp-rp2040-m1-lights-time.uf2`; on the main screen, run each effect for 10 s (L2's list), press several keys during Ripple | the profile bar shows `LED <a>/<b>us` (for example `LED 640/910us`): `a` the most in the last second, `b` the most since boot. Write down `a` for each effect and the final `b`. Exit test 4 wants both under 2 000 |
| T2. Input loop unchanged | flash `pad-rp-rp2040-m1-inject.uf2`; Rainbow (the menu, A1); `mise run hwtest picopadii-m3-inject-xinput --measure`; then the same with Ripple while you press keys | input pass mean about 6.5 µs and max as in M1 (6.48 µs, 258 µs); injected press to taken p50 ≤ 0.64 ms, p99 ≤ 1.73 ms; no usbmon drops |

T2's numbers are from M1 (round 5): the M2 rounds did not time the
input loop. If a value is off, run T2 on main's inject UF2 too, to get
an M2 baseline.

### Round 18 results (2026-10-28, build cb14be7)

The flash kept the store: the global settings and the five profiles
read back the same as before the round.

| Step | Result |
|---|---|
| L1–L6 | pass. The owner then changed the design: the effect and the colours become two choices ([decisions](decisions.md)) |
| L7, L8 | not run (they wait for the effect and colours split) |
| L9 | not run |
| D1–D3 | pass |
| R1 | pass (dimmed both times, no red). The owner wants a blink, not a static dim ([decisions](decisions.md)) |
| R2, R3 | pass |
| R4 | pass: `padctl set profile 0 rumble_leds=colour --no-save` changed the active profile at once; the lights went to teal, in zen too. Then `padctl revert` |
| T1 | fail against the 2 000 µs target: Ripple 1 200–1 500 µs with every key pressed, about 2 000 µs at rest; the most since boot 2 155 µs. Only Ripple was timed. The lights are on core 1, so the input does not wait for them |
| T2 | pass against the build before the lights (0bd5aaa, the same `inject` build), see below |

T2, the `inject` build, 15 s captures, no usbmon drops:

| Build, LEDs, the owner's taps | Pass mean | Pass max | Injected p50 | Injected p99 | Injected max | Keys p99 |
|---|---|---|---|---|---|---|
| 0bd5aaa, Pressed, no taps | 17.9 µs | 273 µs | ≤ 768 µs | ≤ 1 152 µs | 1 176 µs | – |
| cb14be7, Pressed, no taps | 14.0 µs | 329 µs | ≤ 704 µs | ≤ 1 216 µs | 1 301 µs | – |
| cb14be7, Ripple, taps | 22.1 µs | 685 µs | ≤ 768 µs | ≤ 2 176 µs | 10 680 µs | ≤ 3 008 µs |
| cb14be7, Pressed, taps | 24.5 µs | 754 µs | ≤ 768 µs | ≤ 3 584 µs | 16 378 µs | ≤ 3 264 µs |
| 0bd5aaa, Pressed, taps | 29.0 µs | 687 µs | ≤ 1 856 µs | ≤ 4 096 µs | 20 562 µs | ≤ 2 944 µs |

- The lights do not slow the input: the build before them gives the
  same numbers, with taps and without.
- The pass mean went from M1's 6.5 µs to 14–18 µs in M2 (the layers,
  turbo, zen, the channel). The M2 rounds did not time it.
- With the owner's taps the tail is long in both builds (keys p99 about
  3 ms; injected presses up to 20 ms, and some skipped). Open: is it
  the input path, or the injector waiting while real keys are held?
  It is older than M3.

Owner decisions from the round (in [decisions](decisions.md)): the
effect and colours split, the rumble blink, and the brightness changes
below. After the round, the owner's saved `turbo_rate` 15 and `leds`
Ripple (a save during the round) went back to 10 and Pressed
(`pad:set`, with the owner's OK).

To fix with the split:

- The brightness: a gamma curve, finer steps at the low end (1, 2, 3,
  5, 7, 10, 15, 20, 30, …), and zen as a fixed low level. The owner
  finds 10 % too bright; zen at 10 % is 1 %. Built: see "Brightness"
  below.
- Ripple's frame time: fewer rings (for example the newest 8), and find
  why it takes about 2 000 µs with no ring.

## Brightness (for the next round)

The manager merges this section into the next round (19 or later).
Build: the brightness change ([as built](m3-plan.md#as-built-the-brightness-after-round-18);
configuration §7.4 "The brightness"). No wire change; the factory
brightness is 67, not 37. The owner's S16 has a saved 10: after the
flash its lights are much darker. That is expected (B4).

Size (RP2040, release, `arm-none-eabi-size -A`), against main's code
(the round 18 build, cb14be7):

| Section | Before | Now | Change |
|---|---|---|---|
| `.text` | 255 524 | 255 272 | −252 |
| `.rodata` | 52 052 | 52 268 | +216 |
| `.data` | 2 744 | 2 744 | 0 |
| `.bss` | 91 908 | 91 908 | 0 |

The rodata: the curve's table (202 B) and the step list. The text is
smaller: the old scale divided by 100 per channel.

| Step | What to do | What to expect |
|---|---|---|
| B1. The saved 10 | flash; plug in, LEDs Pressed; press keys | much darker than before at 10 %: the idle keys a faint blue, a pressed key a dim white. Every key still lit |
| B2. Each step up | quick settings (Fn + Start); Bright+ again and again from 10 | the banner shows 15, 20, 30, 40, 50, 60, 70, 80, 90, 100 %; each step brighter, the low steps by small amounts, the top ones by large amounts |
| B3. Each step down | Bright− again and again to off | 90 … 20, 15, 10, 7, 1 %, then off. At 7 % and 1 % the idle blue looks the same (1 of 255); the white of a pressed key gets dimmer (2, then 1). At 1 % each key shows its faintest glow. Off: dark |
| B4. The old look | Bright+ to 30 %, then 20 %; then the menu (Fn held 3 s), LEDs, Brightness row, Left/Right | 30 % is about the light of the old 10 % or a little less; pick a level the owner likes (25 to 30 is the guess). The menu's row walks the same steps as the keys. Start keeps it; then A2 saves it |
| B5. Zen | at 30 % or more: a Fn tap (zen), another (off), another (normal) | zen: every key at its faintest glow (1 %), much darker than the normal level; a pressed key still shows (white 1 next to blue 1). Off: dark. Normal: the level is back |
| B6. Zen at 0 | brightness off (LEDs on/off key); a Fn tap (zen) | zen stays dark |
| B7. The factory default | (only with the owner's OK, it needs `pad:set`) `mise run pad:set led_brightness=default`; look; then set the owner's level back | 67 %: the same colours as M2 (idle blue 24, pressed white 93) |

## Round 19: Status for syncing; learn mode for one boot only

The manager can join this round and "Brightness" above in one flash.
Build: the channel's sync fields (design §8.10, "Status for
syncing"; [decisions](decisions.md), 2026-10-28, A to D). A wire
change: `StatusReply` fields 8 to 13 and three flags, all optional;
pad-config `ErrorKind::LearnAtPlugIn`. The storage is not changed.

### Size (RP2040, release, `arm-none-eabi-size -A`)

Against main (4c0040c), both built from paths of the same length (the
panic messages hold the source path).

| Section | Before | Now | Change |
|---|---|---|---|
| `.text` | 255 272 | 256 932 | +1 660 |
| `.rodata` | 52 892 | 52 932 | +40 |
| `.data` | 2 744 | 2 744 | 0 |
| `.bss` | 91 908 | 91 948 | +40 |

The text: the unsaved sections, the next mode and the new Status
encoding; padctl's new commands are on the PC. The bss: the preset
entries' CRC, `presets_gen` and `channel_gen`. The stack: the channel's
`run` frame is 5 708 B (was 5 700 B); the config service's is 3 068 B
(the same).

The largest `Status` frame is 76 B (was 52 B). A typical one is about
47 B: one 64-byte packet.

### What the manager needs

- **The default UF2** (`mise run uf2`).
- **Reads**: `mise run pad:status` and `mise run pad:hello` (read-only,
  no OK).
- **RAM writes with no save**: `cargo run -q -p padctl -- mode …`,
  `padctl set … --no-save` and `padctl revert` change RAM only, never
  the flash. Make sure that the gamepadii session is not in a live test
  on the pad. Each step ends with a `revert`, so the pad is as before.
- **S8 restarts the pad** into learn mode; a replug brings the default
  mode back. Skip it if the owner does not want a restart.
- A slot is 0-based: the screen's P1 is slot 0. Before S1, note
  `pad:status`'s "next mode" and "default": the steps say "the
  default" for that mode. If slot 1 holds no profile, use a slot that
  `padctl hello` or the menu shows, in S3.

### Step by step

| Step | What to do | What to expect |
|---|---|---|
| S1. At rest | `mise run pad:status` | `unsaved: none`; `next mode: <the default>, the mode at plug-in` (or the active profile's mode, if it has one); `default:` the default mode; `channel_gen` and `presets_gen` are numbers, not "not sent"; flags without `unsaved` |
| S2. A change on the pad, on P1 | on P1 (switch to it first): Fn + Start (quick settings), the SOCD key once; then `mise run pad:status` | `unsaved: profile slots 0`; flags `unsaved`; `channel_gen: <n> (the pad changed the config since)` |
| S3. Undo on the pad | press the SOCD key again until SOCD is back to its first value; `mise run pad:status` | `unsaved: none` again (unsaved means "differs from the flash") |
| S4. Another slot and the globals, from the PC | `cargo run -q -p padctl -- set profile 1 leds=rainbow --no-save`; `cargo run -q -p padctl -- set global turbo_rate=12 --no-save`; `mise run pad:status`; `mise run pad:hello` | status: `unsaved: global, profile slots 1`; flags `unsaved, unsaved-global`; `channel_gen` equal to `config_gen` ("came from the channel"); `presets_gen` unchanged. hello: the same `unsaved:` line |
| S5. Revert | `cargo run -q -p padctl -- revert`; `mise run pad:status` | `unsaved: none` |
| S6. Learn as the default is refused | `cargo run -q -p padctl -- mode learn`; `mise run pad:status` | `padctl: SetMode: the pad refused: error 200 at global.default_mode: learn mode is for one boot only`. Status: `default:` unchanged, `next mode` unchanged, no `restart-pending`, `last result: 200`. The OLED shows no banner |
| S7. The next mode after SetMode | `cargo run -q -p padctl -- mode hid`; then `cargo run -q -p padctl -- mode switch --one-boot`; then `cargo run -q -p padctl -- revert`; `mise run pad:status` after each | after `mode hid`: `next: hid, the mode at plug-in` (`switch` etc. if P1 has its own mode: then the profile's mode), `unsaved: global`, flags with `restart-pending`. After `--one-boot`: `next: switch, for one boot (a SetMode)`, flags with `one-boot`. After `revert`: `next mode` and `default` as in S1, `unsaved: none`, no `one-boot` (`restart-pending` stays until a restart) |
| S8. Learn for one boot (optional) | `cargo run -q -p padctl -- mode learn --one-boot`; `cargo run -q -p padctl -- restart`; then unplug and plug in with no key held | `SetMode taken`, `next: learn, for one boot`. The pad comes back in learn mode (`1209:0003`, the OLED says Learn). After the replug: the default mode again; `mise run pad:status` as in S1 |

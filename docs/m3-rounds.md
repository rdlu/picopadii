---
title: "M3 rounds"
weight: 13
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

**The owner's first look, on 7350c82 (2026-10-28):** the curve stays
([decisions](decisions.md)). At 1 % a key tends to show one channel
only (the "a lit key stays lit" rule keeps the strongest channel), so
the colours look wrong; the owner keeps 1 % as an option. At 7 % the
colours start to differ from each other, and the yellow tones change
most (red and green round to few values). From about 15 % the colours
look right.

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
| B5. Zen | at 30 % or more: a Fn tap (zen), another (off), another (normal) | zen: every key at 10 %, darker than the normal level, with the colours still right. Off: dark. Normal: the level is back |
| B6. Zen at 0 | brightness off (LEDs on/off key); a Fn tap (zen) | zen stays dark |
| B7. The factory default | (only with the owner's OK, it needs `pad:set`) `mise run pad:set led_brightness=default`; look; then set the owner's level back | 67 %: the same colours as M2 (idle blue 24, pressed white 93) |

## Flash of 7350c82 (2026-10-28)

The owner asked for the build on main before rounds 19 and 20 run.
`pad:flash` of the default UF2; no steps. The store was kept: the
global settings and the five profiles read back the same. The saved
`leds = Pressed` reads as `led_effect pressed:50` and `led_colours
default-colours`. Unsaved none, no presets. Now different on the pad:
`rumble_leds` not set is blink off, and the saved brightness 10 shows
through the new curve. Rounds 19 and 20 still wait for their steps.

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
| S4. Another slot and the globals, from the PC | `cargo run -q -p padctl -- set profile 1 led_effect=rainbow --no-save` (`leds=rainbow` before round 20's build); `cargo run -q -p padctl -- set global turbo_rate=12 --no-save`; `mise run pad:status`; `mise run pad:hello` | status: `unsaved: global, profile slots 1`; flags `unsaved, unsaved-global`; `channel_gen` equal to `config_gen` ("came from the channel"); `presets_gen` unchanged. hello: the same `unsaved:` line |
| S5. Revert | `cargo run -q -p padctl -- revert`; `mise run pad:status` | `unsaved: none` |
| S6. Learn as the default is refused | `cargo run -q -p padctl -- mode learn`; `mise run pad:status` | `padctl: SetMode: the pad refused: error 200 at global.default_mode: learn mode is for one boot only`. Status: `default:` unchanged, `next mode` unchanged, no `restart-pending`, `last result: 200`. The OLED shows no banner |
| S7. The next mode after SetMode | `cargo run -q -p padctl -- mode hid`; then `cargo run -q -p padctl -- mode switch --one-boot`; then `cargo run -q -p padctl -- revert`; `mise run pad:status` after each | after `mode hid`: `next: hid, the mode at plug-in` (`switch` etc. if P1 has its own mode: then the profile's mode), `unsaved: global`, flags with `restart-pending`. After `--one-boot`: `next: switch, for one boot (a SetMode)`, flags with `one-boot`. After `revert`: `next mode` and `default` as in S1, `unsaved: none`, no `one-boot` (`restart-pending` stays until a restart) |
| S8. Learn for one boot (optional) | `cargo run -q -p padctl -- mode learn --one-boot`; `cargo run -q -p padctl -- restart`; then unplug and plug in with no key held | `SetMode taken`, `next: learn, for one boot`. The pad comes back in learn mode (`1209:0003`, the OLED says Learn). After the replug: the default mode again; `mise run pad:status` as in S1 |

## Round 20: the effect and the colours; rumble blinks; Ripple's frame time

Build: the effect and colours split, the rumble blinks and the ring cap
([as built](m3-plan.md#as-built-the-effect-and-the-colours-after-round-18);
configuration §7.1; [decisions](decisions.md), 2026-10-28). A wire
change: new fields (profile 13 and 14, global 15 to 18), new
`rumble_leds` shapes (codes 3 to 7), the LED preset is colours only.
The storage is not changed: the old fields still read.

### Size (RP2040, release, `arm-none-eabi-size -A`)

Against main (c8cf8f3). Main was built from a longer path: the panic
messages hold the source path, so the rodata change is not exact.

| Section | Before | Now | Change |
|---|---|---|---|
| `.text` | 256 936 | 270 292 | +13 356 |
| `.rodata` | 53 004 | 53 044 | +40 |
| `.data` | 2 744 | 2 744 | 0 |
| `.bss` | 91 948 | 92 004 | +56 |

The text: the codecs of the new types and of the old ones (both
decode), `RumbleLeds` with eight shapes, the blinks and the fast
effects, the menu's colours row and the colour keys. The bss: the
`Motion` (8 rings and the blink) in the lights' static and the larger
`LightsConfig`. The stack: the lights task's frame is 7 004 B (was
7 052 B); the screen's `draw` 4 380 B (was 4 268 B); the config
service's 3 012 B (was 3 068 B).

### What the manager needs

- **UF2 files** (`mise run uf2`): `pad-rp-rp2040-m1.uf2` (the default)
  and `pad-rp-rp2040-m1-lights-time.uf2` (T1).
- **The owner's saved LED settings.** The S16's global record has the
  old `leds` (Pressed) and `led_fallback` (Pressed). After the flash
  they read as the effect `pressed:50` and the default colours: the
  lights look the same. A save (A2, or a padctl save) writes them as
  the new fields 15 and 16 and drops the old ones.
- **The padctl writes.** L7, L8 and the restore save to the pad's
  config storage (`pad:set`, `pad:set-profile`, `pad:preset-put`,
  `pad:preset-clear`): ask the owner's OK with the round's OK. R2 to
  R4 use `--no-save` and end with `padctl revert` (RAM only). Make sure
  that the gamepadii session is not in a live test on the pad.
- **Before C1**, note the start state: `mise run pad:get`,
  `mise run pad:get-profile 0`, `mise run pad:get-profile 1` and
  `mise run pad:presets`. If slot 1 holds no profile, L7 makes one with
  `--new`. If `pad:presets` lists slot 0, use a free slot in L8.
- **After L8**, put the settings back, in this order (the pad refuses to
  clear a preset that a profile still names):
  `mise run pad:set-profile 0 led_effect=default led_colours=default`,
  `mise run pad:set-profile 1 led_effect=default led_colours=default`,
  `mise run pad:preset-clear 0`, then
  `mise run pad:set led_effect=pressed led_colours=default-colours`
  (the owner's look, now in the new fields).
- **Rumble from the PC**: Linux, the pad in XInput (B2 held at
  plug-in, or the default), `fftest /dev/input/eventN` as in round 18:
  effect 4 is about 128 on the left motor for 5 s, effect 5 about 192
  on the right motor.

### Step by step

The default UF2 for C1 to R4, then the `lights-time` UF2 for T1. The
S16's Fn key is the Turbo key. A slot is 0-based: the screen's P1 is
slot 0.

| Step | What to do | What to expect |
|---|---|---|
| C1. The saved settings | flash; plug in; press keys; `mise run pad:get` | the lights as before: idle blue, white under a pressed key. `pad:get`: `led_effect pressed:50  set (default from-profile)`, `led_colours default-colours  set (default from-profile)`, `effect_fallback pressed:50  default`, `colours_fallback default-colours  default` |
| C2. The menu's three rows | Fn held 3 s (menu), LEDs; Down, Down, Down; Up | three framed rows: `Effect ◀ Pressed ▶`, `Colours ◀ Default ▶`, `Brightness` with its cells. Down goes round the three rows; Up goes back. Left/Right on a row does not change the page's font |
| C3. Pressed with colours | Effect Pressed; on the Colours row: Four Colours, Lavender, Grape, Brick, Jewels; press keys on each | each key in its set colour by its button (Four Colours: B1 yellow, B2 red, B3 green, B4 blue, the rest grey); a pressed key a lighter tint. As round 18's L3 |
| C4. Static with colours | Effect Static, then the same sets | the same colours as C3; a press changes nothing. With Default: every key the idle blue |
| C5. Rainbow with colours | Effect Rainbow; Colours Default, then Four Colours, Grape, Jewels | Default: the full rainbow moving left to right in about 4 s, as before. Four Colours: grey, red, yellow, blue and green blending across the keys. Grape: purple fading to a dark purple and back. Jewels: its colours blending |
| C6. Chase with colours | Effect Chase; Colours Default, then Four Colours, Brick | Default: one bright blue key at a time, the rest dim blue, about 5 keys a second, as before. A set: every key dim in its own colour; the head key bright in its own colour (a grey key bright white) |
| C7. Ripple with colours | Effect Ripple; Colours Default, then Lavender; press several keys fast; then stop | Default: white rings over the idle blue, as before. Lavender: the rings light each key in a lighter tint of its colour. At most 8 rings at a time; once the keys are released, the lights are still within about half a second |
| C8. Back and Start | change both rows, then Back; open LEDs again, pick Ripple and Lavender, A1 | Back: the lights return to the settings before. A1: Ripple in Lavender stays; the unsaved icon shows |
| C9. The quick keys | Fn + Start (quick settings); Up (`Efx`) a few times; then B2 (`Col+`) a few times, then B1 (`Col−`) | Efx: the next effect of the menu's list each time (after Ripple: `LED effect / From profile`, then `Pressed`, `Static` …); the colours stay. Col+: the next colours each time (after Lavender: `LED colours / Grape`, then `Glacier` …); Col−: back the same way; the effect stays. The lights follow each key. Then A2 (save) or the menu's Save, if the owner wants to keep the choice |
| L7. Profile switch | `mise run pad:set led_effect=from-profile led_colours=from-profile`; `mise run pad:set-profile 0 led_effect=rainbow led_colours=default-colours`; `mise run pad:set-profile 1 led_effect=chase:80 led_colours=four-colours` (if slot 1 holds no profile: `mise run pad:set-profile --new 1 led_effect=chase:80 led_colours=four-colours`); switch between P1 and P2 (Fn + Capture, the slot key) | each command ends with "saved to flash"; the read back marks the changed lines. P1: the full rainbow. P2: Chase in Four Colours, about 8 keys a second. The lights change at the switch |
| L8. Custom preset colours | `mise run pad:preset-put 0 name=Round20 colours=b1:#FF0000,b2:#00FF00,b3:#0000FF,b4:#FFFF00`; `mise run pad:set-profile 1 led_effect=static led_colours=custom:0`; switch to P2. Then `mise run pad:preset-put 0 colours=b1:#FFFFFF,b2:#00FF00,b3:#0000FF,b4:#FFFF00`; then `mise run pad:set-profile 1 led_effect=ripple`, press keys; then `mise run pad:preset-clear 0` | B1 red, B2 green, B3 blue, B4 yellow, every other key dark. The second put: B1 turns white at once, with no switch. Ripple: the rings light the four keys in a lighter tint and the dark keys grey. The clear is refused: `error 216 at profile[1].led_colours` and the hint to change that field first; the lights do not change. Then the restore steps above |
| L9. Caps Lock (keyboard) | plug in with R2 held (keyboard mode); press Caps Lock on the PC keyboard | as round 18 L9: no key turns green (the default keymap has no Caps Lock key) |
| R1. Blink off, the default | XInput, P1, Effect Pressed (the menu), `rumble_leds` not set; `fftest` effect 4, then effect 5 | effect 4: every LED blinks about 8 times a second; the dark half is not black (about a third of the light). Effect 5: faster (about 10 a second) and darker in the dark half. Then the lights are normal |
| R2. The blink options | for each value: `cargo run -q -p padctl -- set profile 0 rumble_leds=VALUE --no-save`, then `fftest` effect 4 (and effect 5 where it says): `blink-dim`; `blink-colour`; `blink-set:lavender`; `blink-off:rate` (4 and 5); `blink-off:depth` (4 and 5) | blink-dim: the same rate; the other half dimmer, never dark. blink-colour: the keys go to teal in the other half. blink-set: to the Lavender colours (B1 and B2 dark purple, B3 and B4 lavender, the rest grey). rate: the other half black; effect 5 blinks faster than 4. depth: about 8 a second both times; effect 5 goes darker than 4 |
| R3. The fast effects | the same way: `fast:rainbow`, `fast:chase`, `fast:ripple`, each with effect 4 | while the rumble lasts: a fast rainbow (one cycle in about 2 s); a fast chase (about 10 keys a second); white rings that start from one key after another, about 4 a second. No press shows meanwhile. After it: the normal Pressed lights |
| R4. The old values | `rumble_leds=dim --no-save`, effect 4; `rumble_leds=colour --no-save`, effect 4; then `cargo run -q -p padctl -- revert` | dim: as round 18 R1 (darker, no blink). colour: as round 18 R4 (halfway to teal). After the revert: `pad:get-profile 0` shows `rumble_leds blink-off  default` |
| T1. Frame time, every effect | flash `pad-rp-rp2040-m1-lights-time.uf2`; for each effect (the menu: Pressed, Static, Rainbow, Chase, Ripple), with Default and with Four Colours: 10 s at rest; then Ripple with many fast presses; then `--no-save` `rumble_leds=fast:ripple` with `fftest` effect 4; then `padctl revert` | the profile bar shows `LED <a>/<b>us`. Write down `a` for each line. The target: every `a` and the final `b` under 1 000 µs. Ripple at rest should now be close to Pressed (round 18: about 2 000 µs) |

### Round 20 results (2026-10-28, build 7350c82)

| Step | Result |
|---|---|
| C2–C9 | pass |
| R1 | pass: blinks with both rumbles, then normal |
| R2 | pass: blink-dim, blink-colour, blink-set:lavender, blink-off:rate and blink-off:depth look right. The owner wants faster blinks: a profile setting `rumble_speed` ([decisions](decisions.md)) |
| R3 | pass, but too slow for the owner: the speed setting scales the fast effects too. `fast:ripple` looks best, "an earthquake effect" |
| R4 | pass: dim and colour as in round 18; `padctl revert` gives `blink-off` (default) and unsaved none |
| L7 | pass: the global `led_effect` and `led_colours` set to from-profile and saved; P2 (SilkSong) got Ripple at 60 with the preset "Silk" (slot 0) and `fast:ripple`; P3 (Celeste) got Pressed with "Summit" (slot 1) and `blink-colour:#3C78FF`; each profile shows its own lights at the switch. The owner keeps both |
| L8 | pass: `preset put 1 … --no-save` changed Summit's face keys to gold on P3 at once; the owner liked it and it was saved |
| T1 | pass (build 0f2676b, the lights-time UF2; the most in a second, µs): Pressed 300 at rest, 600 pressing (most 718); Static the same; Rainbow 500 / 800; Chase 400 / 700; Ripple 350 / 850 (most 875; round 18 about 2 000 at rest); fast Ripple during rumble on P2 450–500. All under 1 000 |

### Round 19 results (2026-10-28, build 7350c82)

| Step | Result |
|---|---|
| S1 | pass: unsaved none; next xinput (the mode at plug-in); default xinput; the counters sent |
| S2 | pass: SOCD on the pad gives `unsaved: profile slots 0`, flags unsaved and system-layer, `config_gen` 109 over `channel_gen` 108 ("the pad changed the config since") |
| S3 | pass: SOCD back gives `unsaved: none` |
| S4 | pass: `unsaved: global, profile slots 1`, flags unsaved and unsaved-global |
| S5 | pass: revert gives `unsaved: none` |
| S6 | pass: `mode learn` refused with error 200 at `global.default_mode`, "learn mode is for one boot only"; nothing changed |
| S7 | pass: `mode hid` gives next hid and default hid (unsaved global, restart pending); `mode switch --one-boot` gives next switch "for one boot", default hid, flag one-boot; revert gives next xinput, default xinput. `restart-pending` stays set after the revert, as documented |
| S8 | not run (optional) |

## Rumble speed (for the next round)

Build: the profile's `rumble_speed` (field 15, 0–100, not set: 50)
([as built](m3-plan.md#as-built-the-rumble-speed-after-round-20);
configuration §7.1 "The rumble speed"; [decisions](decisions.md),
2026-10-28). A wire change: one new profile field. The storage is not
changed. Size (RP2040, release, against main 0f2676b): `.text` +652 B,
`.rodata` +16 B, `.bss` +8 B.

XInput, P1 (slot 0), Effect Pressed. `fftest /dev/input/eventN` as in
round 20: effect 4 is about 128 on the left motor for 5 s, effect 5
about 192 on the right. Every `set` uses `--no-save`; the last step
reverts. Make sure that the gamepadii session is not in a live test.
The rates below are from the formula (configuration §7.1); the eye
cannot count above about 10 a second, so "faster" and "a flicker" are
the checks there.

| Step | What to do | What to expect |
|---|---|---|
| S1. The default is faster | `cargo run -q -p padctl -- set profile 0 rumble_leds=blink-off:rate --no-save` (`rumble_speed` not set: 50); `fftest` effect 4, then 5 | effect 4 about 14 blinks a second, effect 5 about 17: clearly faster than round 20's R2 (about 8 and 10). The other half black |
| S2. Speed 0, round 20's rate | `... set profile 0 rumble_speed=0 --no-save`; effect 4, then 5 | as round 20's R2 `blink-off:rate`: about 8 and 10 a second |
| S3. Speed 100 | `... set profile 0 rumble_speed=100 --no-save`; effect 4, then 5 | about 20 and 25 a second: a fast flicker, each blink still dark (not a steady dim) |
| S4. Depth only | `... set profile 0 rumble_leds=blink-off:depth rumble_speed=N --no-save` for N 0, 50, 100; effect 4 each | the same rate for effects 4 and 5 at one speed: about 8, 14 and 20 a second |
| S5. The fast effects | `... set profile 0 rumble_leds=fast:ripple rumble_speed=N --no-save` for N 0, 50, 100; effect 4 each. Then `fast:chase` and `fast:rainbow` at 50 and 100 | ripple: rings from key after key, about 4 a second at 0 (round 20's), 7 at 50, 10 at 100, each ring faster. chase at 50: about 17 keys a second; at 100 about 25. rainbow: one cycle in about 1.1 s at 50, 0.8 s at 100 |
| S6. Read back and revert | `cargo run -q -p padctl -- get profile 0`; then `cargo run -q -p padctl -- revert` | `get`: `rumble_speed 100  set (default 50)` (the last value). After the revert: `rumble_leds blink-off  default`, `rumble_speed 50  default`, unsaved none |
| S7. Out of range | `... set profile 0 rumble_speed=101 --no-save` | refused before it sends: "the rumble speed is 0 to 100"; nothing changes |

## Sega and Neo Geo colour sets (for the next round)

Build: five new colour sets, codes 29 to 33
([M3 plan](m3-plan.md#console-colour-sets); [decisions](decisions.md),
2026-10-28). A wire change: new `ColourSet` codes only. The storage
is not changed. Size (RP2040, release, against main 22a2a4b): `.text`
+248 B, `.rodata` +56 B, `.bss` +0 B.

Changed after the owner's look on b9b6a17 (2026-10-28): Black Six (31)
is retired, so G4 is removed; Clear Purple, Glacier and Clear Pink are
clear shells (a faint colour, a bright glow under a press), checked in
G9 to G11. A wire change: code 31 retired only. Size (RP2040, release,
against main bb8b165): `.text` +112 B, `.rodata` −676 B, `.bss` +0 B.

The factory profile, Effect Static (a press changes nothing), then
Pressed for S6. The S16 by row: top B3 B4 R1 L1, bottom B1 B2 R2 L2.
"The rest" is the D-pad keys and the stick keys. The colours are a
first guess: note each one that looks wrong on the LEDs (too dark, the
wrong hue, two colours that look the same).

| Step | What to do | What to expect |
|---|---|---|
| G1. The list | menu (Fn held 3 s), LEDs, the Colours row; Right past Jewels | after Jewels: Arcade Four, Red Trio, Violet Six, Pastels, then From profile. No Black Six. The page's font does not change |
| G2. Arcade Four | stop on Arcade Four | B3 red, B4 green (top); B1 yellow, B2 blue (bottom); R1, L1, R2, L2 and the rest a dim grey, not off |
| G3. Red Trio | stop on Red Trio | B1, B2, R2 red; the rest a dim grey |
| G4. (removed) | Black Six is retired (owner, 2026-10-28: "the black six color has no difference at all") | — |
| G5. Violet Six | stop on Violet Six | B1, B2, R2, B3, B4, R1 violet (blue-purple); L1, L2 and the rest a mid grey |
| G6. Pastels | stop on Pastels | B1 green, B2 yellow, R2 blue; B3, B4, R1 light grey; L1, L2 pink; the rest a white-grey, a little darker than B3 |
| G7. Pressed | Effect Pressed; press B1 and R2 on each of the four sets | the pressed key a lighter tint of its colour (red to pink, violet to lavender) |
| G8. Back | Back | the lights return to the settings before |
| G9. Grape and Clear Purple | Effect Pressed, brightness 67 %; stop on Grape, then Clear Purple; press B1 on each | Grape: every key a saturated deep purple; B1 a lighter purple. Clear Purple: every key a faint grey-violet, dimmer and greyer than Grape; B1 a bright, near-white violet glow. The two sets clearly differ |
| G10. Glacier and Clear Pink | the same on Glacier, then Clear Pink | Glacier: a faint grey-blue, a white-blue glow. Clear Pink: a faint grey-pink, a white-pink glow. Blue against pink: they differ |
| G11. The ring | Effect Ripple on Clear Purple; press B1 | the ring is the bright glow over the faint keys |

### Flash of b9b6a17 (2026-10-28, end of round 20)

The default UF2 of main: zen at 10 %, `rumble_speed`, and the Sega and
Neo Geo colour sets. The saved settings, the five profiles and the two
presets read back the same. The global `led_effect ripple:50` from the
T1 steps was not saved, so the flash dropped it (`from-profile`, as
saved). Unsaved none. Not tested on the pad yet: the rumble speed
steps and the steps G1–G8 of the new colour sets.

## Menu lists (for the next round)

Build: value lists, groups and pages in the OLED menu (owner,
2026-10-28; screen [§6.8.3](design/screen.md#683-the-fn-keys-layers-the-menu-and-the-status-marks),
the key table; [decisions](decisions.md), 2026-10-28). No wire
change; the storage is not changed. Size (RP2040, release, against
main 62a6357): `.text` +3 008 B, `.rodata` −628 B, `.bss` +0 B. The
largest core 1 frame of the screen, `screen::Main::draw`, is 4 428 B
(+32 B).

The theme list as a font picker (V18; owner, 2026-10-28 on 846204e):
each name in its theme's bar font, four lines. Size (RP2040, release,
against main 6cefb8e): `.text` +184 B, `.rodata` +24 B, `.bss` +0 B.
`screen::Main::draw` is 4 404 B (−24 B).

The S16 by row: top B3 B4 R1 L1, bottom B1 B2 R2 L2. A is B1. Open the
menu with Fn held 3 s. Nothing here saves: Home at the end of each
step leaves the settings as they were. Make sure that the gamepadii
session is not in a live test.

| Step | What to do | What to expect |
|---|---|---|
| V1. The effect list | LEDs; on the Effect row press B1 | a full-screen list titled `Effect`: From profile, Pressed, Static, Rainbow, Chase, Ripple. The current value is checked and framed. A scroll mark at the right when the list is longer than five lines |
| V2. The preview follows | Down to Rainbow, then to Chase | the LEDs show each effect as the frame moves; the check stays on the value from before |
| V3. Pick | B1 on Chase | back to the LEDs page, the Effect row reads `Chase`; the LEDs run Chase. Not kept yet: Home now drops it |
| V4. Back drops | B1 again, Down twice, then B2 | back to the row with `Chase` (the value from before the list); the LEDs return to Chase. Do the same with Back (S1) and L3: the same |
| V5. Start in a list | B1, Down, Start | back to the row with the next effect (Start picks, as B1); the page stays open |
| V6. The colours list | Down to the Colours row; B1 | the list titled `Colours`: From profile, Default, then each colour set. The font does not change as the frame moves |
| V7. Page down | R2, R2, R2, R2 | the frame and the window move five lines at each press, the LEDs follow; at the last colour (Pastels) R2 does nothing more |
| V8. Page up | L2 until the top | five lines up each press; at From profile L2 does nothing more. Up at the top wraps to Pastels |
| V9. The theme list | Back, Home; menu again, Theme; B1 on the Theme row | the list titled `Theme`, every theme, the current one checked. Each name is in its theme's bar font (see V18) |
| V10. Theme pick and keep | Down to another theme; B1; Start | B1: back to the Theme page in that theme. Start: kept in RAM (the unsaved floppy); the main screen uses it after Home |
| V11. Rows with no list | Theme page, Down to the Bar row; B1 | B1 confirms the page as before (back to the list of entries); no list opens. The same on LEDs' Brightness row and on Turbo |
| V12. Groups | open LEDs; R1 several times | Zen, Theme, Default mode, BOOTSEL, Profiles, Input mode, SOCD, D-pad, Turbo, LEDs, around. Save is skipped. L1 goes back the same way |
| V13. Groups drop | LEDs, Right on Effect (another effect), then R1 | the Zen page; the LEDs return to the setting from before (not kept). Back: the list of entries with Zen selected |
| V14. Groups from a list | LEDs, B1, Down, then L1 | the list closes with no change, then the Turbo page shows |
| V15. Groups on the list | on the list of entries, L1 and R1 | nothing |
| V16. Pages on the lists | on the list of entries, R2, R2, L2; then Profiles, R2 | the list: five entries down, then to BOOTSEL (the end), then up five. Profiles: P6 framed, P6–P10 shown |
| V17. Every theme | for each theme (Theme page, Start, Home), open the three value lists once | each list fits the screen; DOS and Commodore show it in their 8 px font or in Tiny8, the same font at every line. In the theme list each name keeps its own font |
| V18. The font picker | Theme page; B1 on the Theme row; Down through every theme, then R2 and L2 | each name in its theme's bar font (Mac, DOS, Unix, Modern A, Modern B, Commodore, Tiny8, Arcade); four lines show. The lines, the title bar and the check do not move or change while the frame moves; only the window scrolls. R2 and L2 move four lines. B1 picks: the Theme page shows in that theme |

### Flash of 846204e (2026-10-28, end of the day)

The default UF2 of main: Black Six retired, the clear shells, and the
menu's value lists (B1), groups (L1/R1) and pages (L2/R2). The owner's
unsaved global `led_effect rainbow` and `led_colours four-colours` were
dropped (owner's choice). The saved global settings, the five profiles
and the presets "Silk" and "Summit" read back the same. Unsaved none.

To test next: "Rumble speed (for the next round)", "Sega and Neo Geo
colour sets" (G1–G11) and "Menu lists" (V1–V18).

### Colour sets and menu lists: results (2026-10-29, build f08626d)

| Steps | Result |
|---|---|
| Sega and Neo Geo colour sets, the clear shells (G1–G11) | pass: "the color sets are good now" |
| Menu lists (V1–V18) | pass: "the menu lists are good" |
| Rumble speed | not run: the menu has no place for it yet. The owner asked for a Rumble page (2026-10-29): built, see below |

The owner also asked for a warning mark under 20 % brightness: from
there the colours use only the basic RGB and lose fidelity. Zen keeps
its low level without the mark.

## Rumble page and the dim warning (for the next round)

Build: the dim warning and the menu's Rumble page (owner, 2026-10-29,
after f08626d; configuration
[§7.4](design/configuration.md#74-hotkeys-and-the-fn-key) "As built
(2026-10-29)", screen
[§6.8.3](design/screen.md#683-the-fn-keys-layers-the-menu-and-the-status-marks);
[decisions](decisions.md), 2026-10-29). No wire change; the storage is
not changed. Size (RP2040, release, against main 77574ce): `.text`
+3 444 B, `.rodata` −20 B, `.data` +16 B, `.bss` +16 B. The largest
core 1 frame of the screen, `screen::Main::draw`, is 4 916 B (+512 B:
the Rumble page's 26 style names for its font); the config service's
task frame is 2 988 B (−40 B). Limit 16 384 B.

The S16 by row: top B3 B4 R1 L1, bottom B1 B2 R2 L2. A is B1. Open
the menu with Fn held 3 s. P1 (slot 0), XInput, the factory
`rumble_leds` (blink off) unless a step says other. Only K1 changes
the RAM config; nothing saves. Make sure that the gamepadii session is
not in a live test. Flashes of about 3 to 30 a second can trouble
photosensitive eyes.

| Step | What to do | What to expect |
|---|---|---|
| D1. The warning on the page | menu, LEDs, Down to Brightness; Left step by step from 67 % to off, then Right to 30 % | a small triangle with a "!" before `15%`, `10%`, `7%` and `1%`; none at `off`, `20%`, `30%` and up. The labels and the font do not move when the mark comes and goes. Back |
| D2. The warning in the banner | Fn + Start (quick settings); R2 (Bright−) until 15 %, then L2 (Bright+) to 20 % | the banner `LED brightness` with the triangle before `15%` (and before 10, 7, 1 on the way down); `20%` and `off` with no mark. Then put the brightness back with L2 or Home (not kept: nothing saves) |
| D3. Not in zen | keep the brightness at 15 % (as D2, then Fn tap to zen) | the zen screen has no mark; the LEDs at the zen level. Tap again twice for normal |
| D4. Every theme | for each theme: LEDs page at 15 % | the triangle fits before the percent in every theme; DOS and Commodore keep one font on the page |
| R1. The entry | menu, the list; Down to Rumble | `Rumble` after `LEDs`, before `Zen`, with a vibrate icon (a body with a zigzag on each side); the value `Blink off` where the values fit |
| R2. The group | LEDs page; R1, then L1 | R1: the Rumble page. L1: the LEDs page again. From Rumble, R1 goes to Zen |
| R3. The page and the preview | open Rumble | three rows: `Style ◀ Blink off ▶`, `Blink by ◀ Both ▶`, `Speed 50` over ten cells (five lit); the bottom line `Start keep · Back`. The LEDs blink at once, off and on, about 17 a second (a 75 % rumble at speed 50), with no game |
| R4. The styles | on Style, Right step by step through the list | the LEDs follow each style: Blink dim (full and a quarter), Blink colour (the lights and teal), Blink Four Colours … Blink Pastels (the lights and that set), Fast Rainbow, Fast Chase, Fast Ripple (an earthquake ripple), Off (no change), Dim (the lights dim), Colour (all teal). The font of the page does not change |
| R5. Blink by | Style `Blink off`; Down to Blink by; Right (Rate), Right (Depth) | the row reads Rate, then Depth; the blink rate changes a little (a fixed preview strength). On Style `Off`, `Dim`, `Colour` or a fast effect, the row reads `-` and Down goes past it to Speed |
| R6. The speed | Down to Speed; Right to 100, then Left to 0 | the number in steps of 10, the cells follow; at 100 the blink is about 25 a second, at 0 about 10. Right at 100 and Left at 0 do nothing more. A held Right repeats |
| R7. The style list | Up to Style; B1 | a full-screen list titled `Style`, 26 lines, `Blink off` checked and framed; Down moves and the LEDs follow; R2 and L2 move five lines; B2 closes it with `Blink off` again and changes nothing: no unsaved floppy (a pick with B1 keeps at once: see K1) |
| R8. Back drops | change a row with Left/Right (not with a list pick); Back | the list of entries; the LEDs return to the normal effect (no blink); no unsaved floppy |
| K1. Keep | Rumble page: Style `Blink Lavender` (B1, Down to it, B1), Blink by `Rate`, Speed `80`; Start | the B1 pick keeps the style at once (2026-10-29): the unsaved floppy shows when the list closes. Start: the list of entries, the floppy still shows; the LEDs stop blinking (no rumble now). `mise run pad:get-profile 0`: `rumble_leds` the blink set Lavender by rate, `rumble_speed 80  set` |
| K2. The real rumble | XInput on Linux; `fftest /dev/input/eventN` (the pad's event device), effect 4 (about 128 on one motor for 5 s) | the LEDs blink between the lights and Lavender's colours, at about the rate of R6 at 80 for a weaker rumble; it stops with the effect |
| K3. A mode with no rumble | restart in HID (B3 held at plug-in); menu, Rumble | the bottom line reads `Rumble: XInput only`; the rows work, the preview blinks, Start keeps (the floppy). Back to XInput after (plug in with B2 held, or nothing held) |
| K4. Drop it | `cargo run -q -p padctl -- revert`, or plug out and in (nothing was saved) | `pad:get-profile 0`: `rumble_leds blink-off  default`, `rumble_speed 50  default`; unsaved none |

## A list pick keeps (for the next round)

Build: a pick in a value list keeps the picked value at once (owner,
2026-10-29, in the round on 0a4f0cb; screen
[§6.8.3](design/screen.md#683-the-fn-keys-layers-the-menu-and-the-status-marks),
configuration [§7.4](design/configuration.md#74-hotkeys-and-the-fn-key);
[decisions](decisions.md), 2026-10-29). Only the picked row is kept:
the page's other Left/Right changes stay a preview until Start. No wire
change; the storage is not changed.

The S16 by row: top B3 B4 R1 L1, bottom B1 B2 R2 L2. A is B1. Open the
menu with Fn held 3 s. Start from nothing unsaved (no floppy). Each
step changes the RAM config only; nothing saves. Make sure that the
gamepadii session is not in a live test.

| Step | What to do | What to expect |
|---|---|---|
| P1. LEDs: a pick keeps | LEDs; on Effect press B1, Down to another effect, B1 | back to the Effect row with that effect; the unsaved floppy shows at once; the LEDs run that effect |
| P2. LEDs: B keeps the pick | B2 | the list of entries; the floppy stays; the LEDs keep the picked effect. Open LEDs again: the Effect row shows it |
| P3. LEDs: only the picked row | Down to Brightness, Left twice; Up to Colours, B1, Down, B1; then B2 | after the pick the LEDs show the new colours at the lower brightness (the preview). After B2: the new colours stay, the brightness returns to the value from before |
| P4. LEDs: B in a list | Colours row; B1, Down twice, B2 | the list closes with the colours from before; nothing more changes |
| P5. LEDs: the same value | Effect row; B1, then B1 on the checked line | the list closes; no new change (the effect of P1 stays) |
| P6. Rumble: a style pick keeps | Rumble; Up to Speed, Right three times to `80`; Down to Style; B1, Down to `Blink dim`, B1 | back to Style `Blink dim`; the LEDs blink dim at speed 80 (the preview of the page) |
| P7. Rumble: B keeps the style only | B2 | the list of entries. `mise run pad:get-profile 0`: `rumble_leds` blink dim by both, `rumble_speed 50` (the speed was not kept) |
| P8. Theme: a pick keeps | Theme; B1 on the Theme row, Down to another theme, B1 | the Theme page in that theme at once; the floppy shows |
| P9. Theme: B keeps it | B2, then Home | the main screen in the picked theme |
| P10. Drop it all | `cargo run -q -p padctl -- revert`, or plug out and in | the effect, the colours, the rumble style and the theme from before; unsaved none |

## Rumble effects and colours (for the next round)

Build: the rumble effect and its colour as two choices, four new
effects, the pad's choice lists (owner, 2026-10-29; configuration
[§7.1](design/configuration.md#71-schema) "As built (2026-10-29): the
rumble effects and the colours" and
[§7.4](design/configuration.md#74-hotkeys-and-the-fn-key), screen
[§6.8.3](design/screen.md#683-the-fn-keys-layers-the-menu-and-the-status-marks),
control channel
[§8.10](design/control-channel.md#810-the-m2-message-set-joint-session-draft-2026-10-26);
[decisions](decisions.md), 2026-10-29). **A wire change**: profile
field 16 `rumble`, field 12 read only, message 21 `ListChoices`,
capability 14, Hello fields 18 and 19. Size (RP2040, release): `.text`
289 296 B, `.rodata` 54 692 B, `.data` 2 768 B, `.bss` 91 996 B. The
largest core 1 frames: the lights task 6 660 B, `screen::Main::draw`
4 500 B, the config service 3 044 B (limit 16 384 B). The new effects
do a few hashes and one blend for each key (integer math): about
0.1 ms a frame on the RP2040 by count; Earthquake adds about that to
the fast ripple (875 µs at its worst in round 20). T1 measures it.

The S16 by row: top B3 B4 R1 L1, bottom B1 B2 R2 L2. A is B1. Open the
menu with Fn held 3 s. P1 (slot 0), XInput. Make sure that the
gamepadii session is not in a live test. Flashes of about 3 to 30 a
second can trouble photosensitive eyes: Lightning and the blinks
flash.

Before the flash: `mise run pad:get-profile 0` on the old firmware.
Write down `rumble_leds` and `rumble_speed` (O1 needs them). For the
effects with the real rumble: `fftest /dev/input/eventN` (the pad's
event device in XInput), effect 4 (about 128 on one motor for 5 s). For a
known strength: `python3 tools/rumble.py /dev/input/eventN STRONG
[WEAK]` (percent of the heavy and the light motor; the lights use the
stronger one).

| Step | What to do | What to expect |
|---|---|---|
| O1. The old value | flash; `mise run pad:get-profile 0` | `rumble_effect`, `rumble_colour` and `rumble_blink_by` in place of `rumble_leds`, mapped: blink off is `blink` `own`; blink dim is `blink-dim`; a blink colour is `blink` with the colour (`teal` for `#40C0B0`); a blink to a colour set is `blink` with the nearest solid colour (Lavender: `purple`); fast Ripple is `earthquake`. `rumble_speed` as before. The menu's Rumble line shows the effect's name |
| C1. The choice lists | `cargo run -q -p padctl -- choices rumble-effects`, then `choices rumble-colours`, then `choices 9` | 11 effects with codes 0–10, keys (`off` … `glacier-melt`) and names; what each uses (`blink`: colour, blink_by, speed; `fire`: speed); `lightning` with own colour white. 11 colours, `teal #40C0B0` first. Kind 9: `none (the pad does not have this kind)` |
| C2. A code the pad does not know | `cargo run -q -p padctl -- set profile 0 rumble_effect=99 --no-save` | refused before a change: `207`, at `profile[0].rumble.effect`; `get profile 0` unchanged |
| M1. The page | menu, Rumble | three rows: `Effect ◀ Blink ▶`, `Colour ◀ None ▶`, `Speed 50` (or the values of O1); the LEDs preview at once. The labels' font does not change in any later step |
| M2. The effect list | on Effect, B1 | a list titled `Effect`, 13 lines: Off, Dim, Colour, Blink, Blink rate, Blink depth, Blink dim, Fast rainbow, Fast chase, Earthquake, Lightning, Fire, Glacier melt; the current one checked. Down moves and the LEDs follow. B2 closes it with no change |
| M3. The Colour row | Effect `Blink`; Down to Colour; Right step by step | `None` (the blink goes dark), Teal, White, Red, Orange, Yellow, Green, Cyan, Blue, Indigo, Purple, Pink; the blink goes to each colour. On Effect `Fire`, `Glacier melt`, `Dim` or a fast effect, the row reads `-` and Down goes past it to Speed. On `Colour` and `Lightning` the first entry reads `Default` (teal, white) |
| M4. Lightning | Effect `Lightning`, Colour `Default` | dark keys; short white flashes on a band of keys, at random places and times, never even; about 3 a second in the preview. Colour `Red`: red flashes |
| M5. Fire | Effect `Fire` | the lowest keys (B1 B2 R2 L2 and the bottom of the plate) red and orange, the top keys darker; a flicker that moves, never a jump |
| M6. Glacier melt | Effect `Glacier melt` | all keys pale ice blue; white drips run down from the top keys to the bottom, about one at a time, at random columns |
| M7. Earthquake | Effect `Earthquake` | the fast ripple (white rings) and a shake: the rows go darker by turns, fast; never fully off |
| M8. Keep | Effect `Lightning` (Left/Right), Colour `Red`, Speed `80`; Start | the list of entries; the unsaved floppy. `mise run pad:get-profile 0`: `rumble_effect lightning  set`, `rumble_colour red  set`, `rumble_speed 80  set` |
| M9. A pick keeps one row | Rumble; Down to Colour; B1, Down to `Teal`, B1; then Up to Effect, Right once; B2 | after the B1 pick: the floppy, and `get profile 0` shows `rumble_colour teal` with the effect of M8. After B2: the effect of M8 stays (the Right was a preview) |
| R1. Strength, Lightning | effect Lightning (M8); `fftest`, effect 4 | flashes while the effect lasts, more often than the preview at 75 % would give at speed 80 for a full rumble; none after it stops |
| R2. Strength, Fire | `padctl set profile 0 rumble_effect=fire --no-save`; `fftest` effect 4, then effect 5 if it has a stronger one | a flame from the bottom; a stronger rumble burns higher and brighter (yellow at the base) |
| R3. Strength, Glacier and Earthquake | as R2 with `glacier-melt`, then `earthquake`; for each, `python3 tools/rumble.py /dev/input/eventN 15`, then `python3 tools/rumble.py /dev/input/eventN 100` (the heavy motor at 15 % and at 100 %, 3 s each). Do not use fftest's effects 4 and 5 here: effect 5 is the light motor at 75 %, so for the lights it is stronger than effect 4 | Glacier: drips run faster with a stronger rumble. Earthquake at 15 %: a light tremor, slow dim rings and almost no shake. At 100 %: a violent quake, fast white rings and a deep shake of the rows. The two are clearly different at a glance |
| R4. Speed | `padctl set profile 0 rumble_effect=fire rumble_speed=0 --no-save`, preview in the menu; then `rumble_speed=100` | at 0 the flicker is slow; at 100 fast. The same for Glacier and Lightning |
| T1. Frame time (optional) | flash `pad-rp-rp2040-m1-lights-time.uf2`; Rumble page open (the preview) on each new effect for 10 s | the profile bar's `LED <a>/<b>us`: `a` under 1 000 for Lightning, Fire and Glacier; Earthquake under 2 000 |
| K1. Drop it | `cargo run -q -p padctl -- revert`, or plug out and in | the values of O1 again; unsaved none |

### Rumble effects and colours, and the list pick: results (2026-10-29, build 52b3fe3)

The pad came back after the flash with the same settings, profiles and
presets (only the counters started again).

| Step | Result |
|---|---|
| O1. The old value | pass: P2's fast ripple read as `earthquake`; P3 kept its blink colour #3C78FF; the others `blink` |
| M1–M7. The page and the effects | pass |
| M8. Keep | pass on the second try (Lightning, Red, 80; profile slot 0 unsaved). On the first try the owner had changed more and saved, so the read-back showed other values: not a fault |
| M9. A pick keeps one row | pass: the colour Teal kept, the effect stayed Lightning |
| R1. Lightning, real rumble | pass |
| R2. Fire, strong and weak | pass |
| R3. Glacier melt | pass |
| R3. Earthquake | **fail: "similar"** at 15 % and 100 % (`tools/rumble.py`). The strength set only the shake depth; the fast ripple looks the same at every strength. Fixed after the round: the strength now also sets the ripple's speed and the rings' light, and the shake is deeper (not linear, up to 220 of 255). **Pass on 6cef3da**: "much better now!" |
| R4. Speed (Fire, 0 and 100) | pass |
| P1, P2, P8, P9. A list pick keeps | pass |
| K1. Drop it | `padctl revert`: done |

fftest is not a strength test for the lights: its effect 4 is the heavy
motor at 50 %, its effect 5 the light motor at 75 %, and the lights use
the stronger motor. `tools/rumble.py` plays an exact strength.

P1's saved rumble is blink, orange, by depth, speed 100: the owner
saved it during M8's first try.

## The game slot through a mode restart (for the next round)

Build: the restart hand-off carries the game slot (builder,
2026-10-29; configuration
[§7.4](design/configuration.md#74-hotkeys-and-the-fn-key) "As built
(2026-10-29): the game slot through a restart";
[decisions](decisions.md), 2026-10-29). No wire change; the storage is
not changed. The hand-off record is version 2: a restart from the old
firmware into this one gives no hand-off (a flash goes through BOOTSEL,
so this does not occur in a round). Size (RP2040, release, against
main cc4c3e5): `.text` +872 B, `.rodata` +32 B, `.data` 0, `.bss`
+200 B, `.handoff` 1 764 B (+600 B; the region is 1 792 B now). The
config service's task frame is 3 268 B (+224 B); limit 16 384 B.

P1 (slot 0) is the active profile, XInput, nothing unsaved. Make sure
that the gamepadii session is not in a live test. `padctl` is
`cargo run -q -p padctl --`. Pick a stored slot for G1 whose SOCD
differs from P1's (`padctl get profile N`), so the screen shows the
change. Nothing in this section saves; the default mode that G3 picks
is unsaved, and G6 drops it.

| Step | What to do | What to expect |
|---|---|---|
| G1. Put a game slot | `padctl game put profile N` (N: the slot picked above, 0-based) | `applied (… bytes, game hash …): the game slot runs`; the fields of slot N; `status: game-slot flag on`. The OLED shows the PC banner `applied`, and the SOCD of slot N in the profile bar. P1's name stays on the screen (the game slot has no name) |
| G2. Status | `padctl status` | `flags` has `game-slot`; `unsaved` none (the game slot is never saved) |
| G3. A restart in the menu | menu (Fn held 3 s), Input mode; Down to HID, B1 | the pad leaves the bus and comes back as `1209:0001` (HID). `padctl status`: mode HID, `game-slot` in `flags`, the global section unsaved (the picked default mode). `padctl game get`: the same fields as in G1. The OLED: the SOCD of slot N, as before the restart, and the unsaved floppy |
| G4. A restart from the PC | `padctl mode xinput --one-boot`, then `padctl restart` | back as `045e:028e` (XInput); `padctl status`: `game-slot` still in `flags`; `padctl game get`: the same fields. The keys work as the game slot maps them (the same buttons in each mode) |
| G5. Clear it | `padctl game clear` | `game slot cleared`; `status: game-slot flag off`; the OLED shows the banner `game slot off` and P1's SOCD again |
| G6. A plug-out clears it | `padctl game put profile N` again; then plug the pad out and in (no key held) | after the plug-in: `padctl status` has no `game-slot`; `padctl game get`: `game slot: not set`. The mode is the saved default (XInput), and nothing is unsaved |

Not in the round (the host tests cover them, `pad-rp/host-tests/tests/handoff.rs` and `game_restart.rs`): a game slot whose `mode`
asks for another mode (no restart, no loop); a game slot that names an
unsaved LED preset (the restart drops it); a version-1 record and a bad
CRC (refused).

## Profile key colours (for the next round)

Build: a profile's own key colours, profile field 17 (builder,
2026-10-29; configuration
[§7.1](design/configuration.md#71-schema) "As built (2026-10-29): a
profile's own key colours"; [decisions](decisions.md), 2026-10-29). A
wire change: a profile is now at most 1024 B, and the hand-off region
is 2816 B. A flash goes through BOOTSEL, so no old hand-off record
meets the new firmware.

P1 (slot 0) is the active profile, XInput, effect `Pressed`, the
default colours, brightness 67 %, nothing unsaved. Make sure that the
gamepadii session is not in a live test. `padctl` is
`cargo run -q -p padctl --`. Nothing in this section saves
(`--no-save`); K8 reverts.

| Step | What to do | What to expect |
|---|---|---|
| K1. Set the colours | `padctl set profile 0 "key_colours=default:#203040,#FFFFFF/-1;b1:#FF2020/1,-/-2;b2:off" --no-save` | `applied`; `get profile 0` shows `key_colours` with the same text, set. The unsaved floppy shows |
| K2. Rest | look at the keys | every key a dim blue-grey (`#203040`); B1 red, a little brighter (70 %); B2 dark |
| K3. Pressed | press and hold each of B3, B1, B2 | B3 white, a little darker (60 %: one step down from 67); B1 white, darker (50 %: its own two steps, the default entry's white); B2 white at 60 % (the default entry's pressed part: a press lights an off key) |
| K4. An unlisted key | `padctl set profile 0 "key_colours=b1:#FF2020" --no-save` | B1 red; every other key the idle blue of the default colours, white under a press: field 14's colours, no step |
| K5. Over field 14 | `padctl set profile 0 led_colours=jewels "key_colours=b1:off" --no-save` | the Jewels colours, B1 dark at rest; a press on B1 shows a tint of black (grey), the Jewels press look |
| K6. The steps at the ends | `padctl set profile 0 "key_colours=default:#FFFFFF/3,#FFFFFF/-3" --no-save`, then brightness to 90 % (brightness keys), then to 7 % | at 90 %: keys at 100 %; a press at 60 %. At 7 %: keys at 20 %, a press at 1 % (the faintest glow, not off) |
| K7. Zen | brightness back to 67 %; Fn tap (zen) | every key at the zen level (10 %): the +3 step does not apply; a press as bright as a key at rest. Fn tap twice more: off, then normal |
| K8. The game slot | `padctl set profile 1 "key_colours=default:off;b1:#FF2020;b2:#2020FF" --no-save --new` if slot 1 is empty (else without `--new`); `padctl game put profile 1` | only B1 (red) and B2 (blue) are lit; `padctl game get` shows `key_colours`. A restart in HID (menu, Input mode) keeps it. `padctl game clear`: P1's colours again. Then `padctl revert` (or a plug-out) drops the unsaved edits |
| K9. The global setting | menu, LEDs, Colours: `Default` (do not save), with the game slot cleared and K1's colours on P1 | the default colours on every key: the global "colours for every profile" hides field 17. `From profile`: K1's colours again |

Not in the round (the host tests cover them): a step out of range and a
key not on the model (refused, `203` and `201`, with the path
`profile[n].key_colours.1.3[4]`); the encoding (golden
`profile-key-colours-s16.cbor`); the largest record (905 B, 24 keys).

## Results: the game slot and key colours by padctl (2026-10-30, build 8fbcde6)

The owner was away and gave the OK to flash and test ("Dont worry about
losing settings"). Only padctl checked these steps. The steps that need
eyes on the LEDs, the OLED, the menu or a plug-out wait for the owner.
Before and after the round, `get global` and `get profile 0..3` are the
same. The pad ends in XInput with nothing unsaved.

| Step | Result |
|---|---|
| Flash 8fbcde6 | pass: the settings are the same after the flash |
| G1. Put a game slot | pass (profile 1): `status: game-slot flag on` |
| G2. Status | pass: `flags 8 (game-slot)`, `unsaved none` |
| G3. A restart in the menu | waits for the owner |
| G4. A restart from the PC | pass, in HID (the pad was in XInput): back as `1209:0001`, `game-slot` in `flags`, the same game slot fields |
| G5. Clear it | pass: `game slot cleared`, `flags 0` |
| G6. A plug-out clears it | waits for the owner |
| K1. Set the colours | pass for the read-back: `applied (145 bytes)`, the same text in `get profile 0`, `unsaved: profile slots 0`. The OLED floppy waits for the owner |
| K1b. A step of 4 | pass: padctl refuses it before the pad (`a brightness step is -3 to 3`) |
| K2 to K9 | wait for the owner (the LEDs) |

The refusal of a key that is not on the model (201) cannot occur on
the S16: all 21 key names are on it. The host tests cover it.

## Results: the game slot and key colours with the owner (2026-10-30, build 81d2a81)

The owner looked at the pad; padctl set each step in RAM only. Global
brightness was set to 67 % in RAM for the steps (the saved level is 10 %).

| Step | Result |
|---|---|
| K2. Rest | pass |
| K3. Pressed | pass on the second try. With K1's steps (B3 one step down to 60 %, B1 two steps down to 50 %), the owner saw no difference. With the ends (-3 against +3) the difference is clear. One step in the middle of the ladder is hard to see on white |
| K4. An unlisted key | pass |
| K5. Over field 14 | pass: "yes, great" |
| K6. The steps at the ends | pass at 90 % and at 7 % |
| K7. Zen | pass |
| K8. The game slot | pass: only B1 and B2 lit, also after the restart in HID |
| G3. A restart in the menu | pass: back as `1209:0001`, the game slot and its key colours kept, the floppy shown. The unsaved edit of a slot that is not active (slot 1) is dropped, as designed (the overlay does not survive a restart, control channel §) |
| K9. The global setting | pass |
| G6. A plug-out clears it | pass: XInput, no game slot, nothing unsaved; every setting as before the round |

M3's hardware steps are all done.

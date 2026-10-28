---
title: "M3 plan"
weight: 4
---

The plan for M3, **Feedback** ([roadmap](roadmap.md)). Draft,
2026-10-28. The owner decided proposals 1, 3 and 5 the same day;
part F waits. Nothing is built yet.

## Where we are (2026-10-28)

- M2 is done. The schema has the LED theme since M2 part H: the
  effect codes, the custom presets (sections `0x30`–`0x3F`), the
  profile's `leds`, the global `leds` and `led_fallback`, and
  `resolve_leds`. The channel has `ClearLedPreset` and
  `ListLedPresets`.
- The firmware runs only `Pressed` (`LedEffect::implemented`). The
  lights task (`pad-rp/src/lights.rs`) has the M1 colours, the Caps
  Lock colour and red for rumble in it.
- Already built in M2, so not in M3: the brightness quick functions
  (`BrightnessDown`, `BrightnessUp`, `LedEffectCycle`), the LEDs entry
  of the menu (its effect list grows by itself with `implemented`),
  the turbo marks on the OLED.

## Goal and exit test

The lights show the profile's theme and the pad's state. The OLED main
screen is the finished M3 screen. The C++ firmware is no longer needed
for anything on the S16.

Exit test, on the S16:

1. Each built-in effect and one custom preset from gamepadii run on the
   S16. A profile switch changes the lights to the profile's theme.
2. A held turbo key blinks its LED at the turbo rate.
3. Rumble from a host shows on the LEDs as the profile asks.
4. The input loop time and the report rate are the same as in M2 with
   every effect (the lights run on core 1 only). The lights frame takes
   less than 2 ms on core 1 (to measure).
5. The owner uses the S16 for one week with no return to the C++
   firmware. *(Proposal: replaces "the C++ fork leaves the S16", which
   is already true.)*

## What M3 builds

| # | Part | Where | Depends on |
|---|---|---|---|
| A | **The LED composer.** A new `no_std` crate, `pad-lights`, with no hardware types. Input: the model's keys (positions and LED indexes), the pressed keys, the time in ms, the resolved choice (a built-in effect or a preset), the brightness. Output: one RGB value per LED. Integer math only (the RP2040 has no FPU). Host tests with golden frames. | `crates/pad-lights` (new) | – |
| B | **The effects.** `Pressed` (as M1), `Static`, `Rainbow`, `Chase`, `Ripple`, and the console colour sets ([below](#console-colour-sets)), `Four Colours` and `Symbols` among them. A custom preset runs its animation over its own colours, with its speed and its pressed colour. `LedEffect::implemented` becomes true for each one when it is built. | `pad-lights`, `pad-config` | A |
| C | **The firmware side.** The lights task calls `pad-lights`. Core 1 keeps the resolved choice and a copy of the active preset in a static; it resolves again after a profile switch, an `Apply` or a preset write. The frame time is measured on the S16. | `pad-rp/src/lights.rs` | A, B |
| D | **Turbo blink.** A held turbo key blinks its LED at the turbo rate, in phase with the reports: the LED is off while the report has the key's off half (`snapshot` `held` against `out`). | `pad-lights`, `pad-rp` | C |
| E | **Rumble as light.** A new profile field (a wire change, see below). The lights take the rumble level from the snapshot. | `pad-config`, `pad-proto`, `pad-lights`, padctl | C |
| F | **The polished main screen.** To define with the owner (see below). | `pad-screen` | – |

**As built, part E's schema and wire part (wave 1, 2026-10-28).** The
profile's field 12, `rumble_leds` (`pad_config::RumbleLeds`): `[0]`
off, `[1]` dim (the default, unset), `[2, rgb]` a colour.
`DEFAULT_RUMBLE_COLOUR` is `0x40C0B0`. The colour is **required** in
`[2, rgb]`: each value then has one encoding, so the profile hash is
stable, and the resolved type keeps no hidden default. The teal is the
colour that a host (gamepadii, the OLED menu) offers first. An unknown
code reads as "not set" and the channel lists it as ignored. Unset at
`Dim` in the full record too, so the factory record and its hash do
not change. Done: the schema, resolve, merge, the sparse save, the
CDDL, `known_fields` and the ignored list, a hand-written fixture
(`profile-rumble-colour-s16.cbor`), and design §7.1. padctl has no
profile `get`/`set`, so it has no command for the field. The lights
side waits for wave 2.

## Proposals for the owner

1. **Decided (owner, 2026-10-28). The colour sets follow the logical
   button.** A colour set colours a key by the button it gives in the
   active profile (south, east, west, north, …), not by its place. A
   remapped key keeps the colour of its button. The other keys get the
   set's body colour ([below](#console-colour-sets)).
2. **Built-in `Static`** has no colours of its own. Proposal: every key
   in the idle colour of `Pressed` (blue). A user who wants colours per
   key makes a custom preset.
3. **Decided (owner, 2026-10-28). `Rainbow` and `Chase` follow the key
   positions**, not the LED order: the rainbow moves from left to right across the model's `x`,
   and the chase goes in the order of the keys' positions. The S16's
   LED chain order then does not show.
4. **`Ripple`**: a press starts a ring at the key's position. The ring
   grows at a fixed speed (the preset's speed) and a key lights while
   the ring passes it. The key-to-key distances come from the model
   once, at a model load, into a table (16 × 16 values for the S16).
5. **Decided (owner, 2026-10-28). Rumble as light**, a profile field
   `rumble_leds`:
   - `off`: the lights ignore rumble;
   - `dim` (default): the LEDs go darker as the rumble gets stronger,
     to off at full rumble;
   - `colour`: the LEDs go to a colour, its strength from the rumble
     level. The default is a soft teal, `0x40C0B0` (owner,
     2026-10-28: not red, which hurts the eyes; teal, not indigo,
     because indigo is near the idle blue of `Pressed`).

   "Another effect" from the roadmap is left out: a short rumble is
   too short to see an effect start. The input modes with no rumble
   (HID, keyboard) never set it. This is a wire change: the schema,
   the CDDL, `known_fields`, padctl's `set`, a fixture, and gamepadii.
6. **The Caps Lock colour** (keyboard mode) stays, as a mark over any
   effect: the key that gives Caps Lock in the profile shows green.
   *(Today the whole idle colour turns green.)*
7. **The polished main screen** (decide later, owner 2026-10-28): the
   roadmap says "Haute42 layout, status row". The owner says what is still wrong or missing on the
   M2 screen; that list becomes part F.

## Console colour sets

The owner asked for colour sets inspired by classic consoles
(2026-10-28). Each set is a built-in effect with a code from 16 up
(`LedEffect`, the colour-set range). The names are neutral: no console,
brand or marketing names. The inspiration is in the code comments only.

A set has two kinds:

- **Shell**: one colour on every key, as a console's case. A pressed
  key shows a lighter tint of it.
- **Full**: a body colour, and a colour for some logical buttons (the
  face buttons, the shoulders, Start). A pressed key shows a lighter
  tint of its own colour.

One console can give a set of each kind. The values below are a first
guess: check each one against photos of the console on the S16's LEDs
(the WS2812s show a colour differently from a screen). A translucent
case shows best as a tinted body with a bright pressed colour.

| Name (proposal) | Kind | Inspiration | Colours |
|---|---|---|---|
| Lavender | Full | the SNES (North America) | body light grey; south and east dark purple; north and west lavender |
| Grape | Shell | the SNES (North America) | purple |
| Four Colours (code 16) | Full | the Super Famicom and the PAL SNES | body light grey; east red, south yellow, north blue, west green |
| Symbols (code 17) | Full | the PlayStation | body grey; north green, east red, south blue, west pink |
| Clear Purple | Shell | the translucent purple GBA | translucent purple |
| Glacier | Shell | the translucent light blue GBA | ice blue |
| Clear Pink | Shell | the translucent pink GBA | pink |
| Pocket | Full | the first Game Boy's screen | body darkest green; face buttons and Start light green |
| Brick | Full | the NES | body grey; face buttons red; Start and Select black (dark) |
| Primary | Full | the N64 | body grey; south blue, west green, the right stick's keys yellow, Start red |
| Big Green | Full | the GameCube | body indigo; south green, west red, north and east light grey |
| Cube | Shell | the GameCube | indigo |
| Jewels | Full | the Xbox 360 | body white; south green, east red, west blue, north yellow |

The owner picks the list for M3; the others wait. Each set is one
small table in `pad-lights` (a body colour and up to eight button
colours, about 30 bytes), so the flash cost is small.

## Order

1. The owner decides proposals 2 and 6 (or accepts them as written).
2. **Wave 1, host only:** A and B (one builder), E's schema and wire
   part (with the wire-change checklist). No hardware.
3. **Wave 2, firmware:** C and D, then E's firmware side. One
   hardware round for the effects and the turbo blink, one for rumble
   (on Windows or Linux with a game or `fftest`).
4. **Wave 3:** F, then the exit test.

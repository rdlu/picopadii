---
title: "M3 plan"
weight: 21
---

The plan for M3, **Feedback** ([roadmap](roadmap.md)). Draft,
2026-10-28. The owner decided proposals 1, 3 and 5 the same day;
part F waits. Wave 1 built parts A and B on the host
([as built](#as-built-wave-1-parts-a-and-b)). Wave 2 put them in the
firmware with parts C, D and E
([as built](#as-built-wave-2-parts-c-d-and-e)); the hardware round is
[round 18](m3-rounds.md#round-18-the-lights-run-pad-lights). After it,
the effect and the colours became two choices, rumble blinks, and
Ripple got cheaper
([as built](#as-built-the-effect-and-the-colours-after-round-18);
[round 20](m3-rounds.md#round-20-the-effect-and-the-colours-rumble-blinks-ripples-frame-time)).

## Where we are (2026-10-28)

- M2 is done. The schema has the LED theme since M2 part H: the
  effect codes, the custom presets (sections `0x30`–`0x3F`), the
  profile's `leds`, the global `leds` and `led_fallback`, and
  `resolve_leds`. The channel has `ClearLedPreset` and
  `ListLedPresets`.
- Before wave 2, the firmware ran only `Pressed`. The lights task
  (`pad-rp/src/lights.rs`) had the M1 colours, the Caps Lock colour
  and red for rumble in it.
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
   **Closed 2026-10-29:** the owner: "the main screen looks quite good
   actually. we fixed things along the way." Part F has no work left.

## Console colour sets

The owner asked for colour sets inspired by classic consoles
(2026-10-28). Each set is a built-in effect with a code from 16 up
(`LedEffect`, the colour-set range). The names are neutral: no console,
brand or marketing names. The inspiration is in the code comments only.

A set has three kinds:

- **Shell**: one colour on every key, as a console's case. A pressed
  key shows a lighter tint of it.
- **Clear** (a clear shell, owner 2026-10-28): a faint tint of the
  colour on every key (dim, low saturation), and a bright, whiter
  glow of the colour under a pressed key, as light through a
  translucent case. The `Ripple` ring is the glow too.
- **Full**: a body colour, and a colour for some logical buttons (the
  face buttons, the shoulders, Start). A pressed key shows a lighter
  tint of its own colour.

One console can give a set of each kind. The values below are a first
guess: check each one against photos of the console on the S16's LEDs
(the WS2812s show a colour differently from a screen). A translucent
case shows best as a tinted body with a bright pressed colour.

| Name | Code | Kind | Inspiration | Colours (first guess, `0xRRGGBB`) |
|---|---|---|---|---|
| Four Colours | 16 | Full | the Super Famicom and the PAL SNES | body light grey `606060`; east red `FF0000`, south yellow `FFC000`, north blue `0000FF`, west green `00C000` |
| Symbols | 17 | Full | the PlayStation | body grey `404040`; north green `00FF60`, east red `FF2020`, south blue `4060FF`, west pink `FF60C0` |
| Lavender | 18 | Full | the SNES (North America) | body light grey `606060`; south (B) and east (A) dark purple `501490`; north (X) and west (Y) lavender `B48CFF` |
| Grape | 19 | Shell | the SNES (North America) | purple `6A0DAD` |
| Clear Purple | 20 | Clear | the translucent purple GBA | faint grey-violet `584078`; glow white-violet `E0C8FF` (was a shell, `7020C0`) |
| Glacier | 21 | Clear | the translucent light blue GBA | faint grey-blue `386078`; glow white-blue `C8F0FF` (was a shell, `60C0FF`) |
| Clear Pink | 22 | Clear | the translucent pink GBA | faint grey-pink `784058`; glow white-pink `FFC8E0` (was a shell, `FF4080`) |
| Dot Matrix | 23 | Full | the first Game Boy's screen | body darkest green `0F380F`; face buttons and Start light green `9BBC0F` |
| Brick | 24 | Full | the NES | body grey `505050`; face buttons red `E00000`; Start and Select dark `000000` |
| Primary | 25 | Full | the N64 | body grey `505050`; south blue `0030FF`, west green `00B000`, Start red `FF0000`; the right stick's keys yellow when the profile map has stick actions |
| Big Green | 26 | Full | the GameCube | body indigo `2A1B6E`; south green `00D040`, west red `FF2020`, north and east light grey `A0A0A0` |
| Indigo | 27 | Shell | the GameCube | indigo `4030A0` |
| Jewels | 28 | Full | the Xbox 360 | body white `808080`; south green `00FF00`, east red `FF0000`, west blue `0040FF`, north yellow `FFC000` |
| Arcade Four | 29 | Full | the Neo Geo (AES pad, MVS panel): A red, B yellow, C green, D blue | body black, dim grey `303030`; A west red `FF0000`, B south yellow `FFC000`, C north green `00C000`, D east blue `0030FF` |
| Red Trio | 30 | Full | the first Japanese Mega Drive pad: red letters on A B C, a blue Start | body black, dim grey `303030`; A south, B east, C R2 red `E00000`; Start blue `0030FF` |
| ~~Black Six~~ | 31, retired | — | the black six-button pads (Mega Drive, Genesis, the black Saturn) | removed (owner, 2026-10-28, on b9b6a17: "the black six color has no difference at all, maybe it should be removed"). Its white `C0C0C0`, grey `606060` and body `303030` looked the same on the WS2812s. Code 31 is never reused; a stored 31 reads as not set |
| Violet Six | 32 | Full | the first grey Japanese Saturn pad: blue-violet buttons | body grey `505050`; A B C X Y Z and Start violet `5028E0` |
| Pastels | 33 | Full | the white Japanese Saturn pad | body white `707070`; A south green `00C040`, B east yellow `FFC000`, C R2 blue `0060FF`; X Y Z (west, north, R1) light grey `B0B0B0`; L and R (L1, L2) and Start pink `FF60A0` |

**The Sega and Neo Geo sets** (owner, 2026-10-28, round 20: "we
forgot to add themes for 3 and 6 main buttons (Sega) and Neo Geo").
Codes 29 to 33; 31 (Black Six) is retired, so four sets stay. The logical buttons of each pad's letters:

- **A B C, X Y Z** (Sega): A south, B east, C R2; X west, Y north,
  Z R1. On the factory map that is the pad's two rows: B1 B2 R2 under
  B3 B4 R1. The all-button pads with a Sega layout print the labels
  there, and the Mega Drive Mini's USB pad mode reads them so. The
  Saturn's L and R are on L1 and L2, the two keys left over.
- **A B C D** (Neo Geo): A west, B south, C north, D east, as the
  NEOGEO mini's pad (a diamond: A left, B bottom, C top, D right) and
  its USB pad mode. On the factory map: B3 A, B4 C on top; B1 B, B2 D
  below, the usual layout for the four-button fighting games on an
  eight-button stick. One row (A B C D across B3 B4 R1 L1) was the
  other choice; a user who wants it maps the row to west, south,
  north, east, and the colours follow.

One set for each pad that looks different. The Genesis and the
European three-button pads (black buttons) and the black Saturn pad
have no own set. `Black Six` stood for them with lit buttons, but
its whites and greys looked the same on the LEDs, so the owner
removed it (2026-10-28). A black body is a dim grey `303030`, because black reads
as off. Start has no LED on the S16, so Start's colour shows on other
models only.

The owner wants every set in M3 (2026-10-28). Each set is one small
table in `pad-lights` (`sets.rs`, `colour_set`: a body colour and a few
button colours; Pastels has the most, nine), so the flash cost is small. Two names differ from
the first proposal, because they are parts of product names: `Pocket`
is `Dot Matrix`, `Cube` is `Indigo`.

## As built (wave 1, parts A and B)

The crate `crates/pad-lights` (2026-10-28). Host tests:
`crates/pad-lights/tests/frames.rs`, golden frames from each rule.

- **The API.** `Layout::new(&model)` once per model; `Theme::new(&layout,
  choice, &pin_map)` once per LED choice; `compose(&layout, &theme,
  &ripples, &input) -> [Rgb8; N]` each frame; `Ripples::update(pressed,
  now_ms)` before each frame. Architecture §6.5 has the parts.
- **The input** (`Input`, `#[non_exhaustive]`, made with `Input::new`):
  the time in ms, the pressed keys, the Caps Lock keys, the keys forced
  off, the brightness. Part D sets `off` for a turbo key's off half.
  Part E adds a rumble field; the callers do not change.
- **The brightness**: every colour is full scale, and the frame showed
  `v × level / 100` (until 2026-10-28; now a curve, see "As built, the
  brightness" below). `Pressed` kept the M1 colours at the default 37 %:
  idle `000041` gives `(0, 0, 24)`; white gives `(94, 94, 94)`, M1 gave
  `(96, 96, 96)`.
- **The built-in animations** run at the default speed (50 %):
  - `Pressed`: idle blue, white under a pressed key.
  - `Static`: every key idle blue; a press changes nothing (proposal 2,
    `builtin::STATIC`).
  - `Rainbow`: red, yellow, green, cyan, blue, magenta, blended. The
    palette spans the plate once by x and moves right, one whole palette
    each `200 000 / speed` ms (4 s).
  - `Chase`: the keys with an LED, by x then y. The head is blue
    `0000FF`, the other keys a quarter of it. One key each `10 000 /
    speed` ms (200 ms).
  - `Ripple`: idle blue; a press starts a white ring at the key. The
    radius grows `speed × 2 / 25` tenths of a mm per ms (0.4 m/s); a
    key lights while its centre is within one large key diameter of the
    ring.
  - Only `Pressed` changes a pressed key; the others show a press by
    their own rule (or not at all). This is easy to change in
    `Theme::builtin`.
- **A colour set** is still. Each key takes the colour of the first
  button of the set that its pin-map action has; a direction or no
  action gets the body. A pressed key shows its tint: each channel
  halfway to 255.
- **A custom preset** runs its animation over its own colours (a key it
  does not name is dark), at its own speed (0: still). Its pressed
  colour shows under a pressed key and is the ripple ring; not set:
  white under a pressed key for `Pressed`, nothing for the others, and
  a white ring. `Rainbow` over a preset blends the named keys' colours
  in x order. `Chase` shows the head in its own colour, the others at
  a quarter.
- **The Caps Lock mark** (proposal 6): the keys in `Input::caps` show
  green `00C000` over any effect (`CAPS_MARK`). The firmware finds the
  key that gives Caps Lock (part C).
- **Sizes.** `Layout` about 2.4 KB, `Theme` about 0.6 KB: statics on
  the pad. The firmware does not link `pad-lights` yet.
- **The menu.** Every effect is `implemented`, so the OLED menu's LED
  entry lists all 18 (and "From profile"). Until part C, the lights
  task still runs `Pressed` for each of them.

## As built (wave 2, parts C, D and E)

The firmware side (2026-10-28). Hardware round:
[round 18](m3-rounds.md#round-18-the-lights-run-pad-lights).

- **Part C, the lights task** (`pad-rp/src/lights.rs`, architecture
  §6.5). The `Layout` is made once at the task's start (the model is
  the build's); the `Theme` again when the config service hands over a
  new `LightsConfig`. Both, the ripples and each key's action are in
  one static (about 4 KB of bss). The config service resolves the
  choice after each wake (`lights_input::led_choice`, the running
  profile: the game slot's when it is set) and compares the choice,
  the custom preset's hash (the slot index has it), the running pin
  map and `rumble_leds` with the last ones. Only on a change does it
  read the preset (the overlay first, `Service::load_preset`). It does
  this once before the slot index is built (a custom preset then shows
  the fallback for that time) and once after. A preset that does not
  resolve runs `Pressed` (and logs a warning on the probe).
- **The menu.** The LEDs entry previews the effect too
  (`Layer::preview_leds`), not only the brightness. The `M3` mark is
  gone: every effect runs. A custom preset set by gamepadii stays a
  choice after "From profile".
- **`LedEffectCycle`** (the quick settings' Up key, `Efx`, and the
  shift layer's action) steps the global LED setting through the
  menu's list, around, in RAM (the unsaved icon), with the banner
  "LED effect / Rainbow". Before, it only said "Pressed only".
- **The brightness** is the global setting or the menu's preview, and
  the zen mode's level or off (`zen::Calm::led_level`). Since
  2026-10-28 zen is a fixed 1 %, not a tenth (see "As built, the
  brightness" below).
- **The Caps Lock mark** (proposal 6 as written): the keys that send
  Caps Lock (`0x39`) in keyboard mode, by the keyboard identity's
  keymap. The default keymap has no Caps Lock key, so today no key
  shows the mark. M2 turned the whole idle colour green; that is gone.
  A keymap in the profile (not yet in the schema) would make it show.
- **Part D, the turbo blink** (`KeyActions::turbo_off`): a pressed
  turbo key whose button (or direction) is in the snapshot's `held`
  and not in its `out` is forced off. A button that a second key gives
  too stays in `out`, so the turbo key stays lit (as the host sees
  it). While a turbo key is held the lights make a frame each 8 ms in
  place of 25 ms: each half of a turbo period at 30/s (16.7 ms) shows
  in two frames or more.
- **Part E, rumble as light** (`pad-lights`): `Input` has `rumble` (0
  to 255, the stronger motor) and `rumble_leds`. After the Caps Lock
  mark: `Dim` makes each channel `v × (255 − r) / 255` (off at 255);
  `Colour(c)` makes it `(v × (255 − r) + c × r) / 255` (all `c` at
  255). Then the keys forced off, then the brightness. Golden frames
  in `crates/pad-lights/tests/frames.rs`. The red for rumble is gone.
- **The frame time** (exit test 4): the input and `compose`, in µs,
  the most in the last second and since boot. The `lights-time` build
  (`pad-rp-rp2040-m1-lights-time.uf2`) shows `LED 640/910us` (the
  last second / since boot) on the OLED's
  profile bar in place of the profile name. No wire change: the
  channel does not carry it.
- **Tests.** `pad-lights`: rumble frames (no rumble, off, dim, colour,
  over the mark, under a key forced off), `fade` and `mix`.
  `pad-rp/host-tests/tests/lights.rs`: the choice with the preview,
  the turbo off keys (a button, a direction, a button that two keys
  give, no map), the keys that send a key, the rumble level.
  `layer.rs`: the effect key's cycle. `menu.rs`: the effect preview.
- **For gamepadii.** No wire change: no field, code or fixture. The
  shared crates are unchanged except `pad-lights`, which gamepadii
  does not copy.

## As built (the brightness, after round 18)

The owner's three changes from round 18 (2026-10-28; configuration
§7.4 "The brightness"). No wire change: no field and no code. The
factory default changes, so two golden fixtures change (below).

- **The curve** (`crates/pad-lights/src/brightness.rs`): the brightness
  stage of `compose` puts the percent through a CIE L* table (101
  `u16` entries, the share of the light out of 65 535) and rounds each
  channel to the nearest value. 10 % is 1.1 % of the light. The
  colour channels get no curve. A lit key stays lit: when all three
  channels round to 0, the strongest channel shows 1.
- **The steps** (`layer::BRIGHTNESS_STEPS`, `step_brightness`): 0, 1,
  7, 10, 15, 20, 30, 40, 50, 60, 70, 80, 90, 100, for the quick
  settings' keys and the menu's row. 2, 3 and 5 are not steps: with
  8-bit channels they look the same as 1.
- **Zen** (`zen::ZEN_LED_LEVEL`): a fixed 10 % (1 % at first; owner,
  2026-10-28), never more than the setting.
- **The default** (`pad_config::DEFAULT_LED_BRIGHTNESS`): 67, not 37.
  67 % perceived is 37 % of the light, so `Pressed` shows the idle blue
  24 and the white 93 (94 before). Re-blessed: `factory-global-s16.cbor`
  and `global-zen-tap-off-s16.cbor` (one byte each: field 5, 37 to 67).
  A global record written with every field (before round 9) keeps its
  37, which is now darker.
- **Tests.** `pad-lights`: the curve rises, levels from the CIE formula,
  a lit key stays lit; the golden frames at 67, 10 and 1 %.
  `host-tests`: the steps up and down (from values off the list too),
  the menu's row, zen at 1 %.
- **For gamepadii.** The default of `led_brightness` is 67 (it shows
  defaults), and the field's meaning is "perceived brightness": a
  brightness slider can say so. Copy the new `pad-config` (the default
  and the two fixtures).

## As built (the effect and the colours, after round 18)

The owner's decisions from round 18 (2026-10-28): the effect and the
colours are two choices, a custom preset is colours only, rumble
blinks, and Ripple's frame time is fixed. The wire and the rules are in
configuration §7.1 ("As built, the effect and the colours" and "Rumble
blinks"); the builder's choices are in [decisions](decisions.md).
Hardware round:
[round 20](m3-rounds.md#round-20-the-effect-and-the-colours-rumble-blinks-ripples-frame-time).

- **pad-config.** `LedEffect` has the five effects (codes 0–4);
  `ColourSet` has the 13 sets (16–28); `EffectSpeed` is `[effect,
  speed]`; `LedColours` is the default colours, a set or a preset.
  New fields: profile 13 and 14, global 15 to 18. The old fields
  (`leds::old`: `OldLedRef`, `OldLedSetting`) decode with the same
  look; nothing writes them but an old preset's effect
  (`EffectChoice::OfPreset`). `resolve_leds` gives a `LedChoice` (the
  effect and the colours, each resolved on its own). `LedPreset` is
  `name`, `colours`, `pressed`, and `old_effect` (read only).
  `RumbleLeds` has eight shapes (`leds::rumble`); unset is blink off.
- **pad-proto.** The CDDL, `known_fields` (global 0–18, profile 0–14),
  the ignored list's coded fields, the re-exports (`EffectSpeed`,
  `ColourSet`, `LedColours` in place of `LedRef`, `LedSetting`).
- **pad-lights.** A `Look` (the effect and speed, the `Colours`, the
  rumble setting) makes the `Theme`: each key's colour, pressed colour
  and brightest colour, and the `Rainbow` palette from the colours.
  `Motion` replaces `Ripples`: at most 8 rings (`MAX_RINGS`), a ring
  goes when it has passed every key (`Layout::reach`), and the blink's
  phase. `compose` has one radius per ring, no division per key, and
  the rumble blinks and fast effects.
- **Why Ripple took 2 ms at rest** (round 18 T1). `Ripples` kept a ring
  for each key for 60 s. Each frame, for each key, it went through
  every ring and computed the ring's radius with a `u32` division. The
  firmware does not turn on embassy-rp's `intrinsics` (the SIO
  divider), so each division is a software routine of about 100
  cycles or more. A ring at rest never lit a key, so the loop never
  stopped early: 16 keys × 16 rings = 256 divisions a frame, with the
  rest of the loop, about 2 ms at 125 MHz from flash. Now the radius is
  once per ring (at most 8), and a ring past the plate goes, so at rest
  there is no ring work.
- **pad-rp.** `LightsConfig` carries the effect (an old preset effect
  read), the colours, the colours' preset, the pin map and
  `rumble_leds`. The config service reads up to two presets: the
  colours' one and the one whose old effect runs. The menu's LEDs page
  has three rows (effect, colours, brightness; `menu::effect_choices`,
  `colour_choices`); the effect keeps the setting's speed. `Efx` steps
  the global effect; `Col-` and `Col+` (until now "not yet") step the
  global colours. A blink or a fast effect gives a frame each 8 ms.
- **pad-screen.** `draw_leds_page` takes the value rows (`ValueRow`)
  and the brightness: three rows. Its font is the first in which every
  choice of every row fits, and the three rows fit under the bar; a
  test checks every theme with every choice.
- **padctl.** `set global` `led_effect`, `led_colours`,
  `effect_fallback`, `colours_fallback`; `set profile` `led_effect`,
  `led_colours`, `rumble_leds` (the blink and fast shapes); `preset put`
  has no effect or speed (`effect=default` drops an old one). An edit
  of an effect drops an old field and keeps its colours.
- **Tests.** pad-config: the codes, the old values' look, the owner's
  old global, the golden split fields, the blink shapes, the sparse
  save. pad-lights: every effect with the default colours as before,
  effects with sets and presets, the blinks (rate, depth, both; dim,
  colour, set), the fast effects, the ring cap and a pad at rest with
  no ring. host-tests: the choice and the preview, the three rows, the
  speed kept, the colour keys. padctl: the value parsing, the golden
  records sent, an old preset field.
- **For gamepadii.** A wire change. Copy `pad-config` and `pad-proto`
  (the new types and fields, the changed fixtures). See the builder's
  report for the list.

## As built (the rumble speed, after round 20)

The owner's input from round 20 R2 and R3 (2026-10-28): the blinks and
the fast effects are too slow. A profile setting scales both. The wire
and the rates are in configuration §7.1 ("The rumble speed"); the
builder's choices are in [decisions](decisions.md). Hardware steps:
[rumble speed](m3-rounds.md#rumble-speed-for-the-next-round).

- **pad-config.** The profile's field 15 `rumble_speed` (`u8`, 0–100,
  not set: `DEFAULT_RUMBLE_SPEED`, 50; over 100 refused). `Profile`
  has `rumble_speed`. `leds::rumble::blink_rates(by, speed)` gives the
  band in thousandths of a blink a second (4–12 at 0, 7–21 at 50,
  10–30 at 100; `Depth` the middle); `fast_effect_speed(speed)` gives
  100 + 1.5 × speed (100 to 250). The constants `MIN_BLINK_RATE`,
  `MAX_BLINK_RATE`, `FIXED_BLINK_RATE` and `FAST_EFFECT_SPEED` are
  gone; `BLINK_RATES_AT_0`, `BLINK_RATES_AT_100`, `FAST_SPEED_AT_0`
  and `FAST_SPEED_AT_100` replace them.
- **pad-proto.** The CDDL rule `rumble-speed` and its comment;
  `known_fields` profile 0–15.
- **pad-lights.** `Look` and `Theme` have `rumble_speed`. The blink
  takes its rates from `blink_rates`; a fast effect runs at
  `fast_effect_speed`; a fast Ripple starts a ring each
  `rumble_ring_ms(speed)` (250 ms × 100 / speed).
- **pad-rp.** `LightsConfig` and the config service's `LightsKey`
  carry the profile's `rumble_speed`, so a change makes a new theme.
  The frame time during a blink stays 8 ms: the fastest blink (30/s)
  has two frames or more in each half.
- **padctl.** `get profile` shows `rumble_speed`; `set profile`
  takes `rumble_speed=0-100|default`.
- **Tests.** pad-config: the bytes of field 15, the default not
  encoded (the factory hash unchanged), the range, the merge, the rates
  and the fast speeds by hand, the golden fixture
  `profile-rumble-speed-s16.cbor` (new, by hand). pad-proto: the CDDL
  rule, `known_fields`. pad-lights: the blink timing at 0 (round 18's
  tests), 50 and 100, a weak rumble at 100, a speed over 100, the fast
  chase at 0, 50 and 100, the ring period. padctl: the parsing and the
  `get profile` lines.
- **Size** (RP2040, release, against main 0f2676b): `.text` +652 B,
  `.rodata` +16 B, `.bss` +8 B.
- **For gamepadii.** A wire change: copy `pad-config` and `pad-proto`.
  The new field 15, its range and default; the removed constants; the
  new fixture. A host shows the rumble speed next to `rumble_leds`,
  with the note on flashes.

## Order

1. The owner decides proposals 2 and 6 (or accepts them as written).
2. **Wave 1, host only:** A and B (one builder), E's schema and wire
   part (with the wire-change checklist). No hardware.
3. **Wave 2, firmware:** C and D, then E's firmware side. One
   hardware round for the effects and the turbo blink, one for rumble
   (on Windows or Linux with a game or `fftest`).
4. **Wave 3:** F, then the exit test.

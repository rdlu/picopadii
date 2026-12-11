---
title: "Configuration"
weight: 7
---

## 7. Configuration

**The field reference is `crates/padii-config/FIELDS.md`**: each
section's fields, types, ranges, defaults and codes. This page holds
the design and its history. Where it and the code disagree, the code
is correct (decisions, 2026-10-29).

### 7.1 Schema

A Rust struct tree, derived from today's `Config` but cleaned:

- no deprecated fields, no migration booleans, no "zapped on write"
  PS4 private key fields in the exported form
- one `schema_version: u16` at the top
- `model_id`: the model of this pad (§6.7); the board's default model
  until the user chooses one
- profiles as a list of up to 16 slots (decided 2026-10-25). A profile
  is about 300–600 bytes of CBOR, so 16 use less than 10 KB of the
  storage. The profile-cycle hotkey goes only through the slots marked
  enabled; the OLED menu can choose any slot. gamepadii decides how many
  slots it fills. The RAM-only game slot is in addition to the 16.
- the lights, layouts and splash as references to board presets when
  they are unchanged, and as full data only when the user changed them
  (this keeps a typical config under 4 KB)
- per-identity sections only for the identities we build

**As built (M2 part A, `crates/padii-config`, 2026-10-26).** The config is
a set of sections, each one CBOR map on its own, so a change rewrites
one small record. Every field is optional on the wire; field 0 of each
record is the schema version that wrote it (`SCHEMA_VERSION = 1`).

| Section | Storage key | Record | Fields (index) | Largest |
|---|---|---|---|---|
| Model | `0x01` | `ModelRecord` | `model_id` (1), a model ID of the board, e.g. `haute42-s16`; unset: the board's default model | 40 B |
| Global | `0x02` | `GlobalRecord` | `default_profile` (1), `theme` (2, the theme's settings ID), `inverted_bar` (3), `sidebar` (4; both unset: the theme's own), `led_brightness` (5, % of the perceived brightness, default 67; 37 before 2026-10-28, with the same light), `fn_hold_ms` (6, 500–10 000, default 3000; 5000 before 2026-10-26, and a saved record keeps its value), `keep_layer_open` (7), `quick` (8, key → quick function; a `Favorite` entry is valid and ignored by the firmware since round 9), `default_mode` (9), `boot_keys` (10, key → mode), `leds` (11, old: the LED setting before round 18, read only), `led_fallback` (12, old, read only), `turbo_rate` (13, 2–30 presses per second, default 10), `zen_tap` (14, default on), `led_effect` (15, the effect and its speed for every profile; unset: each profile's own), `led_colours` (16, the colours for every profile; unset: each profile's own), `effect_fallback` (17, the effect of a profile that names none, default `Pressed` at 50), `colours_fallback` (18, the colours of a profile that names none, default the default colours), `name` (19, the pad's name, at most 24 bytes of UTF-8; unset or empty: the default name) | 512 B |
| Profile *n* meta | `0x20 + n` | `ProfileMetaRecord` | `name` (1, at most 16 bytes of UTF-8; longer is refused), `enabled` (2, in the cycle) | 32 B |
| Profile *n* | `0x10 + n` | `ProfileRecord` | `map` (1, key → action), `socd` (2), `dpad_mode` (3), `four_way` (4), `invert_x` (5), `invert_y` (6), `fn_tap` (7), `shift` (8, Fn + key → action), `mode` (9, the input mode at plug-in; unset: the global default, §7.4), `leds` (10, old: the LED choice before round 18, read only), `turbo` (11, the turbo keys; unset: none), `rumble_leds` (12, old: the lights under rumble before 2026-10-29, read only, mapped to 16), `led_effect` (13, the effect and its speed; unset: the global fallback), `led_colours` (14, the colours; unset: the global fallback), `rumble_speed` (15, 0–100 %, how fast the rumble effects go; unset: 50), `rumble` (16, the rumble effect, its colour and `BlinkBy`, a record of numbered parts; unset: Blink, no colour, both), `key_colours` (17, the profile's own key colours over 14; unset: none) | 1024 B (600 B before field 17) |
| Game slot | none (RAM only) | `ProfileRecord` | as a profile | 1024 B |
| Macros *n* | `0x40 + n` | `MacrosRecord` | `macros` (1, a list of macros, `null` for an empty index; §7.1.1) | 512 B |
| Game slot macros | none (RAM only) | `MacrosRecord` | as a slot's | 512 B |
| LED preset *n* | `0x30 + n` | `LedPresetRecord` | `name` (1, as a profile name), `colours` (2, key → `0xRRGGBB`; a key not named is dark), `effect` (3, old: unused since round 18, read only), `speed` (4, old, read only), `pressed` (5, the colour under a pressed key; unset: a tint of the key's colour) | 320 B |

- Slots *n* = 0–15. The name and the cycle flag are a section of their
  own: a rename or an enable is one small write (`SetProfileMeta`), and
  the profile hash (§8.10) is the CRC-32 of the profile section with
  every field set and no schema version (`Profile::content_hash`), so a
  rename does not change it.
- Keys are key IDs (§6.7). An action is `[code]` or `[code, arg]`:
  0 none, 1 button (the Linux names of §8.4, code = bit in `Buttons`:
  0 `south` … 13 `misc1`, 14 `c`, 15 `gripl`, 16 `gripr`), 2 D-pad
  (0 up, 1 down, 2 left, 3 right), 3 turbo. Limits: 32 keys in a map, 16 in the shift layer, 8 boot
  keys. The largest sections measure 270 B (profile) and 281 B
  (global); the factory ones are 100 B and 90 B.
- **Records and resolved types.** The records (all `Option`) are what
  goes to flash and over the channel. `resolve(&model)` checks a record
  against the model (each key on the model and named once, numbers in
  range, texts not too long) and lays it over the factory defaults: an
  unset field keeps the default, and a key map is laid over the default
  map key by key (`none` unmaps a key, and a key that an older record
  does not name keeps its default). The result is `Global`,
  `ProfileMeta` and `Profile`, with no `Option` left except "the theme's
  own"; `to_record()` gives the full record back. An error has a path:
  `profile[3].map[l3b]: key not on this model`.
- **Sparse saves** (round 9, 2026-10-26). A save writes
  `to_sparse_record()`: only the fields, and the map entries, that
  differ from what `resolve` lays the record over (the model's factory
  globals and profile; for a slot's meta, no name and in the cycle).
  Before, a save wrote every field, so a factory default changed later
  never reached a saved pad (round 9: the Fn hold stayed 5000 ms). This
  covers the pad's save (the save key, the menu's Save, the channel's
  `Save`) and the channel's writes to other slots (kept in RAM until a
  save). The `sparse` tests check, field by field and over 2000 random
  configs on the S16 and the S13, that the sparse record resolves to
  the same config. Unchanged: `GetSection` returns full records (a
  stored slot is resolved and sent full; a newer firmware's record or
  one that does not resolve goes out as stored); the profile hash is
  the full record's CRC, so a save does not change it; LED presets are
  written full (host data with fixed defaults; their list hash is the
  CRC of the stored bytes, the same as `SectionData.crc`); the restart
  hand-off carries full records (RAM only).
- **No migration.** A record written before round 9 keeps every field.
  A stored value equal to an old default is a setting like any other:
  the owner's S16 keeps `fn_hold_ms` 5000 (stored by the round 8 save)
  and the next save keeps it too, since 5000 differs from today's 3000.
  To get the new default, set the hold to 3000 (gamepadii) or reset the
  config; a save then leaves the field out.
- `Profile::to_runtime(&model)` gives the `PinMap` and `Settings` of the
  pipeline. The factory profile (`factory_default(&model)`) is the M1
  compiled profile; a host test proves that for the S16.
- In RAM: `Global` 176 B, `Profile` 192 B (M3 part E), `ProfileMeta` 32 B,
  `LedPreset` 304 B (the pipeline's `PinMap` is 384 B). Since
  2026-11-02, `Global` has the name too (a `String<24>`, 28 B more).
- **The pad's name** (owner, 2026-11-02; global field 19). The user
  names the pad from padctl (`set global name=...`) or gamepadii. A
  name is at most 24 bytes of UTF-8; a longer one is refused (`204`),
  never cut. An empty name is "not set": a save leaves the field out.
  The **effective name** is the set name, or else the **default
  name**: the model's name, a space and the **short serial**
  (`Haute42 S16 9AB9`). The short serial is four uppercase hex digits:
  the CRC-16/CCITT-FALSE of the 8 bytes of the flash unique ID
  (`Hello.board_uid`). Not the last bytes of the ID: the S16's ID is
  ASCII text (`C008856.`), so its last byte can be the same on every
  chip. A CRC-16 finds every burst of 16 bits or less, so two IDs that
  differ in one byte, or in two bytes side by side, always give two
  short serials. The RP2350 reads no unique ID: its short serial is
  always `313E`. One function, `padii_config::effective_name`, makes it
  for the firmware, padctl and gamepadii. The pad shows it in `Hello`
  (§8.10, field 20) at once after a rename, and on the boot splash
  (§6.8.1) and as the USB product string of its own identities (§8.6)
  from the next plug-in.

**The LED theme (M2 part H, `padii-config`'s `leds` module, 2026-10-26).**
Since round 18 the effect and the colours are two choices (below,
"As built, the effect and the colours"); this part is the M2 schema,
whose values still decode. Data only. The light engine is `padii-lights` (M3, architecture §6.5):
it has the rules and the colours of each effect.

| Built-in effect | Code | Kind | Since |
|---|---|---|---|
| `Pressed`: an idle colour, white under a pressed key (the M1 lights) | 0 | animation | M1 |
| `Static`: each key in its colour, still | 1 | animation | M3 |
| `Rainbow`: moves from left to right across the keys' x | 2 | animation | M3 |
| `Chase`: one key at a time, in the keys' position order | 3 | animation | M3 |
| `Ripple`: a press starts a ring that grows across the key positions | 4 | animation | M3 |
| `Four Colours` | 16 | colour set, full | M3 |
| `Symbols` | 17 | colour set, full | M3 |
| `Lavender` | 18 | colour set, full | M3 |
| `Grape` | 19 | colour set, shell | M3 |
| `Clear Purple` | 20 | colour set, clear | M3 |
| `Glacier` | 21 | colour set, clear | M3 |
| `Clear Pink` | 22 | colour set, clear | M3 |
| `Dot Matrix` | 23 | colour set, full | M3 |
| `Brick` | 24 | colour set, full | M3 |
| `Primary` | 25 | colour set, full | M3 |
| `Big Green` | 26 | colour set, full | M3 |
| `Indigo` | 27 | colour set, shell | M3 |
| `Jewels` | 28 | colour set, full | M3 |
| `Arcade Four` | 29 | colour set, full | M3 |
| `Red Trio` | 30 | colour set, full | M3 |
| (retired: `Black Six`) | 31 | none: reads as not set | M3, removed 2026-10-28 |
| `Violet Six` | 32 | colour set, full | M3 |
| `Pastels` | 33 | colour set, full | M3 |

- Codes 0–15 are animations (a custom preset runs one with its own
  colours), 16 and up built-in colour sets. A code is never reused; an
  unknown one reads as "not set". Retired: 31 (`Black Six`, owner
  2026-10-28). A stored or received 31 is an unknown code: the field
  reads as not set, its fallback applies, and a write lists the field
  as ignored. The names are neutral: the colour
  sets' console inspiration is in the code comments only.
- `LedRef` (a profile's `leds`, the global `led_fallback`): `[0,
  effect]` a built-in, `[1, slot]` a custom preset. `LedSetting` (the
  global `leds`): `[0]` from the profile, `[1, effect]` or `[2, slot]`
  for every profile. A slot over 15 is refused (`out of range`).
- `resolve_leds(global, profile, has_preset)`: the global setting when
  it is not "From profile", else the profile's own, else the fallback;
  a custom slot with no preset is skipped, and in the end `Pressed`.
  At run time a preset that is gone falls back; `Apply` refuses a
  config that names an empty slot (`check_presets`, error `NoPreset`,
  channel code 216).
- A preset's colours are checked against the model (each key on the
  model, once; at most 32; 24-bit colours); its effect must be an
  animation. Brightness stays global (`led_brightness`).
- Storage keys `0x30`–`0x3F` (presets) and `0x40`–`0x4F` (macros,
  2026-11-10): every schema key is below `0x50`, clear of the XSM3
  secret's `0x0100` and the storage test's `0xFFFE`. The largest preset measures 261 B
  (32 keys with 32-bit numbers), so it fits one `Put`. 16 full presets
  add about 4 KB to the storage.
- Fixtures: `led-preset-s16.cbor` and `profile-leds-s16.cbor` are new;
  `factory-global-s16.cbor` gained fields 11 and 12 (a full record has
  every field), and the bytes before them are kept as
  `global-s16-before-leds.cbor`, which still decodes to the same
  factory settings.

**As built (M3 part E, the schema, 2026-10-28): rumble as light.** The
profile's field 12, `rumble_leds` (`padii_config::RumbleLeds`), says what
the lights do while the host asks for rumble. Owner decisions of
2026-10-28. The lights side (`padii-lights`, the firmware) is wave 2.

| Value | CBOR | The lights |
|---|---|---|
| `Off` | `[0]` | ignore rumble |
| `Dim` (the default until round 18) | `[1]` | go darker as the rumble gets stronger, to off at full rumble |
| `Colour(rgb)` | `[2, rgb]` | go to the colour, its strength from the rumble level |

- The colour is required in `[2, rgb]`. A host offers
  `DEFAULT_RUMBLE_COLOUR`, a soft teal `0x40C0B0`, first. Not red:
  saturated red hurts the eyes. Not indigo: it is near the idle blue of
  `Pressed`. A required colour gives one encoding for each value, so
  the profile hash is stable, and the resolved type has no hidden
  default. `[2]` alone does not decode (the record is refused).
- An unknown code reads as "not set" (`codes::lenient`), and the
  channel lists it as ignored (`profile[n].rumble_leds`). A colour over
  24 bits is refused (`out of range`).
- Unset at the default (`Dim`), in the full record too: the factory
  profile's record and its hash are as before the field. A save writes
  it only when it differs from `Dim`.
- The input modes with no rumble (HID, keyboard) never set a level, so
  the field has no effect there.
- Sizes: the largest profile measures 345 B (8 B more); `Profile` in
  RAM is 192 B (8 B more).
- Fixture: `profile-rumble-colour-s16.cbor` is new, written by hand
  (the factory fixture with one entry more and `{12: [2, 0x40C0B0]}` at
  the end). The other fixtures and the factory profile's hash are
  unchanged.
- padctl gets and sets it (2026-10-28, for round 18):
  `padctl set profile 0 rumble_leds=colour` (the teal),
  `rumble_leds=colour:#RRGGBB`, `off`, `dim` or `default`. The same
  command sets the profile's `leds` (an effect or `custom:<slot>`), and
  `padctl preset put` writes a custom preset. gamepadii sets them too.

**As built (round 18, 2026-10-28): the effect and the colours.** The
owner's decision of 2026-10-28: the effect is how the lights move, the
colours are which colours they use, and any effect runs with any
colours. A custom preset is colours only.

| Type | CBOR | Values |
|---|---|---|
| `LedEffect` | a code | `Pressed` 0, `Static` 1, `Rainbow` 2, `Chase` 3, `Ripple` 4 (the codes of before; 5–15 free) |
| `EffectSpeed` | `[effect, speed]` | an effect and its speed, 0–100 % (50 is the old default) |
| `ColourSet` | a code | the 18 colour sets: `Four Colours` 16 to `Jewels` 28 (the codes of before), `Arcade Four` 29 to `Pastels` 33 (added after round 20) |
| `LedColours` | `[0]`, `[1, set]`, `[2, slot]` | the default colours (the idle blue `000041` and a white press), a colour set, a custom preset's colours |
| `BlinkBy` | a code | what the rumble strength changes in a blink: `Both` 0, `Rate` 1, `Depth` 2 |

- **The fields.** Profile 13 `led_effect` and 14 `led_colours`; global
  15 `led_effect` and 16 `led_colours` (unset: each profile's own), 17
  `effect_fallback` and 18 `colours_fallback`. Each resolves on its
  own (`resolve_leds`, `LedChoice`): the global value, else the
  profile's own (only when the global one is unset), else the
  fallback. A preset slot with no preset is skipped; in the end
  `Pressed` and the default colours. `Apply` refuses an empty slot
  (`check_presets`, `216`, at `led_effect` or `led_colours`).
- **The speed lives with the effect** (`[effect, speed]`), in the
  profile and in the global setting.
- **Only a moving effect uses its speed** (2026-11-03):
  `LedEffect::uses_speed` is true for `Rainbow`, `Chase` and `Ripple`,
  false for `Pressed` and `Static`. A host can hide the speed for a
  still effect. A padii-lights test (`effect_speed`) draws each effect at
  two speeds: the frames differ only where `uses_speed` is true.
- **The old fields still decode, with the same look.** The profile's
  10 and the global 11 and 12 (`OldLedRef`, `OldLedSetting`) map to an
  effect and colours (`leds::old`):

| Old value | Effect | Colours |
|---|---|---|
| `[0, 0–4]`, an effect | that effect at 50 | the default colours |
| `[0, 16–28]`, a colour set | `Pressed` at 50 (the old sets tinted a pressed key) | that set |
| `[1, slot]`, a custom preset | the preset's old effect and speed (`Static` at 50 when not set) | the preset's |
| the global `[0]` ("From profile") | each profile's own | each profile's own |

- A new field wins over an old one at the same level. A save writes
  the new fields only, with one exception: an effect that is "the
  preset's old effect" (`EffectChoice::OfPreset`) has no new encoding,
  so it is written back as the old `[1, slot]`. Every other value is
  written in the new fields, and the old field goes.
- **A custom preset is colours only**: `colours` and `pressed`. Its
  fields 3 and 4 (the old effect and speed) still decode
  (`LedPreset::old_effect`) and are written back as they were; nothing
  new writes them. They run only where an old value names the preset.
- **The factory records.** The factory global no longer writes fields
  11 and 12: `factory-global-s16.cbor` and
  `global-zen-tap-off-s16.cbor` lose `{11: [1, 0], 12: [0, 0]}`. The
  bytes of before are `global-s16-before-split.cbor`, which decodes to
  the same settings. The factory profile and its hash are unchanged.
- **New fixtures**, written by hand from this schema:
  `profile-leds-split-s16.cbor` (Chase at 80, Lavender),
  `profile-colours-custom-s16.cbor` (the colours of preset 0),
  `global-leds-split-s16.cbor` (the four global fields),
  `global-s16-old-leds-pressed.cbor` (an old global, `{11: [1, 0], 12:
  [0, 0]}`: the owner's S16), `profile-rumble-blink-s16.cbor` (below).

The effects with colours (`padii-lights`, `theme.rs`):

| Effect | With the colours |
|---|---|
| `Pressed` | each key in its colour; a pressed key in the preset's pressed colour, else white (the default colours), else a clear shell's glow, else its tint (halfway to white) |
| `Static` | each key in its colour; a press changes nothing |
| `Rainbow` | the colours' palette, blended, moves left to right across the keys' x: the full rainbow (the default colours), a set's colours (the body first, then the buttons; a shell: its colour and a quarter of it), a preset's named keys by x |
| `Chase` | each key at a quarter of its brightest colour; the head at its brightest (the colour scaled until its strongest channel is 255) |
| `Ripple` | each key in its colour; a ring lights a key in its pressed colour (the default colours: a white ring) |

**Rumble blinks (round 18 R1, 2026-10-28).** `rumble_leds` has five
new shapes after the three of before; the codes 0–2 are kept:

| Value | CBOR | The lights while the host rumbles |
|---|---|---|
| `Off` | `[0]` | ignore rumble |
| `Dim` | `[1]` | darker by the strength (the default before round 18) |
| `Colour(rgb)` | `[2, rgb]` | toward the colour by the strength |
| `BlinkOff(by)` | `[3, by]` | blink: off in the other half (**the default**, unset) |
| `BlinkDim(by)` | `[4, by]` | blink: dim (three quarters of the depth) in the other half |
| `BlinkColour(by, rgb)` | `[5, by, rgb]` | blink: toward the colour in the other half |
| `BlinkSet(by, set)` | `[6, by, set]` | blink: toward each key's colour in the set in the other half |
| `Fast(effect)` | `[7, effect]` | `Rainbow`, `Chase` or `Ripple` at full speed while the rumble lasts, over the lights' colours |

- The strength (the stronger motor, 0–255) gives the blink's rate (in
  the band of the rumble speed, below; 4 to 12 blinks a second before
  round 20) and its depth (96 to 255 of 255). `by` picks: `Both`,
  `Rate` (the full depth), `Depth` (a fixed rate, the band's middle). A
  rumble starts in the other half, so a short one shows.
- While a blink or a fast effect runs, the lights make a frame each
  8 ms (as for a turbo key).
- `Dim` is now encoded (`[1]`): unset is blink off. The factory profile
  has no field 12, so its record and hash are unchanged; a profile
  saved with `Dim` before round 18 had no field 12 either, so it now
  blinks (the owner's decision).

**The rumble speed (round 20, 2026-10-28).** The owner found the blinks
and the fast effects too slow (round 20 R2 and R3). The profile's field
15, `rumble_speed` (`u8`, 0–100 %, not set: `DEFAULT_RUMBLE_SPEED`,
50), scales both. It is a profile field only, as `rumble_leds`. The
`rumble_leds` shapes do not change.

| `rumble_speed` | `Both`, `Rate` (weak to full rumble) | `Depth` | fast effect (effect speed) | fast `Ripple`: a ring each |
|---|---|---|---|---|
| 0 | 4–12 blinks/s (round 18's) | 8/s | 100 (round 18's) | 250 ms |
| 50, the default | 7–21 blinks/s | 14/s | 175 | 142 ms |
| 100 | 10–30 blinks/s | 20/s | 250 | 100 ms |

- **The blink band** (`leds::rumble::blink_rates`): each end moves in a
  straight line with the speed, in thousandths of a blink a second:
  4 000 + 60 × speed to 12 000 + 180 × speed. The strength picks inside
  the band for `Both` and `Rate`; `Depth` takes the band's middle.
  Integer math, exact.
- **The fast effect** (`leds::rumble::fast_effect_speed`): the effect
  speed 100 + 1.5 × the rumble speed (rounded down), up to 250: faster
  than any normal effect (the normal scale stops at 100). At 250 the
  chase moves a key each 40 ms, the rainbow crosses its palette in
  0.8 s, and the ripple ring grows 2 mm a ms. A fast `Ripple` starts a
  ring each 250 ms × 100 / the effect speed (`padii_lights::rumble_ring_ms`).
- **The frames.** While a blink or a fast effect runs, a frame comes
  each 8 ms. The fastest blink (30/s) has halves of 16.7 ms, two frames
  or more each, so it shows; the frame time stays 8 ms (no more WS2812
  writes, about 0.5 ms each, on core 1). At 250 the ripple ring moves
  16 mm in a frame, below its width (2 × 24 mm on the S16), so it never
  jumps over a key.
- **Eyes.** Flashes of about 3 to 30 a second can trouble
  photosensitive eyes. A host shows a note next to the setting.
- Unset at 50, in the full record too: the factory profile's record and
  hash are unchanged. A save writes it only when it is not 50. Over
  100 is refused (`out of range`, `rumble_speed`).
- Sizes: the largest profile measures 360 B (limit 600); `Profile` in
  RAM is 192 B (unchanged: the byte fits in padding).
- Fixture: `profile-rumble-speed-s16.cbor` is new, written by hand (the
  factory fixture with two entries more, `{12: [3, 1], 15: 80}`, at
  the end). The other fixtures are unchanged.
- padctl: `padctl set profile 0 rumble_speed=80`, `rumble_speed=default`;
  `get profile` shows it.
- The OLED menu's Rumble page (2026-10-29, §7.4) sets `rumble_leds`
  and `rumble_speed` of the active profile too.
- `Fast` with `Pressed` or `Static` is refused (`out of range`).
- Fixture: `profile-rumble-blink-s16.cbor`, `{12: [5, 0, 0x40C0B0]}`.

**As built (2026-10-29): the rumble effects and the colours.** Not yet
tried on the S16 ([M3 rounds](../m3-rounds.md#rumble-effects-and-colours-for-the-next-round)).
The owner: "the rumble page has the same problem as the themes. We
should separate in two groups. One is the effect, and another is the
color set. The special console colors are not really needed here. A
set of solid colors are." And: "these effects can change in the
future. so the protocol and fields must contemplate it."
padii-config's `FIELDS.md` has the codes and the parts; it is the
authority.

- **Field 16, `rumble`** (`RumbleRecord`, resolved to `Rumble`): a map
  of numbered parts, each optional. `0` the effect (a `RumbleEffect`
  code), `1` the colour (a `SolidColour` code), `2` an exact colour
  (`0xRRGGBB`, wins over part 1), `3` `BlinkBy` (the blinks only). A
  part that this firmware does not know is skipped, so a later part (a
  parameter of a new effect) needs no new field. Not set: Blink, the
  effect's own colour (none for the blink), `Both`.
- **Open codes.** The effect and the colour are open codes: a new one
  is a firmware change, and a code is never used again for another
  thing. The pad keeps a code that it does not know (a profile written
  by a newer firmware): the lights play Blink with the colour, and the
  code stays in the record. A write with such a code is refused (`207`,
  `profile[n].rumble.effect` or `.rumble.colour`): the pad checks each
  code in `Apply` (`Profile::check_codes`), not at load, so a flash
  record never fails.
- **The effects** (`RumbleEffect`, the menu's order): Off 0, Dim 1,
  Colour 2, Blink 3, Blink dim 4, Fast rainbow 5, Fast chase 6,
  Earthquake 7, Lightning 8, Fire 9, Glacier melt 10. Each says what it
  uses (`params`: the colour, `BlinkBy`, the rumble speed) and its own
  colour (Colour: teal; Lightning: white; the others none). Fire and
  Glacier melt have their own palettes and ignore the colour. The
  strength (the host's level) and `rumble_speed` change each effect
  (`padii_lights::rumble`): a stronger rumble blinks faster, shakes
  deeper, strikes more often, burns higher and hotter, melts faster.
  Earthquake (changed after the round of 2026-10-29, where 15 % and
  100 % looked "similar"): the strength sets the ripple's speed (about
  half the effect speed for a weak rumble, all of it at 255), the
  rings' light (40 % of the way from the key's colour to the ring's
  colour, up to all of it) and the shake's depth (strength² × 220 /
  255², of 255: 4 at 15 %, 220 at 100 %, so some light stays).
- **The solid colours** (`SolidColour`): Teal 0 (`40C0B0`), White 1,
  Red 2, Orange 3, Yellow 4, Green 5, Cyan 6, Blue 7, Indigo 8, Purple
  9, Pink 10. The colour sets leave the rumble.
- **Keys.** Each effect and colour has a stable kebab-case key
  (`glacier-melt`, `teal`): gamepadii's profile files and padctl use
  it. A key never changes; the name can. Since 2026-10-29 every
  settings enum has keys (padii-config `Keyed`, `FIELDS.md`).
- **Field 12, read only.** A record with field 12 and no field 16 is
  mapped when it loads: `Off`, `Dim`, `Colour(rgb)` stay; a blink off
  is Blink, blink dim is Blink dim, blink colour is Blink with the
  colour, a blink to a colour set is Blink with the nearest solid
  colour; `Fast` Rainbow, Chase, Ripple is Fast rainbow, Fast chase,
  Earthquake. A save writes field 16 only. Field 16 wins over field 12.
- **The pad describes its choices**: `ListChoices` (control channel,
  §8.10) lists the effects and the colours with their codes, keys,
  names and parameters. A host builds its menus from it.
- Fixture: `profile-rumble-split-s16.cbor` (the factory record with
  `{15: 80, 16: {0: 8, 1: 2}}`, Lightning in red), written by hand.
- padctl: `rumble_effect`, `rumble_colour`, `rumble_blink_by`, each one
  part; `padctl choices rumble-effects`.
- A profile with a rumble value other than the default gets a new hash
  on this firmware: its full record has field 16 in place of field 12.
  The factory profile's hash does not change.

**As built (2026-10-29): a profile's own key colours.** Not yet tried
on the S16 ([M3 rounds](../m3-rounds.md#profile-key-colours-for-the-next-round)).
The owner set the format: a game profile (the RAM-only game slot) must
carry its own colours. A game slot cannot use a stored preset: a preset
that is not saved is gone after a restart, and the game slot then drops
(`216`). padii-config's `FIELDS.md` has the parts; it is the authority.

- **Field 17, `key_colours`** (`KeyColours`): part `0` is the default
  entry (every key that is not listed), part `1` a map from key ID to
  an entry, at most 24 keys. An entry (`KeyLed`) has four optional
  parts: `0` the rest colour, `1` the rest brightness step, `2` the
  pressed colour, `3` the pressed brightness step. A colour is
  `0xRRGGBB`; `0x000000` is off. A step is -3 to 3.
- **Field 17 paints over field 14.** For each key and each part: the
  key's entry, else the default entry, else the colours of field 14
  (or the global fallback colours when field 14 is not set), with no
  step. Both fields can be set. The pressed colour falls back the same
  way, then to the pressed look of field 14's colours (white for the
  default colours, a preset's pressed colour, a clear shell's glow, or
  a tint of the key's new colour). The effect still comes from field 13.
- **The global setting.** The global field 16 (colours for every
  profile) hides field 17, as it hides field 14 (`padii_config::key_colours`).
  With "From profile" (the default, and in the menu's preview), field
  17 shows.
- **Off.** A key off at rest stays dark in every animation (the
  rainbow, the chase, the ripple ring); only its own press lights it,
  in its pressed colour. A pressed part that is off keeps the key dark
  under a press. A step never lights an off key (black stays black in
  the brightness stage). Rumble is a stage over all of this, as for the
  Caps Lock mark.
- **The brightness steps** move along the brightness ladder
  (`padii_lights::LADDER`: 0, 1, 7, 10, 15, 20, 30 … 100 %, the steps of
  the brightness keys) from the global `led_brightness`. Up starts at
  the highest ladder step at or below the level, down at the lowest at
  or above it (67 + 1 is 70, 67 − 1 is 60). A step stops at 1 and at
  100; a level of 0 stays off. The composer makes the seven levels
  once a frame, so a key's level is one table read. The rest step
  applies at rest and in the animations; the pressed step to a pressed
  key in `Pressed`. Zen shows its fixed level and ignores the steps.
- **The rainbow** runs over the keys' colours left to right (each
  change of colour once), as for a custom preset.
- **The size** (decision 2026-10-29): the longest profile record grew
  from 376 B to 905 B, so `MAX_PROFILE_LEN` is 1024 B (600 B before),
  the storage's largest value. A key entry list has at most 24 keys
  (`MAX_KEY_COLOURS`), not 32: with 32 the longest record is 1073 B.
  The hand-off region grew to 2816 B (§7.4).
- **In RAM** an entry is 9 bytes (a colour in 3 bytes and a bit per
  part), so a resolved `Profile` is 472 B (200 B before) and a
  `ProfileRecord` 544 B (272 B before). Core 1 has several on its
  stack.
- **Errors** (`Apply` and a load): a step out of -3 to 3 or a colour
  over 24 bits is `203 OutOfRange`; a key not on the model `201`, a key
  twice `202`. A wire path has at most 32 bytes, so the path numbers
  the parts: `profile[n].key_colours.1.3[4]` is key 4's pressed step,
  `profile[n].key_colours.0.0` the default entry's rest colour. The
  pad drops an empty entry or part, so the same colours give the same
  hash.
- Fixture: `profile-key-colours-s16.cbor` (the factory record with
  field 17: a default entry with all four parts, B1 red with a pressed
  step of -2, B2 off), written by hand.
- padctl: `key_colours=default:#203040/0,#FFFFFF/-1;b1:#FF2020,-/-2;b2:off`
  (`tools/padctl/README.md`).

#### 7.1.1 Macros (2026-11-10)

A macro is a list of steps that the pad plays when a key with the
action `Macro(n)` (code 11) is pressed. Phase 1 (2026-11-10) is the
wire and the storage. Phase 2 (2026-11-10) is the player: the rules,
the time, the route to core 0 and the cost are in
[architecture §6.4](architecture.md#64-the-pipeline-padii-core)
("Macros"). The fields are in `crates/padii-config/FIELDS.md`.

- **The section** `{0: schema, 1: [* macro / null]}`: index *n* of the
  list is `macro-n`. The pad trims the `null`s at the end and leaves
  out an empty list. A section with no macro removes the macros.
- **A macro** `{0: [+ step], ?1: true, ?2: again}`: the steps, `repeat`
  (play while the key is held) and `again` (0 `ignore`, the default; 1
  `queue`: a press while it plays queues one more play).
- **A step** `[buttons, dpad, hold_ms]` or `[buttons, dpad, hold_ms,
  wait_ms]`: the inputs to press, how long, and the pause after them.
  Bit *n* of `buttons` is input *n* (a button code), bit *d* of `dpad`
  is input 32 + *d* (up, down, left, right): the game screen's input
  numbers. No inputs is a pause. `hold_ms` is 1 or more. A reader
  skips the items after the fourth.
- **Limits:** 16 macros, 128 steps in a section, 512 bytes. A key map
  or a shift layer refuses `Macro(n)` with *n* of 16 or more.
- **The budget** (padii-store's `budget` test): every key of the schema at
  its largest, with the secret, is about 31 KB of values. The map then
  has room for 18 more values of 1 KB, after any number of saves.

#### 7.1.2 Variants (2026-11-11)

**Status: built** (2026-11-11, the variants plan, stages A to E), after
gamepadii's review and the owner's answers. The text below is the
design. **As built**, it differs in these points (`docs/decisions.md`,
2026-11-11):

- **The favourite keys** in order: B3, B4, R1, L1, B1, B2 (the profiles
  layer's reading order: the top row, then the bottom row).
- **The Variant page:** Start or A picks; Y (B4) adds the variant to
  the favourites or takes it out; Back goes to the menu's list, or to
  the variant layer when its Up key opened the page (2026-11-11, §7.4,
  "The list key").
- **The recent variants** are in RAM since the plug-in. A restart in
  another mode keeps the pick (the hand-off, version 3) but not the
  recent list.
- **The screen:** the bar takes turns between the two names; the game
  screen keeps the profile's name only.
- **Tournament mode** (M9) is not built. Core 0 has one macro player,
  so its off switch (`MacroPlayer::set_enabled`) stops a variant's
  macros too. M9 uses that switch.
- **The backup:** format 4 holds every variant of the pad (§7.1.2,
  the wire, below; `docs/advanced/profile-files.md`).

**The problem** (owner, 2026-11-11). One game can need many moves: all
the special moves of Ultimate Mortal Kombat 3 are about 23 characters
× 8 moves. A player can also want other moves for each character.
Today a profile holds its own macros (§7.1.1): 16 macros and 512 bytes
in each profile, and 16 profiles. A profile mixes two things: the
set-up of the pad (the mode, the key map, the LEDs, the screen) and
the moves. To change the character, the player must change the whole
profile, and 16 profiles are not enough for a large cast.

**The idea.** Keep the moves apart from the profile.

- A **variant** is a named list of up to 16 macros, for example
  "UMK3 Scorpion". Its macros use the format of §7.1.1 with no change.
- The **profile** keeps the key map: a key has the action `Macro(n)` as
  now (`Fn+B1 = macro-0`). The profile also names the variants that it can
  use.
- The **active variant** gives `macro-n`. A change of the variant changes the
  moves and keeps the keys: `Fn+B1` stays "special move 1" for each
  character.
- So a profile is a *set-up* (UMK3, SF6, Silksong), and a variant is a
  *character*. 16 set-ups are enough for most players.

**The data.**

- **A variant** `{0: schema, 1: name, ?2: short, 3: [* macro / null]}`.
  The name is up to 20 characters (owner, 2026-11-11), for the screen
  and the Variant page: at most 20 Unicode characters and 80 bytes of
  UTF-8. A long name scrolls in the bar. `short` is up to
  6 bytes, for the variant layer's labels (below). The game,
  longer names, a description and notes stay in gamepadii's library
  (gamepadii's review: "Ultimate Mortal Kombat 3" is 24 bytes). The
  limits of a variant: 16 macros, 128 steps, **1024 bytes** (twice a
  profile's macros of today: about 120 steps).
- **A macro's name** (new, optional, also in a profile's own macros):
  `?3: name`, up to 12 bytes. The pad shows it where it shows a macro:
  the history and the game screen's labels. So after a change of the
  variant, "macro-0" shows as "Spear". RAM: 16 × 12 bytes for the active
  variant. Room stays in the step and the macro maps for the trainer's
  time windows (M10).
- **The profile's name: 24 characters** (owner, 2026-11-11; now 16
  bytes). It comes with this work: at most 24 Unicode characters and 96
  bytes of UTF-8, as the pad's name. A profile name is often a game's
  title ("Ultimate Mortal Kombat 3" is 24). The old 16-byte field stays
  readable; the build step decides how the longer name is stored (a new
  meta field, append-only, §7.1). Both limits count characters, not
  bytes.
- **`Hello` gives the name limits** (gamepadii's request, 2026-11-11):
  for the profile name and the variant name, the characters and the
  bytes. `name_len` is bytes only now. So gamepadii checks a name
  against the pad, not against a fixed number.
- **A variant ID** is a number from 0 to 255 (owner, 2026-11-11: the
  storage, not the IDs, sets the limit). gamepadii gives the IDs and
  keeps them in its library file, so every pad of a pad set gets the
  same IDs and the same profile bytes.
- **A missing variant is no error.** A profile can name a variant that is not
  on the pad, and a variant can be deleted while a profile names it. The
  pad accepts both: a missing variant gives no macros. So a restore or a
  sync can put the variants and the profiles in any order. The variant list
  read lets gamepadii warn.
- **The profile** gets two new optional fields. `variants`: a list of
  up to 128 variant IDs, in the menu's order (a full cast fits: Smash
  Ultimate has 89 fighters; a list of 128 IDs is about 130 bytes of the
  profile's 1024). The first one is the default. `favourites`: up to 6
  IDs from that list, for the variant layer (below). With no list, the profile uses its own macros (§7.1.1), as
  now. So the profiles of today do not change.
- **One source at a time.** When the profile has a list, `macro-n`
  comes from the active variant only. Its own macros section is not used.
  (Open question 1.)

**The storage: a new flash area.** The variants get their own area,
`VARIANTS`, 128 KB from the free flash, right below `CAPTURE`. It is a
key-value map of the same kind as the settings storage (§7.2), with
the variant ID as the key. Its capacity is 31 pages × 4094 bytes, about
124 KB: for example 120 variants of 1 KB at the limit, or about 400 variants of
300 bytes. The full UMK3 cast is about 15 KB. The settings area does
not move and does not change. The free flash goes from about 1.33 MB to
about 1.2 MB. A UF2 update keeps the variants, as it keeps the images.
`pad:backup` includes the area.

**RAM.** Only the active variant is in RAM: one decoded variant, as the player
has now. A 1 KB variant needs about 3 KB of statics (now about 1.6 KB for
512 bytes). The decode stays in a static (the core 1 stack lesson of
2026-11-10).

**On the pad.**

- **The variant layer** (owner, 2026-11-11): Fn + Select (S1) opens
  it. It takes the place of the user layer (§7.4, "to be defined"). No
  Fn + key combo changes: Fn + Left and Fn + Right keep their turbo
  toggle. A player uses the same 4 or 5 characters for a time, so the
  layer puts them under the fingers, as the profiles layer does for
  profiles:
  - **The face buttons** B1, B2, B3, B4, and R1, L1: the
    **favourites**, up to 6. A press selects that variant and closes
    the layer.
  - **The triggers** R2 and L2: the two **recent** variants, the last
    two used before the active one (RAM only, since the plug-in).
  - **Up** (the big thumb key): the **Variant** page of the menu.
  - Each key shows its variant's name as a label, as the quick
    settings layer does. The active variant is underlined. A profile
    with no variant list shows "no variants".
- **The Variant page** is the main way to choose from a full cast. It
  lists the profile's variants by name in a list that scrolls, with the
  navigation of the main menu. A press selects one. A second key on an
  item adds it to the favourites or removes it.
- **The favourites** are a profile setting: the menu or gamepadii
  changes them, and `Save` keeps them, as the other settings.
- **A short name** for the layer's labels: key 2 of the variant,
  `?2: short`, up to 6 bytes (for example "Scorp"). With no short
  name, the label is the start of the name.
- **The screen** (owner, 2026-11-11): the profile's name and the variant's
  name share the name's place in the bar. They take turns: the
  profile's name, then the variant's name, and again. A long name scrolls
  as a profile's long name does now (screen §6.8.8: a hold of 1.5 s,
  1 px each frame, a hold at its end), and the turn changes after the
  scroll ends. A short name stays about 3 s. After a change of the variant,
  the variant's name shows at once.
- **The active variant** stays in RAM. A restart keeps it (the hand-off
  region). A plug-in starts with the profile's default variant. (Open
  question 4.)
- **Tournament mode** (M9) turns off every macro, the variants too.

**The wire** (a wire change; the checklist in
`.claude/skills/wire-change/SKILL.md`).

- The section `Variant(id)`, `[0x72, id]`: get, put (with `Apply`) and
  delete. It is saved at once, as an image part, not with `Save`: a
  library is not a setting that the user tries before keeping it.
  `revert` and `Save` do not touch the variants.
- **One `Apply`** can hold variants and a profile together, so a push of a
  profile with its variants is one change. The staging buffer is 4 KB: a
  profile and two full variants, or more small ones. A larger push sends
  the variants first, then the profile (a missing variant is no error, above).
- A read of the variant list: for each variant, its ID, its name, its size and
  its CRC-32. The CRC-32 is over the exact section bytes of padii-config's
  encoder, so gamepadii compares with no read (as for profiles). A
  profile's hash covers its `variants` list.
- `Status`: the active variant ID and its hash, and the variant area in
  the storage use (used, capacity, the largest variant that fits), so
  gamepadii shows the same lines as the Stats page.
- A request to select a variant (RAM only), for gamepadii's "play as".
- `Cap::Variants`.
- The config backup gets format 4: the variants as `[0x72, id]`.
- The game slot (RAM, `GameMacros`) stays as it is, for tests from the
  PC with no flash write. A game slot profile with a `variants` list
  uses the variants on the pad, with the same rules.

**gamepadii's part.** The library on the PC: import, names, the game,
the edit of the steps. It sends variants to the pad and puts a list into a
profile. On a console with no PC, the variants on the pad work alone.

**Layouts in a variant** (owner, 2026-11-11; **built** 2026-11-24: the
wire, the pad and padctl; the hardware round is next). A profile is a game or a
class of similar games, and its variants are the versions in it. So a
variant holds more than moves: a part of the key map.

- Key 4 of the variant: a key map *overlay*, `{key: action}`, with the
  actions of a profile's map. It changes only the keys that it names;
  the other keys keep the profile's map. A key 5 can do the same for
  the shift layer.
- The rules of the profile's map apply (the Fn key cannot move; SOCD
  and the D-pad mode stay the profile's).
- The labels (the game screen) can follow, as a later key.
- So the first version held macros only, and the format kept keys 4
  and 5 free for this. The wire name is general from the start:
  the section `Variant(id)`, not a name with "macro" in it, so no
  rename is necessary.
- **The plan** (owner, 2026-11-24; decision 2026-11-24):
  - An empty map is no overlay. The encoder leaves it out, so the hash
    has one form.
  - The overlay counts in the variant's 1024 bytes. A variant can have
    an overlay and no macro.
  - The overlay applies while its variant is active: at plug-in (the
    default variant), at a pick and at a profile switch. A profile with
    no `variants` list has no overlay.
  - The section reads give the stored records. `Profile::lay_variant`
    (padii-config) gives the merged map to a host.
  - Capability `VariantLayouts`. A pad with no such capability drops
    keys 4 and 5. `Status` gets no new field: the active variant's
    CRC-32 covers the overlay. The backup stays format 4.

**The combo trainer (M10).** A combo is a macro with a time window for
each step. The trainer can read its combos from the same variants, so one
library serves both. The window format comes with M10, in the free
keys of the step and the macro.

**Stats** (Maintenance → Stats). The storage line becomes one line for
each area: the settings (used of 56 KB), the images (slots used of
16), the variants (count, used of 124 KB), the capture (empty or
saved) and the free flash.

**Answered in gamepadii's review** (the owner confirms): 1, the variant
replaces the profile's own macros fully, and gamepadii offers "make a
variant from this profile's macros"; 4, the default variant at each plug-in, no
flash write during play (gamepadii's select request covers "play as");
5, saved at once; 6, the counts: 256 IDs, 128 in a list and 6 favourites (owner, 2026-11-11; gamepadii first said 128 and 32 were enough).

**Open questions** (for the owner):

1. Answered (above).
2. Answered (owner, 2026-11-11): no Fn + key combo; the variant layer
   (Fn + Select) has the favourites, the recent ones and the Variant
   page.
3. Answered: the two names take turns in the name's place (owner,
   2026-11-11).
4. Answered (above).
5. Answered (above).
6. Answered (above).

### 7.2 Codec and storage

- Encoding: CBOR with `minicbor` (decided 2026-10-25, see §8.4). Each
  field has a fixed index (`#[n(1)]`), so a firmware reads the records of
  an older or a newer firmware: an unknown field is skipped, a missing
  field is "not set". The same record types are the flash records and
  the channel's sections; the config in RAM is their resolved form
  (§7.1). No migration code is needed for an added field.
- Flash: a key-value map over the last 64 KB of flash with
  `sequential-storage` (§10.5). One key per config section, so a profile
  save rewrites one small record. The crate gives wear levelling, a CRC
  per record and power-fail safety. The hand-written alternative is two
  slots with a generation counter; it is simpler to reason about, but it
  rewrites everything on each save and it is more code to test. The
  draft takes the crate.
- Built (M2 part B, 2026-10-26): `crates/padii-store` over
  `sequential-storage` 8.0.2, and `pad-rp/src/storage.rs`. The details
  below.
- The PS4 key material (if a user has it) is a separate record, never
  exported over the channel.

**The region.** The last 64 KB of the flash, as the memory layout's
`STORAGE` region (the image region of §7.2.1 is right below it, and the
firmware image ends below that; the linker and a build-time
check in `storage.rs` hold the layout and `padii-store` to the same
range):

| Build | Flash | Region (XIP addresses) |
|---|---|---|
| RP2040 (the Haute42 pads) | 2 MB | `0x101F0000`–`0x10200000` |
| RP2350 | 4 MB assumed | `0x103F0000`–`0x10400000` |

On the RP2040 the region covers the GP2040-CE config
(`0x101F8000`–`0x10200000`), so the first boot formats it (§7.3). The
RP2350 build assumes 4 MB (its memory layout); a board with more flash
keeps its storage at the 4 MB mark until the build knows the real size.

**The layout.** The first 4 KB sector is a header (a magic and the
layout version); the other 15 sectors are the `sequential-storage` map.
A key is a `u16` (the schema names the sections), a value is at most
1 KB. A format erases the header first and writes it last, so any
region without our header (blank flash, the GP2040-CE config, another
layout version, a format that a power cut stopped) is formatted at
boot, and every load then answers "none": the factory default. The
header is written only by a format, so it does not wear; it is the one
place whose damage costs every value (then the pad starts from the
factory default).

**The host tests** (`crates/padii-store/tests`) use a mock flash that
behaves as the RP2040's (byte writes that only clear bits, 4 KB sector
erases) and panics on any access outside the region. A power cut is
injected at every write and every sector erase of a save, four ways
(nothing done, half done, an erase that leaves noise, all done but no
success reported). After each cut the region opens as ours, the saved
key reads its old or its new value exactly, every other key keeps its
value, and the next save works. The open after a cut also finds the
stored keys (below): every key with a value is in its set. When that
open repairs the map, a cut at each step of the repair is tested too.
Results:

| History | Saves | Cuts | Worst erases per save | Saves by erases (0/1/2/3/4) |
|---|---|---|---|---|
| 7 keys of 40 B–1 KB, in turn | 300 | 2868 | 1 | 270/30/0/0/0 |
| globals + 16 profiles of 1 KB, then 2 keys again and again | 167 | 2284 | 4 | 139/22/3/0/3 |
| 38 keys of 1 KB (38 KB live), in turn | 68 | 2748 | 4 | 42/1/14/9/2 |
| random saves and removals, cuts also in the save after a cut | 3000 | 496 | – | – |
| a format | – | every step | – | – |

Also tested: a flipped bit in a record (it reads as the older value or
none, never the damaged bytes), a page of noise in the map (no key
reads noise; the other pages' keys stay), the GP2040-CE config and a
region of zeros (formatted), a full map (42 values of 1 KB fit; the
save that does not fit fails with nothing written; after removals the
old records are collected and saves work again), and wear: 20 000
saves of about 1 KB cost 0.31 erases per save, spread over the 15
sectors within one erase of each other (at 100 000 erases per sector,
about 4.8 million saves).

**The cost of a save.** Most saves write one record (a few hundred
bytes) and erase nothing. When the open page is full, the save first
collects the oldest page: its live records are copied forward, then it
is erased. Cold records (profiles that are rarely saved) are copied at
each wrap, and with 17 KB or more of them a single save can cascade over
up to **4 sector erases** and about 12 KB of programming. At about
45 ms per erase (W25Q16JV: typical; the data sheet's maximum is
400 ms), that save takes about 200 ms. The input does not stop for all
of it: the firmware's flash does one step per call (one sector erase,
or one 256-byte page program) and yields to the input loop between
steps, so the longest input pause is one sector erase (design §9.4).
The `storage-test` build times both on the S16 (hardware round 8).

**The stored keys** (round 17, 2026-10-27). The map's cache knows where
the stored keys are, but not which keys are missing. So a load of a
missing key (an empty slot, a preset never made) read every record of
the map: two reads per record over 15 pages. Once a key has been saved
a few hundred times every page is full of its old records, and the
channel's boot index (48 loads, most of missing keys) took about 14 s
on the S16 (round 16b).

Now `padii-store` keeps the set of stored keys:

- The open builds it with one pass over the map, and never keeps it
  across a reset: it always comes from the flash.
- A load of a key outside the set answers "none" with no flash read.
- A save adds its key before it writes, and a removal takes its key
  out only when it is done. A load that finds nothing takes the key out
  too. So the set may hold a key with no value (a save that failed),
  never the reverse.
- A format empties the set.
- The set holds 64 keys (the schema has 50, the `storage-test` key is
  one more): a sorted array of `u16`, 130 bytes. With more keys the set
  is not complete, and a load of a key outside it scans the map, as
  before.

The open then loads each stored key once, so the map's cache knows
where its newest record is: a later load of a stored key reads one
record (two reads). The cache holds 64 keys (it held 24; 8 bytes each),
so no stored key is pushed out. The firmware opens the store in `main`,
before the input task runs, so the open's reads are plain XIP reads with
no input pass between them.

After a power cut the map may need a repair, and `sequential-storage`
8.0.2's record iterator does not repair (its start returns `Corrupted`
before the repair runs). So when the open's pass fails, the open loads
key `0xFFFF` (which no caller stores, so the load scans the whole map
and repairs it) and runs the pass once more. If that fails too, the set
is "unknown" and each load scans the map, as before.

The map does not grow: each page that fills makes the save collect the
oldest page (its live records move forward, the old records go), so
the map is 15 pages after any number of saves. A load of a stored key
whose place the cache does not know reads at most the whole map, once;
then the cache knows it. On the host, a store like the S16's (1 700
saves of the globals, two slots) costs these flash reads:

| Work | Before | Now |
|---|---|---|
| Load of a missing key | 596 | 0 |
| Boot: `config::boot` (3 loads) and the slot index (48 loads) | 28 521 | 14 |
| The open: the pass over the keys, then one load of each stored key | 0 | 626 + 2 818 |
| Revert with nothing unsaved (3 loads) | 6 | 6 |

**At boot and at run time** (M2 part D, 2026-10-26, `pad-rp/src/config.rs`,
`config_service.rs`). Every build opens the store at boot, before core 1
starts, and loads the global section, then the default profile's meta
and content sections. A section that is missing (empty storage, a region
just formatted) is the factory default; one that does not decode or that
the model refuses is the factory default too, with a warning in the log
(`config: profile[0].map[200]: key not on this model, factory default`).
Nothing panics, and a broken section is not "unsaved": the next boot
gives the same. With empty storage the pad is the M1 pad (the factory
default is the compiled profile; host tests hold them equal).

- Core 1's config service owns the config in RAM after boot: the
  globals, the active slot's name and content. `config_gen` (a `u32`)
  goes up on every change of it, and `unsaved` says that it differs
  from the flash; both are in the snapshot.
- *As built (round 11, 2026-10-27): unsaved means "differs from the
  flash".* `Config` keeps the globals, the meta and the profile as the
  flash has them (the baseline: loaded at boot, by a switch or a
  revert, or last saved) and a part is unsaved only while it differs
  from it. Before, an edit marked its part unsaved against the value
  just before it, so SOCD changed and changed back still showed the
  floppy. The baseline is a full copy, not a hash: the resolved values
  are small (the profile is under 200 B; it is the sparse records that
  can be large), a compare is cheap, and a hash could collide. Cost:
  about 350 B more RAM in the config service's task. A save makes the
  saved part the baseline (unless the part changed while the save ran:
  then it stays unsaved until the next save); a switch and a revert
  load the baseline with the values; the restart hand-off lays the
  carried parts over the next boot's flash config as edits, so they are
  unsaved only where they still differ (round 10's fix falls out of
  this); the channel's writes to the active profile and the globals are
  edits like the pad's. A switch to a slot with channel writes waiting
  in the overlay loads the slot from the flash and lays those writes
  over it: they leave the overlay and become the active profile's
  unsaved changes (before, the overlay kept them and a save wrote them
  after the RAM's, so an edit made after the switch was lost). Host
  tests: a change and its undo, a save then a change, a switch and a
  revert, the hand-off over a flash that differs from the factory, the
  overlay taken into the RAM config, a host write back to the flash's
  value.
- A save (`request_save`, for the save key and the channel) encodes the
  changed sections on core 1 and hands each to core 0's storage task;
  nothing saves without a request. A section whose stored record came
  from a newer firmware is refused unless the save is forced.
- The input task starts its pace again after each flash step, so after an
  erase it does not run the missed passes back to back (since
  2026-11-09 a late pass never runs the missed ones: `pace.rs`,
  rust-stack §10.3.3). A flash read
  yields too, so a load that scans the map does not hold up a pass
  (since round 17, only a load when the store does not know all its
  keys scans the map).
- Key `0xFFFE` stays reserved for the `storage-test` counter; the
  schema's keys are `u8`.

#### 7.2.1 The image region (2026-11-06)

The game screen's images (screen §6.8.8) are not in the settings map.
Each profile slot has one 4 KB sector in a 64 KB region right below the
settings storage: the **image region**
(`pad-rp/src/image_sector.rs`, `pad-rp/src/images.rs`; decisions
2026-11-06).

The flash map:

| Range (RP2040, 2 MB) | Range (RP2350, 4 MB assumed) | Contents |
|---|---|---|
| `0x10000000`–`0x101D8000` | `0x10000000`–`0x103D8000` | the firmware image (the memory layout's `FLASH`) |
| `0x101D8000`–`0x101E0000` | `0x103D8000`–`0x103E0000` | the capture log (`CAPTURE`, §7.2.3, 2026-11-11) |
| `0x101E0000`–`0x101F0000` | `0x103E0000`–`0x103F0000` | the image region (`IMAGES`): slot *n* at `+ n × 4 KB` |
| `0x101F0000`–`0x10200000` | `0x103F0000`–`0x10400000` | the settings storage (`STORAGE`, §7.2) |

Nothing links into `CAPTURE`, `IMAGES` or `STORAGE`. The linker stops
an image that reaches `CAPTURE` (since 2026-11-11; `IMAGES` before),
and `build.rs` checks the regions against the code's
constants. So a UF2 (made from the image's loaded sections only) never
writes them, and a UF2 update keeps the images. The full-flash backup
(`mise run pad:backup`, `picotool save -a`) includes the region, and
`pad:restore` writes it back.

**The sector.** A header, then three opaque parts at fixed places. The
firmware does not read the parts; the wire sections (`labels[n]`,
`screen[n]`, `splash[n]`, step 3, built 2026-11-06) give them their
meaning (padii-config's `images` module, screen §6.8.8).

| Bytes | Field |
|---|---|
| 0–3 | magic `"PIMG"` |
| 4 | version (1) |
| 5 | 0 |
| 6–7 | the labels' length (at most 1024) |
| 8–9 | the screen part's length (at most 320) |
| 10–11 | the splash's length (0, none, or 1024) |
| 12–15 | CRC-32 of bytes 0–11 and the three parts at their lengths |
| 16–1039 | the labels |
| 1040–1359 | the screen part |
| 1360–2383 | the splash |

The screen part is at most 320 bytes: the 10 × 10 icon (20 bytes), the
8 × 8 icon (8 bytes) and the 64 × 32 zen logo (256 bytes) are 284 bytes,
and 36 bytes stay free for a format byte and flags of step 3. The
sector uses 2384 bytes; the rest stays erased.

A sector with a bad magic, version, length or CRC has **no images**:
the erased flash, the GP2040-CE leftovers in this area (no format is
necessary), and a write that a power cut stopped. A clear erases the
sector only. No generation counter: a slot has one sector, and the old
images go at the erase.

**The write.** Core 1's config service calls `images::write(slot,
parts)`. It computes the header (the CRC is outside any lock), copies
the parts into a static buffer of 10 pages (one short lock for each
page), and hands the request to core 0's storage task through the
storage's one-request slot (§9.4). The task erases the sector (one
flash step), then programs each page that holds data, page 0 (the
header) last (at most 10 steps). Each step is one call of the
one-step flash, with a yield after it: the input loop runs between two
steps. The worst input pause is one sector erase (about 45 ms; the
W25Q16JV maximum is 400 ms), as for a settings save. A whole write is
about 50 ms. A power cut before the last program leaves no images; a
cut in it leaves a header that fails its CRC (or, with labels shorter
than 112 bytes, the whole new images). Empty parts are a clear.

**The read.** `images::read(slot)` gives the three parts as slices of
the memory-mapped flash, with no copy and no flash step. The CRC is
checked once for each slot: at boot (`images::scan`, before the input
task, at most 16 × 2.4 KB of CRC, about 5 ms) and by core 0 after each
write (one page of CRC, then a yield). A valid bit in RAM keeps the
result. Before an erase, core 0 clears the slot's bit and moves
`images::generation`; after the write it moves it again. A reader
checks `SlotImages::is_current()` after its draw, and draws again when
it is false. A reader does not keep the slices across an await.

**The factory reset** (the channel's `FactoryReset` and the menu's
entry, both through `storage::format`) erases the settings region, then
the image region: 16 more sector erases, one step each (about 0.7 s
more).

**The API for steps 3 and 4** (`pad-rp/src/images.rs`):

| Call | Where | Does |
|---|---|---|
| `read(slot) -> Option<SlotImages>` | any core | the parts: `labels()`, `screen()`, `splash()` (`Option`), `parts()`, `is_current()` |
| `write(slot, Parts).await` | core 1 | the new images (`Error::TooLong`, `Busy`, `Slot`, `Flash`) |
| `clear(slot).await` | core 1 | no images (one erase) |
| `generation()` | any core | moves at each change of a sector |

The parts given to `write` can be slices from `read`, of the same slot
too: the copy is done before the erase. The game slot's images stay in
RAM (decisions 2026-11-06); they are not in this region.

**The wire sections (step 3, built 2026-11-06).** The channel's
storage (`link.rs`) has three calls for the config service:
`image(slot, part, out)` copies a part (and copies it again once when
the generation moved), `image_hash(slot, part)` gives its CRC-32, and
`write_images(slot, [Option<&[u8]>; 3])` writes the given parts and
keeps the others (`images::write`, one erase and up to 10 programs).
`Apply` writes each slot's staged sections in one call, before it
makes the config sections live; so a transaction with three parts of
a slot is one sector write. The config service keeps the hashes of
each slot in RAM (16 × 3 × `Option<u32>`, read at boot and after each
write) for `ListProfiles`. The `Save` of a cleared slot clears its
images, and a `Revert` clears the images of a slot that it empties.

**The host tests** (`pad-rp/host-tests/tests/images.rs`, on padii-store's
mock flash): the header bytes against a CRC-32 written bit by bit from
the spec; parts too long; erased, zero and foreign sectors; each field
of the header damaged; every part size from empty to the maximum; the
write's steps (1 erase and at most 10 programs; pages of 0xFF are not
programmed); a power cut at every step of a write, four ways (the slot
reads as its old images only when the erase did not start, else as
none or the new ones; the other slots keep theirs); a clear; the
factory reset (16 erases, every slot empty).

#### 7.2.2 The storage use (2026-11-10)

The owner asked for a measure of the storage (2026-11-10). padii-store
gives it (`Store::usage`, `padii_store::Usage`) from its key set: the
store keeps the length of each key's newest value (from the open, each
save and each load). It reads no flash.

- **used**: for each key, its value's length and 10 bytes (the record
  header of 8 bytes and the key of 2). Old records and removed ones do
  not count: a collection frees them.
- **capacity**: 14 pages of 4094 bytes (a page less its two state
  bytes): 57 316 bytes. The map keeps its 15th page empty for the
  collection.
- **largest**: the longest value, at most 1024 bytes, that a save
  surely stores now. The rule comes from `sequential-storage` 8's save.
  A save that does not fit the open page goes to the next page; each
  next page first gets the live records of the page after it (the
  oldest), and the save tries again. After 14 pages it fails with
  `Full`. So a save of a record of *r* bytes fails only when every page
  has fewer than *r* bytes free after its live records. The page with
  the fewest live records has at most `used / 14`. So a record fits
  when *r* ≤ 4094 − ⌈`used` / 14⌉, and `largest` is that less 10, at
  most 1024. A longer value can fit too when the pages are not equal.
  A test (`crates/padii-store/tests/budget.rs`) saves and removes values
  at random until the map is full, again and again: no save of up to
  `largest` bytes failed.
- **image_slots**: the slots with images in the image region (§7.2.1).
  The region has one sector for each slot, so it never fills up.

At the schema's worst case (every section at its largest, the secret,
the test key) `used` is 31 904 bytes (56 %) and `largest` is 1024. An
empty map full of 1 KB values (42) has `used` 43 428 bytes (76 %) and
`largest` 982: there `largest` is the useful number, not the percent.

The firmware: core 0's storage task puts the use into a static after
each request, before the waiter wakes (`storage::usage`). Core 1's
config service takes it after each channel request, the boot, a save
and a revert, and `Status` sends it as field 18 (control channel
§8.10). The menu's Stats page shows `used/capacity` in KB (`Storage
31.2/56 KB`; `?` when the store does not know every key).

#### 7.2.3 The capture log (2026-11-11)

The capture proxy's log (stage 1, [M6 plan](../m6-plan.md#the-capture-proxy-owner-2026-11-07-after-the-long-packet-fix);
decisions 2026-11-11): what a USB host did to the pad's device side,
kept on the flash so that it stays after a power cut. It is not in the
settings map. It has 32 KB right below the image region (the table
above), the memory layout's `CAPTURE`; `pad-rp/src/capture/mod.rs`
checks the region against its constant at build time.

| Range (RP2040) | Range (RP2350) | Size |
|---|---|---|
| `0x101D8000`–`0x101E0000` | `0x103D8000`–`0x103E0000` | 32 KB: 8 sectors |

**The format** is padii-proto's (`crates/padii-proto/src/capture.rs`): a
32-byte header (magic `"USBL"`, version 1, the stop, the flags, the
length, the counts, a CRC-32) and the entries. A log with no magic,
another version or a bad CRC is no log: the erased flash and the
GP2040-CE leftovers in this area too. Header byte 6 is the flags: bit 0
is set in a log of the `xsm3` build (below).

**Every device mode** (the second step, 2026-11-11). The driver
wrapper records each mode. Each mode names its *stream reports*
(`Mode::streams` in `pad-rp/src/mode.rs`, a host test checks them
against the identity's encoder):

| Mode | Stream reports (on IN 1, `0x81`) | In full |
|---|---|---|
| Switch Pro | report ID `0x30` | the `0x21` and `0x81` replies |
| Switch 2 Pro | report ID `0x09` | the command replies (bulk IN 2) |
| PS3 | report ID `0x01` | the feature reports (EP0) |
| XInput, XInput++ | the input report (type `0x00`) | the LED report (type `0x01`) |
| HID, keyboard, Switch (HORI), learn | every report on IN 1 | the channel's vendor IN |

**The filters.** They keep the order of the first requests and the
rare packets, and the log does not fill in one second at 1000 reports
a second:

- *Stream reports*: the first 4 after each bus reset in full, then a
  count; a `skipped` event (code 13) gives the count of the run before
  the next entry.
- *Repeated OUT packets*: an OUT packet on an endpoint other than EP0
  that is the same as the last one on that endpoint (its length and its
  bytes) is counted, not kept. The first of a run is in full. A
  `repeated` event (code 14: the endpoint, the count, the first time)
  comes before the next entry. A bus reset starts again. EP0's data
  stages are always in full. The Switch's `21 21` subcommands stay in
  full: each has a new counter byte.

**The arming** (decisions 2026-11-11), at a plug-in only (not after a
restart or a crash) and never in learn mode:

- *L3*, the key above X (B3), held at plug-in: with a boot key, a
  capture in that key's mode (B1 + L3 Switch Pro, B2 + L3 XInput, B3 +
  L3 HID, L2 + L3 HORI, R1 + L3 XInput++, R2 + L3 keyboard). L3 alone:
  the mode at plug-in. L3 is no factory boot key and in no combo (a
  host test).
- *The arm marker*: 16 bytes (`"USBA"`, 1, `arm-next`) at the start of
  the area's last page (`0x101DFF00` on the RP2040). The channel's
  `ArmCapture` (31) and the menu's Maintenance → Capture write it. At
  boot a marker arms a capture in the mode of that boot; the arming's
  erase removes it. It is for the modes with no boot key (Switch 2 Pro,
  PS3) and for a user's bug report. `ClearCapture` erases it too.
  `CaptureData.armed` shows it, and the OLED shows `REC next` in place
  of the profile name while it waits. The log ends before that page
  (the RAM log is 32 512 bytes), so a marker does not touch the last
  log; a log of the first firmware that reaches the page is erased by
  the arm.

**The proxy** (stage 2, 2026-11-11; [M6 plan](../m6-plan.md#stage-2-the-proxy-owner-2026-11-11-built-not-tested-on-the-s16)).
In the host-port build, a Switch Pro boot with `added` at `relay` and
an armed capture runs the proxy: the pad passes each report between
its device side and the device on its host port. The log then has the
entries of both sides on one clock:

- *A host port entry* has bit 7 of its kind (`0x80` to `0x84`;
  `capture::HOST_PORT`). There the pad is the host: `h-setup` and
  `h-out` are what the pad sent to the device, `h-in` what the device
  sent back (`0x80`: an EP0 data stage, with its bytes). `h-event`:
  the attach, the detach, the bus reset, a failed request (`stall`,
  `abort`).
- *A detach on the host port* (2026-11-12): the device side leaves the
  bus too, so the Switch sees a detach, and comes back when the host
  port has a configured device again (at least 0.5 s later). The log
  has `h-event detach`, then the device side's `event detach`; after
  the new enumeration (`h-event attach`, the `h-setup` lines), the
  device side's `event attach` and the Switch's new enumeration and
  handshake. The OLED's relay screen shows the capture's mark in the
  product's place (design §6.8.9).
- *The header*: byte 6, bit 1 (`FLAG_PROXY`). The version stays 1.
- *The filters* run for each side apart: the device's `0x30` reports
  on IN 1 (4 in full after each attach or reset, then a count), and
  the repeated OUT packets of each side.
- *Private data*: the log can hold the device's Bluetooth address and
  the console's. It stays on the owner's PC.

**The XSM3 build.** A capture of the `xsm3` build in XInput can hold
the console's XSM3 challenges (EP0 OUT data stages; the pad's answers
are EP0 IN data stages, which the log keeps as a length only). No key
material is in the log. The flag bit tells `padctl capture get` to
print `made with the xsm3 build: keep it private`.

**The writes** go through core 0's storage task, as a settings save
(§7.2, design §9.4): one flash step at a time, the input loop between
two steps.

- **The arming** (L3 at plug-in, or the arm marker): `main` erases the
  8 sectors before core 1 and the USB start (about 0.4 s; at most 3.2 s
  on the W25Q16JV). A new capture overwrites the last one.
- **The arm marker** (`ArmCapture`, the menu): one page program. When
  the page is not erased (a log of the first firmware), the 8 sector
  erases come first.
- **The save**: up to 127 page programs, page 0 (the header) last, so
  a power cut before the end leaves no magic. Each is under 1 ms: no
  erase during the session with the host.
- **The clear** (the channel's `ClearCapture`): 8 sector erases, one
  step each. The marker goes too.

A UF2 update keeps the log (nothing links there). The full-flash backup
(`pad:backup`) includes it and `pad:restore` writes it back. The
factory reset does not erase it.

### 7.3 Import from GP2040-CE

Decided 2026-10-25: **no import tool, and no protobuf in the firmware.**
The user's profiles go into the gamepadii profile library on the computer
(`gamepadii library pull`, KDL files), and gamepadii writes them to the
new firmware. Global settings (LEDs, OLED, hotkeys, add-ons) are not
carried over; the user sets them again in gamepadii.

Decided 2026-10-25: **the firmware does not keep the old config.**
Flashing a UF2 does not erase the 32 KB at `0x101F8000`, but the firmware
owns that range: at the first boot it finds no valid storage there and
formats it. The backup is the user's job, before the flash:

Our flashing tool and our docs say this before a first flash over
GP2040-CE:

1. Run `gamepadii library pull`, to keep the profiles.
2. For a way back to GP2040-CE, also keep a full backup: `gamepadii
   backup`, a web-config backup, or `picotool save -r 0x101F8000
   0x10200000 old-config.bin` in BOOTSEL.

The text below is the earlier plan, an import in the firmware. It stays
as a reference only.

On first boot, if neither slot is valid and the 32 KB at `0x101F8000` end
with the magic `0xD2F1E365` and the CRC matches, decode the nanopb
`Config` and convert what we keep: profiles, hotkeys, keyboard map,
gamepad options, the LED options and animation profiles, the display
options, the analog options. Then write our slot. The user keeps their
settings. This is the only place where a protobuf decoder is needed; a
minimal one for proto2 varints, strings and submessages is small.

### 7.4 Hotkeys and the Fn key

Decided 2026-10-25. Profiles own their hotkeys (gamepadii wish 8), so a
profile could remove the hotkey that leaves it. To prevent that, the
system functions live on one **Fn key**, outside every profile. On the
S16 the Fn key is the turbo key (GPIO 14 in GP2040-CE data; in the board
file as `turbo` since 2026-10-25, not yet checked on the S16; the learn
wizard confirms it). This follows the fork today, where a hold
of the turbo key opens the menu.

The model says which key is the Fn key. Newer Haute42 models have a
dedicated one: the Emotion-17 has an Fn key at the top left with Turbo
next to it (owner, from photos, 2026-10-25). There the Fn key is only
Fn, and Turbo is a normal key that a profile maps (to turbo by
default). On a model like the S16, with no Fn key, the Turbo key
doubles as Fn, and its tap is turbo.

The Fn key is a tap-hold key:

| Gesture | Action | Stored |
|---|---|---|
| Hold alone for the long-hold time | the **main menu** (OLED): theme, default mode, LEDs, BOOTSEL | global, never in a profile |
| Fn + Home (A1) | the main menu, at once | global |
| Fn + Start (S2) | the **quick settings** layer, at once: LEDs, SOCD, D-pad, the input mode | global |
| Fn + Select (S1) | the **variant layer**, at once: the running profile's favourite and recent variants, and the Variant page (§7.1.2; it replaced the user layer, 2026-11-11) | global |
| Fn + Capture (A2) | the **profiles** layer, at once: P1–P16, one slot per key (round 9; P12 on the Profiles page only since 2026-11-11), and the Profiles page | global |
| Hold for less, with other keys | **Fn + key**: turbo on that key, on or off (since round 12); a key with a shift entry keeps it (SOCD, LEDs, a button…) | each profile |
| Tap alone (within about 300 ms) | the **zen mode** cycle by default (round 12); a button or a direction if the profile sets one | each profile |

(Entry points decided by the owner on 2026-10-26; before, Fn + Start
opened one "system layer" with the menu inside.)

- The long-hold time is a global setting. The default is **3 s**
  (5 s from 2026-10-25, 3 s since 2026-10-26: the entry keys are the
  fast way, and the hold must not catch a slow Fn + key).
- A tap is known only when the key goes up before the long-hold time. So
  the tap action always comes late. gamepadii must not offer a game
  button for the tap, or must offer an "immediate" mode that has no tap
  and no long hold (then the fallback combo below opens the system
  layer).
- A model with no Fn key uses a fallback combo (S1 + S2 held) for the
  system layer. Until the model is confirmed, only the keys that every
  model of the board has open the system layer (§6.7).
- A profile cannot change the system layer. It can change only the tap
  and the shift layer.

**The layers** (decided 2026-10-25; the fixed keys and the entry
points 2026-10-26). While a layer or the menu is open, the pad
sends a neutral report to the host (no buttons, sticks centred), so
nothing reaches the game. The OLED draws the pad from the model data
with the label of each key.

*Fixed keys* (the function-key row; not configurable; every Haute42
model has these keys):

| Key | Xbox / PS name | Action in a layer and the menu (owner, 2026-10-26) |
|---|---|---|
| S2 | Start / Options | confirm: on a layer's keys page it opens the menu; in the list it opens the entry; in an entry it keeps the choice; on BOOTSEL its hold of 2 s confirms; on Factory reset its hold of 5 s confirms |
| A1 | Home / Guide / PS | exit, from any page, dropping a choice not kept |
| S1 | Select / Back / Share | back one level: an entry → the list → the layer it came from (or out); the Profiles or the Variant page that a layer's list key opened → that layer; in Maintenance, an entry → the Maintenance list → the list; on a layer's keys page, out (or back to the menu, when the menu opened it) |
| A2 | Capture / Touchpad | save: write the current settings to flash (a layer's keys page) |

*The list key* (owner, 2026-11-11): in the profiles layer and in the
variant layer, the big thumb Up (`layer::LIST_KEY`) is labelled "List".
It opens the menu's page of the same items: the Profiles page, the
Variant page. Back on that page goes back to the layer, as Back on the
list goes back to the layer that opened the menu. When the menu's list
opened the page, Back goes to the list. L1/R1 on that page go to
another entry's page; Back there goes to the list. A pick on the page
is a go key, as before. The two layers work the same way, so the
profiles layer has no key for P12 (below).

The BOOTSEL hotkey (S1 + S2 + A1 held 2 s) works from anywhere, a layer
open or not: core 0 checks it on the raw keys. In a layer, a press of one
of its keys while another of them is held is dropped, so the hotkey on
its way does not open the menu or exit.

The save key is the only way to keep a change without a computer,
because nothing saves to flash as a side effect: quick changes are RAM
only until saved. BOOTSEL is only in the full menu, in its Maintenance
list (below), with a confirmation (a hold of S2 for 2 s). No Fn + key
shortcut opens it. The BOOTSEL keys at plug-in (S1 + S2) and the
BOOTSEL hotkey do not change.

The factory reset is on the control channel: `FactoryReset` with its
confirm token (control channel §8.10), which `padctl factory-reset --yes` and
gamepadii send. It erases the config storage, the XSM3 key material
too, and the image region (§7.2.1), and the pad restarts with the
factory config.

The full menu has a **Factory reset** entry too (owner, 2026-11-05: "Yes,
with a hold to confirm"), in the Maintenance list after BOOTSEL. Its page says what the reset
erases: every profile, the settings, the presets, the game slot and
the XSM3 keys. Start held for 5 s confirms (`menu::FACTORY_RESET_HOLD_MS`;
BOOTSEL's 2 s is too short for a step that erases the settings). A
release before that, Back or Home does nothing. The layer stays open
on core 0 (the neutral report) until the reset. Core 1 then runs the
channel's path (`Service::factory_reset`): core 0's storage task
formats the store one flash step at a time, so the 1 ms input path
never waits for a whole erase. Then the pad resets with no hand-off,
as after the channel's `FactoryReset`. If the format fails, the banner
says "Factory reset / failed" and the pad runs on with its RAM config.

**Maintenance** (owner, 2026-11-05: "factory reset should not be so
easy to access. Can we put bootsel and factory reset under another
menu?"). The list's last entry, after Save, opens a submenu, the
Maintenance list: Stats, Credits, BOOTSEL, then Factory reset
(`menu::MAINTENANCE`, `pad-rp/src/menu/maintenance.rs`). Stats and
Credits are the read-only pages of the About entry, which was on the
list before (owner, 2026-11-10: "can we move this about to the
maintenance submenu and split into the stats and the credits?"; screen
§6.8.3). The list opens on Stats. Up/Down move (around the ends),
Start, A or Right opens an entry, a back key goes back one level: an
entry's page → the Maintenance list (on that entry) → the list (on
Maintenance). L1/R1 do nothing on these pages, and the list's L1/R1
groups skip Maintenance. So the factory reset page is at least four
key presses from the list (Up, Start, Up, Start), then the 5 s hold.
BOOTSEL and Factory reset keep their own holds.

*Quick functions* (the large keys; global; gamepadii can change them;
the defaults come from the model data). Decided 2026-10-25. They show
in the quick settings layer (Fn + Start). Since round 9 the profiles
layer (Fn + Capture) has a fixed key per slot, and the table's
favourites are ignored. The D-pad keys move a selection only inside
the menu.

Default layout for the S16 and the S13. It uses only keys that both
models have, so the same defaults work on both:

```
 Right hand, top row:     X/□      Y/△      RB/R1    LB/L1
                         (free; Fav 1–4 until round 9)

 Right hand, bottom row:  A/×      B/○      RT/R2    LT/L2
                         Colour−  Colour+  Bright−  Bright+

 Left hand:  extra Up  = input mode (picker)
             Left      = SOCD mode (cycle)
             Down      = D-pad mode (cycle)
             Right     = LEDs on/off
             thumb Up  = LED effect (cycle)

 Free on the S16: the second L3, L3, R3 (the S16-only keys)
```

- SOCD and the D-pad mode are cycle keys: one press goes to the next
  mode. After a cycle key, the OLED shows the new value (for example
  "SOCD: last wins").
- Favorite profiles (until round 9): four keys, each went to one
  profile slot. The schema keeps `QuickFn::Favorite` (code 1) for
  compatibility: it still validates (a slot 0–15), and the firmware
  ignores it (no label, no action); the factory table has none since
  round 9 (`factory-global-s16.cbor` re-blessed).
- The *adjust* keys (brightness, colour, the SOCD, D-pad, LED effect
  and theme cycles, LEDs on/off) keep the layer open; the *go* keys (a
  favourite, a mode in the picker, save) close it, unless the global
  "keep open" setting is on (round 8, 2026-10-26; before, every quick
  function closed it). Any layer closes by itself 10 s after the last
  key.

**The input mode picker.** A change of input mode makes the pad
re-enumerate (it leaves the bus and comes back as another device), so it
is not a cycle key. The input mode key opens a picker: the OLED shows one
mode on each large key (XInput, HID, Keyboard, Switch, …), and a press
on a mode's key switches to it. The new mode lasts until the next
plug-in, as the fork's one-boot mode; the save key makes it the default.
Two other ways stay: a key held at plug-in (M1, it does not change the
saved default) and gamepadii (`SetMode`).

**The profile's mode** (decided 2026-10-26). A profile can have an
input mode (optional; empty means the global default mode). The pad
reads it only at plug-in, so a profile switch never makes the pad leave
the bus in the middle of a game. At plug-in the mode is the first of:

1. a boot key held;
2. the mode of the profile that starts (the saved default profile);
3. the global default mode (XInput).

When the active profile's mode differs from the running mode, the mode
is **pending**: the OLED marks the mode with a pending icon (after the
name, or a changed mode icon in the icon sidebar), until the next
plug-in. In the system layer the input mode key then offers **apply
now**: one press re-enumerates in the pending mode, for a PC game that
the user paused first. On a console a wrong mode is not recognised at
all, so nothing is lost by a change there. Proposal, to test: if the
host has not configured the device in the running mode (no
`SET_CONFIGURATION`, or no report was ever read), the pad applies a
pending mode at once.

As built (M2 part D, 2026-10-26): the mode is field 9 of the profile
record. The boot keys and the default mode come from the global section
(the factory ones are M1's, changed on 2026-10-30). Several boot keys held at once count as
none, so the profile's mode decides; after a crash reset no boot key is
read. A profile with no mode never makes a pending mode (it runs in any
mode), so a boot key choice on such a profile shows nothing. The
pending mode is a flag in the snapshot; the icon and "apply now" come
with the system layer (part E) and the menu (part G).

**Profile switch** (M2 part D). `request_profile(slot)` (for the system
layer and the channel): core 0's storage task reads the slot's sections,
core 1 decodes and resolves them (the factory default for a missing or
broken one) and hands the new pin map and settings to the input loop,
which swaps them between two passes. The pipeline keeps its state (the
debounce times, the SOCD and 4-way press orders), so a key held across a
switch does not bounce, and the USB device stays as it is. Unsaved
changes of the profile that was active are dropped by a switch (only the
active profile is in RAM); unsaved global changes stay.

**Boot keys** (decided 2026-10-25, built in M1, `pad-rp/src/profile.rs`;
since M2 part D read from the global section, with these as the factory
default; the Switch Pro, HORI and XInput++ keys from the owner,
2026-10-30). Hold one key while you plug in the pad; the pad starts in that
mode for this boot. With no key held, the pad starts in the starting
profile's mode, else the global default mode (XInput by default).

| Key (Xbox / PS name) | Input mode | USB ID |
|---|---|---|
| B1 (A / Cross) | Switch Pro (since 2026-10-30; HORI before) | `057E:2009` |
| B2 (B / Circle) | XInput | `045E:028E` |
| B3 (X / Square) | HID gamepad | `1209:0001` |
| L2 (LT / L2) | Switch (HORI; since 2026-10-30) | `0F0D:0092` |
| R1 (RB / R1) | XInput++ (since 2026-10-30) | `1209:0005` |
| R2 (RT / R2) | keyboard | `1209:0002` |
| R3 (decided 2026-10-25) | learn (button *n* is GPIO *n*, for the learn wizard, §6.7) | `1209:0003` |

- B1 is the Switch Pro, the Switch mode for most players. The HORI mode
  moved to L2; it can go later if the Switch Pro keeps working well
  (owner, 2026-10-30).
- B2 and B3 are where the GP2040-CE defaults put the same kinds of mode
  (B2 XInput, B3 the HID mode that GP2040-CE calls DInput), and R2 is
  its keyboard key. A player who comes from the fork keeps the habit.
- R1 is XInput++. B4 stays free (the Haute42 defaults use it for PS5,
  which is parked, §5).
- R3 is learn mode: it is outside the eight keys that GP2040-CE reads at
  boot (B1–B4, L1, L2, R1, R2), so the platform modes keep those keys
  (B4 and L1 stay free for modes to come), and a thumb key (a top-row
  key on the S13) is not held by accident at plug-in.
- No boot key is S1, S2, A1 or A2. S1 + S2 at plug-in is BOOTSEL (it is
  checked first), and S1 + S2 + A1 and S1 + S2 + A2 are the BOOTSEL and
  panic-test combos. All seven boot keys are common keys of the board,
  so every model has them.
- A global record saved with the boot keys in full (before the sparse
  saves) keeps its own keys: there B1 stays the HORI mode, and L2 and
  R1 come from the factory set.

**The order of the modes in a list** (owner, 2026-10-30). A list that
shows the input modes to the user puts them from the best supported and
recommended to the least:

1. XInput++ (`xinput-plus`)
2. Switch Pro (`switch-pro`)
3. Switch 2 Pro (`switch2-pro`; unverified, M4 part B)
4. Xbox, the plain XInput mode (`xinput`)
5. HID (`hid`)
6. Keyboard (`keyboard`)
7. HORI (`switch`)
8. PS3 (`ps3`; unverified, M6 part 1)

Learn mode is not in the lists: it is a tool mode. The source is
`InputMode::MENU_ORDER` in `padii-config`. The menu's Input mode and
Default mode lists, padctl's help and its messages, and gamepadii use
it. The codes on the wire do not change (`InputMode::ALL` is in the
order of the codes). The boot keys do not change. The Switch 2 Pro
mode goes right after the Switch Pro (owner); it has no boot key. The
PS3 mode (M6 part 1, 2026-11-06) goes last until a PS3 takes it; it has
no boot key (§5.4).

**The texts and the host of each mode** (2026-11-03). One table in
`padii-config`, beside the codes, for the OLED, the menu, padctl and
gamepadii. It is not on the wire.

| Mode | `name` (the lists) | `short_name` (the sidebar) | `host` | `button_names` |
|---|---|---|---|---|
| `xinput` | Xbox | Xbox | PC | Xbox |
| `hid` | HID | HID | PC | Xbox |
| `keyboard` | Keyboard | Kbd | PC | Xbox |
| `switch` | Switch | Switch | Switch | Switch |
| `learn` | Learn | Learn | PC | none (the keys) |
| `switch-pro` | Switch Pro | SwPro | Switch | Switch |
| `xinput-plus` | XInput++ | XIn++ | PC | Xbox |
| `switch2-pro` | Switch 2 Pro | Sw2Pro | Switch 2 | Switch |
| `ps3` | PS3 | PS3 | PS3 | Ps |

- The texts are the ones the OLED showed before the table: the firmware
  takes `Mode::name` and the menu's `mode_label` from it, so the fonts
  of the mode pages do not change.
- `short_name` has at most 6 characters (`InputMode::SHORT_NAME_LEN`),
  so the sidebar keeps its width. When `name` fits, it is the same.
- `host` is the host the mode is made for (`Host`: PC, Switch,
  Switch 2, PS3). Another host can take it too: the HORI pad and the Switch
  Pro work on a Switch 2.
- The table is in `padii-config`, not `padii-proto` or `padii-screen`: the
  codes are there (`padii-proto` takes `InputMode` from it), and the
  firmware's logs and a host tool need the texts with no display code.
- Two or more boot keys held at once: the default mode. Other keys held
  do not count.
- After a crash reset the boot keys are not read (the keys may still be
  held from the game), so the pad comes back in the default mode.
- Later the boot keys become profile data (design §6.7: "the default
  pin map, hotkeys and boot keys for this model"), and gamepadii can
  change them.

The layer works like a prefix key in Emacs (`C-x`, then a key), and the
OLED labels are its which-key: they show what each key does now.

**As built (M2 part E, 2026-10-26).** Not yet tried on the S16 (the
next hardware round, `docs/m2-rounds.md`). The entry points, the fixed
keys and the menu changed in round 8: see *As built (round 8)* below,
which wins where the two differ.

- *The Fn key* is model data: `fn_key = "turbo"` in the S16's model
  file (checked: a key of the model). The S13 has none, so it uses the
  fallback combo: S1 + S2 and no other key, held 1 s. The BOOTSEL hotkey
  (S1 + S2 + A1, 2 s) never opens the layer: with A1 held the sample is
  not the combo. The combo opens again only after it is let go.
- *The engine* (`padii_core::SystemKeys`, pure, host-tested): the Fn key
  is down from its press edge. Held alone (no other key at any pass of
  the hold) for `fn_hold_ms` (default 3 s), it opens the menu. S2
  pressed while Fn is held opens it at once (S2 first, then Fn, does
  not). A key pressed while Fn is held takes the shift layer until it
  is released, even after Fn goes up; keys held before Fn stay game
  keys. Released alone before the hold time, Fn is a tap: the profile's
  tap action for 50 ms. The S16's factory tap is Turbo, which is data
  only (no turbo engine yet): **a tap does nothing visible**. The Fn key
  never reaches the host, nor the map. Learn mode has no Fn key (the
  wizard must see Turbo).
- *The shift layer* is the profile's `shift` key map laid over the pin
  map (`Profile::shift_map`). Its actions are the profile's key actions
  (codes 0–3: a button, a direction, none, turbo). The system actions of
  the examples above (SOCD, LEDs) are not key actions in the schema, so
  a shift key cannot do them yet (an open question).
- *While the layer is open* the report is neutral (only the counter
  moves). Keys held when it closes, and the key that closed it, wait
  for their release, so nothing leaks into the game.
- *Fixed keys*: S2 closes, S1 goes back (on the first page: closes), A1
  opens the menu (part G, below), A2 saves every changed section (the OLED says "Save: done"
  or "Save: failed").
- *Quick functions* (the defaults above): Fav 1–4 switch to slots 0–3
  (the active one is underlined; a press on it does nothing). Colour−
  and Colour+ say "LED colour: not yet" (M3). Bright− and Bright+ step
  the brightness through the brightness steps (below; 0 is off); the
  lights scale with it (the factory 67 % is the M1 colours). LEDs on/off sets
  0 % and back to the last level. The LED effect key steps the global LED
  setting through the menu's list ("From profile", then each built-in
  effect, around; M3 part C) and says "LED effect: Rainbow". SOCD and D-pad cycle the active
  profile's setting. A theme key (none by default) cycles the themes.
  Each shows its new value on the OLED for 1.5 s; the change is RAM
  only (the unsaved icon) until A2.
- *The picker*: each boot key's key shows its mode (B1 SwPro, B2 Xbox,
  B3 HID, L2 Switch, R1 XIn++, R2 Kbd; not learn mode). The running mode is
  underlined; a press on it makes it the default mode in RAM. Another
  mode restarts the pad in it, and makes it the default mode in RAM (A2
  then saves it). With a pending mode, the input mode key reads "Now"
  and restarts in the pending mode, without changing the default.
- *The restart* (`pad-rp/src/restart.rs`, `handoff.rs`). embassy-usb
  (0.6, and 0.7 since 2026-12-11) builds the device once, from `'static` buffers, for one identity; the
  endpoints belong to tasks that never end, and embassy-rp's
  `Bus::disable` does nothing, so the device cannot be built again in
  place. The pad restarts with the watchdog instead, and the host sees a
  re-plug. A record in RAM that the reset keeps (`.handoff`, 1280 bytes
  right after the crash record in SRAM4, NOLOAD; 1792 bytes since
  2026-10-29, 2816 bytes since the profile's field 17, below) hands the next boot the
  mode, the active slot, whether the mode was picked, and every section
  that differs from the flash, as the CBOR a save writes (CRC-32 over
  it). Since 2026-10-29 it also carries the game slot (below). That boot loads the slot, lays the carried sections over it (they
  stay unsaved), uses the mode, reads no boot key and no BOOTSEL keys,
  and holds back the keys held through the reset until their release. A
  power cut clears the record (the CRC fails), so the mode lasts until
  the next plug-in. The restart waits for any flash step to end.
- *The unsaved-changes prompt*: a favourite key whose switch would drop
  unsaved changes (the active profile's name or content; global changes
  survive a switch) shows "Unsaved changes / A2: save / P3 again:
  discard". A2 saves, then switches; the same favourite key discards and
  switches; any other key goes back to the first page.
- *Cost*: core 0 pays two compares a pass while nothing happens (the
  engine, and the hand-off of an opening or a press to core 1: one
  atomic and the wake signal, only on those passes).

**As built (2026-10-29): the game slot through a restart.** Not yet
tried on the S16 (`docs/m3-rounds.md`). The decision: "The game slot
for a game launcher" ([decisions](../decisions.md), 2026-10-29). A
game launcher puts a game slot through gamepadii; when the game needs
another input mode, the pad restarts, and the game slot stays.

- *The record* (`pad-rp/src/handoff.rs`, version 2). Bytes 14–15 hold
  the game slot's length (0: not set). The game slot's CBOR (its full
  `ProfileRecord`) follows the carried global, meta and profile
  sections. The CRC-32 covers it too. A record of version 1 (before the
  game slot) is refused.
- *The size rule.* Each part has its own room at its maximum: global
  512 B, meta 32 B, profile 1024 B, game slot 1024 B, after a 20 B
  header: 2612 B (1764 B before the profile's field 17, when a profile
  was at most 600 B). So all parts always fit together, and no part
  pushes out another one. The `.handoff` region is 2816 B now (1792 B
  before field 17, 1280 B before the game slot),
  at the same address in `memory-rp2040.x` and `memory-rp235x.x`; the
  rest of SRAM4 has no user. A check in `handoff.rs` stops the build
  when the record grows over the region, and a host test compares the
  region with the linker scripts.
- *Active as before.* A set game slot is always the running profile
  (the channel has no state "set but not active"). So the record holds
  the bytes only. The next boot (`main.rs`) resolves them as `Apply`
  does, and core 0 runs the game slot from the first input pass. The
  config service gives it to the channel (`Service::restore_game`), so
  `Status` shows the game-slot flag and `GetSection` reads it. The
  OLED shows the running settings, as before the restart.
- *The LED presets.* After the slot index is built, the config service
  checks the game slot's presets against it
  (`Service::check_game_presets`). A preset that is gone drops the game
  slot, with a log line: `Apply` refuses a game slot that names a
  missing preset (`216`), so the restart does not keep one. A preset
  is gone when it was only in the overlay (written, not saved): a
  restart loses the overlay. Until the check, the lights show the
  fallback for a missing preset, as for any profile.
- *No restart loop.* The boot after a restart takes the mode of the
  record. It reads no boot key, and not the profile's or the game
  slot's `mode`. The game slot's `mode` makes no pending mode (the
  screen's and `Status`'s pending mode read the active profile only)
  and no restart: its `Apply` does not restart, and `Restart { Pad }`
  uses the one-boot mode, else the active profile's mode, else the
  default mode. So nothing restarts the pad on its own after the
  boot. A launcher that needs a mode sends `SetMode { one_boot }` and
  `Restart`.
- *What clears it.* A power cut or a plug-out (the record fails its
  CRC), BOOTSEL and a factory reset (no hand-off), and as before a
  profile switch, `Revert`, `ClearGameSlot` and a change from the pad's
  keys. A mode picked in the system layer is not a change of the
  config, so it keeps the game slot.
- *Cost.* The config service's task frame is 3 268 B (+224 B: the game
  slot passed to the task). `restart::restart` writes the record in
  place, so its frame left the list of the largest (it was 2 444 B).

**As built (M2 part G, 2026-10-26): the small menu.** Not yet tried on
the S16. Superseded in round 8 (below): the picker line became
full-screen pages, and the keys changed. A1 in the system layer opened it (`pad-rp/src/menu.rs`, pure,
host-tested; the screens in padii-screen's `menu.rs`, design §6.8.3).

- *The list*: Theme, Default mode, LEDs, BOOTSEL, each with its icon.
  Up/Down move (both Up keys of the S16; around the ends), A1 or Right
  opens an entry, S1 goes back to the keys page, S2 closes the layer.
  The cursor stays where it was for the next time.
- *The picker line* (owner, 2026-10-26): inside an entry Left/Right
  change the choice and the bottom line shows it, A1 keeps it (RAM: the
  unsaved icon) and goes back to the list, S1 goes back without it, S2
  closes the layer without it. Until A1 the choice is a preview: the
  RAM config does not change.
- *Theme*: the whole screen is the main screen in the chosen theme, with
  the user's inverted bar and sidebar settings, and the key map live
  (the host still gets the neutral report); "◀ Tiny8 7/8 ▶ A1 keep".
- *Default mode*: XInput, HID, keyboard, Switch (not learn mode); A1
  makes it the global default mode. The line says "A1 next plug-in":
  no re-enumeration here, the layer's input mode picker does that.
- *LEDs*: three rows (round 18), Up/Down between them, Left/Right on
  the value. *Effect*: "From profile", then the effects that the lights
  run (`LedEffect::implemented`), each at the setting's speed (the page
  has no room for a speed row: padctl and gamepadii set it). *Colours*:
  "From profile", the default colours, each colour set. A preset that
  gamepadii set stays as a choice after "From profile", so A1 on it
  changes nothing (the menu offers no other presets). *Brightness*: the
  brightness steps (below; 0 is off). The lights preview the three at
  once (M3 part C: the config service gives the lights the settings,
  and puts the brightness in the snapshot). A1 keeps the three in one
  edit. The colour quick functions (`ColourPrev`, `ColourNext`, B1 and
  B2 in the factory quick settings) step the global colours through the
  same list, as `LedEffectCycle` steps the effect.
- *BOOTSEL*: "A1 hold 2 s: BOOTSEL · S1 back". While A1 is held a bar
  fills; at 2 s the pad restarts into the ROM's USB bootloader, the path
  of the BOOTSEL hotkey (after any flash step). A release before that
  does nothing. Core 0 sends only presses, so core 1 reads A1 from the
  snapshot each 20 ms during the hold.
- *Cost*: none on core 0; the drawing and the hold are on core 1.

**As built (round 8, 2026-10-26): the entry points, the layers, the
menu pages.** Not yet tried on the S16 (`docs/m2-rounds.md`, the next
round). Code: `padii-core/src/fnkey.rs` (the entry), `pad-rp/src/layer.rs`
(the layers), `pad-rp/src/menu.rs` (the menu), the screens in
padii-screen's `system.rs` and `menu.rs` (design §6.8.3).

*Entry points* (core 0's `Opened`, core 1's `layer::Open`):

| Gesture | Opens | Title in the bar |
|---|---|---|
| Fn held alone 3 s (`fn_hold_ms`) | the menu | ≡ Menu |
| Fn + Home (A1) | the menu | ≡ Menu |
| Fn + Start (S2) | the quick settings layer | Quick settings |
| Fn + Select (S1) | the variant layer | Variants |
| Fn + Capture (A2) | the profiles layer | Profiles |
| the fallback combo (no Fn key: S1 + S2 for 1 s) | the menu, with the three layers as its first entries | ≡ Menu |
| Fn + any other key | that key's Fn + key action (the profile's `shift` map; unchanged) | – |
| Fn tapped alone | the profile's tap action (Turbo, data only: nothing yet) | – |

- Only one entry key opens: an entry key pressed while another one is
  held, or two in the same pass, opens nothing (they are Fn + key
  presses then). So Fn + S1 + S2 + A1 is the BOOTSEL hotkey and nothing
  else.
- The key that opened a layer waits for its release before it acts in
  the layer: the Start that opened the quick settings does not open
  the menu too.
- *The variant layer* (2026-11-11, §7.1.2) replaced the user layer,
  which had the fixed keys only. *The schema* is unchanged: a second quick-function
  table for it (and a page for each layer) can come later as new
  global fields, because field indexes are append-only (§7.1); this
  round needed none.
- *The profiles layer* (round 9: P1–P16, below) holds the favourites P1–P4 (from the `quick`
  table, the factory keys B3, B4, R1, L1; the active one underlined),
  with the unsaved-changes prompt as before. The quick settings layer
  shows the other quick functions; its picker is as before.
- *Each layer's badge* (owner, 2026-10-26; replaced in round 9 by the
  icon left of the title, below): the which-key page shows the
  layer's icon and short name (Quick, User, Profiles) at the right edge,
  as low as it stays clear of the labels (the bottom right on most
  pages); the icon alone at the bottom right where the name does not
  fit. Icons from Cozette: a gauge (U+F0E4), a person (U+F007), a list
  (U+F03A); the menu's bar has ≡ (U+2630) before "Menu".
- *Adjust and go keys*: see the quick functions above. `keep_layer_open`
  now means "also after a go key".
- *Idle close*: 10 s after the last key (a press, or the release of a
  BOOTSEL hold), from any page; a choice not kept is dropped. Never
  while Start is held on the BOOTSEL page.

*The menu* (`pad-rp/src/menu.rs`): full-screen pages in the list's
style, the hints on one small bottom line.

- *The list*: Theme, Default mode, LEDs, BOOTSEL (with the three layers
  first on a model with no Fn key: seven entries, four lines shown, a
  scroll mark). Up/Down move (around the ends), Start or Right opens an
  entry, Back goes back to the layer the menu came from (or out), Home
  exits. The cursor stays where it was.
- *Theme*: the eight themes, four lines, a scroll mark; each name in its
  own theme's small font, and the whole page drawn in the theme under
  the cursor with the user's bar setting. The configured theme has a
  check mark. Start keeps it (RAM: the unsaved icon), Back returns
  without a change.
- *Default mode*: XInput, HID, Keyboard, Switch; the running mode tagged
  "now", the saved default checked; the note "applies at next plug-in".
  Start makes it the default (RAM).
- *LEDs*: two rows, "Effect ◀ Pressed ▶" and "Brightness" with a bar of
  ten cells and the percent. Up/Down select the row, Left/Right change
  it; the lights preview the brightness. Start keeps both, Back or Home
  drop both. Hint: "Start keep · Back".
- *BOOTSEL*: the title, "Hold Start 2 s", a bar that fills, "Back to
  leave". At 2 s the pad restarts into the ROM's bootloader.

**As built (round 9, 2026-10-26): the layer icons, P1–P16, the full
menu, the menu keys.** Not yet tried on the S16 (`docs/m2-rounds.md`,
the next round). Owner feedback from the round 9 hardware round.

- *The layer's icon* goes left of the title in the bar of every
  which-key page (quick settings, its picker, user layer, profiles), as
  the menu's ≡ before "Menu"; the badge at the bottom right is gone
  (design §6.8.3).
- *The profiles layer*: P1–P16 on the 16 keys that are not Start,
  Back, Home, Capture or Fn (`layer::PROFILE_KEYS`), in a reading order
  of the pad:

  | Slot | Key | Where |
  |---|---|---|
  | P1–P4 | B3, B4, R1, L1 | right hand, top row, left to right |
  | P5–P8 | B1, B2, R2, L2 | right hand, bottom row |
  | P9–P11 | Left, Down, Right | left hand |
  | P12 | none (Up until 2026-11-11) | the Profiles page only; Up is the list key |
  | P13, P14 | L3, R3 | the small keys |
  | P15 | the second Up | above the left hand |
  | P16 | the second L3 | S16 only |

  The same key is the same slot on every model; a model without the key
  has no key for that slot (the S13: no P16). Since 2026-11-11, P12 has
  no key: Up opens the Profiles page (above, "The list key"). The other
  slots kept their keys. The active slot is
  underlined, an empty one (no stored profile) a short dash. A slot with a
  profile switches (the unsaved-changes prompt as before; its key again
  discards); an empty one shows "P5: empty" and the layer stays.
  A key held when the profile changes keeps its old action until it is
  released (a latched key, owner 2026-11-02, design §6.4). In a layer
  this does not show: the open layer already took the held keys away.
  It shows on a switch from gamepadii (`SetProfile`) or a profile
  hotkey (Fn + key, profile next or previous).
- *The menu has everything the quick settings layer has* (owner):
  Profiles, Input mode, SOCD, D-pad, LEDs, Theme, Default mode, Save,
  BOOTSEL, in that order (what a player changes most first); Variants
  (the Variant page, §7.1.2) comes after Profiles; on a model with no Fn
  key the quick settings layer comes first (the menu's Profiles and
  Variants pages replace the other two layers' entries there). The
  list scrolls.
  - *Profiles*: the 16 slots with their names (`P3 Tekken`), the empty
    ones tagged `empty`, the active one checked. Confirm switches (a go
    key), with the prompt ("Start again: discard", A2 saves; another
    key goes back to the menu); an empty slot shows the banner.
  - *Input mode*: XInput, HID, Keyboard, Switch, the running one tagged
    `now`. Confirm on another one restarts the pad in it and makes it
    the default (in RAM), as the picker; on the running one it becomes
    the default mode. The picker's "apply now" (a pending mode) is only
    in the quick settings layer for now.
  - *SOCD*, *D-pad*: the active profile's mode checked; confirm sets it
    (RAM, the unsaved icon).
  - *LEDs*: as round 8 (effect and brightness). No colour row: the
    colour keys say "not yet" until M3, so the page offers nothing
    there; LEDs off is brightness 0.
  - *Save*: confirm on the list saves at once ("Save: done"); the menu
    stays.
- *The menu's keys* (owner): confirm is Start or A (B1); back is Back,
  B (B2), L3 or R3 (and the S16's second L3); Home exits. Both Up keys
  are Up: the big thumb Up is never a confirm key (some models, e.g.
  the S12 Pro, have no other Up), on every model. The BOOTSEL page's
  hold is Start only (the hold reads Start's pin). In a layer's keys
  page the keys keep their functions: B2 is P6 in the profiles layer,
  not back.
- *Value lists, groups and pages* (owner, 2026-10-28): A on the LEDs'
  Effect or Colours row, or on the Theme page's Theme row, opens a
  vertical list of the row's values (also the Rumble page's Effect and Colour rows,
  2026-10-29); A or Start picks, a back key goes back with no change.
  A pick keeps the picked value at once (owner, 2026-10-29): one
  `edit_global` for a global setting, one `edit_profile` for the rumble
  effect or colour, no edit for the value that the setting has. A back key on the
  page after that does not drop it. Only the picked row is kept: the
  page's other Left/Right changes stay a preview until Start. L1/R1 go to the previous/next entry's page. L2/R2
  move a page in a vertical list and stop at the ends. The key table is
  in screen §6.8.3.
- *N15 fix*: the LEDs page chose its font from the shown effect's name,
  so Left/Right changed the page's look ("From profile" is wider than
  "Pressed"). The font now fits every choice. Only the Theme page draws
  in another theme (`menu::preview_theme`; a host test).
- *Sparse saves*: see §7.1.
- *Stack check*: `mise run firmware` runs `tools/stack-frames.py` on the
  RP2040 release ELF and fails if one function's frame is larger than
  half of core 1's stack (`CORE1_STACK`, 32 KB): the frames from
  `sub sp, #N` and from `ldr rX, [pc]` + `add sp, rX` in
  `arm-none-eabi-objdump -d`. Today the largest is 16 292 B, the
  config service task's future written in place at spawn (the same
  before round 9), 92 B under the limit (round 11: 1 724 B, below).

**As built (round 11, 2026-10-27): the Theme page's three rows, unsaved
against the flash, the channel's state in a static.** Not yet tried on
the S16 (`docs/m2-rounds.md`, the next round).

- *The Theme page* (owner, 2026-10-27; in the style of the LEDs page):
  three rows, `Theme ◀ Modern B ▶`, `Bar ◀ Normal ▶`, `Sidebar ◀ Icons
  ▶`. Up/Down pick the row (around the ends; the selected one framed),
  Left/Right change its value: the build's themes (around the ends);
  Auto, Normal, Inverted; Auto, Text, Icons. "Auto" ("Theme" before
  2026-10-27) is the setting not set, the theme's own choice (the schema's `None`); a row left on
  it keeps `None`, so a later change of the theme's own choice still
  reaches it, and a set value moved back to "Auto" is `None` again.
  The whole page (bar and rows) is drawn in the chosen theme with the
  chosen bar and sidebar style (`menu::preview_look`); the sidebar is
  not on this page, so where the chosen style is the icon sidebar the
  Sidebar value has the icon sidebar's gamepad (8 × 5) before it (on
  Tiny8, whose own choice is icons, "Auto" shows it too). The theme's
  name is in the theme's own small font where it fits (every shipping
  theme); the labels in the theme's small font, else Tiny8 (DOS,
  Commodore, Arcade); the font fits every value of the Bar and Sidebar
  rows, so Left/Right there do not change it (N15). Confirm (Start, A)
  keeps all three in RAM (one edit of the globals, the floppy), back
  (Back, B, L3, R3) and Home drop all three. The scrolling theme list
  is gone. The quick settings' theme key is unchanged (it cycles the
  theme only). Design §6.8.3.
- *Unsaved means "differs from the flash"*: see §7.1, "As built (round
  11)". With the Theme page: a theme changed and changed back leaves
  nothing unsaved.
- *Stack*: the channel's `Service` (the overlay, the 4 KB staging
  buffer, the slot index, the game slot) and its 2 KB reply buffer are
  a `static` in `config_service.rs` (`CHANNEL`, a `StaticCell`), not
  locals of the task: the task future, which embassy builds on core 1's
  stack at spawn, shrank from about 16.3 KB to 4.9 KB, and its spawn
  frame from 16 292 B to 1 724 B. One owner, no `unsafe`: the task
  calls `StaticCell::init_with` once (a second call panics) and the
  task is spawned once; `init_with` builds the value in place (no
  temporary on the stack; the frame check would show one). A
  `ConstStaticCell` was tried first: the value has non-zero bytes (the
  `None` of some options, the token seed), so it went to `.data`, 17 KB
  more flash and a copy at boot. The largest frame now is the main
  task's, 6 540 B (core 0's stack).

**As built (round 12, 2026-10-27): turbo, Fn + key, the zen mode.**
Not yet tried on the S16 (`docs/m2-rounds.md`, the next round). Owner
decisions of 2026-10-26 (`decisions.md`). It wins over the round 8
table where they differ (the rows "Fn + any other key" and "Fn tapped
alone").

- *The turbo engine* (`padii-core/src/turbo.rs`, pure, host-tested).
  While a key with turbo on is held, its output goes on and off at the
  rate, the on half first: the press itself is never delayed. Each key
  has its own phase, kept from the pass timestamps (no timer): the next
  toggle is the last one plus the half period, so the rate is exact over
  time whatever the pass jitter; a pass late by up to a period (a flash
  erase, about 45 ms) catches up, a later one starts the phase again.
  A release ends the output at once; a press again starts pressed.
  Cost: two compares a pass with no turbo key held, a step per held
  turbo key otherwise.
- *Where it acts*: on the mapped output, after SOCD. In a turbo key's
  off half the pipeline drops the buttons that only turbo keys give (a
  second key on the same button keeps it), and the directions that only
  they give, after SOCD and before the D-pad mode. So SOCD always sees
  the held keys: a turbo Left held after Right under last wins gives
  Left, nothing, Left, never Right; with Right pressed last, Right
  stays. With 4-way on, the one direction 4-way keeps can be the turbo
  one: its off half is then no direction. In a stick D-pad mode the
  stick centres in the off half. Only game keys run turbo: a shifted
  key (Fn + key) and a neutral pass (a layer open) never do.
- *Which keys*: every key but the four special keys (Start, Select,
  Home, Capture: only the layers and the menu) and the Fn key
  (`padii_config::turbo_able`, `SPECIAL_KEYS`). The directions too (the
  fork turbos buttons only; the owner's rule is "any key but the four
  special ones").
- *The schema*: the profile's turbo keys are field 11 of the profile
  record, an array of key IDs, sorted (`KeySet`); not set: none, so the
  factory profile, its fixture and its hash are unchanged. Validation:
  on the model, once each (201, 202); a special key is valid but never
  runs turbo. In RAM the resolved profile keeps them as a 64-bit set of
  key IDs (`KeyBits`, 8 bytes where a `KeySet` takes 36; a key ID of 64
  or more is refused with 203; the COSMOX board numbers its keys 0–20). The rate is global field 13, presses per second, 2–30; not
  set: 10 (GP2040-CE's default). It is left unset at 10 in the full
  record too, so `factory-global-s16.cbor` is unchanged. The menu's
  Turbo page sets it since round 13 (below); gamepadii sets it too.
- *Fn + key toggles turbo* on that key in the active profile: RAM only
  (the unsaved icon) until the save key, and a banner "Turbo / B1: on"
  for 1.5 s. Core 0 hands the press to the config service as it does a
  shift system action (`Runtime::shift_turbo`, `shift_pass`); the
  service toggles (`layer::toggle_turbo`) and posts the new runtime, so
  the toggle runs from the next few passes. While Fn + the key is held
  the key sends nothing; after its release a press runs turbo.
- *The shift layer coexists*: a key with an explicit shift entry keeps
  it (a button, a direction, `none`, a system action); a key with no
  entry, or the entry `turbo` (code 3), toggles turbo. So the shift map
  gives nothing for a turbo-toggle key (`Profile::shift_map`); the
  special keys and Fn keep their normal action there (they open
  layers, or are the BOOTSEL hotkey). The channel's input events report
  no action for a turbo toggle (it ran on the config).
- *The zen mode* (`pad-rp/src/zen.rs`): a Fn tap alone, down and up
  within 300 ms (`TAP_MAX_US`; a release alone after that and before
  the hold time is nothing now), cycles zen → off → normal. Zen: the
  OLED shows only the profile name (the bar font, the small font when
  too wide; `P3` for a profile with no name) and the mode's icon and
  name (the hourglass while the mode is pending), centred
  (`padii_screen::draw_zen`); the LEDs at a fixed 10 % (below; until
  2026-10-28 a tenth of the brightness). Off: the OLED blank, the LEDs off. Not saved: a plug-in
  starts normal. The layers and the menu open from zen and off as
  always; while one is open the OLED and the LEDs are as in normal (the
  LEDs page previews the brightness), and the zen state comes back when
  it closes. Banners (a turbo toggle; since 2026-10-27 a change from the
  PC, see below) show over the zen screens. Core 0
  owns the state (one atomic byte: the state and "a layer is open"),
  the screen and the lights read it.
- *The brightness* (owner, round 18, 2026-10-28: 10 % was too bright).
  `led_brightness` is a percent of the perceived brightness: 10 looks
  like a tenth of full. `padii-lights` puts it through the CIE L* curve
  (`crates/padii-lights/src/brightness.rs`, a table of 101 entries,
  integer math): L* up to 8 gives `L / 903.3` of the light, above it
  `((L + 16) / 116)³`. 10 % gives 1.1 % of the light (before, 10 %),
  50 % gives 18 %, 67 % gives 37 %. Each channel is `v × share`,
  rounded to the nearest value.
  - *The colours get no curve*: a colour is the value the LED gets at
    100 %. The colour sets and the presets keep their look at full
    brightness.
  - *A lit key stays lit*: at a low level all three channels of a key
    can round to 0. Then its strongest channel (or channels) shows 1,
    and the others stay 0. The hue can change at that level; the key
    does not go dark or white. Black and level 0 stay dark.
  - *The steps* (the quick settings' Bright− and Bright+, the menu's
    brightness row): 0, 1, 7, 10, 15, 20, 30, 40, 50, 60, 70, 80, 90,
    100 (`layer::BRIGHTNESS_STEPS`). The owner asked for 1, 2, 3, 5, 7,
    10, 15, 20, 30, …; the LED channels have 8 bits, so 2, 3 and 5 %
    show a full white key as 1, the same as 1 %. The list keeps only
    steps that change a white key: 1 % (1), 7 % (2), 10 % (3), 15 %
    (5), 20 % (8), 30 % (16). A dim colour such as the idle blue
    (`000041`) shows 1 from 1 % to 15 %. A value off the list (set from
    the PC) goes to the next step in the key's direction: 67 up is 70,
    down is 60.
  - *The default* is 67 %: 37 % of the light, the M1 and M2 colours
    (the idle blue 24, the pressed white 93; M2 gave 94). A record that
    has no brightness gets the new default, so the light does not
    change. A record that has a brightness keeps the number, and the
    number now gives less light: a saved 10 % gave 25 of 255 for white,
    now 3. The owner's S16 has a saved 10: it now looks much darker.
    The light of the old 10 % is now about 38 %, and the owner found
    it too bright; about 25 to 30 % is a good start. A saved 37 % gives
    the old light at 67 %.
  - *Zen* shows a fixed 10 % (`zen::ZEN_LED_LEVEL`; 1 % until the
    owner's look at 7350c82), and never more than the setting: off
    stays off.
    Before, zen showed a tenth of the brightness.
- *The Fn tap's action stays configurable* (`fn_tap`, field 7): `turbo`
  (code 3, the factory tap) is the zen cycle; a button or a direction
  is a 50 ms press as before (that profile has no zen tap); `none` and
  the system actions do nothing. No schema change, and a profile that
  set a button tap keeps it.
- *The key map's turbo marks*: a turbo key gets the inner ring of the
  four key states (design §6.8.1), pressed or not, in every theme and
  sidebar (a fit test in padii-screen); the input loop puts the running
  turbo keys in the snapshot when it takes a runtime. The history adds
  back what the off half took, so a held turbo key is one entry.
- *Cost and stack*: core 0 pays two compares a pass for turbo with no
  turbo key held, and one compare for the zen tap and the layer flag.
  The frame check passes: the largest frame is the main task's, 6 948 B
  (core 0); the config service's 2 868 B.

**As built (round 13, 2026-10-27): the bar icons, the turbo count, the
Turbo page, the panel off.** Not yet tried on the S16 (`docs/m2-rounds.md`,
round 13). From the owner's round 12 feedback.

- *The bar icons line up* (design §6.8.3): every icon in a bar, the
  lead one and the unsaved floppy, is centred on the title's capitals
  (cap height to baseline, descenders aside), inside the bar and a
  blank row clear of its rule, in every theme, both bars and every
  font a bar may use; one function draws every bar. Each entry page of
  the menu (Profiles, Input mode, SOCD, D-pad, Turbo, LEDs, Theme,
  Default mode, BOOTSEL) has its list icon left of its title, as the
  layers do.
- *The turbo count* (owner, option 1): a held turbo key is one history
  entry with its pulses, `A×12`, counting up while held, frozen at the
  release, after 99 it starts again from 0 (round 14); a normal press has none. Core 0 counts the
  pulses (the output going on again while the key stays held) per
  button and direction in the snapshot; the screen's history adds them
  to the held entries each frame. Learn mode has no turbo and no count.
- *The Turbo page*: a menu entry after D-pad (the game settings first,
  then the look; the bolt, Cozette U+F0E7, in the list and the bar),
  its value in the list (`10/s`). One row, `Rate ◀ 10/s ▶`: Left/Right
  change the rate by 1 from 2 to 30, stopping at the ends; confirm keeps
  it (global field 13 through `Config::edit_global`: RAM, the floppy,
  and the input loop gets the new rate with the next runtime); back and
  Home drop it. Back to the flash's rate leaves nothing unsaved.
- *Zen off turns the panel off*: the OLED's display-off command (0xAE,
  the same on the SSD1306 and the SH1106) instead of a blank frame, and
  no frames while off; display-on (0xAF) after the next frame when off
  ends, a layer or the menu opens, or a banner shows (a turbo toggle in
  off). `zen::Panel` holds the panel's state and plans each frame (pure,
  host-tested with the cycle, a layer from off, a banner and a failed
  transfer).

**As built (round 14, 2026-10-27): the small title bars, five lines,
auto-repeat.** Not yet tried on the S16 (`docs/m2-rounds.md`, round 14).
From the owner's round 13 feedback.

- *One title bar* (design §6.8.3): every layer's bar (quick settings,
  the input mode picker, user layer, profiles) and every menu bar (the
  list and each entry's page: Profiles, Input mode, SOCD, D-pad, Turbo,
  LEDs, Theme, Default mode, BOOTSEL) is in the theme's small font, else
  Tiny8's 3 × 5 where a title does not fit (DOS, Commodore); the same
  font and height on every such page of a theme. Only the main screen's
  profile bar keeps the big bar font. The icons keep the round 13
  rule (sized to the capitals, centred on them, clear of the rule).
- *Five lines*: the menu's list and its list pages show five lines
  (four before); the list scrolls by five (`menu::VISIBLE`, the same
  number in padii-screen). SOCD's five modes fit without scrolling.
- *Auto-repeat*: a held Up/Down in the menu's lists and a held
  Left/Right on a value row (Turbo, the LEDs' two rows, the Theme
  page's three) step at the press, after 400 ms, then each 80 ms, until
  the release, another key, a page change or the end of the value (a
  repeat does not wrap; a press does where the row wraps). The config
  service polls the held key in the snapshot each 20 ms while it
  repeats (core 0 still sends presses only). Not in the layers.

**As built (round 15, 2026-10-27): the menu hold on the Turbo page; zen
in the menu and the quick settings.** Not yet tried on the S16
(`docs/m2-rounds.md`, round 15). From the owner's round 14 requests.

- *The Turbo page has two rows* (owner: as the LEDs page): `Rate ◀
  10/s ▶` and `Menu hold ◀ 3.0 s ▶`, how long the Fn key held alone
  opens the menu (the global `fn_hold_ms`). The label was `Hold` first;
  the owner wanted `Menu hold` (2026-10-27), which with `10.0 s` does
  not fit the 8 px small fonts of DOS and Commodore, so their page uses
  Tiny8. Up/Down
  pick the row (no repeat), Left/Right change it with the auto-repeat:
  the hold in steps of 0.5 s over the setting's whole range, 0.5–10 s
  (`MIN_FN_HOLD_MS`, `MAX_FN_HOLD_MS`; 20 values; no wrap at the ends).
  A hold set from the PC off the half seconds (3.2 s) shows in tenths
  and steps to the half second on that side. Start keeps the rate and
  the hold in one global edit (the floppy; unsaved means "differs from
  the flash", §7.1), Back drops both; the list's Turbo line still shows
  the rate. The kept hold reaches core 0 with the next runtime, as the
  rate does (`Runtime::fn_setup`, applied between two passes): after
  keeping 1.5 s, Fn held alone opens the menu at 1.5 s (host-tested
  through the input loop). The shortest hold is longer than the tap
  window (300 ms, `padii_core::fnkey::TAP_MAX_US`), so a quick press
  stays a tap: a compile-time assert in `menu.rs`.
- *Zen in the menu* (owner): an entry *Zen* after LEDs (a crescent moon,
  after Cozette U+F186), two rows: `Now ◀ Normal ▶` (Normal, Zen, Off,
  around the ends: the state, not saved, as before) and `Turbo tap ◀
  On ▶` (the new global `zen_tap`; first `Tap`, renamed by the owner;
  DOS and Commodore use Tiny8 for it). Start keeps both: the state goes to core 0 and
  shows when the menu closes (while it is open the panel and the
  lights stay normal); the tap is a global edit (the floppy). Back
  drops both.
- *`zen_tap`*, the global record's field 14 (bool; not set: on, the
  behaviour before the field; unset at its default, as `turbo_rate`).
  Off: a Fn tap alone does nothing. The profile's `fn_tap` code
  `turbo` (the factory one) still means "the zen cycle, when enabled";
  a button or direction tap still pulses (`Runtime::zen_tap` is
  `fn_tap == turbo && global.zen_tap`). padctl gets and sets it
  (`zen_tap=off`); padii-proto knows field 14; the CDDL notes it.
- *The ZEN key* in the quick settings (owner): R3 on the S16 and the
  S13, label `ZEN`, a new quick function (`QuickFn::ZenCycle`, code 12)
  in the factory quick table. R3 never had a factory quick function, so
  a record saved before round 9 (its favourites on B3, B4, R1, L1)
  does not hide it. A press cycles zen → off → normal from the current
  state, as a tap, also with `zen_tap` off. It closes the layer, also
  with "keep open": the state shows only with the layer closed; the
  banner says `Zen` and `on`, `off` or `normal`. No config change.
- *Core 1 sets the state, core 0 owns it* (`zen.rs`): the menu and the
  ZEN key run on core 1; core 1 writes a request byte (the state and a
  count), core 0 takes it before its next pass. One writer per byte,
  as before (no read-modify-write across cores). The menu opens on, and
  the ZEN key cycles from, the state as asked (`zen::wanted`: a
  request not yet taken, else the state).
- *Wire changes* (gamepadii): Global field 14 `zen_tap`; quick function
  code 12; the factory Global changes (its quick table has ten entries,
  R3 → `[12]`): `factory-global-s16.cbor` re-blessed; a new fixture
  `global-zen-tap-off-s16.cbor` (the factory record with `{14: false}`).
  The profile fixtures and the factory profile's hash are unchanged.

**As built (round 16, 2026-10-27): Auto on the Theme page; a change
from the PC shows.** Not yet tried on the S16 (`docs/m2-rounds.md`,
round 16). Owner decisions of 2026-10-27.

- *Auto*: the Theme page's Bar and Sidebar rows show their unset value
  (the theme's own choice) as `Auto`, not `Theme`. Only the text; the
  stored value is `None` as before, and the page's font is the same in
  every theme (Inverted is the widest value).
- *A change from the PC shows a banner*, in every zen state. A
  control-channel request that changed something and succeeded
  (`Apply`, `Save`, `Revert`, `SetProfile`, `SetMode`,
  `SetProfileMeta`, `ClearProfile`, `ClearGameSlot`, `ClearLedPreset`)
  names its change (`channel::pc_change`, `Handled::pc`); the config
  service shows it as a message for 1.5 s, title `PC`, value
  `applied`, `saved`, `reverted`, `profile P2`, `mode HID`, `P3
  renamed`, `P3 cleared`, `preset cleared` or `game slot off`. The
  reads (`Hello`, `Status`, `List*`, `Events`, `InputState`,
  `GetSection`), `Begin` and `Put` (staged, not live), the restarts,
  an error and a retry answered from the reply cache show nothing.
  Before, nothing showed for a host's change in any state.
- *In zen off* the screen already lit the panel for a banner: the
  banner over a blank frame, display-on after it, and display-off when
  it ends. The LEDs stay off (they read the zen state, which does not
  change). *In zen* the banner is over the zen screen. Core 1 sets the
  banner (`layer::Banner`) and draws it; core 0's zen byte is not
  touched, so no new cross-core flag.

**As built (2026-10-29): the Rumble page and the dim warning.** Not yet
tried on the S16 ([M3 rounds](../m3-rounds.md#rumble-page-and-the-dim-warning-for-the-next-round)).
Owner requests of 2026-10-29, after build f08626d; the rest are builder
choices ([decisions](../decisions.md)). No wire change.

- *The dim warning*. A warning mark (a triangle with a "!", Cozette
  U+F071) shows before a global `led_brightness` of 1 % to 19 %: on the
  LEDs page's Brightness row and in the brightness banner (Bright+,
  Bright−, the shift layer's actions). The limit is
  `layer::DIM_WARNING_BELOW` (20), with the owner's reason: "the colors
  start to use only the basic RGB, losing fidelity". The level is
  still allowed: a low level is useful. No mark at 0 (off), and none in
  zen or off (`layer::dim_warning`): zen's fixed 10 %
  (`zen::ZEN_LED_LEVEL`) is on purpose. The steps that get it: 1, 7, 10
  and 15. The menu list's LEDs line (`60%`) has no mark: the owner
  asked for the page and the banner.
- *The Rumble page* (`pad-rp/src/menu/rumble.rs`): an entry *Rumble*
  after LEDs, so L1/R1 go from one to the other (the groups of
  2026-10-28). It edits the **active profile** (`rumble` and
  `rumble_speed`, §7.1), not a global setting. Three rows (the effect
  and the colour split later on 2026-10-29, as the themes' groups):

  | Row | Left/Right | A (B1) | Values |
  |---|---|---|---|
  | Effect | the next or previous effect, around | the value list | 13 effects, below |
  | Colour | the next or previous colour, around | the value list | own (`None` or `Default`), the 11 solid colours; `-` for an effect that uses no colour, and Up/Down skip the row then |
  | Speed | ±10, stops at 0 and 100 (a value from the PC goes to the next step) | confirms | 0–100, over ten cells |

  Start keeps all three with one `edit_profile` (one "unsaved" change,
  the floppy; nothing changes when the values are the same). Back (and
  B, L3, R3), L1/R1 and Home drop them. A pick in the Effect or Colour
  row's value list keeps that part at once with one `edit_profile`
  (2026-10-29), with the profile's other parts and speed: a back key
  after it keeps the pick and drops only the Left/Right changes.
  Left/Right repeat while held, as on the other value rows.
- *What the menu offers*: Off, Dim, Colour, Blink, Blink rate, Blink
  depth, Blink dim, Fast rainbow, Fast chase, Earthquake, Lightning,
  Fire, Glacier melt. `BlinkBy` has no row of its own: Blink is both,
  Blink rate and Blink depth are the others, so the list stays short.
  Blink dim and the other effects keep the profile's `BlinkBy`. The
  Colour row's first entry is the effect's own colour: `None` (the
  blink goes dark) or `Default` (teal for Colour, white for
  Lightning).
- *What the menu keeps and does not set*: an exact colour from the PC
  shows as `Custom` (second on the list) and stays until another
  colour is picked. A code that this firmware does not know (a profile
  from a newer firmware) shows as `Unknown` at the end of its list and
  stays. A speed off the steps of 10 shows as set until Left/Right
  moves it. padctl's `set profile` and gamepadii set any colour and any
  speed.
- *The preview*: while the page or its value list shows, the lights
  show the chosen effect, colour and speed as under a rumble of 75 %
  (`lights_input::RUMBLE_PREVIEW_LEVEL`, 191 of 255), so the blink and
  the speed can be seen with no game. A stronger host rumble shows as it
  is. The preview goes into the lights' config
  (`LightsConfig::rumble_preview`, made by the config service from
  `Layer::preview_rumble`), as the LEDs page's preview does; core 0 and
  the snapshot's rumble do not change. It stops when the page closes.
  The page's preview covers all three rows (the speed changes the
  blink too), not only the Effect row.
- *A mode with no rumble*: XInput, XInput++ and the Switch Pro have
  rumble (HID, keyboard, the HORI Switch and learn have no rumble out).
  The page still edits the profile, and its bottom line says
  `Mode has no rumble` in place of `Start keep ·
  Back`. The preview works in every mode.
- *The icon*: drawn by hand (8 × 7, and 7 × 5 in the bar): a pad's body
  with a zigzag on each side, the usual sign of a device that vibrates.
  Cozette has no such glyph; the bolt is turbo's already.

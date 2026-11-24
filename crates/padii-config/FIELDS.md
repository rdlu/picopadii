# The config fields: a reference

This page is a summary for a host author. The authority is the code of
this crate (`src/record.rs`, `src/codes.rs`, `src/leds.rs`), the CDDL
in padii-proto (`padii-proto.cddl`) and the golden fixtures in
`tests/fixtures/`. Where this page and the code disagree, the code is
correct. The test `tests/fields_doc.rs` checks the indexes, the names,
the checked defaults, the enum codes and the keys of this page against
the code.

## Rules

- A section is one CBOR map, keyed by the field index.
- Every field is optional. "Not set" is not zero: it gives the default.
- Field 0 of each record is the schema version that wrote it
  (`SCHEMA_VERSION`, now 1). It changes only if a field's meaning
  changes.
- An index or a code is never used again. A reader skips an unknown
  field. An unknown code in a field reads as "not set". In a key map,
  an entry with an unknown code is dropped, so the key keeps its
  default.
- A key map is `{ key ID: value }`, laid over the model's default map
  key by key. A key ID is padii-boards' `KeyId`.
- The pad sends full records (`GetSection`). A save writes only the
  fields that differ from the default (a sparse record).
- The Default column: the value of a field that is not set, on the
  Haute42 S16. A value in backticks is the CBOR value.
- Since: the date of the commit that added the field. "2.0" is the
  first schema, 2026-10-26.

## Sections

| Section | `SectionRef` | Storage key | Record | Largest |
|---|---|---|---|---|
| Global | `[0]` | `0x02` | `GlobalRecord` | 512 B |
| Profile meta, slot *n* | `[1, n]` | `0x20 + n` | `ProfileMetaRecord` | 112 B |
| Profile, slot *n* | `[2, n]` | `0x10 + n` | `ProfileRecord` | 1024 B |
| Game slot | `[3]` | none (RAM only) | `ProfileRecord` | 1024 B |
| Model ID | `[5]` | `0x01` | `ModelRecord` | 40 B |
| LED preset, slot *n* | `[6, n]` | `0x30 + n` | `LedPresetRecord` | 320 B |
| Macros, slot *n* | `[0x70, n]` | `0x40 + n` | `MacrosRecord` | 512 B |
| Macros, game slot | `[0x71]` | none (RAM only) | `MacrosRecord` | 512 B |
| Variant *id* | `[0x72, id]` | the variants area, key *id* | `VariantRecord` | 1024 B |

Slots *n* are 0–15. Section `[4]` is the model data, not a config
record (see padii-proto). A variant ID *id* is 0–255; a variant is not in
the settings map, but in a flash area of its own (see "Variant").

## Global

| Index | Name | Type | Range | Default | Since |
|---|---|---|---|---|---|
| 0 | `schema` | `u16` | | `1` on a write | 2.0 |
| 1 | `default_profile` | `u8` | 0–15 | `0` | 2.0 |
| 2 | `theme` | text | ≤ 24 B | `"modern-b"`; an unknown ID shows the default theme | 2.0 |
| 3 | `inverted_bar` | `bool` | | the theme's own | 2.0 |
| 4 | `sidebar` | Sidebar | | the theme's own | 2.0 |
| 5 | `led_brightness` | `u8` | 0–100 % | `67` | 2.0 |
| 6 | `fn_hold_ms` | `u16` | 500–10000 | `3000` | 2.0 |
| 7 | `keep_layer_open` | `bool` | | `false` | 2.0 |
| 8 | `quick` | key map → QuickFn | ≤ 32 keys | the factory quick functions (below) | 2.0 |
| 9 | `default_mode` | InputMode | not `learn` | `0` (xinput) | 2.0 |
| 10 | `boot_keys` | key map → InputMode or `null` | ≤ 8 keys | the factory boot keys (below) | 2.0 |
| 11 | `leds` | OldLedSetting | slot 0–15 | read only (below) | 2026-10-26 |
| 12 | `led_fallback` | OldLedRef | slot 0–15 | read only (below) | 2026-10-26 |
| 13 | `turbo_rate` | `u8` | 2–30 presses/s | `10` | 2026-10-27 |
| 14 | `zen_tap` | `bool` | | `true` | 2026-10-27 |
| 15 | `led_effect` | EffectSpeed | speed 0–100 | each profile's own | 2026-10-28 |
| 16 | `led_colours` | LedColours | slot 0–15 | each profile's own | 2026-10-28 |
| 17 | `effect_fallback` | EffectSpeed | speed 0–100 | `[0, 50]` | 2026-10-28 |
| 18 | `colours_fallback` | LedColours | slot 0–15 | `[0]` | 2026-10-28 |
| 19 | `name` | text | ≤ 24 B | not set: the default name | 2026-11-02 |
| 20 | `added` | Added | | `0` (off) | 2026-11-08 |

- `zen_tap` true: a Fn tap whose action is `turbo` cycles the zen mode.
- `added`: what the pad does with a controller on its host port (the
  host-port build; M6 part 3). `off`: the host port is off (since
  2026-11-12: no device is read; a change to `off` while the port runs
  restarts the pad). `relay`: the pad restarts as a
  Switch Pro Controller for that boot and sends a copy of the
  controller's reports; `off` again goes back to the boot mode.
  `merge` (2026-11-13): the controller's input joins the pad's keys in
  the pad's own mode; the profile's fields 20 to 24 set how. No restart.
  A build with no host port stores the field and ignores it.
- `name`: the pad's name, at most 24 bytes of UTF-8 (a longer one is
  refused, never cut). Not set, or empty: the default name, the model's
  name, a space and the short serial (`Haute42 S16 9AB9`). The short
  serial is four uppercase hex digits: the CRC-16/CCITT-FALSE of the 8
  bytes of `Hello.board_uid` (padii-config's `pad_name`). The pad shows
  the effective name in `Hello` (field 20), on the boot splash and as
  the USB product string of its own identities. A write without the
  field clears the name (a global write replaces the section).
- The LED choice of a profile: the global field 15 or 16 when it is
  set, else the profile's own (13, 14), else the fallback (17, 18). A
  custom slot with no preset is skipped. `Apply` refuses a field that
  names an empty preset slot (padii-proto `216`).
- A `Favorite` entry in `quick` is valid, and the firmware ignores it.
- Factory quick functions: B1 `ColourPrev`, B2 `ColourNext`, R2
  `BrightnessDown`, L2 `BrightnessUp`, UP2 `InputMode`, LEFT
  `SocdCycle`, DOWN `DpadCycle`, RIGHT `LedsToggle`, UP
  `LedEffectCycle`, R3 `ZenCycle`.
- Factory boot keys (2026-10-30): B1 switch-pro, B2 xinput, B3 hid,
  L2 switch, R1 xinput-plus, R2 keyboard, R3 learn. B4 is free. One boot key held at plug-in picks its mode; none or several
  give `default_mode`.

## Profile

The same record for a stored slot and for the game slot.

| Index | Name | Type | Range | Default | Since |
|---|---|---|---|---|---|
| 0 | `schema` | `u16` | | `1` on a write | 2.0 |
| 1 | `map` | key map → KeyAction | ≤ 32 keys | the model's default map | 2.0 |
| 2 | `socd` | SocdCode | | `1` (LastWins) | 2.0 |
| 3 | `dpad_mode` | DpadModeCode | | `0` (Digital) | 2.0 |
| 4 | `four_way` | `bool` | | `false` | 2.0 |
| 5 | `invert_x` | `bool` | | `false` | 2.0 |
| 6 | `invert_y` | `bool` | | `false` | 2.0 |
| 7 | `fn_tap` | KeyAction | | `[3]` (Turbo: the zen cycle) | 2.0 |
| 8 | `shift` | key map → KeyAction | ≤ 16 keys | no entries | 2.0 |
| 9 | `mode` | InputMode | not `learn` | the global `default_mode` | 2026-10-26 |
| 10 | `leds` | OldLedRef | slot 0–15 | read only (below) | 2026-10-26 |
| 11 | `turbo` | `[key ID]`, sorted | ≤ 32 keys, ID < 64 | no keys | 2026-10-27 |
| 12 | `rumble_leds` | RumbleLeds | | read only (below) | 2026-10-28 |
| 13 | `led_effect` | EffectSpeed | speed 0–100 | the global fallback | 2026-10-28 |
| 14 | `led_colours` | LedColours | slot 0–15 | the global fallback | 2026-10-28 |
| 15 | `rumble_speed` | `u8` | 0–100 % | `50` | 2026-10-28 |
| 16 | `rumble` | the parts below | known codes on a write | Blink, no colour, Both | 2026-10-29 |
| 17 | `key_colours` | the parts below | ≤ 24 keys | field 14's colours only | 2026-10-29 |
| 18 | `variants` | bytes: variant IDs | ≤ 128, each once | no list: the profile's own macros | 2026-11-11 |
| 19 | `favourites` | bytes: variant IDs | ≤ 6, each in field 18 | no favourites | 2026-11-11 |
| 20 | `added_buttons` | `bool` | | `true` | 2026-11-13 |
| 21 | `added_sticks` | AddedSticks | | `1` (On) | 2026-11-13 |
| 22 | `added_dead_zone` | `u8` | 0–50 % | `10` | 2026-11-13 |
| 23 | `added_gyro` | `bool` | | `true` | 2026-11-13 |
| 24 | `added_rumble` | `bool` | | `true` | 2026-11-13 |

- `mode` is read only at plug-in, when no boot key is held.
- `shift`: Fn + a key with no entry, or with `[3]`, toggles that key's
  turbo. Start, Select, Home, Capture and the Fn key never have turbo.
- `rumble_speed` scales the blink rate band (4–12 blinks/s at 0, 7–21
  at 50, 10–30 at 100), the fast effects' speed (100 + 1.5 × speed)
  and the speed of Lightning, Fire and Glacier melt.
- The profile hash is the CRC-32 of the full record with no field 0.
  It covers fields 18 and 19.
- `variants` (2026-11-11): the variants that the profile can use, in
  the order of the Variant page; the first is the default variant at
  each plug-in. A CBOR byte string, one byte for each ID (128 IDs are
  130 bytes). With a list, `macro-n` comes from the active variant
  only; the profile's own macros section is not used. A missing
  variant is no error: it gives no macros. An ID twice is `202`.
- `favourites` (2026-11-11): up to 6 IDs of `variants`, on the variant
  layer's keys B1, B2, B3, B4, R1 and L1 (Fn + Select). An ID that is
  not in `variants` is `200`; an ID twice is `202`.
- Fields 20 to 24 (2026-11-13) are the merge: what a controller on the
  host port does when the global `added` is `1` (Merge). With another
  `added` they do nothing.
  - `added_buttons`: the controller's buttons and D-pad join the pad's
    keys, by position (B is South, A East, Y West, X North). A press on
    either side counts. SOCD runs after, on the one D-pad.
  - `added_sticks`: the controller's sticks. A stick out of the dead
    zone takes the place of the pad's stick on that side (the D-pad as a
    stick, an analog stick); in it, the pad's stick stays. Swap puts the
    controller's left stick on the right stick and its right stick on
    the left.
  - `added_dead_zone`: the radius of the dead zone, in percent of a
    full deflection. Over 50 is `203`.
  - `added_gyro`: the controller's motion goes to the host. Only the
    Switch Pro mode carries it now; the other modes send no motion or
    zeros.
  - `added_rumble`: the host's rumble goes to the controller.

## Profile field 16: rumble

What the lights do under rumble (2026-10-29): a map of numbered parts,
each optional. A reader skips a part that it does not know, so later
parameters fit in. A write sets only the parts that differ from "not
set", and never both 1 and 2.

| Index | Name | Type | Range | Default | Since |
|---|---|---|---|---|---|
| 0 | `effect` | RumbleEffect code | an open `u8` | `3` (Blink) | 2026-10-29 |
| 1 | `colour` | SolidColour code | an open `u8` | the effect's own colour | 2026-10-29 |
| 2 | `rgb` | rgb | 24 bits; wins over 1 | the effect's own colour | 2026-10-29 |
| 3 | `blink_by` | BlinkBy | | `0` (Both) | 2026-10-29 |

- **Open codes.** The effect and the colour are `u8` codes that a later
  firmware adds to. A code is never used again or renumbered. The pad
  lists the codes it knows with padii-proto's `ListChoices` (kinds 0 and
  1); a host builds its menus from that list.
- **An unknown code** in a write (`Apply`) is refused: `207
  UnknownCode`, with the path `profile[n].rumble.effect` or
  `profile[n].rumble.colour`. A stored record keeps an unknown code (a
  downgrade): the lights play Blink for an unknown effect and teal for
  an unknown colour, and the code comes back after an upgrade.
- **The own colour** (parts 1 and 2 not set): teal for Colour, white
  for Lightning, none for Blink (the other half is dark). Each effect's
  entry in `ListChoices` gives its own colour.
- **The parameters** of each effect are in the table RumbleEffect
  below, and in `ListChoices` (`params`). Fire and Glacier melt use
  their own palette and ignore the colour.

## Profile field 17: key_colours

A profile's own key colours (2026-10-29): a colour and a brightness
step for each key, at rest and pressed. A game profile carries its
colours here, so it does not need a stored LED preset.

| Index | Name | Type | Range | Default | Since |
|---|---|---|---|---|---|
| 0 | `default` | an entry (below) | | every key that is not listed | 2026-10-29 |
| 1 | `keys` | key map → an entry | ≤ 24 keys, keys of the model | no keys | 2026-10-29 |

## A key colour entry

Each part is optional.

| Index | Name | Type | Range | Default | Since |
|---|---|---|---|---|---|
| 0 | `rest` | rgb | 24 bits; `0x000000` is off | the fallback (below) | 2026-10-29 |
| 1 | `rest_brightness` | int | -3 to 3 steps | no step | 2026-10-29 |
| 2 | `pressed` | rgb | 24 bits; `0x000000` is off | the fallback (below) | 2026-10-29 |
| 3 | `pressed_brightness` | int | -3 to 3 steps | no step | 2026-10-29 |

- **The fallback**, for each key and each part: the key's entry, then
  the default entry, then the profile's colours (field 14, or the
  global `colours_fallback` when field 14 is not set) with no step.
  Field 17 paints over field 14; both can be set. The pressed colour
  falls back the same way: then the pressed look of field 14's colours
  (white for the default colours, a preset's `pressed`, a clear shell's
  glow, else a lighter tint of the key's colour).
- **Off.** The colour `0x000000` is off: the key is dark. A step does
  not light it, and the effects keep it dark (the rainbow too). A
  pressed part that is off keeps the key dark under a press.
- **A brightness step** moves along the brightness ladder (0, 1, 7,
  10, 15, 20, 30, 40 … 100 %) from the global `led_brightness`: +1 is
  the next step up. A step stops at the lowest step above 0 and at
  100. A global brightness of 0 stays off, and the zen mode ignores
  the steps.
- **The global setting** "colours for every profile" (global field 16)
  hides field 17, as it hides field 14. The effect still comes from
  field 13 (or the global setting).
- **Errors** (on a write and on a load): a colour over 24 bits is `203
  OutOfRange`; a step outside -3 to 3 is `203 OutOfRange`; a key that
  the model does not have is `201 KeyNotOnModel`; a key twice is `202
  KeySetTwice`. The path names the parts by their numbers, then the
  key ID, because a wire path has at most 32 bytes:
  `profile[n].key_colours.1.3[4]` is key 4's pressed brightness,
  `profile[n].key_colours.0.0` the default entry's rest colour, and
  `profile[n].key_colours.1[4]` key 4 itself. A step that does not fit
  an `i8` does not decode: `213 BadRecord`.
- **One encoding.** The pad drops an empty entry and an empty part, so
  the profile hash is the same for the same colours.

## Profile meta

| Index | Name | Type | Range | Default | Since |
|---|---|---|---|---|---|
| 0 | `schema` | `u16` | | `1` on a write | 2.0 |
| 1 | `name` | text | ≤ 24 characters, ≤ 96 B of UTF-8 | no name (the factory slot 0: `Default`) | 2.0 |
| 2 | `enabled` | `bool` | | `true` | 2.0 |

A longer name is refused (`204 TooLong`), never cut. The limit was 16
bytes until 2026-11-11: a name that was valid stays valid. `Hello` gives
the limits (padii-proto, fields 21 and 22). `enabled`: the slot is in the
profile cycle.

## LED preset

Colours only since 2026-10-28. The effect is chosen in a profile or in
the global section.

| Index | Name | Type | Range | Default | Since |
|---|---|---|---|---|---|
| 0 | `schema` | `u16` | | `1` on a write | 2026-10-26 |
| 1 | `name` | text | ≤ 16 B of UTF-8 | no name | 2026-10-26 |
| 2 | `colours` | key map → rgb | ≤ 32 keys, 24 bits | a key not named is dark | 2026-10-26 |
| 3 | `effect` | LedEffect | | read only: `1` (Static) | 2026-10-26 |
| 4 | `speed` | `u8` | 0–100 % | read only: `50` | 2026-10-26 |
| 5 | `pressed` | rgb | 24 bits | a lighter tint of the key's colour | 2026-10-26 |

## Model ID

| Index | Name | Type | Range | Default | Since |
|---|---|---|---|---|---|
| 0 | `schema` | `u16` | | `1` on a write | 2.0 |
| 1 | `model_id` | text | ≤ 24 B, a model of the board | the board's default model | 2.0 |

## Macros

The macros of one profile slot (decision 2026-11-10, configuration
§7.1.1, the `macros` module): a config section, so `Save` writes a
slot's and `Revert` drops them, as a profile's content. The game slot's
stay in RAM. The key action `[11, i]` starts macro *i*. An empty
section: no macro. The hash is the CRC-32 of the section's bytes
(`ProfileEntry` field 7, `StatusReply` field 17).

Not a record of `Option` fields: the pad checks the section at `Apply`
and keeps the canonical encoding of what it decoded.

| Index | Name | Type | Range | Default | Since |
|---|---|---|---|---|---|
| 0 | `schema` | `u16` | | `1` on a write | 2026-11-10 |
| 1 | `macros` | `[macro / null]` | ≤ 16 | no macro | 2026-11-10 |

- The index in the list is the macro's index (0–15). `null`: no macro
  at that index. A writer leaves out the `null`s at the end.
- The limits: at most 16 macros, 128 steps in all, and 512 bytes. The
  bytes count first: 128 of the shortest steps take 521 bytes. A longer
  section is refused with `209`.
- `Apply` refuses a slot that holds no profile after the `Apply`
  (`212`), and the game slot's macros with no game slot (`212`). A
  write of the game slot's profile clears the game slot's macros,
  unless the same transaction writes them.

## A macro

A CBOR map.

| Index | Name | Type | Range | Default | Since |
|---|---|---|---|---|---|
| 0 | `steps` | `[+ step]` | ≥ 1 | | 2026-11-10 |
| 1 | `repeat` | `bool` | | `false` | 2026-11-10 |
| 2 | `again` | Again | 0–1 | `0` | 2026-11-10 |
| 3 | `name` | text | ≤ 12 B of UTF-8 | no name | 2026-11-11 |

- A macro plays one time. With `repeat`, it plays again while its key
  stays down, and stops at the end of the step in which the key goes
  up. With `repeat`, the pad ignores `again`.
- A writer sends `repeat` only when it is `true`, `again` only when
  it is not `0`, and `name` only when it is not empty.
- `name` (2026-11-11): the pad shows it where it shows the macro (the
  history, the game screen's labels). A longer name does not decode
  (`213`).
- `Apply` refuses a macro with no step (`200`, path `macros[3][2]`) and
  an `again` code that the pad does not know (`207`).
- A reader skips an unknown field of a macro. The `ignored` list of
  `Done` does not name it (as an action's later items).

## A step

A CBOR array, not a map: `[buttons, dpad, hold]`, or `[buttons, dpad,
hold, wait]` when the wait is not 0. A reader skips the items after the
fourth. The combo trainer (M10) will read the same step type
(`padii_config::Step`).

| Index | Name | Type | Meaning |
|---|---|---|---|
| 0 | `buttons` | `u32` | Bit *n*: input number *n*, the `Button` code *n*. |
| 1 | `dpad` | `u8` | Bit *d*: input number 32 + *d*, the `Direction` code *d*. |
| 2 | `hold` | `u16` | How long the inputs stay pressed, in ms: 1–65535. |
| 3 | `wait` | `u16` | The time with no input after the hold, in ms. Not sent: 0. |

- The input numbers are the game screen's (see "A label action"), and
  the bits are those of padii-proto's `InputState` reply. No input is a
  pause.
- `Apply` refuses a bit that the pad does not know (`207`: a button
  code 17–31, a direction bit 4–7) and a hold of 0 (`203`). The path is
  the step: `macros[3][2].steps[5]`; the text names the field.
- The pad presses the steps' inputs as logical inputs of the pad: an
  added controller never starts a macro and never gets its inputs. No
  macro plays while the global `added` is merge or relay (decision of
  2026-11-10).

Example (`macros-fireball.cbor` in padii-proto's `tests/fixtures/`):
macro 0 is a quarter circle: Down, Down + Right, Right + West, 17 ms
each.

```text
A2                      map, 2 pairs
   00 01                schema: 1
   01 81                macros: array of 1
      A1 00 83          {0: array of 3 steps
         83 00 02 11        [0, 0b0010 (down), 17]
         83 00 0A 11        [0, 0b1010 (down + right), 17]
         83 04 08 11        [0b100 (west), 0b1000 (right), 17]
```

### Again

| Code | Name | Key |
|---|---|---|
| 0 | `Ignore` | `ignore` |
| 1 | `Queue` | `queue` |

`Ignore`: a press of the key while its macro plays has no effect.
`Queue`: the pad keeps one press, and the macro plays again at once
when it ends; a further press while one waits is dropped. A code that
the pad does not know plays as `Ignore`.

## Variant

A named list of up to 16 macros (2026-11-11, configuration §7.1.2),
for example the moves of one character. A variant has an ID (0–255),
which the host gives. It is section `[0x72, id]`, in a flash area of
its own (128 KB): an `Apply` saves it at once, and `Save` and `Revert`
do not touch it. A profile names the variants that it can use (field
18). An empty `Put` deletes the variant. The hash is the CRC-32 of the
section's bytes, as the pad keeps them (its canonical encoding).

| Index | Name | Type | Range | Default | Since |
|---|---|---|---|---|---|
| 0 | `schema` | `u16` | | `1` on a write | 2026-11-11 |
| 1 | `name` | text | 1–20 characters, ≤ 80 B | | 2026-11-11 |
| 2 | `short` | text | ≤ 6 B | the start of the name | 2026-11-11 |
| 3 | `macros` | `[macro / null]` | ≤ 16 | | 2026-11-11 |
| 4 | `map` | key map → KeyAction | ≤ 32 keys, not the Fn key | no overlay | 2026-11-24 |
| 5 | `shift` | key map → KeyAction | ≤ 16 keys, not the Fn key | no overlay | 2026-11-24 |

- Field 3 has the format of the macros section's field 1, with no
  change ("A macro", "A step"). The limits: 16 macros, 128 steps in
  all, and 1024 bytes.
- `short`: the label of the variant layer's key. Not set: the first 6
  bytes of the name (cut at a character).
- `Apply` refuses a variant with no name (`200`), a longer name or
  short name (`204`), and a macro or a step as for the macros section
  (path `variant[7][2].steps[5]`).
- Fields 4 and 5 are the key map overlay (owner, 2026-11-24,
  capability `VariantLayouts`). They have the format of the profile's
  fields 1 and 8. While the variant is active, each entry replaces the
  profile's action for that key. The other keys keep the profile's.
  SOCD, the D-pad mode and the Fn tap stay the profile's.
- An empty map and an absent field have the same meaning: no overlay.
  The encoder leaves an empty map out, so the hash has one form.
- The overlay counts in the variant's 1024 bytes. A variant with an
  overlay and no macro is valid (field 3 is `[]`).
- `Apply` refuses a key that is in the overlay twice, a macro index of
  16 or more, a key that is not on the model, and the Fn key (path
  `variant[7].map`). padii-config's `VariantRecord::check` and
  `check_model` are the same checks for a host.
- A pad with no `VariantLayouts` drops fields 4 and 5 and reports them
  as ignored. Its hash then differs from the host's.
- `Profile::lay_variant` gives the merged map, as the pad runs it. The
  section reads give the stored records, not the merged map.

Example with an overlay (`variant-layout.cbor`): variant "SF6 Modern",
no macro; the map puts north on B1 and nothing on R2; the shift layer
puts macro 0 on B2.

Example (`variant-scorpion.cbor` in padii-proto's `tests/fixtures/`):
variant "UMK3 Scorpion", short "Scorp", macro 0 "Spear": Back, Back +
Low Punch (west), 17 ms each.

```text
A4                        map, 4 pairs
   00 01                  schema: 1
   01 6D "UMK3 Scorpion"  name: 13 bytes
   02 65 "Scorp"          short: 5 bytes
   03 81                  macros: array of 1
      A2 00 82            {0: array of 2 steps
         83 00 04 11          [0, 0b0100 (left), 17]
         83 04 04 11          [0b100 (west), 0b0100 (left), 17]
         03 65 "Spear"     3: name, 5 bytes}
```

## Game screen sections

The game screen's data of a slot (2026-11-06, design §6.8.8): the
`images` module, not config records. The pad keeps a stored slot's in
its image region (configuration §7.2.1), not in the settings storage:
`Apply` writes them at once, outside `Save` and `Revert`. The game
slot's stay in RAM. An empty section: no part. The hash of each is the
CRC-32 of its bytes (`ProfileEntry`, `StatusReply`).

| Section | `SectionRef` | Storage | Record | Largest |
|---|---|---|---|---|
| Labels, slot *n* | `[0x40, n]` | the image region | `LabelsRecord` | 1024 B |
| Labels, game slot | `[0x41]` | none (RAM only) | `LabelsRecord` | 1024 B |
| Screen, slot *n* | `[0x50, n]` | the image region | `ScreenRecord` | 320 B |
| Screen, game slot | `[0x51]` | none (RAM only) | `ScreenRecord` | 320 B |
| Splash, slot *n* | `[0x60, n]` | the image region | raw | 1024 B |
| Splash, game slot | `[0x61]` | none (RAM only) | raw | 1024 B |

The fixtures are in padii-proto's `tests/fixtures/`:
`labels-silksong.cbor` (the flow, two history-only actions),
`labels-sf6-positions.cbor` (positions, Cozette, an action with no
input, a D-pad input) and `screen-images.cbor`.

## Labels

A CBOR map. `Apply` checks it with padii-screen's `check_labels`.

| Index | Name | Type | Range | Default | Since |
|---|---|---|---|---|---|
| 0 | `schema` | `u16` | | `1` on a write | 2026-11-06 |
| 1 | `font` | LabelFont | 1–3 | no field: the pad picks | 2026-11-06 |
| 2 | `actions` | `[action]` | ≤ 32, ≤ 28 on the screen | no actions | 2026-11-06 |

## A label action

A CBOR array, not a map: 32 actions with full labels take at most 916
bytes. A writer sends 5 items, with `null` for an item that is not set
(a flow action is `[input, null, null, short, long]`). A reader skips
the items after the fifth.

**The input numbers** are the codes of the key map's outputs: a
`Button` code (the `b` of a key action `[1, b]`), or 32 + a `Direction`
code (the `d` of `[2, d]`). So the pad compares them with the outputs
of the profile's key map, with no other table. They are not the index
in `KeyAction::ALL`: South is `0` here (index 1), D-pad Right is `35`
(index 21). `padii_config::images::button_input` and `dpad_input` give
them.

| Index | Name | Type | Meaning |
|---|---|---|---|
| 0 | `input` | `u8` or `null` | The logical output that gives the action: `0`–`31` a `Button` code (`17`–`31` are kept), `32`–`35` a D-pad direction (`32` + its `Direction` code). `null`: none, the box never inverts. Another number is kept and never shows as pressed. |
| 1 | `x` | `u8` or `null` | The box's left pixel in the label area (128 × 34). `255`: history only. |
| 2 | `y` | `u8` or `null` | The box's top pixel. `null` with `x` `null`: the flow places the box. |
| 3 | `short` | text | 0–4 bytes: capitals, digits, the space and `#*+-.:<=>@_~`. Required on the screen. |
| 4 | `long` | text | At most 16 bytes of printable ASCII. Required for a history-only action. |

- All the actions on the screen have a position, or none has one. With
  positions, `font` must be set.
- An input gives at most one action. One action on two keys (through
  the key map) inverts one box.
- `Apply` refuses a bad list with `200 Invalid`: the text is
  padii-screen's `LabelError` (`Overlap(2, 5)`), the path the action
  (`labels[3].actions[5]`). A font code that the pad does not know is
  `207`.

### LabelFont

| Code | Name | Key |
|---|---|---|
| 1 | `Tiny8` | `tiny8` |
| 2 | `Spleen5x8` | `spleen5x8` |
| 3 | `Cozette` | `cozette` |

No field 1: the pad picks the font (the flow uses the largest font with
room). A writer never sends `0`; a reader takes `0` as no field.

## Screen

A CBOR map of images in the SSD1306 page layout: a byte for each
column of a page, bit 0 on top, page 0 first. An image of another
length is refused (`200`, path `screen[3].icon_10`).

| Index | Name | Type | Range | Default | Since |
|---|---|---|---|---|---|
| 0 | `schema` | `u16` | | `1` on a write | 2026-11-06 |
| 1 | `icon_10` | `bstr` | 20 B: 10 × 10 | no icon of this size | 2026-11-06 |
| 2 | `icon_8` | `bstr` | 8 B: 8 × 8 | no icon of this size | 2026-11-06 |
| 3 | `zen_logo` | `bstr` | 256 B: 64 × 32 | the zen screen of the theme | 2026-11-06 |

## Splash

Not CBOR: the section's bytes are the 1024 bytes of the 128 × 64 frame
buffer (8 pages of 128 columns, bit 0 on top), or none. Another length
is refused (`209`).

## Retired and read-only values

| What | Status |
|---|---|
| Global 11 `leds`, global 12 `led_fallback`, profile 10 `leds` | Read only since 2026-10-28 (the split of the effect and the colours). A new field at the same level wins. A write leaves them out, except `[1, slot]` (global 11: `[2, slot]`) while the effect is still that preset's old effect. |
| LED preset 3 `effect`, 4 `speed` | Read only since 2026-10-28. Used only where an old `[1, slot]` names the preset. Kept on a write, so the preset's hash stays the same. |
| Profile 12 `rumble_leds` | Read only since 2026-10-29 (the split of the rumble effect and the colour). Field 16 wins. A write leaves it out. |
| ColourSet 31 (Black Six) | Retired 2026-10-28. Reads as "not set". Never used again. |
| `Favorite` in `quick` | Valid, but the firmware ignores it since 2026-10-26 (round 9). |

How an old value maps to the new fields:

| Old value | Effect | Colours |
|---|---|---|
| `[0, 0–4]` (an effect) | that effect at 50 | `[0]` |
| `[0, 16–30, 32–33]` (a colour set) | `[0, 50]` (Pressed) | that set |
| `[1, slot]` (OldLedRef), `[2, slot]` (OldLedSetting) | the preset's fields 3 and 4 (`[1, 50]` when not set) | `[2, slot]` |
| `[0]` (OldLedSetting only: from profile) | each profile's own | each profile's own |

The profile's field 12 `rumble_leds` is read only since 2026-10-29 (the
split of the rumble effect and the colour). Field 16 wins. A write
leaves field 12 out. Its values map to field 16 so:

| Old value | Effect | Colour | Blink by |
|---|---|---|---|
| `[0]` off, `[1]` dim | Off, Dim | own | Both |
| `[2, rgb]` colour | Colour | the solid colour with exactly that RGB, else the RGB | Both |
| `[3, by]` blink off | Blink | own (the other half dark) | `by` |
| `[4, by]` blink dim | Blink dim | own | `by` |
| `[5, by, rgb]` blink colour | Blink | as for colour | `by` |
| `[6, by, set]` blink set | Blink | the set's nearest solid colour (below) | `by` |
| `[7, 2]`, `[7, 3]` fast Rainbow, Chase | Fast rainbow, Fast chase | own | Both |
| `[7, 4]` fast Ripple | Earthquake | own | Both |

A colour set's solid colour: Red for FourColours, Brick, ArcadeFour and
RedTrio; Green for Symbols, DotMatrix and Jewels; Purple for Lavender,
Grape, ClearPurple and VioletSix; Cyan for Glacier; Pink for ClearPink
and Pastels; Blue for Primary; Indigo for BigGreen and Indigo.

## Types

The CBOR shape of each type. The CDDL has the same rules.

| Type | CBOR |
|---|---|
| rgb | `uint`, `0xRRGGBB` |
| EffectSpeed | `[LedEffect, speed]`, both required |
| LedColours | `[0]` default, `[1, ColourSet]`, `[2, slot]` custom preset |
| OldLedRef | `[0, LedEffect or ColourSet code]`, `[1, slot]` |
| OldLedSetting | `[0]` from profile, `[1, LedEffect or ColourSet code]`, `[2, slot]` |
| RumbleLeds | the table below; every part is required (read only) |
| RumbleRecord | a map of parts (profile field 16) |

**Keys.** Each value of an enum below has a stable key: a kebab-case
string for a host's files and padctl (2026-10-29). The pad's choice
lists send it too. The rules:

- A key never changes once it is out. The name can change; the key
  cannot. A new value gets a new key.
- A retired value has no key, and its old key is never given to
  another value.
- The key is the name in kebab case (`LastWins` is `last-wins`).
  Exception: `XInput` is `xinput`.
- A value with an argument puts the argument in the key:
  `[1, 0]` (Button South) is `south`, `[2, 0]` (Dpad Up) is `dpad-up`,
  a `Favorite` of slot 3 is `favorite-3`.
- Case counts: `Blink` is no key.
- `padii-config` has `key()` and `from_key()` on each enum, and the
  trait `Keyed` over all of them. `RumbleLeds` is read only and has no
  keys.

### InputMode

| Code | Name | Identity | Text | Short | Host | Key |
|---|---|---|---|---|---|---|
| 0 | `XInput` | `045E:028E` | Xbox | Xbox | PC | `xinput` |
| 1 | `Hid` | `1209:0001` | HID | HID | PC | `hid` |
| 2 | `Keyboard` | `1209:0002` | Keyboard | Kbd | PC | `keyboard` |
| 3 | `Switch` | `0F0D:0092` | Switch | Switch | Switch | `switch` |
| 4 | `Learn` | `1209:0003`, for one boot only | Learn | Learn | PC | `learn` |
| 5 | `SwitchPro` | `057E:2009` | Switch Pro | SwPro | Switch | `switch-pro` |
| 6 | `XInputPlus` | `1209:0005` (a test PID, provisional) | XInput++ | XIn++ | PC | `xinput-plus` |
| 7 | `Switch2Pro` | `057E:2069` (unverified) | Switch 2 Pro | Sw2Pro | Switch 2 | `switch2-pro` |
| 8 | `Ps3` | `054C:0268` (unverified) | PS3 | PS3 | PS3 | `ps3` |

The table is in the order of the codes (`InputMode::ALL`). A list for
the user shows the modes in `InputMode::MENU_ORDER` (owner,
2026-10-30): `xinput-plus`, `switch-pro`, `switch2-pro`, `xinput`,
`hid`, `keyboard`, `switch`, `ps3`. Learn mode is not in it. The PS3
(M6) is last until a console test; the owner can move it.

The texts are not on the wire (2026-11-03): one table for the OLED, the
menu, padctl and a host tool. Text is `InputMode::name` (the mode lists,
at most 12 characters). Short is `InputMode::short_name` (the sidebar
and the boot key picker, at most 6). Host is `InputMode::host`, the
host the mode is made for (`Host::name`). `InputMode::button_names`
gives whose button names the input history uses: the Xbox names on the
PC modes, the Switch names on the Switch modes, the PlayStation names
on the PS3 mode, none in learn mode.

### SocdCode

| Code | Name | Key |
|---|---|---|
| 0 | `Neutral` | `neutral` |
| 1 | `LastWins` | `last-wins` |
| 2 | `UpPriority` | `up-priority` |
| 3 | `FirstWins` | `first-wins` |
| 4 | `Off` | `off` |

### DpadModeCode

| Code | Name | Key |
|---|---|---|
| 0 | `Digital` | `digital` |
| 1 | `LeftStick` | `left-stick` |
| 2 | `RightStick` | `right-stick` |

### Sidebar

| Code | Name | Key |
|---|---|---|
| 0 | `Text` | `text` |
| 1 | `Icons` | `icons` |

### Added

| Code | Name | Key |
|---|---|---|
| 0 | `Off` | `off` |
| 1 | `Merge` | `merge` |
| 2 | `Relay` | `relay` |

### AddedSticks

| Code | Name | Key |
|---|---|---|
| 0 | `Off` | `off` |
| 1 | `On` | `on` |
| 2 | `Swap` | `swap` |

### Button

The Linux gamepad names. The code is the bit in padii-proto's
`InputStateReply.buttons`. Codes 14 to 16 are the Switch 2 Pro
Controller's C, GL and GR (Linux `BTN_C`, `BTN_GRIPL`, `BTN_GRIPR`).
Only the Switch 2 Pro mode sends them; in every other mode a key with
one of them sends nothing.

| Code | Name | Key |
|---|---|---|
| 0 | `South` | `south` |
| 1 | `East` | `east` |
| 2 | `West` | `west` |
| 3 | `North` | `north` |
| 4 | `Tl` | `tl` |
| 5 | `Tr` | `tr` |
| 6 | `Tl2` | `tl2` |
| 7 | `Tr2` | `tr2` |
| 8 | `Select` | `select` |
| 9 | `Start` | `start` |
| 10 | `Thumbl` | `thumbl` |
| 11 | `Thumbr` | `thumbr` |
| 12 | `Mode` | `mode` |
| 13 | `Misc1` | `misc1` |
| 14 | `C` | `c` |
| 15 | `Gripl` | `gripl` |
| 16 | `Gripr` | `gripr` |

### Direction

| Code | Name | Key |
|---|---|---|
| 0 | `Up` | `up` |
| 1 | `Down` | `down` |
| 2 | `Left` | `left` |
| 3 | `Right` | `right` |

### KeyAction

`[code]` or `[code, arg]`. Codes 4–10 are system actions for the shift
layer. The firmware runs them; in the map or as the Fn tap they do
nothing. Code 11 starts a macro of the profile (2026-11-10), in the map
or the shift layer; as the Fn tap it does nothing. A write with an
index of 16 or more is refused (`203`).

| Code | Name | Argument | Key |
|---|---|---|---|
| 0 | `None` | An explicit "unmapped". | `none` |
| 1 | `Button` | Button | the Button's key (`south`) |
| 2 | `Dpad` | Direction | `dpad-` and the Direction's key (`dpad-up`) |
| 3 | `Turbo` | | `turbo` |
| 4 | `SocdCycle` | | `socd-cycle` |
| 5 | `DpadCycle` | | `dpad-cycle` |
| 6 | `BrightnessDown` | | `brightness-down` |
| 7 | `BrightnessUp` | | `brightness-up` |
| 8 | `LedEffectCycle` | | `led-effect-cycle` |
| 9 | `ProfilePrev` | | `profile-prev` |
| 10 | `ProfileNext` | | `profile-next` |
| 11 | `Macro` | index 0–15 | `macro-` and the index (`macro-0`) |

### QuickFn

`[code]` or `[code, arg]`.

| Code | Name | Argument | Key |
|---|---|---|---|
| 0 | `None` | | `none` |
| 1 | `Favorite` | slot 0–15 | `favorite-` and the slot (`favorite-0`) |
| 2 | `ColourPrev` | | `colour-prev` |
| 3 | `ColourNext` | | `colour-next` |
| 4 | `BrightnessDown` | | `brightness-down` |
| 5 | `BrightnessUp` | | `brightness-up` |
| 6 | `InputMode` | | `input-mode` |
| 7 | `SocdCycle` | | `socd-cycle` |
| 8 | `DpadCycle` | | `dpad-cycle` |
| 9 | `LedsToggle` | | `leds-toggle` |
| 10 | `LedEffectCycle` | | `led-effect-cycle` |
| 11 | `ThemeCycle` | | `theme-cycle` |
| 12 | `ZenCycle` | | `zen-cycle` |

### LedEffect

Codes 0–15 are effects. The colour sets start at 16, so an old value
holds either.

| Code | Name | Key |
|---|---|---|
| 0 | `Pressed` | `pressed` |
| 1 | `Static` | `static` |
| 2 | `Rainbow` | `rainbow` |
| 3 | `Chase` | `chase` |
| 4 | `Ripple` | `ripple` |

### ColourSet

| Code | Name | Since | Key |
|---|---|---|---|
| 16 | `FourColours` | 2026-10-26 | `four-colours` |
| 17 | `Symbols` | 2026-10-26 | `symbols` |
| 18 | `Lavender` | 2026-10-28 | `lavender` |
| 19 | `Grape` | 2026-10-28 | `grape` |
| 20 | `ClearPurple` | 2026-10-28 | `clear-purple` |
| 21 | `Glacier` | 2026-10-28 | `glacier` |
| 22 | `ClearPink` | 2026-10-28 | `clear-pink` |
| 23 | `DotMatrix` | 2026-10-28 | `dot-matrix` |
| 24 | `Brick` | 2026-10-28 | `brick` |
| 25 | `Primary` | 2026-10-28 | `primary` |
| 26 | `BigGreen` | 2026-10-28 | `big-green` |
| 27 | `Indigo` | 2026-10-28 | `indigo` |
| 28 | `Jewels` | 2026-10-28 | `jewels` |
| 29 | `ArcadeFour` | 2026-10-28 | `arcade-four` |
| 30 | `RedTrio` | 2026-10-28 | `red-trio` |
| 31 | (retired) | 2026-10-28, retired the same day | none |
| 32 | `VioletSix` | 2026-10-28 | `violet-six` |
| 33 | `Pastels` | 2026-10-28 | `pastels` |

### BlinkBy

What the rumble strength changes in a blink.

| Code | Name | Key |
|---|---|---|
| 0 | `Both` | `both` |
| 1 | `Rate` | `rate` |
| 2 | `Depth` | `depth` |

### RumbleEffect

Field 16, part 0. An open code: a later firmware adds codes. The
parameters: C the colour, B `blink_by`, S the profile's `rumble_speed`.
The rumble strength (the host's level) drives every effect but Off.
`ListChoices` sends the name and the key.

| Code | Name | Parameters | Own colour | What it does | Key |
|---|---|---|---|---|---|
| 0 | `Off` | | | The lights ignore rumble. | `off` |
| 1 | `Dim` | | | Darker as the rumble gets stronger, off at full rumble. | `dim` |
| 2 | `Colour` | C | Teal | Toward the colour as the rumble gets stronger. | `colour` |
| 3 | `Blink` | C B S | none | Blinks; the other half dark, or the colour. | `blink` |
| 4 | `BlinkDim` | B S | | Blinks between full and dim. | `blink-dim` |
| 5 | `FastRainbow` | S | | The rainbow, fast. | `fast-rainbow` |
| 6 | `FastChase` | S | | The chase, fast. | `fast-chase` |
| 7 | `Earthquake` | S | | The fast ripple and a shake across the rows; more strength, a deeper shake. | `earthquake` |
| 8 | `Lightning` | C S | White | Dark keys, short random flashes; more strength, more flashes. | `lightning` |
| 9 | `Fire` | S | | A flicker from the bottom up, red and orange; more strength, hotter and taller. | `fire` |
| 10 | `GlacierMelt` | S | | Pale blue, white drips down the keys; more strength, a faster melt. | `glacier-melt` |

### SolidColour

Field 16, part 1. An open code. The RGB at full scale (the brightness
scales it).

| Code | Name | RGB | Key |
|---|---|---|---|
| 0 | `Teal` | `0x40C0B0` | `teal` |
| 1 | `White` | `0xFFF0E0` | `white` |
| 2 | `Red` | `0xFF0000` | `red` |
| 3 | `Orange` | `0xFF3800` | `orange` |
| 4 | `Yellow` | `0xFF9800` | `yellow` |
| 5 | `Green` | `0x10FF20` | `green` |
| 6 | `Cyan` | `0x00D0FF` | `cyan` |
| 7 | `Blue` | `0x0020FF` | `blue` |
| 8 | `Indigo` | `0x3800FF` | `indigo` |
| 9 | `Purple` | `0x9000FF` | `purple` |
| 10 | `Pink` | `0xFF1870` | `pink` |

### RumbleLeds

Read only since 2026-10-29 (profile field 12; see "Retired and
read-only values").

| Code | Name | CBOR |
|---|---|---|
| 0 | `Off` | `[0]` |
| 1 | `Dim` | `[1]` |
| 2 | `Colour` | `[2, rgb]` |
| 3 | `BlinkOff` | `[3, BlinkBy]` |
| 4 | `BlinkDim` | `[4, BlinkBy]` |
| 5 | `BlinkColour` | `[5, BlinkBy, rgb]` |
| 6 | `BlinkSet` | `[6, BlinkBy, ColourSet]` |
| 7 | `Fast` | `[7, LedEffect]`: Rainbow, Chase or Ripple only |



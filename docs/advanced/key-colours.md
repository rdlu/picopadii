---
title: "Key colours and custom LED presets"
weight: 4
description: "Set the LEDs from padctl: the effect and the colours of a profile, a colour and a brightness step for each key, your own LED presets, and the lights under rumble."
keywords: [LED, key colours, key_colours, custom preset, preset, effect, colour set, brightness step, ladder, rumble effect, rumble colour, padctl]
---

The [LEDs](../guide/leds.md) page of the guide tells how to change the
LEDs with the pad's keys and the menu. This page tells how to set them
from padctl, with all the values. There are four parts:

| Part | Where | What it sets |
|---|---|---|
| The effect | a profile's `led_effect`, or the global `led_effect` | how the lights move: `pressed`, `static`, `rainbow`, `chase`, `ripple`, and the speed |
| The colours | a profile's `led_colours`, or the global `led_colours` | the colour of the keys: the default colours, a colour set, or a custom preset |
| The key colours | a profile's `key_colours` | a colour and a brightness step for each key, over the colours |
| The rumble lights | a profile's `rumble_*` fields | what the lights do when the host sends rumble |

Any effect runs with any colours.

## The effect and the colours

**An effect** is its name or its code, then an optional speed after a
colon (0 to 100 %, 50 if you give none). Case, spaces, `-` and `_` do
not matter.

| Code | Effect |
|---|---|
| 0 | `pressed` |
| 1 | `static` |
| 2 | `rainbow` |
| 3 | `chase` |
| 4 | `ripple` |

Examples: `rainbow`, `chase:80`, `Ripple:20`, `4`.

**Colours** are one of these:

- `default-colours`: the idle blue, and white under a press.
- a colour set, by its key or its code: `four-colours` (16), `symbols`
  (17), `lavender` (18), `grape` (19), `clear-purple` (20), `glacier`
  (21), `clear-pink` (22), `dot-matrix` (23), `brick` (24), `primary`
  (25), `big-green` (26), `indigo` (27), `jewels` (28), `arcade-four`
  (29), `red-trio` (30), `violet-six` (32), `pastels` (33). Code 31 is
  retired.
- `custom:SLOT`: the colours of a custom preset, slot 0 to 15.

```sh
padctl set profile 0 led_effect=rainbow
padctl set profile 1 led_effect=chase:80 led_colours=custom:0
padctl set profile 1 led_effect=default led_colours=default
```

In a profile, `default` clears the field: the profile then uses the
global fallback (`effect_fallback`, default `pressed:50`;
`colours_fallback`, default `default-colours`).

### The global setting

The global `led_effect` and `led_colours` are `from-profile` by default:
each profile uses its own. Set one of them to an effect or to colours,
and every profile uses that value.

```sh
padctl set global led_colours=jewels      # the same colours in every profile
padctl set global led_colours=from-profile
```

The global colours hide the profile's colours **and** its key colours.

## Key colours

The key colours give each key its own colour and brightness, at rest
and under a press. They paint over the profile's colours. A game
profile carries its colours in them ([the game slot](game-slot.md)).

```sh
padctl set profile 0 "key_colours=default:#203040/0,#FFFFFF/-1;b1:#FF2020,-/-2;b2:off"
```

Put the field in quotes: the `;` and the `#` mean something to the
shell.

### The syntax

```text
key_colours=ENTRY;ENTRY;...
ENTRY       = NAME:REST  or  NAME:REST,PRESSED
NAME        = default, or a key name
REST, PRESSED = [COLOUR][/STEP]
COLOUR      = #RRGGBB, off, or -
STEP        = -3 to 3
```

- `default` is the entry for every key that you do not list.
- A key name is a key of the board, case ignored. On the S16: `left`,
  `down`, `right`, `up`, `b1` to `b4`, `r1`, `r2`, `l1`, `l2`, `s1`
  (Select), `s2` (Start), `l3`, `l3b`, `r3`, `up2`, `a1` (Home), `a2`
  (Capture), `turbo`. `padctl preset get` lists the keys of your model.
- `off` is dark. `-` is "not set": the part falls back.
- A step moves the brightness up or down the brightness ladder, from
  the global brightness.
- At most 24 keys.
- `key_colours=default` clears the field.

`padctl get profile` prints the field in the same form, with `off` for
`#000000`.

### Where a value comes from

For each key and each part (rest colour, rest step, pressed colour,
pressed step), the pad takes the first value that is set:

1. the key's own entry,
2. the `default` entry,
3. the profile's colours (`led_colours`, or the global fallback), with
   no step.

So in the example above, B1 is red at rest. Its press is white, from
the default entry, two steps darker, from its own entry.

### The brightness steps

A step moves along the brightness ladder, the same steps as the
brightness keys:

```text
0  1  7  10  15  20  30  40  50  60  70  80  90  100   (%)
```

Up starts at the highest step at or below the global brightness. Down
starts at the lowest step at or above it. At 67 %, +1 is 70 % and −1 is
60 %. A step stops at 1 % and at 100 %. A global brightness of 0 stays
off. The zen mode ignores the steps.

> [!TIP]
> One step in the middle of the ladder is hard to see, mostly on white.
> In the owner's round, −3 against +3 was clear
> ([M3 rounds](../m3-rounds.md#results-the-game-slot-and-key-colours-with-the-owner-2026-10-30-build-81d2a81)).

### Off keys

A key that is off at rest stays dark in every effect: the rainbow, the
chase and the ripple too. Only its own press lights it, in its pressed
colour. A pressed part that is off keeps the key dark under a press. A
step never lights an off key.

### Examples

These are from the owner's round. `--no-save` keeps them in RAM;
`padctl revert` drops them.

```sh
# B1 red; every other key the profile's colours
padctl set profile 0 "key_colours=b1:#FF2020" --no-save
# the Jewels colours, B1 dark at rest
padctl set profile 0 led_colours=jewels "key_colours=b1:off" --no-save
# every key bright at rest, dim under a press
padctl set profile 0 "key_colours=default:#FFFFFF/3,#FFFFFF/-3" --no-save
# only B1 and B2 lit
padctl set profile 0 "key_colours=default:off;b1:#FF2020;b2:#2020FF" --no-save
```

## Custom LED presets

A custom preset is a set of colours that you make: a name, a colour for
each key, and the colour under a pressed key. There are 16 preset
slots, 0 to 15. A profile or the global setting uses a preset with
`led_colours=custom:SLOT`. A preset has no effect of its own.

| Command | What it does |
|---|---|
| `padctl preset list` | the slots that hold a preset: slot, name, hash |
| `padctl preset get SLOT` | the preset's fields, and each key of the model with its colour (or `dark`) |
| `padctl preset put SLOT FIELD=VALUE ...` | changes the given fields, saves, reads back. The other fields stay. An empty slot starts with no name and every key dark |
| `padctl preset clear SLOT` | empties the slot, then saves |

`preset put` and `preset clear` take `--no-save` and `--force`, as
`set` does.

| Field | Values |
|---|---|
| `name` | up to 16 bytes |
| `colours` | `KEY:#RRGGBB,...`. `all:#RRGGBB` gives every key that colour. A later entry wins: `all:#202020,b1:#FF0000`. `none`: every key dark. It replaces the whole map: a key that you do not name is dark |
| `pressed` | `#RRGGBB`, or `default`: a lighter tint of each key's colour |
| `effect` | only `default`: drops the old effect and speed of a preset from before 2026-10-28 |

```sh
padctl preset put 0 name=Test colours=all:#202020,b1:#FF0000,b2:#00FF00
padctl preset put 0 pressed=#FFFFFF
padctl preset get 0
padctl set profile 1 led_colours=custom:0
```

padctl checks the key names against the pad's model before it sends a
change. A typo sends nothing.

**A preset in use.** The pad refuses `preset clear` while a profile or
a global setting names the slot. The refusal is code `216`, with the
field's path, for example `profile[1].led_colours`. Change that setting
first:

```sh
padctl set profile 1 led_colours=default-colours
padctl preset clear 0
```

The pad also refuses a profile that names an empty preset slot. Write
the preset first.

## The lights under rumble

When the host sends rumble, the LEDs show its strength: the rumble as
light.
The modes that get rumble from the host are Xbox (XInput), XInput++, the
Switch Pro and the Switch 2 Pro ([console details](console-details.md)).
Each profile sets what the lights do:

| Field | Values | Not set |
|---|---|---|
| `rumble_effect` | `off`, `dim`, `colour`, `blink`, `blink-dim`, `fast-rainbow`, `fast-chase`, `earthquake`, `lightning`, `fire`, `glacier-melt`, or a code (0 to 10) | `blink` |
| `rumble_colour` | `own`, a solid colour (`teal`, `white`, `red`, `orange`, `yellow`, `green`, `cyan`, `blue`, `indigo`, `purple`, `pink`, or a code 0 to 10), or `#RRGGBB` | `own` |
| `rumble_blink_by` | `both`, `rate`, `depth`: what the strength changes in a blink | `both` |
| `rumble_speed` | 0 to 100: how fast the effects go | 50 |

- `own` is the effect's own colour: none for `blink` (it goes dark),
  teal for `colour`, white for `lightning`. `fire`, `glacier-melt`,
  `dim` and the fast effects ignore the colour.
- A stronger rumble blinks faster and deeper, strikes more often, burns
  higher, and melts faster.
- An edit of one field keeps the others.
- `padctl choices rumble-effects` and `padctl choices rumble-colours`
  list what your pad has, with each code and key.

| `rumble_speed` | blink, `both` or `rate` (weak to full rumble) | blink, `depth` | the other effects (effect speed) |
|---|---|---|---|
| 0 | 4 to 12 a second | 8 a second | 100 |
| 50 | 7 to 21 a second | 14 a second | 175 |
| 100 | 10 to 30 a second | 20 a second | 250 |

```sh
padctl set profile 1 rumble_effect=lightning rumble_colour=red
padctl set profile 1 rumble_effect=fire rumble_speed=80
padctl set profile 0 rumble_blink_by=rate rumble_speed=80 --no-save
```

> [!WARNING]
> Flashes of 3 to 30 a second can trouble photosensitive eyes.

To try an effect at a known strength on Linux, use `tools/rumble.py` in
the repository. It plays a rumble on the pad's evdev device. Each
strength is 0 to 100 %:

```sh
python3 tools/rumble.py /dev/input/eventN STRONG [WEAK] [--ms 3000]
```

More: [design §7.1, the profile fields](../design/configuration.md#71-schema),
[the field reference](../../crates/padii-config/FIELDS.md).

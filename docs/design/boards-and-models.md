---
title: "Boards, models and profiles"
weight: 5
---

## 6.7 Boards, models and profiles (pad-boards)

One PCB is sold in many cases. The GP2040-CE `Haute42COSMOX` config is one
UF2 for the G13/S13, T13/M13, G16/S16, T16/M16, R16 and E16. The S16 has
16 large keys and 4 small keys in a top row. The S13 has 13 large keys and
6 small keys: L3 and R3 move to the top row, and the second L3 is not
there. Other models put the function keys on the front panel (HauteBox
Zero, reported by a review, not checked).

The firmware cannot detect the model. A GPIO with no switch reads the
same as a switch that is not pressed, and a WS2812 chain gives no
readback. So the model is data that the user chooses, and the firmware
keeps it in the config.

GP2040-CE has three settings that describe the hardware: the pin map, the
OLED layout and the LED preset. The user chooses each one, and they can
disagree (an S16 can show the S13 layout). We replace them with three
layers that do not overlap:

| Layer | Describes | Set by | When |
|---|---|---|---|
| **Board** | the PCB: electrical facts | the board file | build time, one UF2 per board |
| **Model** | the case: which keys exist and where | a model file, chosen by `model_id` in the config | first setup; can change live |
| **Profile** | the user: key → action | gamepadii, hotkeys | any time |

**Board file** (for example `boards/haute42-cosmox/board.toml`; the
format is below, under *The files today*):

- chip, flash size, the config region
- each GPIO: `input`, `adc`, `reserved`, or `peripheral(i2c0.sda)`
- peripherals: I2C pins, the LED data pin and colour order, the host port
  D+ pin, ADC pins
- the boot defaults: input mode per boot key, debounce, brightness steps
- the splash bitmap (a file)
- the list of models that this UF2 carries, and the default model

**Model file** (for example `boards/haute42-cosmox/models/s16.toml`):

- `id` (`haute42-s16`), a display name, and `source`: `measured` (from a
  real pad with the learn wizard) or `unverified` (from photos, product
  pages or GP2040-CE data)
- the keys. Each key has a stable key ID, the GPIO, a face (`top`,
  `front`, `side`), a position and size in mm on that face, a shape, the
  printed labels, and the LED indexes under it. The printed labels are
  what the plate shows, per platform (`xbox = "X"`, `ps = "Square"`), and
  can be empty: on the S16 the D-pad and the four S16-only keys have no
  print. The printed label is a fact of the model; the action is part of
  the profile. gamepadii and the OLED show the printed label where it
  exists, and the current action otherwise
- the LED chain: the count, the case LED range
- analog modules, if the model has them (which ADC pins, which stick)
- the default pin map, hotkeys and boot keys for this model

The key ID is stable within a board: the same switch position on the PCB
has the same ID in every model. On the wire and in the gamepadii library
we use key IDs, not GPIO numbers.

Positions in mm are the one source of the layout. The OLED screen scales
them to pixels for the top face, and gamepadii draws its picture from the
same data. A user can still choose another OLED picture, but that is a
display option, not a hardware description.

**Validation.** `build.rs` checks each board and model file: no pin used
twice, I2C pins in the right bank, LED indexes inside the chain, each key
on an `input` or `adc` pin. At run time, a model change is refused if a
hotkey, a boot key or the BOOTSEL combo needs a key that the model does
not have. The firmware must not lock the user out of the bootloader. A
pin map can name a GPIO with no key; that entry is never pressed, and
gamepadii shows a warning.

A model change reinitialises the pins (digital or ADC), the LED chain and
the screen. It needs no restart.

**The files today (M1, proposal).** TOML under
`crates/pad-boards/boards/<board>/`: `board.toml` and
`models/<model>.toml`, the models listed in the board file. `build.rs`
parses them with serde (unknown fields are errors), checks them, and
writes Rust consts; the crate itself is `no_std` with no TOML parser.
Each board is a module (`pad_boards::haute42_cosmox`) with `BOARD`, one
const per model (`S16`, `S13`), `keys::*` (the key IDs by name),
`INPUT_GPIOS` and `LED_COUNT`. Positions and sizes are stored in tenths
of a mm (`u16`), so the firmware needs no floats.

- The status is per section, not per file: the board has one for the
  inputs, the LEDs, the screen, the BOOTSEL keys and the reserved pins;
  a model has one for the keys, the LEDs, the positions and the labels,
  each `measured`, `verified` (checked in a hardware round) or
  `unverified`. The `source` above is the weakest of the model's four.
- A board input has a key ID (a number, the one on the wire), a name
  (for people and the model files) and a GPIO. Model keys name the
  input.
- The board file has the BOOTSEL keys and `common_keys`.
- Not there yet: ADC pins, the boot defaults, the splash, the config
  region, the default pin map per model, analog modules, key shapes.
- The checks, each a build error with the file and the key: a GPIO used
  twice (inputs, reserved, the LED pin, the I2C pins) or not on the
  chip; I2C pins in the wrong bank; key IDs or names used twice; a model
  key that is not a board input, or listed twice; an LED index outside
  the chain or under two keys; a key not inside the plate; mm values with
  more than one decimal; a BOOTSEL key that is not a common key; a model
  without a common key; labels that are empty or not printable ASCII; a
  listed model with no file.

The S16 files: the pins, the LED order and the screen bus are
`verified` (M0 round). The S16 positions are not measured: they are the
GP2040-CE OLED layout that the M0 screen drew correctly, scaled at 3 mm
per pixel, so `unverified`; so are the labels, which come from the
GP2040-CE actions, not from the plate. The S13 file is all `unverified`
(the GP2040-CE "G13/S13" layout; its LED indexes are a guess).

**A wrong or missing model** (decided 2026-10-25). Haute42 ships one UF2
for the whole family, so today a user sets the OLED layout by hand, and
can set the wrong one. Three rules:

- **Unset is a real state.** A new pad starts with `model_id: unset`, not
  a guess. `Status` reports `model_confirmed: false`, and the OLED shows a
  generic layout. gamepadii asks which pad it is (its quick
  identification: "press the key below the left thumb key, or skip"); the
  OLED menu can set it too, for a user with no computer.
- **A key press can prove the model wrong.** A press on a GPIO that the
  chosen model does not have proves that the model is wrong, or that the
  pad was modded. The firmware sets a flag and records an event, and
  gamepadii proposes the model that has that key. The limit: no press can
  prove that a key is missing.
- **Safe combos use only common keys.** The board file lists the keys
  that all its models have. While the model is unset or not confirmed,
  the BOOTSEL combo and the configuration combo use only those keys, so a
  wrong model never locks the user out of the bootloader.

**Where the data comes from.** GP2040-CE data is a starting point only,
and the model files built from it are `unverified`. A model becomes
`measured` when someone runs the learn wizard on a real pad:

- The **learn identity** is a plain HID device where button *n* is GPIO
  *n*. It needs no control channel, so it works in M1, through UF2, with
  no debug probe.
- The **learn wizard** is a TUI in this repository. It reads the learn
  identity through hidraw (later, `HeldPins` over the channel), asks the
  user to press each key, and lets the user place the key on a grid. The
  output is a model file. The logic is a library crate, so gamepadii can
  embed it later for DIY pads.
- Positions in mm come from a measurement of the case or from the
  maker's drawings. The wizard's grid is enough for the OLED and for the
  gamepadii picture.

The S16 is the first `measured` model. The other models in the six
GP2040-CE Haute42 configs ship as `unverified` until someone with that pad
confirms them. Boards whose chip and firmware are not known (HauteBox Zero
and One) are out of scope.

**What gamepadii gets.** `Hello` reports `model_id` and a hash of the
model. `GetSection(Model)` returns the full model. gamepadii can also read
the model files through `pad-boards`, but the pad's answer wins. A profile
from the gamepadii library that names a key the model does not have is
applied without that key, with a warning.

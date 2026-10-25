---
title: "Boards, models and profiles"
weight: 5
---

## 6.7 Boards, models and profiles (pad-boards)

One PCB is sold in many cases. The GP2040-CE `Haute42COSMOX` config is one
UF2 for the G13/S13, T13/M13, G16/S16, T16/M16, R16 and E16. The S16 has
16 large keys and 5 small keys in a top row (the Turbo key at its left
end, above Left; see below). The S13 has 13 large keys and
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
  print. The S16's Turbo key is printed "Turbo", but it is no platform
  button, so the file has no label for it (the format has no plain plate
  label yet). The printed label is a fact of the model; the action is part of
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
- Key sizes: each key is `small`, `large` or `jumbo`, with the
  diameters in `[sizes]` (`large = 24.0`, `small = 12.0`, `jumbo =
  30.0`). `jumbo` is for the big thumb Up key of the S16 and the S13;
  `[sizes]` needs it only when a key uses it.
- Not there yet: ADC pins, the boot defaults, the splash, the config
  region, the default pin map per model, analog modules, key shapes.
  Open: some newer Haute42 pads have "peanut" keys (two merged circles,
  a capsule), often for L3 and R3. That would be a per-key `shape`
  (round by default; a capsule with a length and an angle) next to the
  size, which stays the diameter class; pad-screen would get a capsule
  bitmap per size.
- The checks, each a build error with the file and the key: a GPIO used
  twice (inputs, reserved, the LED pin, the I2C pins) or not on the
  chip; I2C pins in the wrong bank; key IDs or names used twice; a model
  key that is not a board input, or listed twice; an LED index outside
  the chain or under two keys; a key not inside the plate (at its own
  diameter); a jumbo key with no `jumbo` in `[sizes]`, or a `jumbo` not
  above `large`; mm values with more than one decimal; a BOOTSEL key that is not a common key; a model
  without a common key; labels that are empty or not printable ASCII; a
  listed model with no file.

The S16 files: the pins, the LED order and the screen bus are
`verified` (M0 round). The S16 positions are not measured: they are the
GP2040-CE OLED layout that the M0 screen drew correctly, scaled at 3 mm
per pixel, so `unverified`; so are the labels, which come from the
GP2040-CE actions, not from the plate. The thumb Up key is `jumbo`,
30 mm: an estimate, not measured. The owner sees a bigger button on the
S16, and GP2040-CE draws it bigger in both layouts (radius 5 against 4
on the S16, 7 against 6 on the S13), 30 mm at each file's scale. The S13 file is all `unverified`
(the GP2040-CE "G13/S13" layout; its LED indexes are a guess).

**The Turbo key** (added 2026-10-25, not yet checked on the S16). The
S16 has a key printed Turbo, small and in line with the four small keys,
at the left end of that row above Left (the owner). GP2040-CE reads it
on GPIO 14 (`GPIO_PIN_14 = BUTTON_PRESS_TURBO`), but its S16 screen
layout does not draw it, and the board file had no GPIO 14 input: the
firmware never pulled the pin up or read it, so the M0 round ("20 of
20") and the learn wizard (round 6) missed it. The board file now has
input 20, `turbo`, on GPIO 14 (the other IDs stay as they were), and the
S16 file a small key at Left's x and the row's y (30, 30 mm), with no
LED (GP2040-CE's 16-LED chain has none on GPIO 14) and no platform
label. It is not a common key: GP2040-CE's S13 layout does not draw it,
so the S13 file leaves it out until someone checks an S13. The board's
`inputs` and the S16's `keys` are `unverified` until a learn round finds
it. The firmware reads it with the other keys; the compiled profile does
not map it (no turbo yet; M2 makes it the Fn key, configuration §7.4),
so learn mode reports it as bit 14 and names it `TURBO` in the history,
and in the game modes it sends nothing, but the key map draws it when
held.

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

**Learn mode and the wizard today (M1).** Built 2026-10-25; not yet run
on the S16 (round 6, [M1 rounds](../m1-rounds.md#round-6-the-learn-mode-and-the-wizard)).

- **The boot key is R3** (hold it at plug-in). R3 is outside the eight
  keys that GP2040-CE reads at boot (B1–B4, L1, L2, R1, R2), so all
  eight stay for platform modes (B4 and R1 are Haute42's PS5 and Xbox
  One, parked; L1 and L2 are free for modes to come). It is a thumb key
  on the S16 and a top-row key on the S13, so it is not held by accident,
  and it is a common key of the board.
- **The learn identity** (`pad_identity::learn`): `1209:0003`, "picopadii
  Learn", one HID interface, a Game Pad application of 48 one-bit
  buttons, a 6-byte report with no report ID: bit *n* (byte *n* / 8, bit
  *n* % 8) is GPIO *n*, 1 = pressed. 48 bits are the GPIOs of the
  RP2350B. The report is the debounced pin sample of the pipeline (no
  map, no SOCD, no D-pad), so the identity needs nothing from the model
  and works on any board. On Linux hid-generic binds, and hid-input
  gives every pin an evdev code (GPIO 0–15 `BTN_GAMEPAD` + *n*, GPIO
  16–47 `BTN_TRIGGER_HAPPY1` + *n* − 16), so `evtest` shows the presses
  too; the wizard reads the raw report through hidraw.
- **The firmware in learn mode:** the pipeline runs with an empty pin
  map (so the debounce only), the report goes out when the debounced
  pins change, the OLED shows the main screen with `Learn` in the
  sidebar and every pressed key by name in the history, and the LEDs
  work as in the other modes. The BOOTSEL keys and hotkey work.
- **The wizard** is `crates/pad-learn` (the logic, std, no terminal:
  gamepadii can embed it) and `tools/learn` (a crossterm TUI). Run it
  with `mise run learn`, or `mise run learn -- --base s16` to start from
  the S16 file (its id, name, cells, sizes, LEDs and labels, and a
  comparison of the keys at the end). It finds the learn device by
  VID:PID under `/sys/class/hidraw`, and asks for one key at a time:
  press it, take or type its name, move it on the grid with the arrows
  (`s` cycles small, large and jumbo), Enter. It catches two pins in one
  press (two keys, or a switch that shorts two pins), a key that bounces
  (a re-press within 60 ms of the release, past the firmware's 5 ms
  debounce), a pin held at the start (a key held, or a pin stuck low), a
  key pressed twice, a pin that the board file does not have, and at the
  end the board inputs never pressed. `d` shows the summary, `w` writes
  the model file (`target/learn/<id>.toml` by default). The file is in
  the `pad-boards` format and is checked with `pad-boards`' own checks
  (`pad_boards::spec`, feature `spec`) before it can be written: keys
  and positions `measured`, LEDs and labels from the base model or
  `unverified`.
- **The grid:** 20 × 13 cells of 12 mm by default (`--grid`, `--pitch`),
  a 252 × 168 mm plate; cell (*c*, *r*) is the position ((*c* + 1) × 12,
  (*r* + 1) × 12) mm. Coarse: enough for the OLED and the gamepadii
  picture; a measurement can refine it later.
- **With no board file** (`--no-board`, a pad whose board is not in the
  tree): the keys are named freely, the model is checked against a board
  made of the learned keys, and the board's `[[input]]` entries are
  written next to the model (`<id>.inputs.toml`).
- **hidraw access:** `/dev/hidrawN` is root-only by default. For one
  session, `pkexec setfacl -m u:$USER:rw /dev/hidrawN` (the wizard says
  which N). For good, a udev rule:
  `KERNEL=="hidraw*", ATTRS{idVendor}=="1209", ATTRS{idProduct}=="0003", TAG+="uaccess"`.

The S16 was the first `measured` model (round 6), and is again once a
learn round finds the Turbo key. The other models in the six
GP2040-CE Haute42 configs ship as `unverified` until someone with that pad
confirms them. Boards whose chip and firmware are not known (HauteBox Zero
and One) are out of scope.

**What gamepadii gets.** `Hello` reports `model_id` and a hash of the
model. `GetSection(Model)` returns the full model. gamepadii can also read
the model files through `pad-boards`, but the pad's answer wins. A profile
from the gamepadii library that names a key the model does not have is
applied without that key, with a warning.

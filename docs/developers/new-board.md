---
title: "A new board or model"
description: "Add a board file and a model file to padii-boards, make a model file from a pad in learn mode, draw the guide's layouts, and keep the shared-crate rules."
keywords: [board, model, board.toml, padii-boards, learn, learn mode, learn wizard, unverified, measured, verified, pad-layout, docs:layouts, shared crate]
weight: 3
---

A **board** is one PCB: the GPIO of each key, the LED chain, the screen
bus and the BOOTSEL keys. A **model** is one case that uses a board:
which keys it has, where they are, their size, their labels and their
LEDs. One board can have many models. The Haute42 COSMOX board has the
S16, the S13, the T16, the T13, the R16 and the E16.

The data is in TOML files. The firmware, the OLED, gamepadii and the
guide's drawings all read it from there.

## 1. The files

```text
crates/padii-boards/boards/
  haute42-cosmox/
    board.toml          the board: inputs, LEDs, screen, BOOTSEL keys
    models/
      s16.toml          a model: keys, positions, sizes, labels, LEDs
      s13.toml
      ...
```

A new board is a new directory with a `board.toml`. A new model is a new
file in `models/`, and its name in the `models` list of `board.toml`.
Start from a file that is near to your pad, and read its comments. The
format and each check are in [design §6.7](../design/boards-and-models.md).

The important rules:

- **Key names and key IDs.** A board input has an `id`, a `name` and a
  `gpio`. The `id` is the place of the name in `KEY_NAMES`
  (`crates/padii-boards/src/lib.rs`). It is the same on every board, and
  the wire uses it. A new kind of key gets a new name at the end of the
  list. Never give an old name a new meaning.
- **Common keys.** `common_keys` in the board file lists the keys that
  every model of the board has. The BOOTSEL keys (`[bootsel]`) must be
  common keys. So a wrong model cannot lock the user out of the
  bootloader.
- **The status.** Each section has a status in `[status]`:

  | Status | It means |
  |---|---|
  | `measured` | measured on a real pad with the learn wizard |
  | `verified` | checked on a real pad in a hardware round |
  | `unverified` | from photos, product pages or GP2040-CE data; not checked |

  Data from GP2040-CE is `unverified` until a pad confirms it. Write
  where each value comes from in a comment.

## 2. Check the files

`crates/padii-boards/build.rs` parses each file and checks it. A broken
file fails the build, with one `error:` line for each problem: a GPIO
used two times, a key outside the plate, an LED index outside the chain,
a BOOTSEL key that is not a common key, an unknown field, and more.

```sh
cargo test -p padii-boards
```

Each board becomes a module of `padii-boards` (`padii_boards::haute42_cosmox`)
with a `BOARD` const and one const for each model (`S16`, `S13`).

## 3. A model file from a pad: the learn wizard

The learn wizard makes a model file from a real pad. The pad must run
picopadii, in learn mode.

1. Hold R3 while you connect the pad. The pad starts in learn mode: a
   HID device (`1209:0003`) where button *n* is GPIO *n*. The OLED
   shows `Learn`.
2. Give your user access to the hidraw node. For one session, use
   `pkexec setfacl -m u:$USER:rw /dev/hidrawN` (the wizard tells you N).
   For all sessions, install the pad's udev rule (`mise run host:udev`,
   [padctl](../advanced/padctl.md#the-udev-rule)). It has a line for this
   node.
3. Start the wizard:

   ```sh
   mise run learn                      # a new model of the COSMOX board
   mise run learn -- --base s16        # start from the S16 file
   ```

4. Press each key in turn. Take or type its name, and move it on the grid
   with the arrow keys (`s` cycles small, large and jumbo). Push Enter.
5. Push `d` to see the summary. Push `w` to write the file.

The file goes to `target/learn/<id>.toml`. The wizard checks it with the
same checks as `build.rs` before it writes it. The keys and the
positions are `measured`. The LEDs and the labels come from the base
model, or are `unverified`.

The wizard also finds problems: two pins in one press, a key that
bounces, a pin held at the start, a key pressed two times, and the board
inputs that you never pressed.

The options (`mise run learn -- --help`):

| Option | What it does |
|---|---|
| `--board B` | the board: a name under `crates/padii-boards/boards/`, a directory, or a `board.toml` (default `haute42-cosmox`) |
| `--no-board` | no board file: name the keys freely, and write the board's `[[input]]` entries next to the model (`<id>.inputs.toml`) |
| `--base M` | a model of the board to start from |
| `--id ID`, `--name NAME` | the model ID and the display name |
| `--out FILE` | the output file |
| `--grid CxR`, `--pitch MM` | the grid (default 20x13) and the cell size (default 12 mm) |
| `--device PATH` | the hidraw node |

Copy the file into `models/`, add its name to the `models` list, and
compare it with the old file. The positions are on a coarse grid: enough
for the OLED and the drawings.

## 4. The firmware

The firmware is for one board and one model. `pad-rp/src/board.rs`
selects them:

```rust
pub use padii_boards::haute42_cosmox::{BOARD, INPUT_GPIOS, LED_COUNT, S16 as MODEL, keys};
```

The binary info of the image names the board, the model and the chip
(`board=… model=… chip=…`). gamepadii refuses a file for another board
or chip. See [build and flash](build-and-flash.md#6-the-binary-info).

## 5. The guide's drawings

`tools/pad-layout` draws the key layout of a model as SVG, from the
model file and the firmware's own tables:

```sh
cargo run -p pad-layout -- models      # list the models
cargo run -p pad-layout -- draw s16 --out /tmp/s16.svg
mise run docs:layouts                  # write the guide's drawings into docs/guide/images/layout/
```

A model with an `unverified` field gets a note under the plate that
names the field. A test checks that the committed drawings are the
output of the tool now. So after a change to a model file, run
`mise run docs:layouts` and commit the SVG files with the change. The
options are in [`tools/pad-layout/README.md`](../../tools/pad-layout/README.md).

## 6. The shared-crate rules

`padii-boards` is a shared crate. gamepadii uses it as a git dependency
fixed to a commit, with `padii-proto`, `padii-config`, `padii-core`,
`padii-client`, `padii-screen` and `padii-lights`. In these crates:

- do not name this project or `pad-rp`;
- write no local paths (`/home/…`);
- depend only on each other and on crates.io.

`tools/check-shared-crates.sh` checks the three rules. `mise run check`
and `mise run check:changed` run it. A new board or model is a change
that gamepadii can see: tell the gamepadii session the new commit.

More: [design §6.7](../design/boards-and-models.md) (boards, models and
the learn wizard), [design §6.8](../design/screen.md) (the OLED layout
of a model).

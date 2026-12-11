---
title: "Build and flash"
description: "Build the picopadii firmware for the RP2040 and the RP2350 with mise tasks, make the UF2 files, flash the pad from the PC or by hand, and read the crash record."
keywords: [build, flash, mise, rustup, picotool, uf2, uf2:default, pad:flash, BOOTSEL, crash record, crash.py, binary info, check:changed]
weight: 1
---

You do not need to build anything to use the pad: a UF2 file and the
BOOTSEL drive are enough. Build the firmware to change it, or to make a
test build for a hardware round.

The firmware is one Rust binary, `pad-rp`, built with
[embassy](https://embassy.dev/). [mise](https://mise.jdx.dev/) runs every
task: `mise tasks` lists them. These steps are for Arch Linux.

## 1. The tools

mise gives the tasks only. It installs no tool. The tools come from
these places:

| Tool | From | Used for |
|---|---|---|
| `rustup` | pacman | the Rust toolchain of `rust-toolchain.toml` |
| `picotool` (2.x) | a separate install on the `PATH` (no pacman package has it) | the UF2 files, the binary info, the flash, the crash record in BOOTSEL |
| `hugo` | pacman | the docs site (`mise run docs`, `docs:check`) |
| `python` | pacman | the checks and the host tools in `tools/` |
| `mise` | pacman | the tasks |

```sh
sudo pacman -S --needed rustup hugo python mise
```

`rust-toolchain.toml` at the root sets the channel (1.99), the two
thumb targets (`thumbv6m-none-eabi` for the RP2040,
`thumbv8m.main-none-eabihf` for the RP2350), rustfmt and clippy. rustup
installs them at the first `cargo` command. `pad-rp/rust-toolchain.toml`
sets 1.100 for the firmware (2026-12-11: embassy's git main needs it;
[design §10.8](../design/rust-stack.md#108-tooling-and-tests)). rustup
uses the file nearest to the directory of the command.

## 2. The layout

The root is a Cargo workspace of the host crates (`crates/`) and the
host tools (`tools/`). `pad-rp/` is its own workspace: the root excludes
it, and it builds only for the thumb targets. `pad-rp/host-tests` tests
the firmware's pure modules on the host.

The [design](../design/_index.md) has the architecture. The crates are
in [design §10](../design/rust-stack.md).

## 3. The gates

```sh
mise run check:changed   # before each commit: the changed crates and their users
mise run check           # at a milestone: all the host gates
```

`check:changed` (`tools/check-changed.py`) finds the changed files and
runs rustfmt, clippy and the tests on the crates that hold them and on
each crate that uses them. When the change reaches the firmware, it also
builds the RP2040 firmware and checks the stack frames. When the change
is in `docs/` or `site/`, it runs `docs:check`.

`check` runs everything: rustfmt, clippy with `-D warnings`, the host
tests, the hwtest unit tests, the shared-crate check, the credits check,
`tools/crash.py --ids`, the udev rule check (`tools/udev/check-rule.py`)
and the docs links. CI
(`.github/workflows/ci.yml`) runs rustfmt, clippy, the host tests and
the two firmware builds.

At a milestone, the full gates are `mise run check`, `mise run
firmware`, `mise run uf2` and `mise run vpad-test`. Between milestones,
`check:changed` is enough for a commit.

## 4. Build the firmware

```sh
mise run firmware
```

The task runs in `pad-rp/`. It does these steps:

1. clippy with `-D warnings` on the default build and on two feature
   builds (`storage-test`, `lights-time`);
2. the RP2040 build (`cargo build --release`);
3. the stack-frame check (`tools/stack-frames.py`): no function frame
   larger than half of core 1's stack;
4. clippy and the build for the RP2350 (`--no-default-features
   --features rp235x,core1-watch`);
5. the binary info check of the two images.

The images are ELF files:

| Chip | File |
|---|---|
| RP2040 | `pad-rp/target/thumbv6m-none-eabi/release/pad-rp` |
| RP2350 | `pad-rp/target/thumbv8m.main-none-eabihf/release/pad-rp` |

> [!NOTE]
> The firmware is for one board and one model at a time. Today that is
> the Haute42 COSMOX board and the S16 model (`pad-rp/src/board.rs`).
> See [A new board or model](new-board.md).

## 5. Make the UF2 files

```sh
mise run uf2:default   # only the default RP2040 UF2, for a flash between milestones
mise run uf2           # all the UF2 files of a hardware round
```

The files go into `pad-rp/target/uf2/`. `uf2:default` makes
`pad-rp-rp2040-m1.uf2`. `uf2` (`tools/build-uf2.sh`) makes the default
file and each test build:

| File | Cargo feature | What it is for |
|---|---|---|
| `pad-rp-rp2040-m1.uf2` | (default) | the normal firmware |
| `pad-rp-rp2040-m1-no-channel.uf2` | `no-channel-interface` | no vendor interface: the control channel on EP0 only |
| `pad-rp-rp2040-m1-measure.uf2` | `measure` | self-timing, and the measure stats request |
| `pad-rp-rp2040-m1-inject.uf2` | `inject` | injected presses (also `measure`) |
| `pad-rp-rp2040-m1-inject-key.uf2` | `inject-key` | B1 goes down and up by itself |
| `pad-rp-rp2040-m1-stall-test.uf2` | `stall-test` | the triggers of the core 1 stall watch |
| `pad-rp-rp2040-m1-if0.uf2` | `xinput-if0` | XInput interface 0 only |
| `pad-rp-rp2040-m1-if01.uf2` | `xinput-if01` | XInput interface 0 and the security interface |
| `pad-rp-rp2040-m1-panic-test.uf2` | `panic-test` | S1 + S2 + A2 held for 2 s panics (the crash record) |
| `pad-rp-rp2040-m1-storage-test.uf2` | `storage-test` | S2 + A2 held for 1 s saves a counter |
| `pad-rp-rp2040-m1-lights-time.uf2` | `lights-time` | the profile bar shows the frame time of the lights |

The comment at the top of `tools/build-uf2.sh` tells more about each
test build. No task makes an RP2350 UF2 now.

> [!WARNING]
> With the `xsm3` checkout next to the repository, `uf2` also makes
> `pad-rp-rp2040-m1-xsm3.uf2`. Do not share that file: it is a build of
> a crate that is not published.

## 6. The binary info

Each image has the RP binary info: the name `picopadii`, the build ID as
the version, the date of the commit, and the target entry
(`board=… model=… chip=…`). picotool reads it from a file, with no pad:

```sh
picotool info -a pad-rp/target/uf2/pad-rp-rp2040-m1.uf2
```

The UF2 tasks run `tools/check-binary-info.py` on each file. The check
fails when the version is not the build ID of this tree. So run it
right after the build: a commit between the two fails it. The format is
in [design §10.11](../design/rust-stack.md).

## 7. Flash from the PC

```sh
mise run pad:flash                                        # the default UF2
mise run pad:flash pad-rp/target/uf2/pad-rp-rp2040-m1-measure.uf2   # another file
```

The task asks for a confirmation. Then it does these steps:

1. When no RP2 boot device (`2e8a:0003`) is on the bus, it runs
   `pad:bootsel`. padctl sends the restart into BOOTSEL on the control
   channel.
2. It flashes with `picotool load -v -x` and starts the firmware.
3. It waits up to 30 s for the pad's `Hello`, and prints the build and
   the mode.

`pad:bootsel` works only when the pad runs this firmware, in any mode
but learn. In learn mode, on another firmware, or after a crash that
stops USB, put the pad into BOOTSEL by hand (below), then run
`pad:flash` again.

> [!IMPORTANT]
> In this project, the owner OKs every flash of the S16
> ([the hardware rounds](hardware-rounds.md)). A subagent never flashes.

USB access: `pad:flash` and padctl need write access to the pad's USB
device. Install the pad's udev rule once (`mise run host:udev`); see
[padctl, the udev rule](../advanced/padctl.md#the-udev-rule).

## 8. BOOTSEL by hand

BOOTSEL is the USB bootloader in the ROM of the chip. In BOOTSEL the pad
is a drive called `RPI-RP2`, and picotool sees it as `2e8a:0003`. Three
ways put the pad into BOOTSEL:

- **At plug-in:** hold S1 + S2 (Back + Start) while you connect the USB
  cable.
- **While it runs:** hold S1 + S2 + A1 (Back + Start + Home) for 2 s.
- **The menu:** hold Fn for 3 s, open Maintenance, then BOOTSEL, and
  hold Start for 2 s ([the menu](../guide/menu.md#bootsel)). The
  BOOTSEL entry is in the Maintenance list, not on the menu itself.

The keys come from the `[bootsel]` table of the board file. They are
common keys of the board, so a wrong model cannot lock you out.

Then flash in one of two ways:

- Copy the UF2 file to the `RPI-RP2` drive. The pad restarts into the
  new firmware when the copy is complete.
- Or run `mise run pad:flash`. It sees the boot device and flashes at
  once.

## 9. The crash record

The S16 has no debug probe. So a panic or a HardFault writes a 128-byte
crash record to RAM and resets the chip. The record is at `0x20040000`
on the RP2040 and at `0x20080000` on the RP2350. RAM keeps it through a
reset and through BOOTSEL. A power loss clears it.

> [!WARNING]
> Do not disconnect the pad between the crash and the read.

After a crash, the OLED shows the crash page for 8 s. After three
crashes with no read between them, the pad goes to BOOTSEL by itself.

Read the record:

```sh
mise run pad:crash
```

`tools/crash.py` finds the pad by itself:

- **The pad runs this firmware:** it sends the crash record request.
  The read clears the record.
- **The pad is in BOOTSEL:** it reads the RAM with `picotool save -r`.
  The record stays.

To keep a copy of the record, save it in BOOTSEL, then decode the file:

```sh
picotool save -r 0x20040000 0x20040600 crash.bin
python3 tools/crash.py --file crash.bin
```

The record gives the kind (panic or HardFault), the crash count, the
uptime and the message. For a HardFault it also gives the PC and the LR.
Give them to `llvm-addr2line` with the ELF of that build.

## 10. A build with a debug probe

On a Raspberry Pi Pico with a debug probe, the `probe` feature halts on
a panic and shows the defmt logs. `pad-rp/.cargo/config.toml` sets
`probe-rs run` as the runner:

```sh
cd pad-rp
cargo run --release --features probe
```

The S16 has no debug probe, so the rounds never use this build.

More: [design §10](../design/rust-stack.md),
[design §6.5](../design/architecture.md), the
[M0 spike](../spike-m0.md) (the crash record).

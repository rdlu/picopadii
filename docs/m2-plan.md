---
title: "M2 plan"
weight: 4
---

The plan for M2, **Configurable** ([roadmap](roadmap.md)). Draft,
2026-10-25, for the owner's review. Part A is built (2026-10-26).

## Goal and exit test

The S16 keeps its settings in flash, has several profiles, and can be
changed in two ways: on the pad (the Fn key and the system layer) and
from gamepadii (the EP0 channel).

Exit test, on the S16:

1. gamepadii reads the config, changes a profile, and saves it. The pad
   uses the change without a restart (or says that it needs one).
2. The system layer on the pad: switch profile, cycle SOCD, pick an
   input mode, save. The OLED shows each change.
3. A power cut during a save keeps the last good config. Tested by
   pulling the cable during saves, in a loop, and in host tests with a
   flash that fails at each step.

## What M2 builds

| # | Part | Where | Depends on |
|---|---|---|---|
| A | **Done (2026-10-26)**, see [§7.1](design/configuration.md#71-schema). The config schema: global settings, up to 16 profiles, the RAM-only game slot, `schema_version`. CBOR with `minicbor`, fixed field indexes, `heapless` limits. A profile becomes the `PinMap` and `Settings` that the pipeline runs. The compiled M1 profile becomes the factory default. | `crates/pad-config` (new) | – |
| B | Storage: `sequential-storage` over the last 64 KB of flash, one key per section. Core 1 encodes, core 0 writes at the end of a pass (design §9.4). Host tests with a mock flash that fails at every write and erase step. | `crates/pad-config`, `pad-rp/src/storage.rs` | A |
| C | The channel (design §8.10, §8.11): the vendor interface with pushed events in the PC identities, EP0 for the direct reads and the console identities; framing, `Hello`, `Status`, `ListProfiles`, `SetProfile`, `SetMode`, `Restart`, `GetSection`, the transaction (`Begin`, `Put`, `Apply`, `Save`, `Revert`), `Events`, `InputState`. Golden fixtures and the CDDL file. | `crates/pad-proto` (new), `pad-rp/src/channel.rs` | A; the joint session |
| D | Profiles at run time: load at boot, switch between passes (no restart), and an empty or broken storage means the factory default. | `pad-rp` | A, B |
| E | The Fn key: a tap-hold engine (pure, in `pad-core`), the system layer with the neutral report, the quick functions, the input mode picker, the save key. The OLED draws the layer: each key's function as its label (the which-key view). | `pad-core`, `pad-screen`, `pad-rp` | A, D |
| F | The gamepadii backend for the new firmware, next to the `gp2040` one. | gamepadii (its agents) | C |

The settings that the M1 rounds asked for go into the schema: the
screen theme (Modern B by default; the Tiny8 build becomes a setting),
the inverted bar, the sidebar style, the LED brightness, the boot keys.

## Order

1. **The joint session with gamepadii** (before C). Agree the M2
   message set, the field indexes and the error format, and fix the
   fixtures. One session, both agents, the owner decides the open
   points. Output: `pad-proto` types and fixtures that both repositories
   test against.
2. **Wave 1, host only, in parallel:** A, then B on top of it; C after
   the session. No hardware.
3. **Wave 2, firmware:** D and the firmware side of C, then E. Hardware
   round 8 (storage and profiles) and round 9 (the system layer).
4. **Wave 3:** F in gamepadii, then the exit test together.

Every hardware round takes the S16 through the hardware lease: message
gamepadii before a flash, and put the fork back after (from the full
backup, `~/.local/share/picopadii/backups/`), unless the owner keeps
the new firmware on it.

## Notes from part A (2026-10-26)

- **Key maps are laid over the model's defaults, key by key**, with
  explicit "none" entries. A record from an older firmware or for
  another model then still works: a key it does not name keeps its
  default. A `Put` stages a whole section; the overlay applies when the
  section is resolved.
- **The schema version** is in each record. Decode does not refuse a
  higher one (unknown fields are skipped); a save over a record from a
  newer firmware is refused unless forced (§8.7, rule 5). Part B and D
  build that check.
- **Turbo** is data only in M2 (`KeyAction::Turbo`, the Fn tap); the
  engine comes with the turbo feature.
- **The factory defaults** are written for the COSMOX board in
  `pad-config`'s `factory.rs`. They move into the board files when a
  second board comes (M4).
- The limits: Fn hold 0.5–10 s, LED brightness in percent (default 37),
  a slot with no meta is unnamed and enabled.

## Decisions for the owner

1. **The Fn key on the S16** (updated 2026-10-25). "Fn key" is only
   the design's name for a role; no key is printed "Fn". The S16 has a
   key printed **Turbo** on the plate. GP2040-CE reads it on GPIO 14
   (`GPIO_PIN_14 = BUTTON_PRESS_TURBO`), but its S16 screen layout does
   not draw it, and our board file has no GPIO 14 input: the firmware
   never sets a pull-up on it or reads it. That is why the M0 round
   ("20 of 20") and the learn wizard did not find it. Done: GPIO 14 is
   in the board file as `turbo` (input 20), and in the S16 model as a
   small key in the top row with Capture, Home, Back and Start, at
   the left end above Left (owner; no LED, not a common key). To do in the next round: confirm it on the S16 (learn mode,
   [M1 rounds](m1-rounds.md#next-round-the-turbo-key-gpio-14)).
   Then the turbo key is the Fn key, as §7.4 says. If it is not on
   GPIO 14, the fallback is S1 + S2 held for 1 s (§7.4).
2. **The theme in M2** (decided 2026-10-26): a global setting, set from
   gamepadii and by a quick function that cycles it. The full OLED menu
   stays in M4.
3. **Save key** (decided 2026-10-26): changes on the pad are RAM only
   until the save key (A2 in the layer). Until then the status bar
   shows an **unsaved icon**, not text: a small disk with a mark,
   drawn for every theme and the icon sidebar.

## Risks

- **The flash write stops the input.** An erase stops both cores for
  about 45 ms. A save happens only when the user asks, so a report
  pause of that length is accepted. Measure it in round 8 (the measure
  build times the gap).
- **`sequential-storage` may erase during a write** (when a page is
  full), so a save is sometimes one erase longer. The host tests count
  the worst case.
- **A fifth interface in the XInput identity** (design §8.11): the
  channel's vendor interface. Windows and Linux must pass again with
  it. Fallback: a build option, and EP0 for that identity.
- **The fork item that gated M2.** The roadmap says M2 waits for fork
  item 1 (config sections over the fork's channel), so gamepadii can
  pull the user's profiles before the switch. The S16 runs fork
  channel v1.16; confirm with gamepadii that item 1 has shipped.
- **RAM.** Only the active profile and the globals are decoded in RAM
  (about 2 KB); the others stay in flash. The M1 build uses 16 KB of
  264 KB.

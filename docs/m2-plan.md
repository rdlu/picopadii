---
title: "M2 plan"
weight: 4
---

The plan for M2, **Configurable** ([roadmap](roadmap.md)). Draft,
2026-10-25, for the owner's review. Nothing here is built yet.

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
| A | The config schema: global settings, up to 16 profiles, the RAM-only game slot, `schema_version`. CBOR with `minicbor`, fixed field indexes, `heapless` limits. A profile becomes the `PinMap` and `Settings` that the pipeline runs. The compiled M1 profile becomes the factory default. | `crates/pad-config` (new) | – |
| B | Storage: `sequential-storage` over the last 64 KB of flash, one key per section. Core 1 encodes, core 0 writes at the end of a pass (design §9.4). Host tests with a mock flash that fails at every write and erase step. | `crates/pad-config`, `pad-rp/src/storage.rs` | A |
| C | The EP0 channel: framing, `Hello`, `Status`, `ListProfiles`, `SetProfile`, `SetMode`, `Restart`, `GetSection`, the transaction (`Begin`, `Put`, `Apply`, `Save`, `Revert`), `Events`, `InputState`. Golden fixtures and the CDDL file. | `crates/pad-proto` (new), `pad-rp/src/channel.rs` | A; the joint session |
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

## Decisions for the owner

1. **The Fn key on the S16.** §7.4 says it is the turbo key (GPIO 14 in
   GP2040-CE's COSMOX config). But the M0 round and the learn wizard
   found 20 keys and none on GPIO 14: the S16 seems to have no turbo
   key. Options:
   - **S1 + S2 held for 1 s** opens the system layer (design §7.4's
     fallback for a model with no Fn key). No per-profile shift layer
     and no tap action on the S16. *Recommended*: two keys that games
     rarely hold together, and every model has them. The BOOTSEL combo
     (S1 + S2 + A1, 2 s) moves into the layer: there it is A1 held.
   - A1 (Guide) as the Fn key: tap is Guide, hold is the layer. The tap
     comes late (on release), which Guide can afford, but A1 is then
     not free for the full menu key of §7.4.
   - Is there a key I missed? If the S16 has a turbo button somewhere,
     the learn wizard can find it.
2. **The theme in M2.** A global setting set from gamepadii, plus a
   quick function that cycles it? *Recommended*: both; the full OLED
   menu stays in M4.
3. **Save key.** §7.4: changes on the pad are RAM only until the save
   key (A2 in the layer). Keep that, or save at once after each quick
   function? *Recommended*: keep it; the OLED shows "not saved" until
   then.

## Risks

- **The flash write stops the input.** An erase stops both cores for
  about 45 ms. A save happens only when the user asks, so a report
  pause of that length is accepted. Measure it in round 8 (the measure
  build times the gap).
- **`sequential-storage` may erase during a write** (when a page is
  full), so a save is sometimes one erase longer. The host tests count
  the worst case.
- **No channel on Windows in M2.** EP0 vendor requests need Linux (the
  kernel driver keeps the device). Windows gets the channel with the
  config identity in M4. The pad itself works on Windows as today.
- **The fork item that gated M2.** The roadmap says M2 waits for fork
  item 1 (config sections over the fork's channel), so gamepadii can
  pull the user's profiles before the switch. The S16 runs fork
  channel v1.16; confirm with gamepadii that item 1 has shipped.
- **RAM.** Only the active profile and the globals are decoded in RAM
  (about 2 KB); the others stay in flash. The M1 build uses 16 KB of
  264 KB.

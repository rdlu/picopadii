---
title: "Releases"
weight: 6
---

Each release of picopadii: one version for the firmware and every crate
(year.week, [decisions 2026-11-13](decisions.md)), the commit, the
control channel's version, and what changed. A release is a local tag
`vYYYY.W`. The steps are in `.claude/skills/release/SKILL.md`.

## 2026.48

Commit: the `Release: 2026.48` commit, tag `v2026.48`. Channel `2.2`
(minor 2). Config schema 1, storage layout 1, backup format 4 (no
change).

### What it has

- **A variant holds a key map overlay** (owner, 2026-11-24,
  [§7.1.2](design/configuration.md#712-variants-2026-11-11)). Keys 4
  (`map`) and 5 (`shift`) of a variant change the profile's action of
  the keys that they name while the variant is active. The other keys,
  SOCD, the D-pad mode and the Fn tap stay the profile's. The Fn key
  cannot be in an overlay. The overlay counts in the variant's 1024
  bytes.
- The pad lays the overlay at plug-in, at a variant pick, at a profile
  switch and after a write of the variant. The input, the lights' pin
  map and `InputState`'s logical actions use the merged map.
- padctl: `variant make … key=KEY:ACTION shift=KEY:ACTION`; `variant
  get` shows the overlay.
- The guide's Variants page: "Change keys with a variant".
- Round 17 (the S16) passed. The soak S3 of 2026.46 ended with no
  crash.

### What gamepadii can see

- **The variant record:** keys 4 `map` and 5 `shift`, key map →
  KeyAction (≤ 32 and ≤ 16 keys), the format of the profile's fields 1
  and 8. An empty map is no overlay; the encoder leaves it out.
  `known_fields` of `Variant` is 0 to 5.
- **padii-config's public API:** `VariantRecord.map`,
  `VariantRecord.shift`, `has_overlay()`, `check_model(&Model)`;
  `VariantError::Overlay(OverlayError)` with `OverlayField` and
  `OverlayErrorKind`; `Profile::lay_variant` and
  `Profile::lay_overlay`.
- **Capability `VariantLayouts` (26).** A pad without it drops keys 4
  and 5 and reports them as ignored.
- **`Apply` errors** of an overlay: 200 (the Fn key), 201 (a key not on
  the model), 202 (a key twice), 203 (a macro index of 16 or more), at
  `variant[id].map` or `variant[id].shift`.
- **Channel minor 2:** `Hello` gives `minor: 2`. The fixtures
  `01-hello.rep.cbor` and `01-hello-variants.rep.cbor` changed (the
  minor and capability 26). New fixture: `variant-layout.cbor`.
- The guide pages: `docs/guide/variants.md`.

## 2026.46

The first release. Commit: the `Release: 2026.46` commit, tag
`v2026.46`. Channel `2.1` (minor 1). Config schema 1, storage layout
1, backup format 4. Before it, the version was `2026.44.0` and the
channel `2.0` since October, through all of the work below.

**The default build has the host port** (owner, 2026-11-13, after the
merge round, the carry round and an afternoon of the soak S3 with no
fault). `-no-port` is the build without it.

### What it has

- The daily pad (M1 to M5): XInput, XInput++, HID, keyboard, HORI,
  Switch Pro, Switch 2 Pro and PS3 identities; SOCD, D-pad modes,
  4-way, invert, turbo; profiles, the Fn layers and the menu; the OLED
  themes, the history and the status bar; the LED effects and presets,
  rumble as light; backup and restore; the control channel and padctl;
  the guides.
- The game screen and macros (M7): action labels, icons and splashes;
  macros with the player and the macro mark; variants and the variant
  layer; the Stats and Credits pages, with the memory rows.
- The firmware's part of the WebUSB page (M8).
- The host port (M6 part 3): an added controller (a Switch Pro
  controller, the 8BitDo Pro 3 receiver, the 8BitDo USB Adapter 2) as a
  relay to the console or merged with the pad's keys (buttons by
  position, sticks out of a dead zone, gyro and rumble), the Controller
  menu, `padctl host`, the relay delay, the capture proxy, and the
  session carried across every restart.
- The code of core 0's input path runs from RAM (a pass mean of about
  16 µs).

### Fixes since the last rounds

- Core 0 reads the merge record only when it changed (pass mean 21.5 →
  16.6 µs with a controller streaming).
- Every restart carries the host port's session (finding M10a: the
  Pro 3 receiver needed a replug after a mode change).
- The no-port menu test counts the Variants entry.

### What gamepadii can see

- **The crates are `padii-*`** (were `pad-*`): `padii-proto`,
  `padii-config`, `padii-boards`, `padii-core`, `padii-client`,
  `padii-screen`, `padii-lights` (and the others). In Rust,
  `pad_x::` is `padii_x::`; the paths are `crates/padii-*/`; the CDDL is
  `crates/padii-proto/padii-proto.cddl`. No wire byte changes with the
  rename.
- **Channel minor 1:** `Hello` gives `minor: 1`. The fixtures
  `01-hello.rep.cbor` and `01-hello-variants.rep.cbor` changed (only
  the minor). Minor 0 was never released, so its fixtures are replaced,
  not kept.
- Every message, field, code and capability added since the start is
  in `PROTOCOL.md` and `FIELDS.md`; the last ones: the profile fields
  20 to 24 (`added_buttons`, `added_sticks`, `added_dead_zone`,
  `added_gyro`, `added_rumble`), `RelayDelay` (request 34, capability
  25), the `added` global field.
- `padii-screen`'s `Stats` has the memory fields (`program`,
  `variants`, `capture`, `images`, `ram`, `stack0`, `stack1`) and the
  `MEMORY` heading.
- The guide pages (gamepadii vendors `docs/guide/`): see the list in
  the message to gamepadii.

# picopadii

A clean Rust firmware (embassy) for arcade pads on the RP2040 and the
RP2350. The first pad is the Haute42 COSMOX S16. The configuration tool
is gamepadii, a separate repository; the firmware has no web UI.

Read before a change:

- `docs/decisions.md`: every decision with its date. A new decision goes
  there in the same change.
- `docs/design/`: the architecture, §1 to §12. Section numbers are the
  same on every page; cite them in comments (`design §8.7`).
- `docs/roadmap.md` and the current pages: `docs/m8-plan.md` (M8, the
  WebUSB page, open), `docs/m7-plan.md` (M7, the game screen) and
  `docs/maintenance-rounds.md` (the rounds between milestones). The M1 to M5 pages are history.
- `docs/process.md`: roles, tests, hardware rules.
- `docs/releases.md`: the releases. One year.week version for the
  firmware and every crate, set only at a release (the `release` skill).

## Layout

- `crates/`: library crates with no hardware types. They run and test
  on the host. Their names are `padii-*` (2026-11-13). `no_std`:
  `padii-core` (the input pipeline), `padii-identity` (USB identities
  as bytes), `padii-boards` (boards and models, from `boards/`),
  `padii-config` (the config schema, CBOR), `padii-proto` (the control
  channel), `padii-store` (the settings storage), `padii-screen` (the
  OLED), `padii-lights` (the LED composer). Host only: `padii-learn`
  (the learn wizard's logic), `padii-client` (the host client of the
  control channel and the probe policy; padctl and gamepadii use it).
- `pad-rp/`: the firmware binary. It is its own workspace (the root
  excludes it) and builds only for the thumb targets.
  `pad-rp/host-tests` tests its pure modules on the host.
- `tools/`: host tools. `padctl` talks to the pad over the control
  channel; `vpad` is the virtual pad; `hwtest` is the guided hardware
  round; `learn` makes a model file from a pad in learn mode;
  `screen-preview` renders the OLED pages to PNG; `rumble.py` plays a
  rumble of a known strength.
- `site/`: the Hugo site of `docs/` (Hextra, vendored). Mounts in
  `site/hugo.toml` place the files in three sections: `docs/guide/`,
  `docs/advanced/` and `docs/developers/`; `docs/design/` and the
  project pages go under Developers. Write a link relative to the file
  in the repository.

**Shared crates.** gamepadii uses `padii-proto`, `padii-config`,
`padii-boards`, `padii-core`, `padii-client`, `padii-screen` and
`padii-lights` as a git dependency fixed to a commit. In these seven: do not name this
project or `pad-rp`, write no local paths, and depend only on each other
and crates.io. `tools/check-shared-crates.sh` checks this.
A test string in these crates that stands for a path must keep its
length (`padii-core/src/crash.rs`).

## Commands

Commands are mise tasks (`mise tasks` lists them all).

```sh
mise run check:changed  # the gates for the changed crates and their users (between milestones)
mise run check      # the full gates: fmt, clippy, host tests, hwtest unit tests, shared-crate check
mise run firmware   # clippy and build for the RP2040 and the RP2350, stack-frame check
mise run uf2        # all the UF2 files of a hardware round
mise run uf2:default  # only the default UF2, for a flash
mise run vpad-test  # the identities and the channel on the virtual pad (after mise run host:vpad)
mise run docs       # serve the docs site
mise run docs:check # build the site; check every internal link and anchor
```

`mise run check:changed` must pass before a commit (owner, 2026-10-28:
partial gates between milestones, because the firmware is stable and a
bad flash is easy to recover). The full gates (`mise run check`, `mise
run firmware`, `mise run uf2`, and `mise run vpad-test`) run at each
milestone. CI
(`.github/workflows/ci.yml`) runs fmt, clippy, the host tests and both
firmware builds.

## Rules for implementers

- **Write it cleanly.** Do not port GP2040-CE function by function. Take
  the goal of a feature, write it from the design, and test it on the
  host.
- **GP2040-CE is a reference for quirks only.** Use it to learn what a
  console expects on the wire. Do not copy its logic or trust its data:
  check each value against a capture, a spec or a console.
- **The consoles are the oracle.** A test on a real PC, Switch,
  PlayStation or Xbox decides. A capture is the next best thing.
- **Nothing blocks the 1 ms input path.** No sleep, no flash write, no
  blocking USB call on core 0.
- Test expected bytes come from captures or specs (golden fixtures), not
  from the code under test.

## Rust style

`rustfmt` with `rustfmt.toml` (120 columns). The lints are in
`[workspace.lints]` in the root `Cargo.toml`; `pad-rp/Cargo.toml` repeats
the table for its own workspace. CI runs clippy with `-D warnings`, so a
lint warning fails the build.

- Use `match` for enums. Do not add a `_ =>` arm on an enum of this
  repository: a new variant must fail to compile where it needs handling.
- Use `if`/`else` for a `bool`, not `match`.
- Use `let … else` for an early return, and `?` to pass an error up. Do
  not nest `if let` more than two levels.
- No `unwrap()`/`expect()` outside tests and the host tools, unless the
  value cannot be absent. Then write why in the `expect` message. On the
  pad, a panic resets it.
  `clippy::unwrap_used` is on at each crate root (`#![warn(…)]`, not in
  `[workspace.lints]`: Cargo cannot set a lint per target), and the root
  `clippy.toml` allows unwrap in unit tests.
- Convert a number for the wire (`padii-proto`, `padii-config`) with
  `try_from`, not `as`, unless the value always fits. Then write why in a
  comment.
- Every `#[allow(…)]` has a `reason = "…"`.
- Keep a module below about 1500 lines. Split a large module into
  submodules in the same crate. A new crate is for code that the host
  tests or gamepadii need without the firmware, not for build speed.

## Writing

All text uses ASD-STE100 Simplified Technical English (STE): docs, code
comments, commit messages, tool messages, and messages to the owner.

- Short sentences: 20 words or fewer for instructions, 25 or fewer for
  descriptions. One instruction in each sentence. Active voice.
- Use each word with one meaning only. A new technical word goes into
  `docs/design/glossary.md` in the same change.
- Commit subjects: `<area>: <what is true now>`, where the area is a
  crate (`pad-rp:`, `padii-config:`), a tool (`padctl:`) or `Docs:`.
  Example: `pad-rp: XInput without the channel's vendor interface`.

## Gotchas

These cost a round or a bug before. Check them in each change.

- **The two cores.** Core 0 runs the input and USB; core 1 runs the
  LEDs, the OLED and the config service. Core 0 owns the input state
  (the zen state, the runtime settings); core 1 asks for a change with
  a one-writer request byte (`pad-rp/src/zen.rs`), never a direct write.
- **Core 1's stack is 32 KB.** `tools/stack-frames.py` (in `mise run
  firmware`) fails on a frame larger than half of it. Keep big buffers
  in statics.
- **A new config field** goes into all of these in the same change: the
  schema in `padii-config`, the CDDL, `known_fields` in
  `crates/padii-proto/src/ignored.rs` (otherwise the pad reports the field
  as ignored), padctl's `get`/`set global`, a golden fixture, and
  `crates/padii-config/FIELDS.md`.
- **Global settings change in one `edit_global`.** Two edits in a row
  leave a wrong "unsaved" mark. "Unsaved" means "differs from the copy
  of the flash".
- **USB identities.**
  - XInput (`045E:028E`) has the four interfaces of a real 360 pad only.
    With a fifth interface, Windows fails the device (Code 10). The
    channel is on EP0 there. The serial `PADP` (`usb::SERIAL_MARK`) is
    the passive mark.
  - embassy-usb has a maximum interface count (a Cargo feature). Over
    it, the pad panics at boot and goes to BOOTSEL.
- **The OLED.** A value page picks its font from every value it can
  show, so the font never changes while a value changes. A label that
  does not fit the 8 px fonts of DOS and Commodore makes those themes
  use Tiny8 on that page. A test checks every theme.
- **A wire change** (a field, a code, a fixture in a shared crate): tell
  the gamepadii session the new commit to use, and what changed.
- **The crash record.** After a panic the pad goes to BOOTSEL. Read the
  record there with `picotool save -r 0x20040000 0x20040600 <file>`,
  then `python3 tools/crash.py --file <file>`.

## Hardware

- The owner OKs every hardware round. The OK for a round covers its
  flashes. `mise run pad:flash` needs no key press: it puts the pad into
  BOOTSEL, flashes, and waits for the pad to answer again.
- Before a flash or a write, make sure that the gamepadii session is not
  in a live test on the pad.
- Read-only tasks need no OK: `pad:hello`, `pad:get`, `pad:info`,
  `pad:backup`, `pad:config-backup`. `pad:crash` reads the crash record
  and clears it.
- `pad:set` (a save writes the pad's config storage), `pad:restore`
  (it overwrites the whole flash) and `pad:config-restore` (it writes
  the whole config) need the owner's OK each time. So does `padctl
  factory-reset`.
- Subagents never touch hardware. A hardware result comes from a
  hardware round, never from a subagent's report.
- By hand: hold S1 + S2 (Back + Start) at plug-in for BOOTSEL. A key held at
  plug-in picks the mode for that boot: B1 Switch Pro, B2 XInput, B3
  HID, L2 HORI, R1 XInput++, R2 keyboard, R3 learn. The menu (Fn held 3 s) also has BOOTSEL.

## Git

- One branch per change, merged locally into `main` (`docs/process.md`,
  "Roles"). No pushes, issues or pull requests without the owner's OK.
- Subagents work in their own git worktree under `.claude/worktrees/`.
  A new worktree can start at an old commit: first reset it to the tip
  of `main` (`git reset --hard main`, when it has no commits of its own).
- Merge with `--ff-only` after a rebase. Do each step (rebase, merge,
  check, flash) as its own command, and stop at the first failure.

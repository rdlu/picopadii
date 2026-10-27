# picopadii

A clean Rust firmware (embassy) for arcade pads on the RP2040 and the
RP2350. The first pad is the Haute42 COSMOX S16. The configuration tool
is gamepadii, a separate repository; the firmware has no web UI.

Read before a change:

- `docs/decisions.md`: every decision with its date. A new decision goes
  there in the same change.
- `docs/design/`: the architecture, §1 to §12. Section numbers are the
  same on every page; cite them in comments (`design §8.7`).
- `docs/roadmap.md` and the current milestone page (`docs/m2-plan.md`,
  `docs/m2-rounds.md`).
- `docs/process.md`: roles, tests, hardware rules.

## Layout

- `crates/`: library crates with no hardware types. They run and test
  on the host. `no_std`: `pad-core` (the input pipeline), `pad-identity`
  (USB identities as bytes), `pad-boards` (boards and models, from
  `boards/`), `pad-config` (the config schema, CBOR), `pad-proto` (the
  control channel), `pad-store` (the settings storage), `pad-screen`
  (the OLED). Host only: `pad-learn` (the learn wizard's logic).
- `pad-rp/`: the firmware binary. It is its own workspace (the root
  excludes it) and builds only for the thumb targets.
  `pad-rp/host-tests` tests its pure modules on the host.
- `tools/`: host tools. `padctl` talks to the pad over the control
  channel; `vpad` is the virtual pad; `hwtest` is the guided hardware
  round; `learn` makes a model file from a pad in learn mode;
  `screen-preview` renders the OLED pages to PNG.
- `site/`: the Hugo site of `docs/`.

**Shared crates.** gamepadii copies `pad-proto`, `pad-config`,
`pad-boards` and `pad-core` into its `vendor/`. In these four: do not
name this project or `pad-rp`, write no local paths, and depend only on
each other and crates.io. `tools/check-shared-crates.sh` checks this.
gamepadii's public text does not name this project either.

## Commands

Commands are mise tasks (`mise tasks` lists them all).

```sh
mise run check      # the commit gates: fmt, clippy, host tests, hwtest unit tests, shared-crate check
mise run firmware   # clippy and build for the RP2040 and the RP2350, stack-frame check
mise run uf2        # the UF2 files of a hardware round
mise run vpad-test  # the identities and the channel on the virtual pad (after mise run host:vpad)
mise run docs       # serve the docs site
```

`mise run check` and `mise run firmware` must pass before a commit. CI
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
- Convert a number for the wire (`pad-proto`, `pad-config`) with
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
  crate (`pad-rp:`, `pad-config:`), a tool (`padctl:`) or `Docs:`.
  Example: `pad-rp: XInput without the channel's vendor interface`.

## Hardware

- The owner OKs every hardware round. Get the OK before each flash, even
  though `mise run pad:flash` needs no key press.
- Read-only tasks need no OK: `pad:hello`, `pad:get`, `pad:info`,
  `pad:crash` (it clears the record), `pad:backup`.
- `pad:set` (a save writes the pad's config storage) and `pad:restore`
  (it overwrites the whole flash) need the owner's OK each time.
- Subagents never touch hardware. A hardware result comes from a
  hardware round, never from a subagent's report.

## Git

- One branch per change, merged locally into `main` (`docs/process.md`,
  "Roles"). No pushes, issues or pull requests without the owner's OK.
- Subagents work in their own git worktree under `.claude/worktrees/`.

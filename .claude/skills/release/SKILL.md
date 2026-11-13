---
name: release
description: Cut a picopadii release - one year.week version for the firmware and every crate, the channel minor, a local tag, release notes, and the message to gamepadii. Use when the owner OKs a release (for example after a soak passes).
---

# A release

The owner OKs each release. A release is local: a tag on `main`, no
push (no pushes without the owner's OK).

1. **The build.** The release is a commit on `main` whose firmware passed
   its rounds (a soak for a large change). Name it.
2. **The version.** `date +%G.%V` gives the year and the ISO week, for
   example `2026.46`. The crates carry `2026.46.0`; a second release in
   the same week is `2026.46.1`. Set it in both places:
   - `version` in `[workspace.package]` of the root `Cargo.toml` (every
     workspace crate: the shared crates and the tools);
   - `version` in `pad-rp/Cargo.toml` (its own workspace).
   Then `cargo update -w` in the root and in `pad-rp/`, for the lock
   files.
3. **The channel minor.** `git diff <last tag> -- crates/padii-proto/padii-proto.cddl
   crates/padii-config/` shows the wire changes since the last release. If
   there are any, `MINOR` in `crates/padii-proto/src/lib.rs` goes up by one,
   with `PROTOCOL.md` (its table) and the fixtures that hold the minor
   (`Hello`). One step for each release, not for each field. A changed
   meaning or a removed field: `MAJOR` goes up, and that is the owner's
   decision.
4. **The other numbers** change only by their own rules, not by the
   release: the config `SCHEMA_VERSION` (a field's meaning changes),
   the storage `LAYOUT_VERSION` (a new flash layout), the backup
   `FORMAT` (a new file format), the record versions in `pad-rp`.
5. **The notes.** A section in `docs/releases.md`: the version, the
   commit, the channel version, and lists of what changed (features,
   fixes) and of each change gamepadii can see (fields, codes,
   capabilities, a shared crate's public API), from `git log <last
   tag>..`.
6. **Gates.** The full gates: `mise run check`, `mise run firmware`,
   `mise run uf2`, `mise run docs:check`. `mise run vpad-test` when
   dummy_hcd is loaded; otherwise say it did not run.
7. **Commit and tag.** `Release: 2026.46`, then `git tag -a v2026.46 -m
   "picopadii 2026.46"` on that commit.
8. **Flash** the release's default UF2 (the owner's OK covers it), and
   check that the Info page shows the version.
9. **Tell gamepadii:** the tag and its commit (pin the tag), the channel
   version, and the notes' list of visible changes. gamepadii vendors
   `docs/guide/` at its pin (`mise run guide:sync`, since 2026-11-13):
   list the guide pages that changed since the last tag
   (`git diff --stat <last tag> -- docs/guide/`).

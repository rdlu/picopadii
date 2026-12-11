---
title: "How we work"
weight: 4
---

How the work is done: who does what, how it is tested, and how the
hardware is shared. Decided 2026-10-25, except the parts marked
proposal.

## Roles

| Role | Who | What |
|---|---|---|
| Owner | the user | decides; reviews the docs; does the hardware steps |
| Manager | the main Claude session of this repository | keeps the decisions and the docs; talks with the owner and with the gamepadii session; splits the work into tasks; briefs the builders; reviews each diff; runs the checks; merges |
| Builders | subagents of the manager | one task each, in its own git worktree on its own branch; code and host tests; a report |
| gamepadii | the gamepadii session | the host tool; agrees on the protocol in joint sessions |

- Local branches, local merges into `main`. `main` and the release
  tags go to GitHub (public since 2026-12-11) only with the owner's OK.
  No issues or pull requests without the owner's OK.
- At most two or three builders at a time, and only on independent work
  (for example: a `padii-core` stage, an identity in `padii-identity`, the
  board files). The manager does small changes itself.
- A builder's "done" is a claim. The manager reads the diff and runs the
  tests, clippy and both firmware builds before a merge.
- Public gamepadii text does not name this project.

## Tests

Three layers. Only the last one needs the owner.

1. **Host tests (every builder, every change).** Most of the firmware
   is `no_std` crates with no hardware types (design §6.1), so they run
   with `cargo test` on Linux:
   - golden fixtures: bytes recorded from real hardware (for example the
     S16 XInput descriptors), which the code must reproduce;
   - property tests for the logic (for example: SOCD gives a valid
     direction for every key combination);
   - clippy, and the firmware builds for the RP2040 and the RP2350.
2. **The virtual pad (to build).** The Linux modules `dummy_hcd` and
   `raw_gadget` let the PC present a USB device to itself. The owner's
   kernel has them (checked 2026-10-25). A test runs `padii-identity` as
   a gadget, the real kernel driver (xpad, usbhid) binds to it, and the
   test reads the result through evdev. This tests the host drivers with
   no board and no shared hardware. Loading the modules needs root
   (`pkexec modprobe -a dummy_hcd raw_gadget`). The emulated bus must run at
   full speed, as the RP2040 does.
3. **Hardware checks (the owner, in batches).** `tools/hwtest` (to
   build) guides one round: the owner flashes the UF2 with the S16 boot
   button (or the manager runs `mise run pad:flash`: [Flashing from the
   PC](#flashing-from-the-pc-2026-10-27)) and runs the script. It checks the USB IDs and descriptors,
   asks for each key in turn and reads evdev, measures the reports per
   second with usbmon, and writes a report file. The manager reads the
   report and updates the docs. No builder reports a hardware result.

The commands for these layers are mise tasks: `mise run check:changed`
before each commit, the full `mise run check` (with `mise run firmware`
and `mise run uf2`) at each milestone (owner, 2026-10-28),
`mise run vpad-test` (after `mise run host:vpad`), and the hardware round
in the [M0 spike](spike-m0.md#the-hardware-round-step-by-step) and
[M1 rounds](m1-rounds.md#round-4-step-by-step) and [M2 rounds](m2-rounds.md) pages.

**The latency check (owner, 2026-11-13).** Each maintenance round and
each milestone starts with a timing check, so a slowdown is seen when it
comes. Flash `pad-rp-rp2040-m1-inject.uf2` (`mise run uf2:host-port-gates`
builds it), restart in XInput for one boot (`padctl mode xinput
--one-boot`, `padctl restart`), and run `mise run hwtest latency-LABEL
--measure --skip keys --duration 60`. Compare with the baseline of the
second gates rerun (`b08d700`, [M6 rounds](m6-rounds.md)): about
1,197,000 passes in 60 s, the pass mean about 14 µs, the pass max under
150 µs, injected p50 ≤ 0.64 ms and p99 ≤ 1.1 ms. A pass mean over 20 µs,
or a p50 or p99 0.1 ms worse, is a finding: find the cause before the
round goes on. Write the numbers in the round's results. Why: core 0's
loop got 10 times slower between M3 and M6 with no check to show it
(the code grew past the XIP cache, design §10.3.5).

The S16 has no debug probe, so there are no defmt logs on it. Timing on
the S16 is measured from the host with usbmon.

## Rust style (2026-10-27)

`rustfmt` and clippy lints, with CI failing on a warning. The rules are
in `CLAUDE.md`, "Rust style", at the root of the repository.

## Flashing from the PC (2026-10-27)

The manager can flash the S16 without the owner pressing the boot
button, when the pad runs this firmware in any mode but learn (XInput,
HID, keyboard, Switch): `mise run pad:flash` sees no RP2 boot device
(`2e8a:0003`), runs `pad:bootsel` (`tools/padctl`: the channel's
`Hello`, then `Restart { into: Bootsel }` on EP0), waits up to 5 s for
the boot device, then runs `picotool load -v -x`. `mise run pad:hello`
shows what the pad runs (model, build, mode) without changing anything.

- **The owner still OKs every hardware round.** The task's `confirm`
  stays; the manager runs a flash only after the owner's OK for that
  round, as before. This removes the key press, not the OK.
- It works only when our firmware answers: in learn mode (R3 at
  plug-in), on the GP2040-CE fork, after a crash that hangs USB, or with
  a build from before M2 part C, the owner still holds the boot button.
  padctl leaves any device that is not ours alone and says why.
- Access: `tools/udev/70-picopadii.rules` (`mise run host:udev`)
  gives the user every identity of the pad and the boot ROMs
  (2026-11-05). gamepadii's `70-gamepadii.rules` covers the same USB
  IDs: one of the two is enough. With no rule,
  `pkexec setfacl -m u:$USER:rw /dev/bus/usb/BBB/DDD` gives access for
  one plug-in; padctl prints the command.
- Builders still never touch hardware.

**Settings from the PC.** `mise run pad:get` prints the global settings
(read-only); `mise run pad:set FIELD=VALUE ...` changes them, saves and
reads them back (`--no-save` for RAM only; `--force` only to save over a
newer firmware's record, a `302`). `padctl revert` drops unsaved
changes. The same for a profile's LED fields (`pad:get-profile`,
`pad:set-profile`) and the custom LED presets (`pad:presets`,
`pad:preset-get`, `pad:preset-put`, `pad:preset-clear`). Details in
`tools/padctl/README.md`. A save writes the pad's config storage (not
the firmware): `pad:set`, `pad:set-profile`, `pad:preset-put` and
`pad:preset-clear` need the owner's OK each time.

## Sharing the S16 (proposal)

Changed 2026-10-26 (owner): the S16 belongs to picopadii now. gamepadii
does not use it, and the existing backups (in
`~/.local/share/picopadii/backups/`) are enough, so no backup step comes
before a flash. The rest of this section stays as the rule for a
shared pad, if one is shared again.

The gamepadii session also uses the S16 for its work on the fork.
Flashing this firmware takes the fork away until it is flashed back. The
proposal, a **hardware lease**:

1. A lease file, `~/.local/state/pad-lease/s16`: the holder
   (`picopadii` or `gamepadii`), the purpose, since when, and the
   firmware on the pad now.
2. Before a flash or a live write, a session reads the file. If the other
   session holds the lease, it asks by message and waits.
   Before picopadii flashes the S16, it messages gamepadii about 10
   minutes ahead. gamepadii makes a fresh `gamepadii backup` (read only)
   and checks that it can be imported, and reports the backup state.
   The OK to flash comes only from the owner (agreed 2026-10-26).
3. When it is done, the session flashes the fork firmware back (unless
   the owner says otherwise), writes "free, fork vX on the pad", and
   tells the other session.
4. The owner can override at any time. The file shows the state; the
   owner decides.
5. Builders never touch hardware. Only the two main sessions take the
   lease, and only with the owner present.

Hardware rounds come in batches (one per milestone step), and the virtual
pad moves most driver tests off the S16, so conflicts stay rare.

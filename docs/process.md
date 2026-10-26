---
title: "How we work"
weight: 6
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

- Everything is local for now: local branches, local merges into `main`.
  No GitHub pushes, issues or pull requests.
- At most two or three builders at a time, and only on independent work
  (for example: a `pad-core` stage, an identity in `pad-identity`, the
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
   kernel has them (checked 2026-10-25). A test runs `pad-identity` as
   a gadget, the real kernel driver (xpad, usbhid) binds to it, and the
   test reads the result through evdev. This tests the host drivers with
   no board and no shared hardware. Loading the modules needs root
   (`pkexec modprobe -a dummy_hcd raw_gadget`). The emulated bus must run at
   full speed, as the RP2040 does.
3. **Hardware checks (the owner, in batches).** `tools/hwtest` (to
   build) guides one round: the owner flashes the UF2 with the S16 boot
   button and runs the script. It checks the USB IDs and descriptors,
   asks for each key in turn and reads evdev, measures the reports per
   second with usbmon, and writes a report file. The manager reads the
   report and updates the docs. No builder reports a hardware result.

The commands for these layers are mise tasks: `mise run check`,
`mise run vpad-test` (after `mise run host:vpad`), and the hardware round
in the [M0 spike](spike-m0.md#the-hardware-round-step-by-step) and
[M1 rounds](m1-rounds.md#round-4-step-by-step) pages.

The S16 has no debug probe, so there are no defmt logs on it. Timing on
the S16 is measured from the host with usbmon.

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

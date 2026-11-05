---
title: "Fork assessment"
weight: 24
---

Status: assessment (2026-10-18). This is a best guess from the surveys in
[the design](design/_index.md) and from the gamepadii design notes. A later
session can investigate each point and correct it.

## 1. The decision

The user continues the GP2040-CE fork (`rdlu/GP2040-CE`) for a while, with
the current design, and adds only what gamepadii needs to operate.
picopadii starts in parallel.

This is the right call. picopadii needs months before it replaces a pad
that works today. The fork also teaches us the exact protocol gamepadii
wants, which lowers the risk of the picopadii protocol design.

## 2. What gamepadii needs from the fork

In order of value. Everything here fits the EP0 control channel with
64-byte frames. A full backup over EP0 takes a few seconds, which is
acceptable. The bulk config identity of [design §8](design/control-channel.md) can wait for the
Tauri GUI.

1. **Config sections over the channel.** The v2 sketch of the control
   channel spec: select a section, read it in chunks, write it in chunks,
   commit with a size and a CRC. This makes `backup`, `profile apply` and
   `slots load` work in any mode, with no trip through web-config.
   - The read side is easy and safe: encode the section into a static
     buffer, serve chunks.
   - The write side must validate and apply in the main loop, never in
     the USB callback.
2. **A stable pad identity.** A STRING with the unique board id. The
   gamepadii cache keyed by the USB serial is a workaround for its
   absence.
3. **Live writes that need a restart today.** The pin mappings of the
   active profile, the keyboard map, the hotkeys, the SOCD mode and the
   D-pad mode. Each is a RAM change plus a reinit, which the profile
   switch path already does.
4. **The custom theme and the lights** as chunked sections. One setup
   packet is too small for the 108-byte theme.
5. **Held pins and one ADC sample** over the channel, so that the TUI can
   do "push the button to assign" with no web-config.
6. **A log ring buffer** readable over EP0. It would have saved days on
   the freeze investigation.

## 3. The boundary

**Update 2026-10-25: the fork is frozen at control channel 1.16.** New
features go in only when they are essential. The boundary below was
passed: the fork also got the lights, the log, the input snapshot,
keymaps, hotkeys, input options, one-boot modes and turbo. The risks of
§4 happened as predicted (the Fn+Right freeze, the `getConfig`
out-of-memory panic, version checks by `git describe`). The protocol
lessons are in gamepadii's `docs/research/new-firmware-wishlist.md` and
in [design §8](design/control-channel.md).

Items 1 to 3 go on the fork. After that the fork gets only bug fixes.
Items 4 to 6 are nice to have; each one adds exposure to the risks below,
so each needs its own decision.

The picopadii spike (M0) starts now, in parallel with item 1 (decided
2026-10-18). The spike does not touch the protocol. Only M2, the control
channel v2, waits for item 1 to ship. See [the roadmap](roadmap.md).

## 4. Risks of staying on the fork

### 4.1 The shared-state problems are structural

The two cores share the gamepad state, the aux state and the whole config
by plain memory writes. Events run on whichever core fires them. Event
handlers are never removed. The freezes that the fork fixed were symptoms
of this class of problem.

Each channel feature that touches the config from a callback adds
exposure. Expect more problems as the channel grows, and expect them to
be hard to reproduce.

Mitigation: keep the callback rule absolute (the callback sets RAM flags
and copies bytes; the main loop applies). Keep every new buffer static.
Measure RAM after each addition with `getMemoryReport`.

### 4.2 Upstream drift

The fork carries two lines already (v0.7.12 and main). Each upstream
release changes `config.proto`, `webconfig.cpp` and the drivers, and the
fork's patches sit in those files. The rebase cost grows with each
channel feature.

Mitigation: keep the channel in its own files with one thin hook (mostly
done). Freeze on one upstream base per gamepadii release; do not track
upstream main continuously.

### 4.3 Schema coupling

The v2 config sections put nanopb bytes on the wire. gamepadii must ship
the firmware's `proto/` for each supported version and check the version
string first. This is the maintenance tax of the JSON API, in a second
form.

Mitigation: one `proto/` snapshot per fork build in gamepadii, selected by
the version string, as the capability check does today.

### 4.4 Saves during PlayStation authentication

The firmware skips flash saves in PS4/PS5 mode while the dongle
authentication needs the flash, so a "persist" request can silently not
happen. gamepadii records it as a note. It stays a sharp edge.

### 4.5 RAM on the RP2040

Section buffers, lwIP, the HTTP server and the web app share 264 KB.
Config mode is the tight case. A few KB of new static buffers is fine;
tens of KB is not.

### 4.6 Toolchain and submodules

Two forked submodules (TinyUSB on `gp2040/0.21-ctrl-timeout`, Pico-PIO-USB
on `fix-rx-enable`) are pinned to branches of one maintainer. If those
forks go stale, the fork inherits them.

### 4.7 Sunk cost

The more the fork does, the later picopadii starts. The boundary in §3 is
the guard. The fork gets what gamepadii needs to operate, and nothing that
is only nice to have.

## 5. What the fork work gives picopadii

- The message set and the chunking rules of the channel, tested against
  a real host program. picopadii's `pad-proto` starts from them.
- The list of settings that users change live, which decides what the
  picopadii pipeline must reload without a restart.
- Captures of every console identity on the wire from a pad that works,
  which are the test values for the picopadii identities.

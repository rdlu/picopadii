---
title: "M6 plan"
weight: 3
---

The plan for M6, **console authentication through relays**
([roadmap](roadmap.md)). Open, 2026-11-06. The wire protocols are in
[console authentication](design/console-auth.md) (§5.3). The hardware
rounds are in the [M6 rounds](m6-rounds.md).

## The order

The owner's order (2026-10-30, [decisions](decisions.md)):

1. **The PS3.** No signer and no host port: a wired DualShock 3 needs
   no authentication. So it comes before the host port.
2. **The Xbox 360.** The local XSM3 responder, then the relay to a
   wired 360 pad.
3. **The PS4**, with the owner's DualShock 4: the identity alone, then
   the DS4 as the relay signer, then the local signer.
4. **The Xbox One and Series**: the relay only.
5. **The PS5**, last and low priority.

## What exists

| Part | Status | Where |
|---|---|---|
| The XSM3 responder (Xbox 360, local signer) | Built 2026-11-04. Waits for the owner's console test | [§5.3, 4.4.1](design/console-auth.md#441-as-built-m6-2026-11-04); the [XSM3 round](m6-rounds.md#the-xsm3-responder-round-xbox-360-to-do) |
| Part 1: the PS3 mode | Built 2026-11-06. Not tested on a PS3 | [§5.4](design/ps3-notes.md); the [PS3 round](m6-rounds.md#the-ps3-round-to-do) |
| The host port (PIO USB host) | Not started. Every relay needs it | §9.1, §10 |

## Part 1: the PS3 mode (built 2026-11-06, not tested on a console)

The pad is a wired DualShock 3, `054C:0268`. The design and the
sources are in [§5.4](design/ps3-notes.md).

**The goal.** A PS3 takes the pad as a wired DualShock 3:

- PS (Home, <kbd>A1</kbd>) works;
- every button works;
- the sticks are at the centre, or follow the D-pad mode;
- a pressure byte is a full press or none.

**What is built:**

- `pad-identity::ps3`: the descriptors, the 49-byte report, the
  feature reports (`Features`), the output report as rumble. Golden
  fixture: `tests/fixtures/ds3-gimx-lsusb.bin` (S2 and S4).
- `pad-config`: `InputMode::Ps3`, code 8, key `ps3`, name and short
  name `PS3`, `Host::Ps3`, the PlayStation button names. It is last in
  `MENU_ORDER`.
- `pad-proto`: `ps3: 8` in the CDDL; `usb::IDENTITIES` has
  `054C:0268`, with no vendor interface.
- `pad-client`: `Identity::Ps3`, verdict `Probe` (no passive mark: a
  program sends `Hello`).
- The firmware: the mode, the feature reports on EP0, the rumble from
  SET_REPORT, SOCD "off" as neutral.
- padctl (`mode ps3`, `default_mode=ps3`), the udev rule, hwtest's IDs,
  `crash.py` (from `usb.rs`).
- The virtual pad: `vpad ps3`, and `tools/vpad/tests/ps3.rs` through
  Linux's hid-sony (in `mise run vpad-test`).
- The guide: [the PS3 mode](guide/modes/ps3.md).

**No vendor interface.** The channel answers on EP0 only, as in the
HORI mode. A real pad has one interface, and the console sees the
interfaces (§5.4).

**No boot key** (the brief). The mode is in the menu (Input mode,
Default mode) and in padctl. The common keys of the S16 that no boot
key uses: B4 (a test keeps it free), L1, L3 and the direction keys.
S1, S2, A1 and A2 are in the BOOTSEL and panic combos, so a test
refuses them. The owner picks a key, if one is wanted.

**Unverified.** Every value is unverified until a PS3 takes the pad.
The list of values where the sources differ is in
[§5.4, what is unknown](design/ps3-notes.md#what-is-unknown).

**The exit test.** The [PS3 round](m6-rounds.md#the-ps3-round-to-do)
passes on the owner's console.

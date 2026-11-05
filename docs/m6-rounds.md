---
title: "M6 rounds"
weight: 11
---

The hardware rounds of M6 (console authentication;
[roadmap](roadmap.md)), on the S16. The rounds between milestones are
in [their page](maintenance-rounds.md).

## The XSM3 responder round (Xbox 360) (to do)

Build: the commit that adds the XSM3 responder (2026-11-04;
[console authentication §4.4.1](design/console-auth.md#441-as-built-m6-2026-11-04)).
The UF2 is `pad-rp-rp2040-m1-xsm3.uf2` (`mise run uf2:xsm3`). It needs
the xsm3 checkout (`../xsm3`, or `XSM3_CRATE`), so the manager builds
it on the owner's PC. **Do not share the UF2.**

**The owner does this round.** The console test is the owner's. X2 and
X7 write the flash: each one needs the owner's OK. Before X1, make sure
that the gamepadii session is not in a live test on the pad.

**The key file.** The owner's, never in a repository: the format is in
`tools/padctl/README.md`, "The XSM3 key material" (lines of
`field hex`, `#` for a comment).

### Before the round (host)

- `mise run check:changed`, `mise run firmware`.
- `mise run firmware:xsm3`: clippy, the build and the stack frames
  with the real crate.
- `mise run test:xsm3`: a whole exchange (identification, init, three
  verifies, a bus reset, wrong keys) through the firmware's EP0 state
  machine and the real crate, with made-up keys.
- A flash backup, for a way back: `mise run pad:backup` (BOOTSEL,
  read-only). **After X2, a flash backup has the key material: do not
  share it.**

### Steps

| Step | What to do | What to expect |
|---|---|---|
| X1 | Flash `pad-rp-rp2040-m1-xsm3.uf2` (`mise run pad:flash` with that file). `mise run pad:hello`. | The pad answers; the config is the same as before the flash. |
| X2 | **Owner's OK.** `mise run pad:xsm3-load <the key file>`. | "the XSM3 key material of … is in the pad's flash (CRC-32 …)", then `stored: yes`, `file: … the same as the pad's`, `in use: no` (the responder starts at the next plug-in). |
| X3 | Unplug the pad. Plug it in with B2 held (XInput). `mise run pad:xsm3-status <the key file>`. | `in use: yes`, `answered: 0`, `refused: 0`. |
| X4 | On a PC (Linux, xpad): play a few seconds. | XInput works as before: the console requests come only from a 360. |
| X5 | Plug the pad into the Xbox 360 in XInput. Play 10 minutes or more: a 360 without the check drops a controller after about 8 minutes. | The pad stays connected; the console reads the Guide key. |
| X6 | (Optional, with a debug probe) Read the defmt log of X5. | One "xsm3: init answered in N us" line (N about 5,000 to 7,000), then "verify answered" lines; no "refused" line. The counts of `pad:xsm3-status` are in RAM: a new plug-in on the PC starts them again, so they do not show the console's exchange. |
| X7 | (Optional) **Owner's OK.** `mise run pad:xsm3-erase`, then a new plug-in on the console. | The console's requests stall, as before the responder: the pad drops after about 8 minutes. Load the key file again after. |

### When it fails: what to read

The status counts start again at each boot, and the pad boots at each
plug-in. So a status on the PC after the console shows nothing of the
console. Without a probe, the result is what the console does (X5).

- **`stored: no`** after X2: the load did not reach the flash. Read the
  error of `pad:xsm3-load`.
- **`in use: no`** after a plug-in: the mode is not XInput (XInput++ has
  no responder), or the build is not the xsm3 build (`pad:hello` shows
  the build; without the `Secrets` capability, padctl says "no XSM3
  signer"), or the stored value is not 448 bytes (the defmt log says
  so).
- **`answered: 0` and `refused: 0`** after the console: the console did
  not send a challenge. Check that the pad is in XInput, not XInput++,
  on the console.
- **`refused` with the last `mac`**, on the init: wrong key material (the
  crate cannot see wrong keys in another way). Compare with
  `pad:xsm3-status <the key file>`: `file: … NOT the pad's` means that
  the pad has another file.
- **`refused` with the last `checksum` or `length`**: the challenge on the
  wire is not what §4.3 says. A USB capture of the exchange is the next
  step.
- **`refused` with the last `no-init`**: a verify came before an init, or
  after a bus reset. One is normal after a reconnect; many are not.
- **`answered` goes up and the console still drops the pad**: the
  answers are wrong in a way that the console sees and the pad does
  not. The first thing to check is the **offset of the serial** in the
  identification packet: the xsm3 crate puts it at payload byte 1, as
  GP2040-CE does; upstream libxsm3's comment says byte 0 (the xsm3
  crate's `docs/decisions.md`, "Open (owner)"; its `reference.md`,
  trap 2). A change there is in the xsm3 crate.
- **The defmt log** (a probe) has a line for each step: "xsm3: init
  answered in N us", or "xsm3: verify refused: …".

### Results

To do (the owner).

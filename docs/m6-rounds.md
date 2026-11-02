---
title: "M6 rounds"
weight: 7
---

The hardware rounds of M6 ([roadmap](roadmap.md)), on the S16. The M4
rounds are in the [M4 rounds](m4-rounds.md) page. The manager flashes
from the PC (`mise run pad:flash`, through the channel).

## Round 1: the model data's shape and Fn key; many hosts at once (pass)

Build: `c6c35bf` (2026-11-02), the default UF2. It was `58155ee27563`
before. The pad's settings are the same after the flash (`pad:get`
before and after).

The changes: the model data has the key shape (field 8) and the Fn key
(field 9). pad-client submits again when `Status.last_result` has a
code that a stalled Submit cannot have. It reports a `103` on a
`Collect` as `306` ([decisions](decisions.md), 2026-11-02).

The owner's steps:

| Step | Result |
|---|---|
| 1. Keys in XInput++: the PC sees them | pass |
| 2. The main page: P1, XInput++ | pass |
| 3. Hold Turbo (Fn) 3 s: the menu opens | pass |
| 4. Plug in again with no key held: XInput++, the same settings | pass |

The gamepadii session's checks (pinned at `c6c35bf`):

| Check | Result |
|---|---|
| `Hello`: build `c6c35bf6e962`, `model_hash` `83a7cec6` | pass |
| `GetSection(Model)`: `fn_key` 20, 21 keys, all round; the CRC-32 of the bytes is the hash of the 732-byte `ModelView` | pass |
| 8 × `pad backup` at once, 5 times (40 runs): no "error 0", no `103` | pass: 10 OK, 30 × `306` |

Before the fix, the same 40 runs gave "error 0" (about 2 in 8) and
4 × `103`.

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

## Round 2: the pad's name

Build: the merge of this change, the default UF2. Not flashed yet.

The changes ([decisions](decisions.md), 2026-11-02): the pad has a name
on the pad, the global field 19 `name` (text, at most 24 bytes). With
no name set, the pad shows its default name: the model's name and the
short serial (`Haute42 S16 9AB9` on the owner's S16, whose unique ID is
`433030383835362e`). The pad shows the effective name in `Hello` (field
20, at once after a rename), on the boot splash and as the USB product
string in HID, XInput++ and keyboard (after the next plug-in).

Sizes (RP2040 release build, against `a97f540`): flash 386 852 B
(+3632 B: the CRC-16, the splash's line break, the Hello reply again),
RAM 106 020 B (+312 B: the boot name, the product string buffer, the
name in `Global`). The largest stack frame of core 1's config service
grows from 4460 to 4620 B (the limit is 16 384 B).

Before the round: `mise run pad:backup`, and make sure that the
gamepadii session is not in a live test on the pad.

The owner's steps:

| Step | What to do | What to expect |
|---|---|---|
| N1 | `mise run pad:hello` (or `padctl hello`) | `name: Haute42 S16 9AB9` |
| N2 | `padctl get global` | `name  not set (model + short serial)  default` |
| N3 | `padctl set global "name=Pad do Rodrigo"` (it saves) | The OLED shows the PC-change banner. `padctl get global`: `name "Pad do Rodrigo" set` |
| N4 | `padctl hello`, with no re-plug | `name: Pad do Rodrigo` |
| N5 | Unplug the pad and plug it in again with no key held | The splash shows `Pad do Rodrigo` for a second, then the main screen |
| N6 | Plug in with B3 held (HID), then `lsusb -v -d 1209:0001 \| grep iProduct` | `iProduct 2 Pad do Rodrigo` |
| N7 | Plug in with R1 held (XInput++), then `lsusb -v -d 1209:0005 \| grep iProduct` | `iProduct 2 Pad do Rodrigo` |
| N8 | Plug in with B2 held (XInput), then `lsusb -v -d 045e:028e \| grep iProduct` | `iProduct 2 Controller`: a borrowed identity keeps its string |
| N9 | `padctl set global name=` | `padctl hello`: `name: Haute42 S16 9AB9`; `get global`: `name ... default` |
| N10 | Plug in again with no key held | The splash shows `Haute42 S16 9AB9` |
| N11 | `padctl set global "name=O pad arcade do Rodrigo!!"` (25 bytes) | padctl refuses it: `name: longer than 24 bytes`; nothing is sent |

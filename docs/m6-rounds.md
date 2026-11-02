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

## Round 2: the pad's name (pass)

Build: `443394b` (2026-11-02), the default UF2 (with round 4).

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

| Step | What to do | What to expect | Result |
|---|---|---|---|
| N1 | `mise run pad:hello` (or `padctl hello`) | `name: Haute42 S16 9AB9` | pass |
| N2 | `padctl get global` | `name  not set (model + short serial)  default` | pass |
| N3 | `padctl set global "name=Pad do Rodrigo"` (it saves) | The OLED shows the PC-change banner. `padctl get global`: `name "Pad do Rodrigo" set` | pass: the banner shows |
| N4 | `padctl hello`, with no re-plug | `name: Pad do Rodrigo` | pass |
| N5 | Unplug the pad and plug it in again with no key held | The splash shows `Pad do Rodrigo` for a second, then the main screen | pass |
| N6 | Plug in with B3 held (HID), then `lsusb -v -d 1209:0001 \| grep iProduct` | `iProduct 2 Pad do Rodrigo` | pass: `iProduct 2 Pad do Rodrigo` |
| N7 | Plug in with R1 held (XInput++), then `lsusb -v -d 1209:0005 \| grep iProduct` | `iProduct 2 Pad do Rodrigo` | pass: `iProduct 2 Pad do Rodrigo` |
| N8 | Plug in with B2 held (XInput), then `lsusb -v -d 045e:028e \| grep iProduct` | `iProduct 2 Controller`: a borrowed identity keeps its string | pass: `iProduct 2 Controller` |
| N9 | `padctl set global name=` | `padctl hello`: `name: Haute42 S16 9AB9`; `get global`: `name ... default` | pass |
| N10 | Plug in again with no key held | The splash shows `Haute42 S16 9AB9` | pass; XInput++ at plug-in |
| N11 | `padctl set global "name=O pad arcade do Rodrigo!!"` (25 bytes) | padctl refuses it: `name: longer than 24 bytes`; nothing is sent | pass |

The settings are the same after the round (`pad:get`). The name is
not set again at the end.

## Round 3: held keys over a profile change; queued_us (pass; queued_us partial)

Build: `443394b` (2026-11-02), the default UF2 (with round 4).

The changes ([decisions](decisions.md), 2026-11-02):

- A key held when the profile changes is a latched key: it keeps its
  old action (button or direction, turbo, invert) until it is released.
  Its next press takes the new profile. SOCD, 4-way and the D-pad mode
  are the new profile's at once ([§6.4](design/architecture.md#64-the-pipeline-pad-core)).
  An open layer (the menu, the profiles layer) already releases the
  held keys, so a switch from a layer latches nothing.
- `InputState` gives the latched key's old button. The up edge of an
  input event names its down edge's action.
- Every input event has `queued_us`: the µs from the core 0 pass that
  saw the edge to core 1's encode of the event.

Sizes (RP2040, against `main` before the change): flash +1184 bytes
(`.text` +1120, `.rodata` +64), RAM +488 bytes (`.bss`: the
pipeline's 48-entry latch table and its masks, the events task's
down actions). The 1 ms pass: with no latched key, one compare and
two stores more.

Before the round: two stored profiles where B1 differs (P1 and P2
below; for example P2 with B1 on `tl2`). Run the steps in XInput with a
gamepad tester on the PC.

The owner's steps:

| Step | What to do | What to expect | Result |
|---|---|---|---|
| A1 | P1 active. Hold B1. Switch to P2 from the PC (`padctl` or gamepadii `SetProfile`). Keep B1 held for 2 s. | The tester shows P1's button for B1 down the whole time. P2's button does not come on. The OLED shows P2. |pass: `south` held from 09:25:34 through the switch (12:26:10 UTC) to the release; no LT; `InputState` keys [4], buttons [south] |
| A2 | Release B1. | P1's button goes up. Nothing else comes on. |pass: `south` up; the up event names `south` (seq 7) |
| A3 | Press and release B1 again. | P2's button goes down and up. |pass: LT down and up; events `tl2` (seq 8, 9) |
| A4 | Hold B1. Open the menu (Fn + Home), pick P1, close the menu. Keep B1 held. | The button goes up when the menu opens (as before). After the close, B1 gives nothing while it is held. |pass: LT up when the menu opened; after the close, keys [4, 8], buttons []; the up event has no action (seq 41). The pad also saw B1 open for 0.9 s before the menu (seq 29, 30): a finger, not the firmware |
| A5 | Release B1, then press it. | P1's button. |pass: `south` (seq 42) |
| A6 | In P1, give B1 turbo (Fn + B1). Hold B1. Switch to P2 from the PC. | B1 keeps pulsing P1's button until it is released. The next press uses P2's B1 (its own turbo). |pass: `south` pulsed at 10/s through the switch (09:30:19) to the release (09:30:28); the next press is LT with no pulse. The switch needed a confirm (`307`: the turbo edit was unsaved); the confirm dropped it |
| A7 | SOCD neutral in P2. In P1, hold Left. Switch to P2 from the PC. Press Right too. | Left stays on until Right comes on; then neither (P2's SOCD on the old Left and the new Right). Release Right: Left again. |pass, with P2's SOCD last-wins (not neutral): Left held over the switch (`InputState` dpad [left]); Right added: Right; Right released: Left; Left released: none |
| B1 | With gamepadii's live view (or `Events` reads), press and release some keys. | Each input event has `queued_us`. Small values, about 1000 µs or less in normal use. |partial: every input event has `queued_us`; down edges 280–360 µs, many up edges 2–5.6 ms, up to 42 ms while the menu is open |
| B2 | Hold B1, switch to P2 from gamepadii, read `InputState`, then release B1. | `InputState.buttons` has P1's B1 button. The up event of B1 names P1's action. |pass (as A1, A2): `InputState.buttons` [south] after the switch; the up event names `south` |

The PC side came from `xpad` (Linux): the button and D-pad changes, read
from the event device. The pad side came from gamepadii's `input watch`
(the events and `InputState`) and `pad switch` (`SetProfile`,
persist=false). At the end the pad is on P1 again, and the settings are
the same (`pad:get`).

Open after this round:

- `queued_us` is often above 1 ms on up edges and while a layer is
  open. Core 1 takes the edges late then; the report from core 0 is not
  late. To find: what core 1 does at those times (the LED ripple, the
  menu drawing).
- An event's time can be earlier than the time of the event before it:
  `SystemLayer` gets its time on core 1, a key edge on core 0 (seq 32
  and 33, and four more).

## Round 4: an abandoned EP0 transfer (pass)

Build: `443394b` (2026-11-02), the default UF2, with the patched
embassy-rp (design §10.1). It also has rounds 2 and 3. The settings are
the same after the flash (`pad:get` before and after).

The cause: on the S16 (build `c6c35bf6e962`), EP0 stopped after the
gamepadii GUI closed during its `Events` reads. Input still worked, but
every EP0 request timed out, also `GET_STATUS`. A re-plug cleared it.

The test: a host script sends `Hello` (a 134 B reply, three packets)
with a 1 ms timeout, so the kernel cancels it in its data stage, then
`Status` with a 1 s timeout. It stops at the first `Status` that fails.

| Step | Build | Result |
|---|---|---|
| R1 | `c6c35bf6e962` | fail, as expected: EP0 stops at the first try (one cut `Hello`); `GET_STATUS` fails too, until a re-plug |
| R2 | `443394b3afd1` | pass: 300 tries, 294 `Hello` cut, every `Status` answered |
| R3 | `443394b3afd1`, after R2 | pass: `padctl hello`, `status` and `get global` decode as before |

## Round 5: why queued_us is late (measured, no fix yet)

Builds: `inject-key` test builds of `b1a1f7c` (2026-11-02), with local
experiments that are not in git. In `inject-key`, B1 goes down for
40 ms in each 137 ms by itself (`measure::injected_pins`). `padctl
events --seconds 20` reads the events and sums up `queued_us`. No one
touched the pad. Each row is about 145 down and 145 up edges.

| Step | Build | `queued_us`, down: median / p95 / max | over 1 ms (down + up) |
|---|---|---|---|
| Q1 | as `main` | 238 / 6382 / 8921 µs | 101 of 291 |
| Q2 | no LED task | 281 / 8539 / 9995 µs | 126 of 292 |
| Q3 | no OLED task | 97 / 124 / 229 µs | 0 of 292 |
| Q4 | OLED: draws, sends no frame | 242 / 7458 / 9798 µs | 106 of 292 |
| Q5 | OLED: sends a full frame, does not draw | 204 / 456 / 1679 µs | 5 of 291 |

So the OLED task's draw holds core 1, and the events task waits behind
it (core 1's tasks share one cooperative executor).

Q6 timed the parts of the main screen's draw on the pad (the largest
value between two edges, about 73 samples each):

| Part | Median | Max |
|---|---|---|
| The whole draw | 13.0 ms | 13.3 ms |
| The history update | 0.68 ms | 1.03 ms |
| `MainScreen::draw` (bar, keys, sidebar, history line) | 11.8 ms | 12.1 ms |
| The `USB` text | 0.35 ms | 0.46 ms |

A frame is 20 ms, so the main screen keeps core 1 busy for about 65 %
of the time. On the host, the same draw sets about 1400 pixels: about
8 µs (1000 cycles) for each pixel on the pad.

Q7 read the XIP cache counters around each draw: about 265 000
accesses and 7400 misses (2.9 %) in 11.3 ms, for both cores. The misses
explain about a third of the time. The rest is the draw code: the
per-pixel iterator chains of the fonts and the key shapes.

Next: a faster draw with the same pixels (golden frame buffers for each
theme), then Q1 again. Cutting the draw into parts with a yield between
them is a second guard.


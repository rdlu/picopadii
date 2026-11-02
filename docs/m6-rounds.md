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


## Round 6: a faster OLED draw (faster; `queued_us` still late)

Builds: this change's `inject-key` UF2 and default UF2 (`mise run
uf2`: `pad-rp-rp2040-m1-inject-key.uf2`, `pad-rp-rp2040-m1.uf2`).

The changes ([decisions](decisions.md), 2026-11-02;
[§6.8.6](design/screen.md#686-how-the-frame-buffer-is-drawn-2026-11-02)):

- pad-screen writes the frame buffer's page bytes: the glyphs and the
  key shapes from tables made at compile time, the fills a byte at a
  time. The pixels are the same: 9272 golden frames, made by the code
  before the change, and all 1260 screen-preview images.
- The main screen takes about 6 times fewer instructions: 30 800 for
  each frame against 186 700 (Cortex-M0 in QEMU, mean of the themes).
  On the host: 1.19 µs against 7.68 µs.
- The draw yields to core 1's other tasks after the history update and
  before the history line. Each part is about 15 000 instructions.

Sizes (RP2040 default build, against `main` before the change): flash
+16 984 bytes (the column tables of 14 fonts, the key shapes' columns,
the new code), RAM +516 bytes (`.bss`: the OLED task's future keeps
its locals over the yields). The largest stack frame of the draw is
3732 bytes (4500 before); the stack-frame check passes.

The pad took about 63 ns for each instruction of the old draw (round
5). At that rate the new draw takes about 2 ms, in parts of about
1 ms. That is not measured on the pad yet.

The manager's steps:

| Step | What to do | What to expect | Result |
|---|---|---|---|
| R1 | Flash the `inject-key` UF2. Touch no key. Run `padctl events --seconds 20`. | About 145 down and 145 up edges. `queued_us` of the down edges: p95 below 1000 µs (6382 µs in round 5, Q1). | Fail. 146 down and 146 up edges. p95 2530 µs down, 2430 µs up; max 3467 µs and 3234 µs. Over 1 ms: 23 down and 22 up. |
| R2 | Flash the default UF2. Check `pad:get` before and after. | The pad answers; the settings are the same. | Pass. |

The owner's steps (default UF2):

| Step | What to do | What to expect | Result |
|---|---|---|---|
| O1 | Look at the main screen in each theme (menu, Theme). Press some keys, and hold a key with turbo. | Each theme looks as before: the bar, the keys, the sidebar, the history line with its arrows, × and count. | Not done yet. |
| O2 | On the Theme page, change the bar (normal, inverted) and the sidebar style. | As before in each style. | Not done one by one (see O3). |
| O3 | Open the menu, a value list and the which-key page (Fn held). Make a banner (a brightness change). | As before. | The menu: pass. The other pages: a spot check, no fault seen (owner, 2026-11-02). |
| O4 | Turn zen on, then off. | As before. | Not done one by one (see O3). |

The results (2026-11-02, build `b3034d7`). The draw is faster, but
its parts are too long for the input events. The parts of the main
screen's draw on the pad (the largest value between two edges):

| Part | Median | Max |
|---|---|---|
| From the frame's start to the first yield (the snapshot, the layer view, the history update) | 0.53 ms | 0.78 ms |
| `MainScreen::draw_body` (the bar, the keys, the sidebar) | 2.2 ms | 2.5 ms |
| `draw_history` and the `USB` text | 1.9 ms | 2.1 ms |

The pad took about 125 ns for each instruction of the new draw: two
times the 63 ns of the old draw, not the same. The XIP cache explains
it. `draw_body` made about 21 000 flash accesses, and 7.5 % of them
were misses (2.9 % in the old draw). The cache is 16 KB, and core 0
uses it too. pad-screen has about 20 KB of code and 29 KB of tables.

Next: shorter parts (round 7).


## Round 7: the OLED draw in short steps (failed: the pad hangs)

Result (2026-11-02): R1 failed. The change is reverted on `main`. Its
commit `29eb98c` stays on the branch `draw-steps-hang` for the next
session. See "Round 7: the hang, and the next steps" below.

Builds: this change's `inject-key` UF2 and default UF2 (`mise run
uf2`: `pad-rp-rp2040-m1-inject-key.uf2`, `pad-rp-rp2040-m1.uf2`).

The changes ([decisions](decisions.md), 2026-11-02;
[§6.8.6](design/screen.md#686-how-the-frame-buffer-is-drawn-2026-11-02)):

- `MainScreen::draw_step` draws the main screen in 12 to about 22 draw
  steps. The firmware yields after each step. Each step is at most
  about 2800 Cortex-M0 instructions in QEMU (3400 with a name of 16
  characters): about 0.35 ms at the 125 ns of round 6.
- The firmware also yields after the snapshot and the history update,
  after the view, before the banner, and after each page compare of
  the flush that finds no change.
- The pixels are the same: the golden frames did not change, and a
  test draws each main screen both ways.
- Faster code under the steps: the icons (a transpose to columns),
  the text measures (no `Glyph` copies, the sample inks at compile
  time), the history update. `blit_columns` runs from RAM.

The steps (QEMU, the S16, the 8 themes, a full history; min to max):

| Step | Instructions |
|---|---|
| The clear, and the bar's fill or rule | 2050 |
| The title's first 10 characters | 2160 to 2560 |
| The rest of the title, and the unsaved icon | 1350 to 1400 |
| The keys, 8 at a time (3 steps) | 1320 to 2250 |
| Each sidebar line (4 steps) | 1270 to 2480 |
| The history's measures, 3 entries at a time | 710 to 2250 |
| The history's rule | 1240 to 1310 |
| Each history entry | 640 to 2780 |
| The `USB` text (after the last step) | 670 to 810 |
| The banner (after a yield) | 7100 to 8000 |
| The zen screen (after a yield) | 5200 to 5500 |

Known long parts: an entry of all 16 buttons at once (about 11 500
instructions), and the pages of an open layer or the menu (19 000 to
39 000; the host gets a neutral report then).

Sizes (RP2040 default build, against `b3034d7`): flash +2364 bytes
(`.text` +1860, `.rodata` +80, `.data` +424). RAM +680 bytes: `.data`
+424 (`blit_columns`), `.bss` +256 (the OLED task's future keeps
`Steps` over the yields). The largest stack frame of the draw is 3684
bytes (3732 before); the stack-frame check passes.

The manager's steps:

| Step | What to do | What to expect | Result |
|---|---|---|---|
| R1 | Flash the `inject-key` UF2. Touch no key. Run `padctl events --seconds 20`. | About 145 down and 145 up edges. `queued_us`, down and up: p95 below 1000 µs, max below 1500 µs (round 6: p95 2530 / 2430 µs). | Fail: the pad did not answer `Hello` after the flash (see below). |
| R2 | Flash the default UF2. Check `pad:get` before and after. | The pad answers; the settings are the same. | Not run. |

The owner's steps (default UF2):

| Step | What to do | What to expect | Result |
|---|---|---|---|
| O1 | Look at the main screen in each theme (menu, Theme). Press some keys, and hold a key with turbo, so that the history fills. | Each theme looks as before: the bar, the keys, the sidebar, the history line with its arrows, × and count. | |
| O2 | Mash many keys for some seconds. | No flicker, and no torn frame (a frame with a part of the old screen). | |

### Round 7: the hang, and the next steps

What the pad did with the `inject-key` build of `29eb98c` (S16, in
XInput++, `1209:0005`):

- The flash wrote the UF2. Then the pad did not answer `Hello` in
  30 s. Each control-channel read after that timed out on EP0.
- Core 0 ran: the PC got Xbox input reports (event18, about 60
  events in 2 s), with B1 pressed by the build.
- The pad did not go to BOOTSEL. A panic or a HardFault writes the
  crash record and goes to BOOTSEL (`pad-rp/src/crash.rs`), so this
  is a hang: core 1 loops or waits forever, or core 1 never starts.
- `picotool reboot -f -u` found no device: XInput++ has no reset
  interface. The pad stays in the hang until a person holds Back +
  Start at plug-in.
- The OLED and the LEDs were not seen (no one at the pad).

State at the end of the session: the S16 still runs the hung build.
The settings were saved in flash before it (`pad:get` before the
round matched round 6). The gamepadii session was told that the pad is
not free.

To recover: hold Back + Start at plug-in (BOOTSEL). Then flash the
default UF2 of `main` (`mise run uf2:default`, then `mise run --yes
pad:flash`). Compare `pad:get` with the values before round 7. Tell
gamepadii "free".

Possible causes, the most likely first (none is checked yet):

1. **`blit_columns` in RAM** (`.data.ram_func` in
   `crates/pad-screen/src/buffer.rs`). It is the only new thing that
   the host tests and QEMU cannot check: a function in `.data`, called
   from flash through a long-branch thunk. Check that the RP2040
   linker script puts `.data.ram_func` in the RAM copy of `.data`
   (`arm-none-eabi-objdump -h`, and the symbol's address in
   `nm`), and that the call goes to a RAM address. Test: build
   `draw-steps-hang` without the `link_section` line.
2. **Core 1 starves the config service.** The OLED task yields about
   20 to 30 times in each frame, and also after each page of the flush
   that has no change. Check that a `yield_now` loop cannot keep the
   OLED task always ready (for example, a frame that takes longer than
   `FRAME_MS`, so that `Timer::at` is always in the past). Test: a build
   with the yields of the flush removed.
3. **Core 1's stack.** The OLED task's future grew by 256 bytes, and
   the draw calls changed. The stack-frame check looks at single
   frames, not at the depth. Test: paint the stack of core 1 and read
   the high mark (or make the stack larger for one build).
4. **A loop in `draw_step`** that never returns `false` for a state
   the host tests do not make (for example, a history state at boot,
   or a `Steps` kept from an earlier frame). The host test draws each
   golden view both ways, but always from `Steps::new()`.

How to test without hands on each hang:

- Test a build first in a mode with a reset interface, so that
  `picotool reboot -f -u` works after a hang. Pick the mode for one boot
  with `padctl mode MODE --one-boot` on the good build, before the
  flash.
- Or add a watchdog for core 1 in the test build: core 0 checks a
  counter that core 1 moves each frame, and goes to BOOTSEL when it
  stops for 2 s. With the crash record, this also gives the place.
- Split the change: flash the steps without the RAM function first,
  then the RAM function alone on top of `b3034d7`.

The goal stays: `queued_us` p95 under 1000 µs (round 6: 2530 µs with
`b3034d7`). If the steps cannot be made safe, the other ways are: run the
hot draw code from RAM only, or draw the main screen only when its view
changed.


---
title: "Rounds between milestones"
weight: 10
---

The hardware rounds on the S16 that belong to no milestone's exit test:
fixes, small features and measurements ([roadmap](roadmap.md)). Until
2026-11-03 this page was "M6 rounds", so older text says "M6 round N"
for round N of this page (owner, 2026-11-03). The console
authentication rounds of M6 get their own page when that work starts.
The M4 rounds are in the [M4 rounds](m4-rounds.md) page. The manager
flashes from the PC (`mise run pad:flash`, through the channel).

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
  are the new profile's at once ([§6.4](design/architecture.md#64-the-pipeline-padii-core)).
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

Owner, 2026-11-03: the 1 ms goal of `queued_us` is dropped. The new
limit is one OLED frame (20 ms), and `b3034d7` meets it. The branch
`draw-steps-hang` is parked. Round 8 finds the cause of its hang, so
that a hang of core 1 cannot occur again
([decisions](decisions.md), 2026-11-03).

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

Recovery (2026-11-02): the owner held Back + Start at plug-in. The
default build of `main` (`39432a0d15e8`, the code of `b3034d7`) was
flashed. `pad:get` is the same as before round 7. The gamepadii session
was told "free".

To recover from such a hang again: hold Back + Start at plug-in
(BOOTSEL). Then run `mise run uf2:default` and `mise run --yes
pad:flash`.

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

The goal of `queued_us` p95 under 1000 µs is dropped (owner,
2026-11-03): see above.

The manager's check (2026-11-03): in the hung build, `blit_columns` is
in RAM (`0x200000dc`, in `.data`), and the call goes through a
long-branch thunk (`__Thumbv6MABSLongThunk`). The placement looks
correct. Cause 1 is not likely, but not excluded. The cause is still
unknown.

## Round 8: find the round 7 hang (2026-11-03: the hang did not come back)

The tool: the core 1 stall watch
([§6.5.1](design/architecture.md#651-the-core-1-stall-watch-2026-11-03),
[decisions](decisions.md), 2026-11-03). With it, a hang of core 1 ends
in a crash record that names core 1's place, then in BOOTSEL, with no
hands at the pad.

Builds (`mise run uf2`):

- `pad-rp-rp2040-m1-inject-key.uf2`: B1 by itself, and the watch.
- `pad-rp-rp2040-m1-watch.uf2`: the default, and the watch.
- `pad-rp-rp2040-m1-stall-test.uf2`: the watch and its triggers.
- `pad-rp-rp2040-m1.uf2`: the default (no watch; the place markers
  only).

Sizes (RP2040, against `main` at `f5f5bf9`): the place markers, in
every build: `.text` +868 bytes, `.bss` +24 bytes. The watch on top
(`core1-watch` against the default): flash +1488 bytes (`.text` +1328,
`.rodata` +160), `.bss` +176 bytes (the two tasks). The stack-frame
check passes in both builds: the largest frame is 11 516 bytes (the
boot task on core 0), the same in both.

What the watch does when it fires:

1. No heartbeat for 2 s, or a channel request that waits 3 s with no
   step of core 1: core 0 panics. The check runs each 250 ms.
2. The first and the second crash reset into the firmware (the default
   mode: the boot keys are skipped after a crash). A hang that comes
   again fires again.
3. The third crash with no read of the record goes to BOOTSEL. With a
   hang at boot, that is about 8 to 10 s after the flash.

How to read the record (in BOOTSEL):

```sh
picotool save -r 0x20040000 0x20040600 /tmp/rec.bin
python3 tools/crash.py --file /tmp/rec.bin
```

Or, with the pad running again: `python3 tools/crash.py` (this reads
and clears the record).

The message: `src/watch.rs:LINE: c1 stall WHAT b=BEATS o=OLED
l=LIGHTS c=CONFIG e=EVENTS s=STACK`.

- `WHAT`: `beat` (no heartbeat: a task holds core 1, or core 1 locked
  up or never started) or `chan` (core 1 runs, but the config service
  does not serve the channel).
- `b`: the heartbeats since boot (one each 100 ms). 0: core 1's
  executor never ran the heartbeat.
- `o`, `l`, `c`, `e`: the place markers in hex, `PPSSNNNN`: `PP` the
  part, `SS` the sub-part, `NNNN` the task's pass count (frames for
  the OLED and the lights, wakes for the others). `00000000`: the task
  never started.
- `s`: the bytes of core 1's stack (32 768) never used. 32 or less: the
  stack overflowed into its guard (a core 1 lockup, cause 3).

The parts (`pad-rp/src/stall.rs`). A `WAIT` part is the task's normal
sleep: the task that holds core 1 is the one that is not at `WAIT`.

| Marker | Part | Meaning |
|---|---|---|
| `o` (OLED) | `01` | The frame's start (the panel's init) |
| | `02` | The boot splash |
| | `03` | `Main::draw`: the snapshot and the history update |
| | `04` | After the first yield: the view |
| | `05` | `draw_body` |
| | `06` | `draw_history` |
| | `07` | The `USB` text |
| | `08` | The zen screen (`SS` 1: the blank screen) |
| | `09` | The menu |
| | `0a` | The profile prompt |
| | `0b` | The which-key page or the picker |
| | `0c` | The banner |
| | `0d` | The flush; `SS` is the page (0 to 7) |
| | `0e` | The panel's on or off command |
| | `0f` | WAIT: the wait for the next frame |
| | `10` | The task ended (no display; `SS` 1: failed frames) |
| | `11` | A draw step; `SS` is the step (only with the steps) |
| `l` (lights) | `01` | A new lights config |
| | `02` | The input and `compose` |
| | `03` | The WS2812 write |
| | `04` | WAIT: the wait for the next frame |
| `c` (config service) | `01` | The boot |
| | `02` | WAIT: the wait for a wake |
| | `03` | The layer's keys |
| | `04` | A menu key's repeat |
| | `05` | The BOOTSEL hold |
| | `06` | The layer's idle close |
| | `07` | The shift layer's actions |
| | `08` | A profile switch |
| | `09` | A save |
| | `0a` | The channel's requests |
| | `0b` | After a request: its delivery, then a restart |
| | `0c` | The lights config |
| | `0d` | The publish |
| `e` (input events) | `01` | WAIT: the wait for an edge |
| | `02` | The edges into events |

To put the watch onto `draw-steps-hang` (R2): rebase or cherry-pick
this change onto the branch. Then mark each draw step in the OLED
task's loop over the steps: `OLED.at(oled::STEP, n)` before step `n`
(the step index, cut to a byte), and `OLED.at(oled::FLUSH, page)`
stays in the flush. Remove the `#[allow(dead_code)]` of `STEP`.

The manager's steps:

| Step | What to do | What to expect | Result |
|---|---|---|---|
| R0 | Flash the `stall-test` UF2 of `main`. Hold S1 + A2 for 2 s. Read the record (above). | The pad resets about 2 to 2.5 s after the 2 s hold (it comes back in the default mode). The record: `c1 stall beat`, `b` not 0. | Pass (owner, 2026-11-03, `stall-test` of `82f92f8`): the pad reset. Record: `c1 stall beat b=566 o=0f000b0a l=040008d9 c=02000000 e=01000006 s=18196`. Every marker is at `WAIT`: the test loop runs in the heartbeat task, which has no marker. |
| R0b | On the same build, hold A1 + A2 for 2 s. Then run `padctl get`. | `padctl get` times out. The pad resets about 3 s after the request. The record: `c1 stall chan`, `c=03…` (the config service stopped right after its wake). | Pass: `padctl get` got no reply, and the pad reset about 3 s later. Record: `c1 stall chan b=772 o=0f000f14 l=04000c14 c=03000001 e=01000015 s=18196`. |
| R1 | Flash the `inject-key` UF2 of `main` (with the watch). Touch no key. Run `padctl events --seconds 60`. Then `python3 tools/crash.py`. | The watch does not fire: no reset in 60 s, no crash record. `queued_us`: max below 20 ms (one OLED frame; round 6: max 3.5 ms). | Pass (`82f92f86e50c`): no reset (uptime 60.9 s), BOOTSEL not entered. `queued_us` down: median 241, p95 2441, max 2868 µs (437 edges); up: median 198, p95 2610, max 2998 µs (438 edges). |
| R2 | Put the watch onto `draw-steps-hang` (above). Flash its `inject-key` UF2. Wait 20 s. | The pad goes to BOOTSEL by itself within about 10 s (three fires), or answers again after a reset. | No hang (`3fde3d99ae67`: `29eb98c` with the watch and the markers, `OLED.at(oled::STEP, n)` for each step). It answered `Hello` after the flash and ran 128 s with no reset. `queued_us` down: median 294, p95 901, max 1680 µs; up: median 215, p95 809, max 1612 µs (438 edges each). Then 6 restarts (`padctl restart`) and 3 more flashes: each boot answered `Hello`. |
| R3 | Read the record in BOOTSEL (above). Record the message here. | `c1 stall beat` or `c1 stall chan`, and the markers. The marker that is not at `WAIT` names the place: for example `o=11050012` is draw step 5 of frame 0x12. `s` tells whether the stack overflowed. | Not run: no fire, no record. |
| R4 | Flash the default UF2 of `main`. Check `pad:get` before and after. | The pad answers; the settings are the same. | Pass: `82f92f86e50c`, `pad:get` the same as at the start of the round. |

If R2 shows no fire and the pad still hangs: the hang holds core 0
too (the critical section's spinlock), or core 0's USB task only.
Then R3 is: hold Back + Start at plug-in, and record that the watch did
not see it.

### Round 8: what it means

- The watch does not fire on a good build (R1): 60 s of injected
  presses, no reset.
- The round 7 hang did not come back on `29eb98c` with the watch:
  1 boot after a flash in round 7 hung, and 10 boots of the watch
  build did not (1 + 3 flashes, 6 restarts). The watch build differs
  from round 7's build by the place markers, the stack paint, and the
  watch tasks. So the hang is rare, or it depends on the code layout
  or on timing at boot. Its cause is still unknown.
- The watch fires on the pad (R0 and R0b, the owner held the keys): a
  heartbeat stall and a channel stall, each with the right record.
- With the steps, `queued_us` p95 was under 1 ms (901 / 809 µs). The
  1 ms goal is dropped (owner, 2026-11-03), so `draw-steps-hang` stays
  parked: its gain is small, and it once hung.

Open, for the owner:

- Whether the watch goes into the default build (`docs/decisions.md`,
  2026-11-03, the open proposal). With it, a rare core 1 hang becomes a
  record and a reset, not a pad that needs Back + Start.

Also in this round (owner, 2026-11-03, the default build of `82f92f8`):
8 keys mashed at the same time for some time: no fault, and no reset
(uptime 2497 s after it). The menu feels OK. `tools/crash.py` did not
find the pad in XInput++ (`1209:0005`); it does now (`48cd635`).


## Round 9: the About page (pass)

Build: the default UF2 of `main` with this change (`mise run
uf2:default`). The change: the menu has an About page at the end, after
BOOTSEL ([§6.8.3](design/screen.md#683-the-fn-keys-layers-the-menu-and-the-status-marks),
[decisions](decisions.md), 2026-11-03), and the docs have a
[credits](credits.md) page.

Sizes (RP2040, against `main` at `ff88db4`): `.text` +5004 bytes,
`.rodata` +468, so flash +5520 bytes; `.data` +48, `.bss` +56, so RAM
+104 bytes. The stack-frame check passes: the largest frame is 11 516
bytes (the boot task on core 0), and `Main::draw` stays at 3 732 bytes,
the same as before.

Preview: `mise run screen-preview`, then
`target/screen-preview/overview-menu-about.png` (each theme: the top,
Now, Fonts, Code, the end) and `<theme>-menu-about*-x4.png`.

The manager's step before the owner's steps:

| Step | What to do | What to expect | Result |
|---|---|---|---|
| M1 | Run `mise run pad:get` and `mise run pad:hello`. Keep both outputs. Flash the UF2 (`mise run pad:flash`). | The pad answers `Hello` with the new build. | |

The owner's steps:

| Step | What to do | What to expect | Result |
|---|---|---|---|
| A1 | Hold Fn for 3 s. The menu opens. Press Up once. | The cursor goes around to the last entry, About, with the information sign. The entry before it is BOOTSEL. | |
| A2 | Press Start (or A). | The About page opens: the title "About", the group "Firmware" with `picopadii 2026.44.0` and the build ID. No "unsaved" mark in the bar. | |
| A3 | Press Down to scroll. Compare the values with the M1 `padctl hello` output. | Build = `firmware: build …`. Name = `name:`. Model = the model's name. Chip = `RP2040`. UID = `uid:` (16 hex digits). Mode = `mode:`. Host = `USB`. Channel = `2.0` (`channel 2.0`). | |
| A4 | Stay on the "Now" group for 10 s or less. Look at Uptime. | The uptime goes up by one each second. It is near `padctl hello`'s `uptime`. | |
| A5 | Hold Down, then press R2 and L2 some times. | The rows scroll with the auto-repeat and stop at the last row; R2 and L2 move five rows and stop at the ends. | |
| A6 | Scroll to "Fonts", "Code" and "Thanks". | Each font has its credit and its licence; no text is cut at the right edge. Code names embassy-executor 0.10.0, embassy-rp 0.10.0 `patched copy`, and the other libraries. The last row: `GP2040-CE, the inspiration`. | |
| A7 | Press Start, A, Left, Right and Capture. | Nothing changes. | |
| A8 | Press Back. Then press Home. | Back: the menu list, on About, with no "unsaved" mark. Home: the main screen, with no "unsaved" mark. | |
| A9 | Change the theme to DOS (menu, Theme), then open About again. Then set the theme back. | In DOS the page uses the small Tiny8 font; every row fits. | |

A9 changes the theme in RAM only (no save); set it back before M2.

The manager's step after the owner's steps:

| Step | What to do | What to expect | Result |
|---|---|---|---|
| M2 | Run `mise run pad:get` and `mise run pad:status`. Compare with M1. | The settings are the same. `pad:status`: no unsaved section. | |

Results (2026-11-06, build `b093ec5f82f1`, no flash: the pad had the
build already). Since round 11 the menu ends with About, then
Maintenance, so A1 is Up twice.

| Step | Result |
|---|---|
| A1 to A9 | Pass (the owner: "all ok"). |
| M2 | The settings are the same, except the theme: arcade in RAM, not saved (the flash has modern-b). A9 set the theme back to a different theme; the page reported the unsaved change as it must. Not a bug. |

## Round 10: the binary info of a UF2 file (pass)

Build: the default UF2 of `main` with this change (`mise run
uf2:default`). The change: each image has the RP binary info, so
`picotool info -a` names the program, the build ID and the target
board, model and chip ([§10.11](design/rust-stack.md#1011-the-binary-info-of-a-uf2-file),
[decisions](decisions.md), 2026-11-03). On the RP2040 the code now
starts 24 bytes later (`0x100001D8`): the binary info header comes
after the vector table. The round checks that the pad still boots and
runs.

Sizes (release builds, against `main` at `440046f`): RP2040 flash
417 596 → 417 968 bytes (+372: the header 20, 4 bytes to align the
code, the entries 32, the texts); RP2350 flash 419 052 → 419 428 bytes (+376). RAM is the same
on both (`.data` and `.bss` do not change). The stack-frame check
passes.

`picotool info -a` of the RP2040 UF2 (build `440046f32434+`, a tree
with changes):

```text
Program Information
 name:          picopadii
 version:       440046f32434+
 web site:      https://github.com/rdlu/picopadii
 description:   The picopadii firmware for the Haute42 COSMOX, model Haute42 S16
 features:      board=haute42-cosmox model=haute42-s16 chip=rp2040
 binary start:  0x10000000
 binary end:    0x100660b8

Build Information
 pico_board:    haute42-cosmox
 build date:    2026-11-03
```

The RP2350 UF2 shows the same, with `chip=rp2350`, `target chip:
RP2350`, `image type: ARM Secure`, and the image definition block at
`0x10000114`.

The manager's steps before the owner's steps:

| Step | What to do | What to expect | Result |
|---|---|---|---|
| M1 | Run `mise run uf2:default`. | The task ends with `binary info OK (<build>, board=haute42-cosmox model=haute42-s16 chip=rp2040)`. | pass |
| M2 | Run `picotool info -a pad-rp/target/uf2/pad-rp-rp2040-m1.uf2`. | The fields of the example above; `version` is the build ID of `main`, with no `+`. | pass: `05ae9dc0f0d4` |
| M3 | Run `mise run pad:get` and `mise run pad:hello`. Keep both outputs. Flash the UF2 (`mise run pad:flash`). | The pad answers `Hello`. Its `firmware: build …` is the same text as M2's `version`. | pass: build `05ae9dc0f0d4` |

The owner's steps:

| Step | What to do | What to expect | Result |
|---|---|---|---|
| B1 | Plug in the pad with no key held. Press each key. | The main screen shows the mode and the profile. Each key gives its event; the LEDs light. | pass (the owner: "keys ok") |
| B2 | Open the menu (Fn held 3 s), then About. | The build ID is the same as M2's `version`. | pass: `05ae9dc0f0d4` |
| B3 | Plug in again with B2 held (XInput), then with B1 held (Switch Pro). | Each mode starts, and the keys work. | pass (2026-11-06, build `b093ec5f82f1`): `045E:028E` and `057E:2009`, keys ok in both (the owner). Also B3 held: HID (`1209:0001`). Then no key: XInput++ again. |

The manager's steps after the owner's steps:

| Step | What to do | What to expect | Result |
|---|---|---|---|
| M4 | Run `mise run pad:get`. Compare with M3. | The settings are the same. | pass |
| M5 | Put the pad into BOOTSEL (`mise run pad:bootsel`). Run `mise run pad:info` (it reads the pad's flash only). Then run `picotool reboot`. | The same fields as M2. The pad starts again in its last mode. | pass: the same fields; XInput++ again |

## Round 11: the factory reset in the menu's Maintenance list (pass)

Build: the default UF2 of `main` with this change (`mise run
uf2:default`). The change: the menu's last entry, Maintenance, opens a
list of BOOTSEL and Factory reset (owner, 2026-11-05: "factory reset
should not be so easy to access"). Start held for 5 s on Factory reset erases the settings storage (the channel's
`FactoryReset` path), then the pad restarts with the factory config
([§7.4](design/configuration.md#74-hotkeys-and-the-fn-key),
[decisions](decisions.md), 2026-11-05). The round erases the owner's
settings and the XSM3 key material, so it starts with a config backup
and ends with a restore.

Sizes (RP2040 release build, against `main` at `7790fbd`): `.text`
+1272 bytes, `.rodata` +168, so flash +1440 bytes; RAM is the same.
The stack-frame check passes (the largest frame is 11 524 bytes, the
boot task on core 0).

The Maintenance list (RP2040 release build, against `main` at
`a295c27`): `.text` +492 bytes, `.rodata` −640, so flash −148 bytes;
RAM is the same. The largest stack frame is the same (11 524 bytes).

Preview: `mise run screen-preview`, then
`target/screen-preview/<theme>-menu-maintenance-x4.png` and
`target/screen-preview/<theme>-menu-factory-reset-x4.png`.

The manager's steps before the owner's steps:

| Step | What to do | What to expect | Result |
|---|---|---|---|
| M1 | Make a config backup: `mise run pad:config-backup`. Keep the file and its config hash. Also run `mise run pad:get` and `mise run pad:hello`, and keep both outputs. | The backup file is written. | |
| M2 | Note if the pad has XSM3 key material (`padctl xsm3 status`). If it has, make sure that its source file is at hand: the reset erases it, and the config backup does not hold it. | The status is known. | |
| M3 | Flash the UF2 (`mise run pad:flash`). | The pad answers `Hello` with the new build. | |

The owner's steps:

| Step | What to do | What to expect | Result |
|---|---|---|---|
| R1 | Hold Fn for 3 s. The menu opens. Press Up once. | The cursor is on "Maintenance", with the wrench, the last entry. The entry before it is About. No "BOOTSEL" or "Factory reset" line is on the menu. | |
| R1a | Press Start. | The page "Maintenance", with the wrench: "BOOTSEL", then "Factory reset". The cursor is on BOOTSEL. | |
| R1b | Press Start. Then press Back. | The BOOTSEL page, then the Maintenance list again, on BOOTSEL. | |
| R1c | Press L1 and R1. | Nothing changes. | |
| R1d | Press Down. | The cursor is on "Factory reset", with the warning sign. | |
| R2 | Press Start. | The page "Factory reset": three lines name what goes (every profile, the settings, presets, game slot, XSM3 keys), an empty bar, and "Hold Start 5 s · Back". Every line fits. | |
| R3 | Press A, Left, Right, Capture. | Nothing changes; the bar stays empty. | |
| R4 | Hold Start for about 3 s, then release it. | The bar fills part of the way, then empties. The pad does not restart. Your settings are the same. | |
| R5 | Hold Start, then press Back while you hold it. Then press Back again. | The Maintenance list, on "Factory reset". No reset. Then the menu, on "Maintenance". | |
| R6 | Open Maintenance and Factory reset again. Hold Start for 5 s or more. | The bar fills. The screen shows "Factory reset / erasing". The pad restarts. | |
| R7 | Look at the main screen and open the menu. | P1, the Xbox mode, the factory brightness (67 %), the factory theme. The Profiles page shows P2 to P16 empty. | |

The manager's steps after the owner's steps:

| Step | What to do | What to expect | Result |
|---|---|---|---|
| M4 | Run `mise run pad:get`. | The factory config: no presets, profile 1 only. | |
| M5 | With the owner's OK, restore the config backup of M1: `mise run pad:config-restore <file>`. | The pad has the config of M1 again. Its config hash is the same as the hash of M1. | |
| M6 | If M2 found key material, load it again with the owner's OK (`padctl xsm3 load FILE`). | `padctl xsm3 status` is the same as in M2. | |
| M7 | Run `mise run pad:get` and compare with M1. | The settings are the same. | |

Results (2026-11-06, build `b093ec5f82f1`, flashed before the round, so
M3 needed no flash):

| Step | Result |
|---|---|
| M1 | Pass: backup `s16-config-20261106-135628.cbor`, config hash `0xa33f67b7`. |
| M2 | Pass: the default build has no XSM3 signer, so no key material to erase. |
| M3 | Pass: the pad ran `b093ec5f82f1` already. |
| R1 to R7 | Pass (the owner). |
| M4 | Pass: every global field at its default, the Xbox mode (`045E:028E`), the name "Haute42 S16 9AB9", nothing unsaved. |
| M5 | Pass: restored and saved in one transaction; the hash reads back as `0xa33f67b7`. |
| M6 | Not needed (M2). |
| M7 | Pass: the settings are the same as in M1. Only `config_gen` (3) and the identity of this boot differ: the pad runs the Xbox mode from the reset until the next plug-in, then XInput++ again. |

## Round 12: Stats and Credits in the Maintenance submenu (passed 2026-11-10)

Build: the default UF2 of `main` with this change (`mise run
uf2:default`). The change: the menu's main list has no About entry. The
Maintenance submenu lists Stats, Credits, BOOTSEL and Factory reset,
and it opens on Stats (owner, 2026-11-10: "can we move this about to
the maintenance submenu and split into the stats and the credits?";
[§6.8.3](design/screen.md#683-the-fn-keys-layers-the-menu-and-the-status-marks),
[decisions](decisions.md), 2026-11-10). No step writes the settings,
and the round does not complete a factory reset.

Sizes (RP2040 release build, against `main` at `b0e0844`): `.text`
+68 bytes, `.rodata` +60, so flash +128 bytes; RAM is the same
(`.bss` 118 784, `.data` 4592). Core 1's deepest chain fits its stack
with 8217 bytes free.

The previews: `target/screen-preview/overview-menu-stats.png`,
`overview-menu-credits.png` and `<theme>-menu-maintenance-x4.png`.

| Step | What to do | What to expect | Result |
|---|---|---|---|
| S1 | Hold Fn for 3 s. The menu opens. Press Up once. | The cursor goes around to "Maintenance", with the wrench, the last entry. The entry above it is "Save". No "About" entry is on the list. | Pass. |
| S2 | Press Start. | The page "Maintenance", with the wrench: "Stats", "Credits" (both with the information sign), "BOOTSEL", "Factory reset". The cursor is on "Stats". | Pass. |
| S3 | Press Start. | The page "Stats", with the information sign: the group "Firmware" with `picopadii` and the version, then the build ID. No "unsaved" mark in the bar. | Pass. |
| S4 | Press Down until the page stops. Press L2, then R2. | The groups Device (Name, Model, Chip, UID, Storage) and Now (Mode, Host, Channel, Uptime, the wake rows). The uptime moves. The page stops at `Init`. L2 and R2 move five rows. | Pass. |
| S5 | Wait 15 s with no key. | The page stays open. | Pass. |
| S6 | Press Back. | The Maintenance list, the cursor on "Stats". | Pass. |
| S7 | Press Down, then Start. | The page "Credits", with the information sign: the group "Fonts" first. | Pass. |
| S8 | Press Down until the page stops. | The groups Fonts, Code (the 14 libraries) and Thanks (`GP2040-CE, the inspiration`). No text is cut. | Pass. |
| S9 | Press Back. | The Maintenance list, the cursor on "Credits". | Pass. |
| S10 | Press Start, then Home. | The Credits page, then the main screen. No "unsaved" mark. | Pass. |
| S11 | Change the theme to DOS (menu, Theme, Start). Open Maintenance, Stats. Scroll to the end. Then open Credits and scroll to the end. | Stats: the small Tiny8 font; every row fits. Credits: the DOS font (bigger letters, more rows); every row fits. | Pass. |
| S12 | Do S11 in Modern B (or set the theme back to your own). | Both pages in the theme's small font; every row fits. | Pass. |
| S13 | Open Maintenance. Press Down twice, then Start. Press Back. | The BOOTSEL page, then the Maintenance list on "BOOTSEL". Do not hold Start. | Pass. |
| S14 | On the Maintenance list, press Up until the cursor is on "Stats", then press Up once more. Press Start. | The cursor goes around to "Factory reset". The Factory reset page opens with an empty bar and "Hold Start 5 s · Back". | Pass. |
| S15 | Hold Start for about 2 s, then release it. Press Back, then Home. | The bar fills part of the way, then empties. No reset. The Maintenance list on "Factory reset", then the main screen. The settings are the same. | Pass. |

Result (2026-11-10, the host-port build of 20b20be): S1 to S15 pass (the owner). After the round: theme modern-b, nothing unsaved, no crash record.

## Round 13: a `Status` read at once after a write (passed 2026-11-10)

Build: the default UF2 of `main` with this change (`mise run
uf2:default`). The change: core 1 publishes the data of the direct
reads before it puts a request's reply in the cache. Before, the
reply went first, and a `Status` read at once showed the state from
before the write (S16, build `d6693b1`, 2026-11-10;
[§8.10](design/control-channel.md#810-the-m2-message-set-joint-session-draft-2026-10-26),
"A read after a reply shows the request"). The steps write the game
slot only (RAM): no settings write.

Sizes (RP2040 release build, against `main` at `b0e0844`): `.text`
+144 bytes, `.rodata` the same; `.bss` +32 (the config service's task).
Core 1's deepest chain is 16 bytes deeper and fits its stack with 8201
bytes free.

| Step | What to do | What to expect | Result |
|---|---|---|---|
| S1 | Flash the UF2 (`mise run pad:flash`). | The pad answers `Hello` with the new build. | Pass: build 20b20beb606b (host-port build), settings unchanged. |
| S2 | Run `padctl game put profile 0`, then `padctl game clear`. | The put prints `status: game-slot flag on`. The clear prints `status: game-slot flag off`. | Pass: flag on after the put, off after the clear. |
| S3 | Run `padctl game put profile 0`. Then run `padctl macros put game crates/pad-proto/tests/fixtures/macros-fireball.cbor; padctl status` (no wait between them). | The `game macros` line of `status` is the CRC-32 that `macros put` printed. | Pass (with `round.cbor`): `status` showed 0x7d09f556, the CRC-32 that the put printed. |
| S4 | Run `padctl game clear; padctl status`. | The game-slot flag is off. The `game macros` line is none. | Pass: flags 0, `game macros: none`. |

## Round 14: the dependency updates and aes 0.9 (passed 2026-11-11)

Two changes on `main`. `9ee4892` takes the semver-compatible updates in
both lock files (33 crates in the main workspace, 19 in the firmware's).
`f34f997` moves `pad-identity` to `aes` 0.9 (`cipher` 0.5,
`hybrid-array`): only the Switch 2 pairing answer uses AES. The two
pairing tests pass (FIPS-197 and the notes' example). The RP2040 text is
1.2 KB smaller. `generic-array` leaves the main workspace.

| Step | What to do | What to expect | Result |
|---|---|---|---|
| D1 | Flash the UF2 (`mise run pad:flash`). | The pad answers `Hello` with the new build; the settings are the same. | Pass: build f34f997cc717 (host-port build), settings unchanged. |
| D2 | On the Switch 2: the menu, **Input mode**, **Switch 2 Pro**, S2 (no save). | The console takes the pad (the pairing exchange), and the buttons work. | Pass (owner). |

## Round 15: the variants (not run yet)

Build: the host-port UF2 of `main` with the variants plan's stages D1
to D4 (`mise run uf2`). The change: a profile with a `variants` list
plays the active variant's macros; Fn + Select opens the variant
layer; the menu has the Variant page; the bar shows the variant's name;
a config backup is format 4 and holds the variants
([§7.1.2](design/configuration.md#712-variants-2026-11-11),
[decisions](decisions.md), 2026-11-11). The first boot formats the
variants area (128 KB below the capture area); the settings do not
change.

The owner's choice (2026-11-11): use any profile slot but the first five
(P1 to P5). The steps use slot 5 (P6 on the screen). Tournament mode
(M9) is not built, so no step tests it: a host test checks that the
macro player's off switch also stops a variant's macros.

Core 1's deepest chain fits its stack with 8241 bytes free (the default
build) and 6145 bytes free (the host-port build).

| Step | What to do | What to expect | Result |
|---|---|---|---|
| V0 | Before the flash: `padctl profiles > before.txt` and `padctl backup before.cbor` (both only read). | The slots and their hashes; a backup file of format 3 or 4. | |
| V1 | Flash the UF2 (`mise run pad:flash`). | The pad answers `Hello` with the new build. `padctl profiles` gives the same lines as `before.txt`. | |
| V2 | `padctl variant list`. | No variants; the area's use: `0 variants, 0 of 122820 bytes used`. | |
| V3 | `padctl variant make /tmp/v1.cbor "Scorpion" short=Scorp macros=crates/padii-proto/tests/fixtures/macros-fireball.cbor`, then `padctl variant make /tmp/v2.cbor "Sub-Zero" short=SubZ`, then `padctl variant make /tmp/v3.cbor "Kitana the Princess"`. | Each prints the name, the short name and the macros (v1: the fireball; v2 and v3: none). v3's short name is `Kitana`. No pad is necessary. | |
| V4 | `padctl variant put 1 /tmp/v1.cbor`, `padctl variant put 2 /tmp/v2.cbor`, `padctl variant put 3 /tmp/v3.cbor`. | Each prints the variant `(on the flash)`. `padctl variant list` shows 1, 2 and 3. | |
| V5 | `padctl profiles`: if slot 5 is empty, `padctl set profile 5 --new variants=1,2,3 favourites=1,2 shift=b1:macro-0`; else the same with no `--new`. | The read-back shows the list `1, 2, 3` and the favourites `1, 2`. The change is saved. | |
| V6 | Fn + Capture, then the P6 key. Look at the top line for 10 s. | `P6` and the profile's name, then `P6 Scorpion` after about 3 s, then the profile's name again. | |
| V7 | Hold Fn and press B1 in a game or a pad tester. | The fireball macro plays (the history shows it). | |
| V8 | Hold Fn and press Select. | The variant layer, title "Variants": `Scorp` on B3 (underlined), `SubZ` on B4, `List` on Up; R2 and L2 have no label. | |
| V9 | Press B4. | The layer closes. The banner "Variant / Sub-Zero". The top line shows `P6 Sub-Zero` at once. Fn + B1 plays nothing. | |
| V10 | Fn + Select again. Press Up. | The layer shows `Scorp` on R2 (the last variant). Up opens the Variant page: `Scorpion` with a star, `Sub-Zero` with a check and a star, `Kitana the Princess`. The cursor is on Sub-Zero. | |
| V11 | Press Down, then Y (B4). | The banner "Favourite / added". Kitana gets a star. The unsaved mark shows. | |
| V12 | Press B1 (OK). | The menu closes. The banner names Kitana. The top line shows `Kitana the Princess`: it scrolls if it does not fit, then the profile's name comes after the scroll. | |
| V13 | Open the menu (hold Fn 3 s), Save. Then `padctl get profile 5`. | The favourites are `1, 2, 3`. No unsaved mark. | |
| V14 | Fn + Capture, the P1 key; then Fn + Capture, the P6 key. | P1: its own name only, no variant. P6: `Scorpion` again (the default variant: the pick is in RAM only). Fn + Select on P1 shows "no variants". | |
| V15 | Change the theme to DOS (menu, Theme). Open the variant layer and the Variant page. Set the theme back. | Every label and every name fits; long names are cut, the font does not change while the cursor moves. | |
| V16 | `padctl backup after.cbor`. | The summary says format 4 and lists the variants 1, 2 and 3. | |
| V17 | Needs the owner's OK (a restore writes the config): `padctl variant delete 2`, then `padctl restore after.cbor`. | The restore writes variant 2 back (`wrote the variants: 2`), and the settings stay the same. `padctl variant list` shows 1, 2 and 3. | |
| V18 | `padctl profiles`. | The lines of P1 to P5 are the same as in `before.txt`. | |

Results (2026-11-11, host-port build `8001dd4`):

| Step | Result |
|---|---|
| V0, V1 | Pass. Backup of format 3 before the flash; after it, the profiles and the settings are the same. |
| V2 | Pass. `0 variants, 0 of 122820 bytes used`. |
| V3, V4 | Pass. Three variants, 114 bytes in all. |
| V5 | Pass, on slot 6 (P7, a new empty slot) in place of slot 5: slot 5 holds the owner's profile "Switch 2". Finding: `get profile` did not show `variants` and `favourites`; fixed in the next commit. |
| V6 to V12 | Pass (owner). |
| V13 | Pass. The favourites are `1, 2, 3`, saved. |
| V14 | Pass (owner). |
| V15 | Pass (owner). The theme stayed DOS in RAM (not saved); `padctl revert` set it back before V16. |
| V16 | Pass. Format 4, variants 1 2 3. |
| V17 | Pass. Variant 2 deleted; the restore wrote it back (`wrote the variants: 2`), the config hash is the same, nothing unsaved. |
| V18 | Pass. P1 to P6 are the same as before the round. No crash record. Slot 6 and the three variants stay on the pad as test data. |

## Round 16: Up opens the Profiles page in the profiles layer (not run yet)

Build: the default UF2 of `main` with this change (`mise run
uf2:default`). The change: in the profiles layer (Fn + Capture), the
big thumb Up shows `List` and opens the menu's Profiles page, as Up
opens the Variant page in the variant layer. Back on a page that Up
opened goes back to its layer; Back on a page that the menu's list
opened goes back to the list. P12 (slot 11) has no key now: it is on
the Profiles page only. The other slots keep their keys (owner and
manager, 2026-11-11;
[§7.4](design/configuration.md#74-hotkeys-and-the-fn-key),
[decisions](decisions.md), 2026-11-11). No step writes the settings.

Use the test slots only: P6 and up (slot 5 and up). P12 can be empty:
then the page shows it `empty`, and a pick shows the banner. The steps
on the variant layer need a profile with variants: P7 (slot 6, the
test data of round 15).

Core 1's deepest chain fits its stack with 8249 bytes free (the default
build) and 6153 bytes free (the host-port build).

| Step | What to do | What to expect | Result |
|---|---|---|---|
| U1 | Flash the UF2 (`mise run pad:flash`). | The pad answers `Hello` with the new build; the settings are the same. | |
| U2 | Fn + Capture. | The profiles layer: `List` on Up (never a dash), P13 on L3, P14 on R3, P15 on UP2, P16 on L3B. No `P12` label. | |
| U3 | Press Up. | The menu's Profiles page, the cursor on the active profile. | |
| U4 | Press Back. | The profiles layer again (not the menu's list). | |
| U5 | Press Up. Move the cursor to P12. Press Start. | P12 with a profile: the switch, the layer closes. P12 empty: the banner `P12: empty`, the page stays. | |
| U6 | Fn + Capture, Up. Move the cursor to P7. Press Start. | The switch to P7 (or the unsaved-changes prompt first). The layer closes. | |
| U7 | Fn + Capture, then L3. Do the same with R3, then with UP2. | Each key switches to its slot as before: L3 P13, R3 P14, UP2 P15. An empty slot shows its banner. | |
| U8 | Fn + Capture, Start (the menu). Open the Profiles entry. Press Back. | The menu's list, on Profiles. Back again: the profiles layer. | |
| U9 | On P7: Fn + Select (the variant layer). Press Up, then Back. | The Variant page, then the variant layer again. | |
| U10 | Press Up. Move to a variant. Press Start. | The pick: the layer closes, the banner names the variant. | |
| U11 | Fn + Select, Start (the menu). Open the Variants entry. Press Back. | The menu's list, on Variants. | |
| U12 | Fn + Capture, Up, then R1 (the next entry's page). Press Back. | The Variant page, then the menu's list (not the layer). Home closes. No unsaved mark. | |

Results (2026-11-11, host-port build `9832e11`): U1 pass (the settings are the same after the flash). U2 to U12 pass (owner). Nothing unsaved at the end.

## Round 17: the key map overlay of a variant (passed 2026-11-24)

The firmware of `main` (`a679c90`, the default build): a variant holds a
key map overlay (keys 4 and 5,
[§7.1.2](design/configuration.md#712-variants-2026-11-11),
[decisions](decisions.md), 2026-11-24). The owner OKs the round, its
writes (variant 200 and slot 8, P9) and the config restore at the end.

Before the round: config backup `s16-config-20261124-150049.cbor`
(config hash `0x2d86b680`). The test variant 200 "SF6 Modern":
`key=b1:north key=r2:none shift=b2:macro-0`, no macros. The test
profile P9 (slot 8), "Overlay test", lists variant 200 only.

| Step | What to do | What to expect | Result |
|---|---|---|---|
| V1 | Flash `main`. | The settings are the same. | pass (only the build changed) |
| V2 | `variant put 200` with the overlay. | The pad reads back the same overlay. | pass |
| V3 | `variant put 201` with `key=turbo:south`. | Refused: error 200 at `variant[201].map`, the Fn key; nothing written. | pass |
| V4 | Switch to P9 (the profile layer). Press B1. | North (Y). | first try: A (not reproduced, below); then pass |
| V5 | Write variant 200 again while P9 runs. Press B1. | Y. | pass |
| V6 | P1, then P9 again. Press B1. | Y. | pass |
| V7 | On P1, write variant 200 again; switch to P9; press B1. | Y. | pass |
| V8 | On P9: R2, B3, Fn + B2. | R2 nothing; B3 its normal action; no turbo toggle. | pass |
| V9 | `variant select none`. Press B1 and R2. | A and RT: the profile's map. | pass |
| V10 | On P1: `pad:config-restore` of the backup. | Slot 8 and variant 200 gone; the hash reads back `0x2d86b680`. | pass |

V4: the first press of B1 gave A. The pad ran P9 with variant 200 and
knew its hash. V5 to V7 did not repeat it, also in the same order as
the first try (V7). The owner says that the first test steps were
possibly not clear. Not reproduced: no fault recorded. A host test
(`a_switch_to_a_slot_with_an_overlay_variant`) covers the order.

End state: build `a679c90ceffb`, XInput++, P1, nothing unsaved,
variants 1 to 3, the config equal to the backup.

## Round 18: az 1.3 and fixed 1.31, a patched embedded-graphics (passed in play, 2026-12-11)

Result (owner, 2026-12-11): build `de75893` (the same code, with Rust
1.100 everywhere). The owner played with the pad: "it seems fine". The
steps below were not run one at a time.

The branch `deps-graphics` ([decisions](decisions.md), 2026-12-11).
embedded-graphics 0.8.2 and embedded-graphics-core 0.4.1 are copies in
`vendor/` that accept `az` 1.3. Both workspaces take az 1.3.0, and the
firmware takes `fixed` 1.31.0 (was 1.29.0). The vendored rp-pio-usb-host
asks for fixed 1.31 again. The source of the copies is not changed.

What uses the new crates in the firmware: embedded-graphics (with az)
draws every OLED page. `fixed` gives the PIO clock dividers: the WS2812
LEDs (embassy-rp) and the host port's PIO driver (rp-pio-usb-host).

The round flashes the default UF2 (the host-port build). The owner OKs
the round. The round writes no settings: leave the menu with no save.

| Step | What to do | What to expect |
|---|---|---|
| G1 | Flash the default UF2 (`mise run pad:flash`). | The pad answers `Hello` with the new build. `pad:get` shows the same settings as before the flash. |
| G2 | Plug in with no key held. Look at the splash and the main screen. Press some keys. | The splash, then the main screen as before. The key states change on the screen with the presses. |
| G3 | Hold Fn for 3 s. Open **Theme**. Press B1 on the Theme row, and move through the 8 themes in the list. Then pick the theme from before. | Each theme draws the page in its fonts, with no broken or cut glyphs. The main screen has the theme from before and no unsaved mark. |
| G4 | In the menu: **Maintenance**, **Credits**. Scroll to the Code list. | `embedded-graphics 0.8.2`, `patched copy`, then `MIT OR Apache-2.0`. The other rows as before. |
| G5 | Look at the LEDs, and press some keys. | The LED effect and colours are as before; the press reactions show. |
| G6 | Plug a USB pad into the host port. Then `mise run pad:host`. | The attach and the device's IDs show, as before. |
| G7 | Plug the pad into the PC with no key held, and use it in a game or a tester for a minute. | Every key works. The pad does not stall or reset. |

## Round 19: embassy from git main (passed in play, 2026-12-11)

Result (owner, 2026-12-11): build `de75893`. The owner played with the
pad: "it seems fine". The steps below were not run one at a time: the
consoles (E8, E9, E17), the halt tests (E13), the inject latency (E11)
and the soak (E15) are still open. Release 2026.50 has this build.

Build: the default UF2 (host port) of `main` after the merge of the
branch `embassy-main`, with round 18's change too (one flash covers both). Every embassy crate comes from one commit of
embassy's git main: embassy-usb 0.7, embassy-usb-driver 0.3 and
embassy-sync 0.9. Its embassy-rp has the two fixes of the old patched
copy ([§10.1](design/rust-stack.md#101-runtime-and-hal),
[decisions](decisions.md), 2026-12-11). The device, configuration,
string and BOS descriptors do not change. Some answers on EP0 change
([§10.2](design/rust-stack.md#102-usb-device)):

- `GET_DESCRIPTOR(DEVICE_QUALIFIER)` stalls in every identity (2026.48
  sent 10 bytes). Windows asks for it at each enumeration.
- A `SET_FEATURE` of remote wakeup stalls in the identities that do not
  declare it. The Switch 2 Pro's `GET_STATUS` is `01 00` (self-powered).
- The halt requests stall on EP0, before `SET_CONFIGURATION`, and with
  a `wLength` other than 0. `GET_STATUS`, `GET_INTERFACE` and
  `SET_INTERFACE` to an interface stall before `SET_CONFIGURATION`.

A halt change or a new enable on `0x81` drops the armed report. The
input loop now sends its state again then, and does not count the
report as taken (`pad-rp/src/report_in.rs`; E13a, E13b). The host port uses
`embassy_usb::host` and the PIO driver on driver 0.3.

If a console fails in this round, look at the changed answers first.

Sizes (release, against `main` at `292a766`): the RP2040 default build
(host port) flash 642,924 bytes (+21,956), RAM 184,294 bytes (+524);
`-no-port` flash 577,496 (+20,544), RAM 178,710 (+88); the RP2350
flash 577,628 (+21,452), RAM 181,158 (+352). embassy-usb 0.7 is most
of the flash (+12.5 KB), then embassy-rp's USB driver (+5.3 KB).
The new code in RAM makes core 0's stack smaller. The default build
has 6,860 bytes free (12,032 before); the host-port `inject` build has
4,268 (9,752 before;
[§10.3.5](design/rust-stack.md#1035-the-xip-cache-and-the-code-in-ram-2026-11-12)).
Both checks pass.

The round needs the owner's OK. It writes no settings. Before E1, make
sure that the gamepadii session is not in a live test on the pad. Make
sure that the Windows VM does not hold the pad (`win:usb-off`).

| Step | What to do | What to expect | Result |
|---|---|---|---|
| E1 | `mise run pad:get` and `mise run pad:info`; keep the output. Flash the default UF2 (`mise run pad:flash`). Then `pad:get` and `pad:info` again. | The pad answers with the new build ID. The settings are the same as before the flash. | |
| E2 | Linux PC, XInput mode (B2 at plug-in). `tools/hwtest/hwtest.py --label embassy-xinput --fixture crates/padii-identity/tests/fixtures/xinput-s16-gp2040.bin`. | Four interfaces; the descriptors are equal to the fixture. Each key gives its xpad event. The reports follow the 1 ms poll; usbmon drops nothing. | |
| E3 | In XInput mode: `mise run pad:hello` and `mise run pad:status` (the channel on EP0). | Both answer, as before. | |
| E4 | Round 4's test: 300 cut `Hello` transfers, each followed by a `Status`. | Every `Status` gets its answer. EP0 never stops (the fix is now embassy's). | |
| E5 | The Windows VM, XInput mode. Device Manager, then the game controller test (`joy.cpl`). | No Code 10. Each key works. | |
| E6 | Linux PC, HID mode (B3 at plug-in). Run `dmesg -w`. Suspend the PC (`systemctl suspend`); wake it with its power button. | No USB error in `dmesg` at the plug-in or at the resume. The pad works after the resume, with no re-plug. | |
| E7 | XInput mode: the wake steps W5 to W7 of the [M4 rounds](m4-rounds.md#the-wake-steps-remote-wakeup-2026-11-03). | As there: Guide wakes the PC, A does not; with `disabled`, Guide does not. | |
| E8 | Switch 1 in the dock, Switch Pro mode (B1 at plug-in). Play 2 minutes with rumble. Put the console to sleep; wake it with its power button. | The handshake, the player light and the rumble work. After the wake the pad works, with no "Synchronized" message. | |
| E9 | Switch 2 in the dock, Switch 2 Pro mode (the menu, then S2, no save). | The console takes the pad (the pairing exchange), and each key works. | |
| E10 | The Pro 3 receiver on the host port, the Pro 3 linked. `mise run pad:host`. Then a relay boot on Switch 1, as in the host-port rounds. | `switch: streaming`. The relay works on the Switch. The longest gap and the core 1 wait are not longer than in the host-port rounds of 2026-11-13. | |
| E11 | The `-host-port-inject` UF2 of this build, then the same UF2 of `7b90492` (2026.48). For each, nothing on the host port: `tools/hwtest/hwtest.py --label <build>-hp-inject --measure`. Flash the default UF2 again at the end. | The two builds give the same numbers: the pass mean within 1 µs, the pass max at most +50 µs, the injected p50 within 0.1 ms. | |
| E12 | XInput mode: `padctl capture arm`, then a re-plug. Press A three times. `padctl capture get --out <file>`. | The log has each SETUP, each IN and OUT packet and each status, as in a capture of 2026.48. | |
| E13 | XInput mode, Linux PC: unbind xpad from interface 0. With pyusb as root, `SET_FEATURE(ENDPOINT_HALT)` on endpoint `0x81` (`ctrl_transfer(0x02, 0x03, 0, 0x81)`). Wait 5 s. Then `CLEAR_FEATURE` (`ctrl_transfer(0x02, 0x01, 0, 0x81)`). | While the endpoint is halted, the menu, the OLED and the LEDs still work. After the clear the pad sends reports again, with no re-plug. | |
| E13a | Still unbound. Read `0x81` (`read(0x81, 32, 100)`) until a read times out. Hold B1 (Xbox A, the bottom face button); do not read. Then `CLEAR_FEATURE` on `0x81`, with no `SET_FEATURE` first. Then `read(0x81, 32, 500)`, B1 still held. Release B1 and read again. | The read after the clear gives a report with A down (byte 3 has `0x10`), not a timeout. The read after the release gives A up. | |
| E13b | Read until a timeout again. Hold B1; do not read. Then `SET_FEATURE` and `CLEAR_FEATURE` on `0x81` in one script line. Then `read(0x81, 32, 500)`. Release B1. Bind xpad again. | The read gives a report with A down, not a timeout. | |
| E14 | The menu: each page, the game screen for 5 minutes, two LED effects. Then the menu's Input mode: change to HID and back. | The OLED never stops and the LEDs move. Each restart gives a new device on the PC; the settings stay. | |
| E15 | One hour of use in the default mode with a device on the host port. Then `mise run pad:crash`. | No reset in the hour. No crash record. | |
| E16 | XInput mode and HID mode, Linux PC: `sudo lsusb -v -d <vid:pid>` for each. | No "Device Qualifier" block (2026.48 had one). The descriptors are the same as with 2026.48. | |
| E17 | Optional, for each console that the owner has: the identity that 2026.48 used on it (HORI on the Switch, PS3 mode on a PS3, XInput on an Xbox 360). Plug in, then 1 minute of play. | The console takes the pad, and each key works. A failure: note the identity, then go back to 2026.48. | |

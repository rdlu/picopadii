---
title: "Architecture"
weight: 4
---

## 6. The ideal architecture

### 6.1 Principles

1. **Everything that can run on the computer, runs on the computer.** The
   pipeline, the report encoders, the LED composer, the OLED screens, the
   config codec and the protocol are `no_std` library crates with no
   hardware types. We test them with `cargo test` on Linux, and gamepadii
   reuses them.
2. **One owner for each piece of state.** Core 0 owns the input frame and
   the USB device. Core 1 owns the lights, the display and the feedback
   outputs. Nothing is shared by a plain write. Core 0 publishes a frame;
   core 1 reads the newest one.
3. **The config is immutable while it runs.** A change makes a new config
   value. The firmware swaps the active pointer at a safe point in the
   loop. No code reads a half-written setting.
4. **No blocking call in the input loop.** No sleep, no flash write, no
   synchronous USB host transfer. Slow work goes to core 1 or to a queue.
5. **Data, not macros.** A board is a data file. A layout is data. A
   lights preset is data. The build validates them.
6. **GP2040-CE is a reference for quirks, not a source of truth.** We use
   the C++ to learn what a console expects on the wire: descriptors,
   report bytes, timing rules, canned feature reports. We capture those
   bytes as expected values in tests. We do not port its logic. The C++
   can have problems nobody has found yet (§3.3 lists the ones we found),
   so each feature is written from this design and from the goal in §2.
   When the C++ and the design disagree, the design wins until a console
   test shows otherwise. The console is the final oracle.

### 6.2 Crates

The target layout. Built so far (M1): `padii-core`, `padii-identity`,
`padii-boards`, `padii-screen` and `pad-rp` (in the repository root, not
under `firmware/`); the M1 learn wizard adds `padii-learn`. The others come
with their milestones.

```
firmware/                          (workspace)
  padii-core/        no_std, no alloc   the pipeline: pin sample → frame
  padii-identity/    no_std             USB identities: descriptors, report
                                      encode, feedback decode (no USB stack
                                      types; byte arrays in and out)
  padii-config/      no_std + std feat  the config schema, defaults, codec,
                                      validation, import of the old format
  padii-proto/       no_std + std feat  the control channel: messages, framing,
                                      capability table (shared with gamepadii)
  padii-lights/      no_std             lights layout + effects → RGB frame
  padii-screen/      no_std             OLED screens on embedded-graphics
  padii-boards/      build-time data    one file per board; generates Rust
  pad-rp/          the binary         embassy-rp (or rp-hal), tasks, storage,
                                      USB stack glue, PIO drivers
  pad-sim/         std binary         runs padii-core + padii-identity + padii-proto
                                      on Linux as a fake pad for gamepadii
```

gamepadii-core adds `padii-config` and `padii-proto` as dependencies with the
`std` feature. The two projects then agree on every byte by construction.

### 6.3 The data types that everything agrees on

- **`PinSample`**: a `u64` mask, one bit per GPIO, 1 = pressed, after
  debounce. 64 bits cover the 48 GPIOs of the RP2350B.
- **`PinMap`**: for each GPIO, an `Action` (the GP2040-CE `GpioAction`
  set, trimmed to what we keep) plus the custom combo masks. One `PinMap`
  is one profile.
- **`Frame`**: the logical state. Buttons `u32` (the same bit positions as
  today), D-pad `u8`, the raw D-pad before cleaning, two sticks as
  `u16` pairs, two triggers as `u8`, the aux mask (Fn), and a frame
  counter. Plain old data, `Copy`, about 24 bytes.
- **`Feedback`**: what the host sent back. Rumble left and right, a player
  number or an LED pattern, a light bar colour, with an "is fresh" flag.
- **`Snapshot`**: `Frame` plus `Feedback` plus the active profile number
  and the mode, published from core 0 to core 1.

### 6.4 The pipeline (padii-core)

A `Stage` is a function `fn(&mut Frame, &Ctx)`. The pipeline is a fixed
array of stages, in this order:

1. `map`: `PinSample` × `PinMap` → `Frame` (buttons, D-pad, Fn, sustain
   pins, digital directions, analog directions, custom combos).
2. `external inputs`: analog sticks from the ADC (deadzones, calibration,
   smoothing), later encoders and host-port gamepads. They write only the
   stick and trigger fields.
3. `direction modifiers`: dual directional merge, invert X/Y, 4-way,
   in that order. 4-way: the direction pressed last wins; on its
   release the newest still held takes over; a tie in one pass goes up,
   down, left, right. It runs before SOCD, so it also decides between
   opposing directions.
4. `socd`: the five modes (neutral, last wins, up priority, first wins,
   off), per axis, with the rule that off becomes neutral on PS3, PS4,
   Switch, Switch Pro, Neo Geo (today's `resolveSOCDMode`;
   `SocdMode::for_host`). Last and first wins keep the press order per
   axis; both directions down in the same pass is a tie and gives
   neutral.
5. `dpad mode`: digital, left stick or right stick. A stick mode writes
   the whole stick each pass (full corners on diagonals), so it overrides
   that stick.
6. `button modifiers`: focus mode, reverse, turbo (with its own
   `turboState`), macros. Turbo and macros run last, as today.
7. `hotkeys`: the 16 slots; a match removes the combo's buttons from the
   frame and emits an `Intent` (change SOCD, load profile 3, restart to
   web-config, LED brightness up, …). Intents are small enum values that
   the firmware acts on outside the stage.

Each stage is pure given a `Ctx` (the config, the clock, the stage's own
small state). This is what makes the pipeline testable on Linux and
re-usable in `pad-sim`.

As built in M1 (`padii_core::Pipeline`), the debounce runs inside the
pipeline, before `map`, and the stages are plain functions and small
state structs (`FourWay`, `Socd`) called in a fixed order with a
`Settings` value, not an array of `fn(&mut Frame, &Ctx)`: with so few
stages, direct calls are simpler and let the compiler inline them. The
direction stages work on one byte, so no stage loops over the 48 pins.
`map` copies the directions to `Frame::raw_dpad` before the cleaning.

**Latched keys** (owner, 2026-11-02). The maps change between two
passes: a profile switch (`SetProfile`, the profiles layer, a profile
hotkey), or an edit of the active profile. A key that is held at that
moment is a *latched key*: it keeps its old action until it is
released. Its next press takes the new maps. The rules
(`Pipeline::latch`, called by `config::Runtime::apply` before the new
maps go in):

- A latched key keeps the action of the map that it went down with:
  the pin map, or the shift layer if it went down with the Fn key held.
  A key latched over two switches keeps its first action.
- A key whose old action is a system action (the shift layer's profile
  next, SOCD cycle, …) or nothing keeps nothing: it gives no button
  until it is released. A key whose new action is a system action runs
  it only at its next press (core 1 runs a system action on a down
  edge only).
- A latched key keeps its turbo: on or off, as it went down
  (`Turbo::latch`). A turbo key keeps its phase.
- A latched direction keeps the invert it went down with: Left under
  "invert X" stays Right on the wire until it is released.
- The other direction stages (4-way, SOCD, the D-pad mode) are the new
  profile's at once. They work on all the held directions together, so
  a latched Left and a new Right are one SOCD pair under the new mode.
  The press orders of 4-way and SOCD stay across the switch.
- The latch ends when the key leaves the mapped pins: at its release,
  or when a layer opens (the report goes neutral, and a key held at the
  close waits for its release, as before). So a switch from the menu or
  the profiles layer latches nothing: the layer already took the held
  keys away.
- The Fn key never reaches the maps, so it is never latched. The Fn
  tap's pulse is not a key: it takes the new profile's tap action.
- A profile with another input mode does not restart the pad (the mode
  changes at the next plug-in, §7.1), so the same rules apply. After a
  restart, the keys held at boot wait for their release.

The cost: with no latched key, one compare and two stores in a pass;
with latched keys, one step for each of them. `latch` itself is one
step for each held key. The latched actions are a 48-entry table in
the pipeline (384 bytes). `InputState` and the input events agree with
the report: `InputState.buttons` is the pass's buttons, and the up edge
of a key names the action of its down edge (§8.10).

**Macros** (M7 phase 2, owner's rules of 2026-11-10;
[configuration §7.1.1](configuration.md#711-macros-2026-11-10)). A key
with the action `Macro(n)` plays macro *n* of the running profile.
`padii_core::macros::MacroPlayer` is in the pipeline
(`Pipeline::macros`), and `Pipeline::map_keys` runs it right after
the map (stage 2 of `pipeline.rs`): its inputs are an OR with the live keys and the Fn
tap's action. So invert, 4-way, SOCD and the D-pad mode act on them as
on a key: a macro's Right with a live Left gives what the profile's
SOCD mode gives. Turbo does not act on them: they are in the part of
the frame that turbo keeps.

- **The rules.** A key down starts its macro; an index with no macro
  does nothing. A macro plays one time, to its end, also if its key
  goes up. With `repeat` it plays again while its key stays down, and
  stops at the end of the step (hold and wait) in which the key goes
  up. `again` = `queue` keeps one press made while the macro plays,
  and plays the macro again at once at its end; a further press is
  dropped (two plays in a row at most). `ignore` and `repeat` drop
  such a press. One macro plays at a time: another macro key has no
  effect and is not kept.
- **"The key"** of a play is the pin that started it. A press of
  another key with the same macro index counts as a press of the
  macro's key (for `queue`). The key is up when its pin is in neither
  the game pins nor the shifted pins. A step with no input is a pause;
  two steps with the same inputs and no wait between them show as one
  press: a step needs a wait for a new press of the same input.
- **The time** (builder's choice). A play has a fixed schedule from the
  pass of its key's press: step *k* starts when step *k* − 1 ends, from
  the pass timestamps, with no timer. A late pass (a flash step stops
  core 0 for about 45 ms) moves the player to the step that the pass's
  time is in. The steps in the gap are not played again and the macro
  does not get longer; only the step that the late pass lands in shows
  for a shorter time. Replaying the missed steps would move every later
  step, and a fireball that comes late is a wrong input in a game. A
  `repeat` macro more than one play behind skips the whole plays at
  once (one division), so the catch-up is at most one play's steps.
- **The macro stops** (and a kept press is dropped) when the maps or the
  macro keys change (`config::Runtime::apply` compares them), and when
  core 0 takes new macros. Core 1 hands new macros over when the
  running profile's macros are not the ones core 0 has: their slot or
  the game slot, and their CRC-32 (`channel::RunningMacros`). So a
  profile switch, a game slot that starts or ends, and an `Apply` or a
  `Revert` that changes the running macros stop it. A change of SOCD or
  of a global setting does not.
- **The latch.** A key held over a switch is latched with the action it
  had; a macro key's action in the pin map is "nothing", so the trigger
  key gives no host input. A latched pin never starts a macro: the
  pipeline leaves the latched pins out of the player's keys. A key that
  is a macro key in the new profile starts its macro at its next press.
- **The route to core 0.** The macro keys go in the runtime
  (`Runtime::macro_keys`, from `Profile::macro_keys`: the map's
  `Macro(n)` keys, and the shift layer as `shift_map` lays it). The
  macros go on their own route: core 1 decodes the section and fills a
  static `MacroSet` (1.1 KB) in a lock
  (`config_service::post_macros`); core 0 copies it into the player
  between two passes (`take_macros`: one atomic load a pass). A runtime
  whose macros differ from core 0's first posts "no macros", so the new
  profile's keys never play the old profile's macros while the new ones
  load (a stored slot's are a flash read on core 0).
- **Off.** `MacroPlayer::set_enabled(false)` stops the macro, and a
  macro key does nothing until it is on again. The controller relay
  turns the macros off: the host gets the added controller's reports,
  never the pad's frame, so a macro would only show on the pad's
  screen. An added controller never starts a macro (the player reads
  the pad's pins only). The merge, when it comes, must add the
  controller's inputs after the pad's pipeline. A tournament rule (M9)
  can turn all macros off with this one call.
- **What shows.** The input history, the game screen's boxes and
  `InputState` read the frame after the pipeline, so they show the
  macro's inputs with no extra work. Turbo never drops a macro input,
  so the history counts no turbo pulses for it. The history also marks
  the entries that a macro starts (2026-11-10): `Pipeline::macro_only`
  gives what only the macro gave in the pass, and the snapshot takes
  it to the screen (screen §6.8.1, "The macro mark").
- **The cost.** With no macro playing and no macro key held, the player
  costs two ANDs, two ORs and two compares a pass; the hand-off one
  atomic load. While a macro plays: a compare with the step's end, and
  one step for each step that ends in the pass. The player is 1.2 KB
  in the input loop's state. The RP2040 build: 4076 bytes more code,
  1480 bytes more `.bss` (2026-11-10).

**The analog sticks** (M4 part F, 2026-11-03; builder's choices that
wait for the owner). Step 2 is `padii_core::analog`. It runs after the
D-pad mode, not before it, because it must know which axes the D-pad
mode took. No board with sticks is built or tested on hardware yet:
the C-AS and the X Series Analog stay `unverified`.

- **From the ADC to the frame**, per stick, each pass: a hysteresis of
  4 counts on each raw axis (ADC noise does not send a report each
  pass); the centre; the board file's inversion; a radial dead zone
  of 160 counts (7.8 % of the half range); a linear scale from there
  to full deflection at 1840 counts (90 %). The direction stays, so a
  full diagonal is on the circle, as on a real pad's stick. Full left
  or up is exactly `0`, full right or down exactly `0xFFFF`, so each
  identity sends its own ends (XInput ±32767 and −32768, HID 0 and
  255, the Switch Pro's 0x200 and 0xE00). Integer steps only: a square
  root and three divisions per stick.
- **The centre** is found at boot: the mean of the first 16 values of
  each axis (16 ms). A mean more than 128 counts from the middle
  (2048) means a stick held at boot; the middle is used. The stick
  sends the centre while it finds it. `AnalogStick::with_centre` takes
  a fixed centre, for a stored calibration later.
- **With the D-pad mode** (`analog::combine`): in the digital mode,
  both analog sticks go out as they are. In the left or right stick
  mode, the D-pad's stick takes the digital directions per axis: an
  axis with a held direction is at full deflection, an axis with none
  takes the analog stick. The other stick is analog. Before this step,
  `DpadMode::apply` centres the stick it does not use (and both in the
  digital mode), so a mode change never leaves a stick deflected
  (2026-11-03). A neutral pass (the system layer is open) keeps its
  centred sticks. A side with no
  analog stick keeps what the pipeline wrote.
- **The tuning** (`analog::Tuning`) is a constant now. A profile field
  for it (the dead zone, the full deflection), and the stick data in
  the model on the wire (§8.10), are later wire changes.
- **On core 0** (`pad-rp/src/adc.rs`): no wait in the input pass. At
  the end of a pass, the ADC starts a round-robin burst over the
  stick channels into its FIFO (`START_MANY`); the FIFO keeps the
  first values and drops the rest. At the start of the next pass, the
  loop stops the ADC and reads the burst. A missing burst keeps the
  last positions; a conversion that still runs delays the next burst
  by one pass. At most four channels (the RP2040's FIFO). The ADC
  takes the stick pins by GPIO number, so the board data decides them.
- **The COSMOX** has no stick: `board::HAS_STICKS` is a const, the
  stick part of the loop is an array of zero passes, and the compiler
  drops it. The S16 image has no ADC code: the RP2040 text is the
  same size, the RP2350 text 8 bytes more (register order in the
  input task). The pure parts are host-tested
  (`padii-core`, `padii-identity/tests/analog_sticks.rs`,
  `pad-rp/host-tests/tests/sticks.rs` with the two stick boards);
  `adc.rs` is checked by the firmware's clippy and build on both
  chips.

### 6.5 The cores and the tasks (pad-rp)

**Core 0, the input core.** One loop, in this order each pass:

1. Read the GPIO bank, debounce (per-pin timestamps as today).
2. Run the pipeline → `Frame` + intents.
3. Give the `Frame` to the active identity → report bytes, if changed or
   if the identity's keep-alive rule says so.
4. Hand the bytes to the USB device stack (IN endpoint, 1 ms).
5. Drain the identity's output reports → `Feedback`.
6. Publish the `Snapshot` (one writer, a sequence-locked double buffer).
7. Act on intents: profile change (rebuild the `PinMap`, re-init pins;
   the held keys stay latched, §6.4),
   setting changes (make a new config value), restart requests (set a
   flag), save requests (push to the save queue).
8. Service the control channel's EP0 requests (they only read the
   snapshot, write a command to a queue, or copy a chunk of a buffer).

The USB host stack runs on core 1, not core 0 (2026-11-06, the
`host-port` build): its PIO driver does each transaction as a busy loop,
which would stop the input loop
([§10.3.1](rust-stack.md#1031-the-choice-m6-2026-11-06)). One core 1
task owns the port. The authentication state machines on core 0 send it
messages and never wait for it. The USB frames come from a timer
interrupt on core 1 (the frame clock, 2026-11-07), not from core 1's
executor, whose tasks can hold it for 15 ms; core 0's NVIC never takes
that interrupt.

**Core 1, the service core.** An async executor with these tasks:

- `lights`: each 25 ms, read the newest `Snapshot`, compose the RGB frame
  (padii-lights), push it to the WS2812 PIO program through DMA.
- `screen`: each 33–50 ms, read the `Snapshot`, draw the current screen
  (padii-screen), send the 1 KB framebuffer over I2C with DMA. Only when
  something changed.
- `feedback`: rumble PWM, player LEDs PWM, the on-board LED, the buzzer.
- `storage`: receives "save this config" from a queue, serialises, and
  writes the flash (pauses core 0 only for the erase and program, see
  §9.4).
- `control`: executes control channel commands that take time: build a
  config section into a buffer, validate a written section, apply it.

Core 0 never waits for core 1. Core 1 only reads what core 0 published.

**The LED composer (padii-lights, M3).** Three parts, each made at a
different time. Integer math only, no allocation, no hardware types.

- `Layout`, once per model: each key's LEDs, its place in the rainbow
  (x across the plate, 0–255), the chase order (the keys with an LED,
  by x, then y), and the key-to-key distances (32 × 32, tenths of a
  mm). About 2.4 KB: a static on the pad.
- `Theme`, once per `Look` (a profile switch, an `Apply`, a preset
  write; round 18: the effect with its speed, the colours and the
  profile's `rumble_leds`): each key's colour, pressed colour and
  brightest colour, the palette of `Rainbow`, the animation, the speed.
  A colour set colours a key by the logical button that the profile's
  pin map gives it.
- `Motion`, updated before each frame: the ripple rings (at most the
  newest 8, each with its key and start; a ring goes when it has passed
  every key, so a pad at rest has none) and the rumble blink's phase.
- `compose`, each frame: a pure function of the layout, the theme, the
  motion and the `Input` (the time in ms, the pressed keys, the marks,
  the keys forced off, the brightness, the rumble level). The order in
  a frame: the animation (a fast one while rumble asks for it), the
  pressed colour, the Caps Lock mark, rumble (`Dim`: `v × (255 − r) /
  255`; `Colour(c)`: `(v × (255 − r) + c × r) / 255`; a blink: off,
  dim or a colour by the blink's depth in its other half; `Off`:
  nothing), the keys forced off (the turbo blink), the brightness. The
  brightness is a perceived level: a CIE L* table (101 entries) gives
  each percent's share of the light, and each channel is `v × share`,
  rounded. A lit key stays lit: when all three channels round to 0,
  its strongest channel shows 1 (round 18, configuration §7.4).
- The work of a frame (round 18 T1: Ripple took about 2 ms at rest).
  The old ripple state kept a ring for each key for 60 s, and each
  frame computed the radius of each live ring for each key, with a
  software division (the M0+ has no divider instruction in this
  build): 256 divisions a frame at rest. Now: one radius for each live
  ring, a compare for each ring and key, and no division for each key
  in `Rainbow`. The lights-time build measures it.

**The lights task (M3 parts C to E, `pad-rp/src/lights.rs`).** The
layout, the theme, the motion and each key's action are in one static
(about 4 KB), never on core 1's stack.

- The config service resolves the effect and the colours after each
  wake: the running profile (the game slot's when it is set), the
  global settings or the menu's preview of them, and the preset index.
  When the choice, a preset's hash (the colours' preset, or the preset
  whose old effect runs), the running pin map or `rumble_leds` changes,
  it reads the preset (the channel's overlay first) and hands
  the lights a `LightsConfig` (a flag and a short lock). The lights
  task makes the theme again at its next frame. So a profile switch,
  an `Apply`, a preset write or clear, the menu, and the
  `LedEffectCycle` quick function all change the lights the same way.
- Each frame it reads the snapshot: the pressed keys, the turbo GPIOs,
  the buttons and the D-pad as `held` (turbo's off half put back) and
  as `out` (the report), the rumble, the host's keyboard LEDs. A
  pressed turbo key whose button is in `held` and not in `out` is
  forced off. The Caps Lock mark goes on the keys that send Caps Lock
  in keyboard mode (none with the default keymap).
- A frame each 25 ms; each 8 ms while a turbo key is held, so each half
  of a turbo period (16.7 ms at the highest rate, 30/s) shows in at
  least two frames.
- The frame time (the input and `compose`, not the WS2812 write) is
  kept in µs: the most in the last second and since boot. The
  `lights-time` build shows both on the OLED's profile bar.

#### 6.5.1 The core 1 stall watch (2026-11-03)

A hang of core 1 does not stop core 0: the pad still sends input, but
the channel, the OLED and the LEDs stop, and in XInput++ the PC cannot
reset the pad (M6 round 7). The stall watch turns such a hang into a
crash record and a reset. It is the `core1-watch` feature, in the
default build since round 8 showed that it fires and does not fire
falsely ([decisions](../decisions.md), 2026-11-03).
`pad-rp/src/stall.rs` has the pure part (host tests), `watch.rs` the
tasks.

- **The heartbeat.** A core 1 task moves a counter each 100 ms. It
  stops when a task holds core 1's executor (a loop with no yield, a
  lockup) or when core 1 never started.
- **The channel watch.** The `Front` counts core 1's steps on the
  inboxes (a take, a finish, a release). A request that waits while the
  count stays the same waits for a core 1 that runs but does not serve
  the channel. A flash step (`storage::steps`) counts as a step too
  (2026-11-03): on EP0, a Save or a format stays in work until its
  reply. A Save of 16 sections takes about 1 s, but at the flash's
  maximum erase time (400 ms) a format takes 6.4 s.
- **The check.** A core 0 task, each 250 ms, not on the input pass.
  It reads the counter (one load) and the `Front`'s two words (a short
  lock). A stall is no heartbeat for 2 s, or a request that waits 3 s
  with no step. Two checks more than 1 s apart (a flash step stopped
  both cores) start the times again.
- **The place markers**, in every build. Each core 1 task (the OLED,
  the lights, the config service, the input events) writes the part
  that it runs now into its own `AtomicU32`: a load and a store, no
  read-modify-write (the M0+ has none). The value is the part (bits
  31..24), a sub-part (bits 23..16: the page of a flush, a draw step)
  and the task's pass count (bits 15..0). Each task writes a `WAIT`
  part before its normal sleep, so the task that holds core 1 is the
  one that is not at `WAIT`. The parts are in `stall.rs`. The
  host-port build adds the host port task's marker (2026-11-07, §10.3.1):
  its waits are `WAIT`, `POLL_WAIT` and `DETACH`. A send adds `SEND`
  (one try) and `SEND_WAIT` (the wait after a NAK). The Switch host
  (2026-11-07, §10.3.2) adds `SWITCH` (`0B`: a string read or an OUT
  report of the handshake).
- **The fire.** The check panics with `c1 stall beat` or `c1 stall
  chan`, the heartbeat count, the four markers in hex and the bytes of
  core 1's stack never used (the stack is painted before core 1
  starts; 32 or less on the RP2040 is an overflow into the guard). For
  example `c1 stall beat b=812 o=0d03002a l=04000a10 c=02000005
  e=01000020 s=20480`. The host-port build adds `h=PPNNNN` before `s`:
  the host task's part and its poll count, with no sub-part, so that
  the longest message fits the record. The panic handler (`crash.rs`) needs nothing
  from core 1: it writes the record and resets the chip with the
  watchdog, and goes to BOOTSEL after 3 crashes with no read.
- **The limits.** The watch cannot see a core 1 that holds the
  critical section's spinlock: then core 0 waits for it too, in the
  check and in the input pass. A flash step pauses core 1 through the
  FIFO interrupt; a core 1 with its interrupts off would hold core 0
  there. Neither was the round 7 hang: core 0 sent input.
- **The test.** The `stall-test` feature: S1 + A2 held for 2 s stops
  core 1 in a busy loop (a beat stall); A1 + A2 held for 2 s stops the
  config service, and the next channel request makes a channel stall.

### 6.6 Identities (padii-identity)

One trait, one struct per platform:

```
trait Identity {
    fn descriptors(&self, cfg: &UsbNames) -> Descriptors;   // device, config, strings, HID reports, MS OS
    fn encode(&mut self, f: &Frame, now: Instant) -> Option<&[u8]>;  // None = nothing to send
    fn feedback(&mut self, out: &[u8]) -> Option<Feedback>;
    fn control(&mut self, req: &SetupPacket, data: &[u8]) -> ControlReply; // vendor and class requests
    fn feature_report(&mut self, id: u8) -> Option<&[u8]>;
    fn tick(&mut self, now: Instant) -> Vec<HostAction, 4>;  // auth steps, keep-alives
}
```

Now (M1), before the trait: each identity is a module with its
`DESCRIPTORS` (device, interfaces, class descriptors as bytes), a
`REPORT_DESCRIPTOR` for the HID ones, `encode(&Frame) -> [u8; N]` and,
where the host sends something back, `feedback`. The XInput, HID gamepad,
keyboard and Switch (HORI) identities are there; the virtual pad
(`tools/vpad`) serves each of them to the real kernel drivers. A device
with an empty serial string has `iSerialNumber` 0. The HID class
requests (SET_IDLE, SET_PROTOCOL, SET_REPORT, GET_IDLE, GET_PROTOCOL) are
answered by the glue: vpad does it in its EP0 handler, the firmware in
its own handler (`pad-rp/src/usb.rs`, M1). The firmware does not use
embassy-usb's HID class: that class writes the HID descriptor itself
(`bcdHID` 1.10 there, 1.11 here), so the bytes on the wire would not be
exactly `DESCRIPTORS`. With the identity's interfaces and our handler,
the wire is `Descriptors::write_config`; `mise run descriptors` writes
it per mode for the hardware round to compare ([M1
rounds](../m1-rounds.md)).

The USB stack glue in `pad-rp` is the only code that knows the USB
library. The identity code knows only bytes. That is what lets us test
"PS4 report for this frame equals these 64 bytes" on Linux against a
capture from the current firmware.

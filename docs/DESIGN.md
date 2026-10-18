# picopadii: a clean Rust firmware for Haute42 pads. Goals, architecture, and plan

Status: brainstorm and exploration draft (2026-10-18). Nothing here is
decided, and no code exists. The words that are new are in the glossary at
the end (§12). The text uses Simplified Technical English.

Sources: GP2040-CE `main` at `8013b41` (read in
`~/Projects/GP2040-CE`), the gamepadii design notes
(`docs/DESIGN.md`, `docs/design/control-channel.md`), and the six Haute42
board configs.

## 1. The question

Can we take the goals and the intent of GP2040-CE, and write a clean
firmware in Rust that:

- runs on the RP2040 and the RP2350,
- supports the Haute42 COSMOX pads first (S16 tested, the other models
  built),
- keeps the pad working on PC (XInput and DInput), Nintendo Switch,
  PlayStation, and Xbox,
- has no web UI, and uses gamepadii as the only configuration tool?

Short answer: yes. The one large risk is the USB host port for console
authentication, and the user decided (2026-10-18) that authentication is
low priority. So the risk sits at the end of the plan and blocks nothing
before it. The one large cost is that console compatibility tests need
the consoles. The rest is well understood work. The current firmware is
about 50,000 lines of C++ plus large C libraries; the new one can be much
smaller because we remove the network stack, the web server, the web
app, and about half of the input modes and add-ons.

## 2. What GP2040-CE wants to be (goals and intent)

These are the goals we keep. They are the reason the project exists.

1. **One input frame per USB poll.** The pad reads the buttons, cleans the
   input, and sends a report at the host's rate (1 kHz on most modes).
   Nothing may add latency to this path.
2. **One logical pad, many USB identities.** The buttons map to a
   platform-free logical state (B1–B4, L1/R1/L2/R2, S1/S2, L3/R3, A1/A2,
   the D-pad, two sticks, two triggers). Each platform gets its own USB
   identity and report format.
3. **Correct direction cleaning.** SOCD modes (up priority, neutral, last
   wins, first wins, bypass), 4-way mode, D-pad as left or right stick, and
   axis inversion.
4. **Profiles and hotkeys.** Several pin maps on the pad, switched live by
   a button combo, with no restart.
5. **Boot-time choices.** Hold a button at plug-in to choose the input
   mode; a hotkey or a button at plug-in to enter configuration or the
   bootloader.
6. **Feedback to the player.** Per-button RGB LEDs with animations, an OLED
   that shows the layout and the state, player LEDs, rumble.
7. **Extra inputs.** Analog sticks (ADC), turbo, macros, focus mode, dual
   directional, tilt, rotary encoders, external ADCs, retro pads, a USB
   keyboard or a USB gamepad plugged into the pad.
8. **Console authentication.** PS4/PS5 and Xbox One demand a signed
   handshake. GP2040-CE forwards it to a real controller or a dongle on a
   second USB port (the "host port").
9. **Configuration without code.** A board config at build time, and a
   web UI at run time that reads and writes every setting.
10. **Many boards.** 58 board configs, most of them one header file.

For our firmware, goals 1–6 and 8 are the core. Goal 7 is partial
(see §5). Goal 9 changes: the board config stays, the web UI becomes
gamepadii. Goal 10 shrinks to RP2040 and RP2350 boards, Haute42 first.

## 3. The current architecture, in short

### 3.1 Two cores, two loops

- **Core 0** runs the input loop with no fixed tick: debounce the GPIO
  mask, map pins to buttons, run the "pre-process" add-ons, clean the
  D-pad, run the "process" add-ons (turbo, macros, focus, reverse,
  sliders), run the hotkeys, copy the state for core 1, give the state to
  the USB driver, run the TinyUSB device task, then save or restart if
  something asked for it. In web-config mode the same loop skips the
  add-ons and serves the network stack instead.
- **Core 1** runs the output add-ons in a free loop with no sleep: the
  OLED, the RGB LEDs (one frame each 25 ms), player LEDs, the on-board LED,
  the buzzer, rumble, reactive LEDs. It also runs the driver's "aux" work,
  which for PS4, XInput and Xbox One is the authentication state machine.

### 3.2 The pieces

| Piece | What it is | Size |
|---|---|---|
| `Gamepad` | pin masks per logical button; `read()` and `process()` | 900 lines, 50 `new`'d mapping objects |
| 19 USB drivers | descriptors, report encoders, host-to-device decoders, auth | 19 folders under `src/drivers` |
| 31 add-ons | one class each, hard-coded load order on each core | `src/addons` |
| `AnimationStation` + NeoPico | LED layout ("lights"), 7 base effects, 6 pressed effects, 4 profiles | PIO1 SM0, 100 LEDs max |
| `GPGFX` + screens | SSD1306 1-bpp framebuffer, widgets, 9 screens, an on-device menu | I2C only |
| nanopb `Config` | 16 top-level sections, 27,131 bytes max, 32 KB at `0x101F8000` | footer `{size, crc32, magic}` |
| webconfig | 67 HTTP endpoints, ArduinoJson, lwIP, RNDIS/ECM, React app in flash | 3,344 lines + 456 KB of web files |
| TinyUSB + Pico-PIO-USB | device on the native port, host on PIO0 (three state machines) | two forked submodules |
| EventManager | synchronous callbacks, no queue, run on the caller's core | |

### 3.3 Problems we must not copy

The surveys found these. Each one is a design rule for the new firmware.

- **No synchronization between the cores.** `GamepadState`, the aux state
  (rumble, player LEDs) and the whole `Config` are shared by plain memory
  writes and `memcpy`. Events run handlers on whichever core fires them.
  Several handlers touch objects that live on the other core.
- **Event handlers are never removed.** The OLED screen registers five
  handlers each time it is built and never unregisters them. Later events
  call a deleted object.
- **The USB host stack is called from both cores.** TinyUSB host is not
  safe for that. The XInput auth path even blocks core 1 with synchronous
  transfers.
- **Blocking sleeps in the input path.** Xbox One auth does `sleep_ms(35)`
  on core 0; an invalid host packet does `sleep_ms(50)` inside the host
  task.
- **A flash save erases and writes all 8 sectors each time.** There is no
  A/B copy, so a power loss during a save loses the config. Saves also
  pause core 1, so the LEDs and the OLED stop.
- **Config has no schema version.** Evolution depends on `has_` flags and
  five migration booleans. Dead migration code exists.
- **The web API is 60 hand-written adapters with different key names.**
  One setter zeroes every key it does not receive. The HTTP method is not
  checked. Two read endpoints stop the pad until a replug.
- **LED hotkeys are hard-coded on core 1**, outside the hotkey table.
- **Layouts, lights and defaults live in C macros**, so a board config is
  a 1,500-line header that nothing can validate.
- **Core 1 add-ons never see a profile change.**
- **Pin masks are 64-bit, but some config fields are still 32-bit**, so
  GPIO 31 and up are broken in boot-mode masks and focus-mode masks.

## 4. What we keep, change, and remove

### 4.1 Keep (same behaviour, new code)

- The logical button model and the mask bit positions. gamepadii, the
  hotkey definitions and the user's muscle memory depend on them.
- The input pipeline order: debounce → map → modifiers → SOCD → D-pad
  mode → turbo/macro/focus → hotkeys.
- Profiles (6 today; we can allow more), hotkeys (16 slots), the keyboard
  map (32 slots), boot-time mode selection, the restart hotkeys.
- The USB identities for the platforms in scope (§5), byte for byte:
  descriptors, report layouts, timing rules, and the feature reports that
  consoles query.
- The LED model: a list of lights with a position, a first LED index and a
  count, a type (button, case, turbo, player), effects for the base layer
  and the pressed layer, profiles, a brightness step.
- The OLED model: a layout of shapes for the left and the right hand,
  status rows, a splash, the on-device menu, the input history.
- Reading the old GP2040-CE config from flash once, so that a user keeps
  the settings when they switch firmware (§7.3).

### 4.2 Change

- **The web UI becomes gamepadii.** The firmware has no HTML, no HTTP, no
  IP stack. The only configuration interface is the control channel (§8).
- **The control channel is designed for the job**, not fitted into EP0
  behind an unchanged descriptor. The constraint is only: in a console
  mode the console sees exactly the identity it expects.
- **The config format becomes ours**, with a schema version and a shared
  Rust crate that gamepadii uses too.
- **Flash storage becomes two slots with a generation counter**, so a save
  is atomic and a power loss keeps the last good config.
- **Board configs become data**, validated at build time, not macros.
- **Add-ons become two kinds of things**: input stages, which run in the
  pipeline on core 0, and services, which run on core 1 and only consume a
  frame. The load order is explicit in code and in the docs.

### 4.3 Remove (not in scope for our boards)

- Input modes for Sega Astro City, Egret II, Mega Drive Mini, Neo Geo
  Mini, PC Engine Mini, PlayStation Classic, Xbox Original, P5 General.
- SInput and Switch 2 Pro at first (see §5).
- Retro pad inputs (SNES, TG16), Wii extensions, the I2C and SPI external
  ADCs, the PCF8575 expander, hall-effect triggers with multiplexers. No
  Haute42 board uses them. They can return later as separate crates if a
  board needs them.
- The gamepad USB host add-on (a controller plugged into the pad to play
  through it) in the first versions. The host port is for authentication
  first.

## 5. Platform scope and the tiers

The user's rule: the pad must keep working on PC, Switch, PlayStation and
Xbox. These are the identities that rule asks for, and what each one needs.

| Tier | Identity | USB class | Needs | Difficulty |
|---|---|---|---|---|
| 1 | XInput (Xbox 360 for PC) | vendor 0xFF/0x5D, 4 interfaces | MS OS strings, vendor control requests, 20-byte report, rumble and LED input | medium |
| 1 | HID gamepad (DInput) | HID | 9-byte report, VID:PID override | small |
| 1 | Keyboard | HID boot keyboard | 32-byte bitmap report plus media keys | small |
| 1 | Switch (Hori Pokken) | HID | 8-byte report, 1 ms | small |
| 1 | PS3 | HID | 49-byte report, canned feature reports, rumble and player LED, Linux quirk | medium |
| 2 | PS4 (arcade stick identity) | HID | 64-byte report with touchpad and IMU fields, feature reports 0xF0–0xF3, authentication through the host port, 5 ms keep-alive rule | large |
| 2 | PS5 (PS4 identity, type 7) | HID | the same, plus authentication is mandatory | large |
| 2 | Xbox One / Series (GIP) | vendor 0xFF/0x47/0xD0 | GIP framing, announce and descriptor state machine, authentication relay through the host port, 15 s keep-alive | large |
| 3 | Switch Pro | HID | handshake, subcommands, SPI flash emulation, 5 ms rate rule | medium-large |
| 3 | XInput with software auth (for the real Xbox 360) | the same as tier 1 | XSM3 (3DES, SHA-1, a custom cipher); the reference is LGPL | large, licence question |
| 4 | SInput, Switch 2 Pro | HID (+ bulk) | new and complex | later, if wanted |

Tier 1 works with no host port and no cryptography. Tier 2 needs the PIO
USB host (§9.3). Tier 3 and 4 are optional.

**Authentication is low priority** (decided 2026-10-18). Tier 2 moves to
the last phase. Until then, this is what each platform gets:

| Platform | Without authentication | With it (last phase) |
|---|---|---|
| PC (Windows, Linux, macOS, Steam) | full: XInput, DInput, keyboard | the same |
| Nintendo Switch | full, with the Pokken identity | Switch Pro adds rumble and the Pro layout |
| PlayStation 3 | full | the same |
| PlayStation 4 | the PS4 identity works for about 8 minutes, then the console drops the pad; the PS3 identity works in PS4 games that accept it | full |
| PlayStation 5 | no (the PS5 refuses a pad with no authentication) | full, through a dongle |
| Xbox One / Series | no | full, through a dongle or a licensed pad |
| Xbox 360 | no | with a real 360 pad as the dongle |

The Haute42 defaults today are: boot with B4 held gives PS5, R1 held gives
Xbox One, both with USB authentication through the second USB-C port. So
an S16 user who moves to our firmware before the last phase loses these
two boot buttons. gamepadii should say so when it installs the firmware.

The PS4 identity without authentication can still ship early: it is the
same code, and the 8-minute window is enough for a test. The host port
is the only thing the last phase adds.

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

```
firmware/                          (workspace)
  pad-core/        no_std, no alloc   the pipeline: pin sample → frame
  pad-identity/    no_std             USB identities: descriptors, report
                                      encode, feedback decode (no USB stack
                                      types; byte arrays in and out)
  pad-config/      no_std + std feat  the config schema, defaults, codec,
                                      validation, import of the old format
  pad-proto/       no_std + std feat  the control channel: messages, framing,
                                      capability table (shared with gamepadii)
  pad-lights/      no_std             lights layout + effects → RGB frame
  pad-screen/      no_std             OLED screens on embedded-graphics
  pad-boards/      build-time data    one file per board; generates Rust
  pad-rp/          the binary         embassy-rp (or rp-hal), tasks, storage,
                                      USB stack glue, PIO drivers
  pad-sim/         std binary         runs pad-core + pad-identity + pad-proto
                                      on Linux as a fake pad for gamepadii
```

gamepadii-core adds `pad-config` and `pad-proto` as dependencies with the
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

### 6.4 The pipeline (pad-core)

A `Stage` is a function `fn(&mut Frame, &Ctx)`. The pipeline is a fixed
array of stages, in this order:

1. `map`: `PinSample` × `PinMap` → `Frame` (buttons, D-pad, Fn, sustain
   pins, digital directions, analog directions, custom combos).
2. `external inputs`: analog sticks from the ADC (deadzones, calibration,
   smoothing), later encoders and host-port gamepads. They write only the
   stick and trigger fields.
3. `direction modifiers`: dual directional merge, invert X/Y, 4-way.
4. `socd`: the five modes, with the rule that bypass becomes neutral on
   PS3, PS4, Switch, Switch Pro, Neo Geo (today's `resolveSOCDMode`).
5. `dpad mode`: digital, left stick or right stick.
6. `button modifiers`: focus mode, reverse, turbo (with its own
   `turboState`), macros. Turbo and macros run last, as today.
7. `hotkeys`: the 16 slots; a match removes the combo's buttons from the
   frame and emits an `Intent` (change SOCD, load profile 3, restart to
   web-config, LED brightness up, …). Intents are small enum values that
   the firmware acts on outside the stage.

Each stage is pure given a `Ctx` (the config, the clock, the stage's own
small state). This is what makes the pipeline testable on Linux and
re-usable in `pad-sim`.

### 6.5 The cores and the tasks (pad-rp)

**Core 0, the input core.** One loop, in this order each pass:

1. Read the GPIO bank, debounce (per-pin timestamps as today).
2. Run the pipeline → `Frame` + intents.
3. Give the `Frame` to the active identity → report bytes, if changed or
   if the identity's keep-alive rule says so.
4. Hand the bytes to the USB device stack (IN endpoint, 1 ms).
5. Drain the identity's output reports → `Feedback`.
6. Publish the `Snapshot` (one writer, a sequence-locked double buffer).
7. Act on intents: profile change (rebuild the `PinMap`, re-init pins),
   setting changes (make a new config value), restart requests (set a
   flag), save requests (push to the save queue).
8. Service the control channel's EP0 requests (they only read the
   snapshot, write a command to a queue, or copy a chunk of a buffer).

The USB host stack, when present, also runs on core 0 but only in its
own task with no blocking calls. The authentication state machines run as
async state machines there.

**Core 1, the service core.** An async executor with these tasks:

- `lights`: each 25 ms, read the newest `Snapshot`, compose the RGB frame
  (pad-lights), push it to the WS2812 PIO program through DMA.
- `screen`: each 33–50 ms, read the `Snapshot`, draw the current screen
  (pad-screen), send the 1 KB framebuffer over I2C with DMA. Only when
  something changed.
- `feedback`: rumble PWM, player LEDs PWM, the on-board LED, the buzzer.
- `storage`: receives "save this config" from a queue, serialises, and
  writes the flash (pauses core 0 only for the erase and program, see
  §9.4).
- `control`: executes control channel commands that take time: build a
  config section into a buffer, validate a written section, apply it.

Core 0 never waits for core 1. Core 1 only reads what core 0 published.

### 6.6 Identities (pad-identity)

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

The USB stack glue in `pad-rp` is the only code that knows the USB
library. The identity code knows only bytes. That is what lets us test
"PS4 report for this frame equals these 64 bytes" on Linux against a
capture from the current firmware.

### 6.7 Boards (pad-boards)

One file per board, for example `haute42-cosmox.toml` (or RON, or a Rust
`const` in a module; the format is open):

- chip, flash size, the config slot addresses
- pin table: GPIO → default action, or `reserved`, or `peripheral(i2c0.sda)`
- peripherals: I2C0 pins, the LED data pin and format, the host port D+
  pin and order, ADC pins for sticks
- defaults: input mode per boot button, debounce, brightness steps
- lights presets (names, the per-light tuples)
- layouts (names, the shapes for both hands)
- the splash bitmap (a file)

A `build.rs` reads the file, validates it (no pin used twice, I2C pins in
the right bank, LED indexes inside the chain), and generates a Rust
module. The same file is readable by gamepadii, which then knows the pad's
physical layout without asking the pad.

The six Haute42 configs differ only in: the LED pin (22 or 28), the case
LED range, two ADC stick pairs on the analog models, brightness defaults,
and the layouts and presets. One base file plus five small overlays
covers them.

## 7. Configuration

### 7.1 Schema

A Rust struct tree, derived from today's `Config` but cleaned:

- no deprecated fields, no migration booleans, no "zapped on write"
  PS4 private key fields in the exported form
- one `schema_version: u16` at the top
- profiles as a list (1 to N, N chosen by flash budget; 8 is reasonable)
- the lights, layouts and splash as references to board presets when
  they are unchanged, and as full data only when the user changed them
  (this keeps a typical config under 4 KB)
- per-identity sections only for the identities we build

### 7.2 Codec and storage

- Encoding: `postcard` with a schema hash (`postcard-schema`). It is
  small, `no_std`, and the same crate serialises the channel messages. A
  protobuf codec gives nothing now that the web API is gone; it stays
  only in the importer (§7.3).
- Flash: a key-value map over the last 64 KB of flash with
  `sequential-storage` (§10.5). One key per config section, so a profile
  save rewrites one small record. The crate gives wear levelling, a CRC
  per record and power-fail safety. The hand-written alternative is two
  slots with a generation counter; it is simpler to reason about, but it
  rewrites everything on each save and it is more code to test. The
  draft takes the crate.
- The PS4 key material (if a user has it) is a separate record, never
  exported over the channel.

### 7.3 Import from GP2040-CE

On first boot, if neither slot is valid and the 32 KB at `0x101F8000` end
with the magic `0xD2F1E365` and the CRC matches, decode the nanopb
`Config` and convert what we keep: profiles, hotkeys, keyboard map,
gamepad options, the LED options and animation profiles, the display
options, the analog options. Then write our slot. The user keeps their
settings. This is the only place where a protobuf decoder is needed; a
minimal one for proto2 varints, strings and submessages is small.

## 8. The control channel, version 2

gamepadii is ours, so the protocol is ours. The rules that stay:

- In a console mode, the console sees the identity byte for byte. No new
  interface, no new string, no new endpoint.
- Nothing slow runs in a USB control callback.
- Any change that does not need a restart happens live and RAM only
  unless the host asks to save.

### 8.1 Two transports, one protocol

| Transport | When | Speed | What it is for |
|---|---|---|---|
| **EP0 vendor requests** | every mode | 64 bytes per request, a few KB/s | status, profile and mode switch, LED quick settings, restart, reading and writing config sections in chunks |
| **Config identity** | a dedicated boot mode (replaces web-config) | bulk endpoints, hundreds of KB/s | full backup and restore, firmware update, the pad as a WebUSB device for a browser tool later |

The config identity is a vendor-class interface with two bulk endpoints,
plus WebUSB and MS OS 2.0 descriptors so Windows binds WinUSB with no
driver install. It is a normal USB identity in the table of §5; it has
no network stack.

### 8.2 Messages

One message set, defined in `pad-proto` as Rust enums, serialised with
`postcard` (self-describing, versioned, the same crate on both sides):

- `Hello { nonce } → { magic, version, capabilities, token, board, modes }`
- `Status → { mode, profile, enabled_profiles, flags, uptime, last_result }`
- `GetString { id }`, `GetSection { id, offset }`, `PutSection { id, offset, bytes }`,
  `Commit { id, len, crc }`
- `SetProfile { n, persist }`, `SetMode { mode }`, `Restart { into }`,
  `SetLights { ... }`, `Lock { ... }`
- `Identify { led_index }` (blink one LED so the user finds it),
  `HeldPins`, `AdcSample { pin }`, `Preview { screen or lights frame }`
  (the live test tools the web UI had)
- `Log` (a ring buffer of `defmt` frames, so gamepadii can show firmware
  logs with no debug probe)

On EP0 each message is chunked into 64-byte frames with a small header
(token, sequence, flags); on bulk it is one packet per message. The host
code in gamepadii already has the EP0 transport, the probe, the
capability check and the simulator; they adapt to the new framing, and
the v1 protocol can stay for the C++ fork pads.

### 8.3 The platforms gamepadii runs on

gamepadii is Linux-only today, and the Tauri GUI comes later. Until it
exists, a Windows or macOS user of our firmware can only use the hotkeys
and the OLED menu. A tiny WebUSB page (served from gamepadii.dlu.one,
not from the pad) is the cheapest cross-platform fallback and reuses
`pad-proto` compiled to WebAssembly. Keep it in mind; do not build it
first.

## 9. The hard parts

### 9.1 Console authentication through the host port (tier 2, low priority)

Today: Pico-PIO-USB (C) gives a full-speed host port on three PIO state
machines; TinyUSB host runs on top; the auth code is a state machine per
console that forwards 56-byte chunks to a dongle and polls it.

The protocols themselves are documented in the C++ (§3 of the USB
survey): PS4 is five `SET 0xF0` pages, a 500 ms wait, nineteen `GET 0xF1`
pages; Xbox One is a relay of GIP auth packets with ACKs; the dongles are
found by VID:PID or by a HID usage page. A Rust port of the state
machines is normal work. The USB host stack is the risk; §10 weighs the
options. Because authentication is low priority, the design only has to
leave room for it: the host port's PIO block and pins stay reserved in
the board file, core 0 keeps a slot for a host task, and the `Identity`
trait has the `tick` and `control` hooks the relays need. No code for it
is written before the last phase.

### 9.2 Timing rules that consoles check

- PS4: a report counter and a time field must advance; if nothing
  changes for 5 ms the counter is bumped and a report is sent anyway.
- Switch Pro: at most one report each 5 ms.
- Xbox One: ANNOUNCE about 500 ms after reset, ACK wait 2 s, keep-alive
  15 s, chunks of 58 bytes.
- XInput: the OUT endpoint must stay armed for rumble and LED packets.
- PS3: Linux's `hid-sony` quirk on report 0xF2.

These become unit tests with a fake clock.

### 9.3 Dual role on one chip

The native USB controller is the device (the console-facing port). The
host port is PIO. On the RP2040 that is PIO0 for the host and PIO1 for the
WS2812 chain, with DMA. On the RP2350 there are three PIO blocks, which
removes the contention.

### 9.4 Flash writes with two cores

A flash erase or program stops XIP, so no code may run from flash on
either core during the write. The embassy-rp flash driver runs the
operation from RAM, pauses core 1 by itself, and must be called from
core 0 (§10.5). Our plan: the `storage` service on core 1 serialises the
record and hands the bytes to core 0 through a queue; core 0 writes at
the end of a pipeline pass. The pause is one erase (about 45 ms for a
4 KB sector) and the programming of a few hundred bytes. The input report
stops for that time; today it also does, for eight sectors. A save
happens only when the user or a hotkey asks, never on a timer. During
the PS4/PS5 authentication window, we delay saves as today.

### 9.5 Pin debounce and the GPIO path

Reading all GPIOs in one register read, then per-pin debounce timestamps
on the changed bits only (today's method), costs a few microseconds. Keep
it. On the RP2350B the bank is 48 bits: use the two-register read.

## 10. The Rust stack

Versions were read from crates.io on 2026-10-18. The short form: the
device side is ready; the host side is young; nothing exists for console
protocols, so we write them.

### 10.1 Runtime and HAL

| Choice | Crate | Version | Why |
|---|---|---|---|
| HAL + async runtime | `embassy-rp`, `embassy-executor`, `embassy-sync`, `embassy-time` | 0.10 / 0.10 / 0.8 / 0.5 (2026-03) | RP2040 and RP2350 (Cortex-M33) in one HAL, PIO programs for WS2812, rotary encoders and PWM, ADC with DMA, multicore with `spawn_core1` and `pause_core1`, a flash driver that already handles the "run from RAM, pause the other core" dance. |
| Alternative | `rp2040-hal` 0.12, `rp235x-hal` 0.4 | 2026-02 | Only if we want RTIC or the RISC-V cores. We do not. |

Decision for the draft: embassy-rp. Core 0 runs a thread executor with
the input loop as one task that wakes each 1 ms (or on the USB IN
endpoint); core 1 runs a second executor for the services. The RISC-V
(Hazard3) cores of the RP2350 have no embassy support; we ignore them.

Open issue to watch: a lost timer alarm on the RP2350A with embassy-rp
0.10.0 (embassy issue 6528).

### 10.2 USB device

`embassy-usb` 0.6 (2026-03) can express everything the identities need:

- a device class of our choice with no IAD (XInput is class 0xFF, Xbox
  One is 0xFF/0x47/0xD0),
- several interfaces per device, each with raw class descriptors (the
  XInput 0x21 descriptor) and interrupt or bulk endpoints,
- several HID interfaces, each with a `RequestHandler` for GET_REPORT
  and SET_REPORT (the PS4 0xF0–0xF3 feature reports),
- a global `Handler` that receives every vendor and class control
  request the stack does not consume (XInput's security requests, the
  Xbox One vendor request 0x20, our control channel),
- string descriptors by index through the same handler (the 0xEE
  Microsoft OS 1.0 string),
- MS OS 2.0 descriptors and WebUSB (for the config identity),
- a device qualifier, and remote wake-up on `main` (unreleased).

Descriptors are built at run time, so the identity for this boot is a
plain `match`.

No Rust project emulates XInput, GIP, Switch Pro or the DualShock 4 on a
microcontroller. We write them from the wire facts (descriptors, report
layouts, timing rules) with captures from a GP2040-CE pad as the test
values.

### 10.3 USB host (the risk of §9.1)

Three ways, in order of preference for this plan:

1. **`rp-pio-usb-host` 0.1.0 (2026-08) + the embassy host stack.** Pure
   Rust, PIO programs from Pico-PIO-USB, implements the embassy host
   driver trait. Full and low speed, hubs. Needs one whole PIO block and
   a system clock of at least 96 MHz. It is two months old, has one
   author, and no shipped product uses it with an embassy-usb device on
   the native port at the same time. The embassy host stack itself moved
   from `embassy-usb-host` 0.1.0 (2026-05) into `embassy-usb` `main`,
   with a HID host class, a report descriptor parser, and a GIP (Xbox
   One) host class merged in 2026-04. We would pin a git revision until
   embassy-usb 0.7.
2. **FFI to Pico-PIO-USB and TinyUSB host (C).** What GP2040-CE uses. It
   is proven, it costs a C toolchain in the build and a polling shim, and
   it keeps the "host task on one core only" rule by construction.
3. **Swap the ports.** Native controller as host, PIO as device. Rejected:
   the console-facing port must be the reliable one.

The plan takes option 1 for the last phase's spike and keeps option 2 as
the fallback. Nothing before that phase depends on the choice, and by
then the embassy host stack will have had a release or two.

### 10.4 Config transport

- The bulk config identity: `postcard-rpc` (0.12 on crates.io targets
  embassy-usb 0.5; `main` has an embassy-usb 0.6 server). It gives
  request/response endpoints and publish/subscribe topics over a vendor
  bulk interface, with an 8-byte key that hashes the path and the
  schema, so a schema drift between pad and gamepadii is detected on the
  wire. Host clients exist for Linux, Windows and macOS (`nusb`, pure
  Rust, no libusb) and for the browser (WebUSB, WebAssembly).
- The EP0 transport: ours, small, in `pad-proto`, carrying the same
  postcard messages in 64-byte frames.
- No IP stack: embassy-usb has CDC-NCM but no RNDIS, and NCM is not
  dependable on Windows 10. This confirms the decision of §8.

### 10.5 Storage and codec

- `sequential-storage` 8 (2026-10): a key-value map over flash with wear
  levelling, CRC, power-fail safety, on `embedded-storage-async`. It
  replaces the hand-written two-slot design of §7.2 with less code and
  the same guarantees. Keys: one per config section, so a profile save
  rewrites one small record, not 27 KB.
- `postcard` 1.1 + `postcard-schema` 0.2 for the record payloads and the
  channel messages.
- `micropb` 0.6 (no_std, no alloc, proto2) for the one-time import of
  the GP2040-CE config (§7.3). It compiles `proto/config.proto` as is.
- embassy-rp `Flash`: erase and program run from RAM, pause core 1 by
  themselves, and must be called from core 0. So the `storage` service
  of §6.5 sends the bytes to core 0, which writes at the end of a
  pipeline pass. This inverts the direction described in §9.4; the
  effect is the same.

### 10.6 Peripherals

| Need | Crate | Status |
|---|---|---|
| WS2812 chain | `embassy_rp::pio_programs::ws2812` with DMA, `smart-leds` 0.4 | ready; colour order configurable |
| SSD1306 OLED | `ssd1306` 0.10 (async), `embedded-graphics` 0.8 | ready; the SH1106 variant needs a thin driver (a day) |
| ADC sticks | embassy-rp `Adc::read_many_multichannel` (DMA round-robin) | ready |
| PWM (buzzer, player LEDs, rumble) | embassy-rp `pwm` | ready |
| Rotary encoder | `pio_programs::rotary_encoder` | ready |
| PCF8575, ADS1115 | `pcf857x` 0.5, `ads1x1x` 0.3 | ready, out of scope now |
| ADS1256, ADS1219 | none | out of scope |

### 10.7 Cryptography

Only two identities need it, and both are optional for us:

- PS4 "keys" mode signs with RSA-2048 PSS. The key material is not
  public, and PS5 needs a dongle anyway. The pure Rust `rsa` crate is
  `no_std` with `alloc`; mbedTLS takes about 3.4 s for this on a Cortex
  M0+, and the Rust crate is expected to be slower. If we ever build it,
  it runs on core 1 with CRT and is measured first. Not in the plan.
- Xbox 360 XSM3 for the real console: 3DES, SHA-1 and a custom cipher,
  with an LGPL reference. The tier 3 entry stays optional; passthrough to
  a real 360 pad covers the console with no cryptography on the pad.

`sha2`, `hmac`, `aes` and `cmac` from RustCrypto are `no_std` and fine
for CRC-style and Switch 2 Pro needs later.

### 10.8 Tooling and tests

- `probe-rs` 0.32 (RP2040 and RP2350), `defmt` 1.2 with RTT, `panic-probe`.
- UF2: `elf2uf2-rs` 2.2 as the cargo runner, `picotool` 2.3.1 for
  loading and for the binary info; `rp-binary-info` embeds the metadata.
- `flip-link` for stack overflow protection on the RP2040; MSPLIM on the
  RP2350.
- Host tests: `cargo test` on the library crates, with property tests
  for SOCD and the pipeline; `insta` snapshots of report bytes.
- On-target tests: `embedded-test` 0.7 through probe-rs, for the flash,
  the PIO and the USB timing.
- Logs with no probe: the `Log` message of the control channel (§8.2),
  and `embassy-usb-logger` in the config identity.

### 10.9 Size and memory

No published numbers exist for an embassy-usb HID device. The expected
flash footprint for executor + USB + HID + defmt is tens of KB, against
1.2 MB today. RAM is the real budget: 264 KB on the RP2040 must hold the
USB buffers, the 100-LED frame, the 1 KB OLED buffer, the config
records, and the host stack. No `alloc` is needed for the plan; `rsa`
would be the only exception.

### 10.10 What we write ourselves

1. Every identity (XInput, HID, keyboard, Switch, PS3, PS4/PS5, Xbox
   One, later Switch Pro): descriptors, encoders, decoders, state
   machines.
2. The authentication relays for PS4/PS5 and Xbox One, on top of the
   embassy HID host and GIP host classes.
3. The pipeline, the lights composer, the screens: written from the
   design, with captures and console tests as the oracle.
4. The board file format and its `build.rs`.
5. The EP0 framing of the control channel; the config identity server
   on postcard-rpc.
6. The GP2040-CE config importer.
7. Possibly an SH1106 driver; possibly fixes in `rp-pio-usb-host`.

## 11. The plan

Each phase ends with the S16 as a daily pad for that phase's modes.

**Phase 0, the spike (2–3 weeks).** A Rust binary on the S16 with
embassy-rp and embassy-usb that reads the 16 buttons, enumerates as
XInput, sends reports at 1 kHz, and shows button presses on the LEDs
from core 1. Measure: loop time, report latency with a logic analyser on
one button and the USB line, binary size, RAM. Compare with the C++
firmware on the same pad. This confirms the stack of §10 or sends us to
rp-hal.

**Phase 1, the PC pad.** `pad-core` complete with tests against captures
from the C++ pad; XInput, HID and keyboard identities; profiles, hotkeys, SOCD,
D-pad modes, debounce; the config schema, the flash map storage, the
import from GP2040-CE; the control channel v2 over EP0 with `Status`,
`SetProfile`, `SetMode`, `Restart`, `Get/PutSection`; gamepadii talking
to it; the OLED main screen with the Haute42 layout and the status row;
LEDs with static colour, pressed colour, rainbow and chase; brightness
hotkeys. The S16 replaces the C++ fork on the user's desk.

**Phase 2, Switch and PS3, and the config identity.** The Pokken and
PS3 identities, and the PS4 identity without authentication; the config
identity with bulk endpoints and WebUSB descriptors; full backup and
restore in gamepadii; the OLED menu; the splash; the display saver; the
input history; the remaining LED effects and the LED profiles; the
on-board LED, the buzzer. Build (not test) the other five Haute42
configs; add the two ADC stick pairs for the analog models.

**Phase 3, extras.** Switch Pro; turbo, macros, focus mode, dual
directional, tilt; Pico and Pico 2 board files and the RP2350 build; the
WebUSB page. Each item is independent, so the order follows demand.

**Phase 4, authentication (low priority).** A spike first:
`rp-pio-usb-host` on a Pico with a DualShock 4 as the dongle,
enumerating it and reading feature report 0x03. Then the USB host port
(per §10's choice); dongle authentication for PS4/PS5; the Xbox One
identity with relay authentication; rumble and player LEDs from these
hosts; the keyboard host add-on on the same port. Test on a PS4 or PS5
and an Xbox with a dongle.

Phases 1 and 2 are a few months of part-time work. Phase 4 depends on the
host stack decision and on access to the consoles, and nothing waits for
it.

## 12. Glossary (new words for this design)

| Term | Meaning |
|---|---|
| identity | One USB device personality for one platform: the descriptors, the report format, the feedback format, the control requests. GP2040-CE calls it an input mode driver. |
| frame | The logical state of the pad after the pipeline, for one pass: buttons, D-pad, sticks, triggers, aux. |
| pin sample | The debounced state of every GPIO as one 64-bit mask. |
| pin map | One profile: the action of each GPIO. |
| stage | One step of the input pipeline. It changes a frame and nothing else. |
| intent | A small value a stage emits when the pad must do something outside the frame, for example load profile 3 or restart. |
| feedback | Data the host sends to the pad: rumble, player number, light bar colour. |
| snapshot | The frame plus the feedback plus the mode and the profile, published from core 0 to core 1. |
| service | A task on core 1 that consumes snapshots and drives an output: lights, screen, rumble, storage. GP2040-CE calls these add-ons too. |
| lights | The list of LEDs on the pad with their positions and types. One LED frame is the RGB value for each. |
| board file | The data file that describes one board: pins, peripherals, defaults, presets. It replaces `BoardConfig.h`. |
| record | One stored config section in the flash map: a key, the postcard bytes, a CRC. |
| section | One top-level part of the config (gamepad options, a profile, the lights, …). The channel reads and writes whole sections. |
| config identity | The USB identity the pad uses in the configuration boot mode: a vendor interface with bulk endpoints, no network. It replaces web-config. |
| oracle | The source of the expected result in a test. The console is the final oracle. A capture from a GP2040-CE pad is the next best one. The C++ source itself is a reference for quirks, not an oracle. |
| host port | The second USB-C port of the pad, driven by PIO, where a dongle or a controller for authentication is plugged in. |
| dongle | A USB device that answers a console's authentication challenge: a real controller or a product made for that. |
| tier | A group of identities with the same cost and the same hardware need (§5). |

Words from the gamepadii glossary keep their meaning here: control
channel, capability, profile, input mode, boot mode, BOOTSEL, UF2, fork,
stock, HELLO, STALL, RAM only, OLED, LED.

Words not to use: driver (say identity for USB, or HAL driver for a
peripheral), add-on (say stage or service), web-config (say config
identity, or configuration mode).

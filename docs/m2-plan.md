---
title: "M2 plan"
weight: 4
---

The plan for M2, **Configurable** ([roadmap](roadmap.md)). Draft,
2026-10-25, for the owner's review. Parts A to E, G and H are built
(2026-10-26).

## Where we are (2026-10-27)

- Merged and flashed on the S16: everything through round 12 (the
  Theme page rows, unsaved against the flash, the channel state in a
  static, turbo with Fn + key, the zen mode). Flashing from the PC works
  (`padctl`, `pad:flash`).
- To test on the S16: the Theme and unsaved steps (T1–T8, U1–U3) and
  the turbo and zen steps (Z1–Z17) in `m2-rounds.md`.
- Left for the exit test: (1) gamepadii against the S16 over the
  channel (read, change a profile, save; the owner to OK gamepadii
  using the S16 for this); (3) the power-cut loop (pull the cable
  during saves); the Windows checks (part C checklist). The vpad tests ran
  on 2026-10-27, all seven pass with nothing skipped: xpad, hid-generic,
  HORI, keyboard, learn, and the channel on the XInput and HID
  identities (sysfs, BOS, MS OS 2.0, Hello, a profile written and saved
  over the vendor interface).
- Open: the turbo rate's menu page; the OLED display-off command for
  zen "off"; the Xbox mode when a host needs it; the user layer's key
  table; the owner's S16 keeps a saved Fn hold of 5000 ms.

## Goal and exit test

The S16 keeps its settings in flash, has several profiles, and can be
changed in two ways: on the pad (the Fn key and the system layer) and
from gamepadii (the EP0 channel).

Exit test, on the S16:

1. gamepadii reads the config, changes a profile, and saves it. The pad
   uses the change without a restart (or says that it needs one).
2. The system layer on the pad: switch profile, cycle SOCD, pick an
   input mode, save. The OLED shows each change.
3. A power cut during a save keeps the last good config. Tested by
   pulling the cable during saves, in a loop, and in host tests with a
   flash that fails at each step.

## What M2 builds

| # | Part | Where | Depends on |
|---|---|---|---|
| A | **Done (2026-10-26)**, see [§7.1](design/configuration.md#71-schema). The config schema: global settings, up to 16 profiles, the RAM-only game slot, `schema_version`. CBOR with `minicbor`, fixed field indexes, `heapless` limits. A profile becomes the `PinMap` and `Settings` that the pipeline runs. The compiled M1 profile becomes the factory default. | `crates/pad-config` (new) | – |
| B | **Done** (2026-10-26, [below](#part-b-storage-done)). Storage: `sequential-storage` over the last 64 KB of flash, one key per section. Core 1 encodes, core 0 writes at the end of a pass (design §9.4). Host tests with a mock flash that fails at every write and erase step. | `crates/pad-store`, `pad-rp/src/storage.rs` | – (keys and bytes only) |
| C | **Done** (2026-10-26, [below](#part-c-the-control-channel-done); host tests and the virtual pad only). The channel (design §8.10, §8.11): `crates/pad-proto` (the constants, the framing and its 64-byte packets, the messages, the error codes, the session and retry state machines, the CDDL file and the golden fixtures), and the firmware side: the vendor interface with pushed events in the PC identities, EP0 for the direct reads and the console identities, every message of §8.10, the shift layer's system actions. | `crates/pad-proto` (new), `pad-rp/src/front.rs`, `channel.rs`, `link.rs` | A; the joint session |
| D | **Done** (2026-10-26, [below](#part-d-profiles-at-run-time-done); host tests only). Profiles at run time: load at boot, switch between passes (no restart), and an empty or broken storage means the factory default. The profile's optional mode, read only at plug-in, and the pending mode (design §7.4). | `pad-rp` | A, B |
| E | **Done** (2026-10-26, [below](#part-e-the-fn-key-and-the-system-layer-done); host tests only). The Fn key: a tap-hold engine (pure, in `pad-core`), the system layer with the neutral report, the quick functions, the input mode picker, the save key, "apply now" for a pending mode, the unsaved-changes prompt on a profile switch (the OLED asks: "unsaved changes: A2 save · switch again to discard"; owner, 2026-10-26). The OLED draws the layer: each key's function as its label (the which-key view). | `pad-core`, `pad-screen`, `pad-rp` | A, D |
| H | **Done (2026-10-26)**, see [§7.1](design/configuration.md#71-schema). The LED theme in the schema (no effects yet): a profile points to a built-in effect or a custom preset; custom presets are their own sections (up to 16, a colour per key, an effect and its speed); the global LED setting is "From profile", a built-in, or a custom one. M3 builds the effects. | `pad-config`, `pad-proto` | A, C |
| G | **Done** (2026-10-26, [below](#part-g-the-small-menu-done); host tests only). A small OLED menu, opened with A1 in the system layer: theme (the picker line: the whole screen is the live preview, the history line shows "◀ Tiny8 2/8 ▶ A1 keep"), default input mode, LEDs (one entry with two axes: Left/Right the LED effect, Up/Down the brightness; the LEDs themselves are the live preview, and the picker line shows both, "◀ Static ▶ ▲▼ 60% A1 keep"; M2 has only the current effect, M3 adds the others), BOOTSEL (with a confirmation). The same picker line for each entry. M4 adds the rest of the menu. | `pad-screen`, `pad-rp` | A, E |
| F | The gamepadii backend for the new firmware, next to the `gp2040` one. | gamepadii (its agents) | C |

The settings that the M1 rounds asked for go into the schema: the
screen theme (Modern B by default; the Tiny8 build becomes a setting),
the inverted bar, the sidebar style, the LED brightness, the boot keys.

## Order

1. **The joint session with gamepadii** (before C). Agree the M2
   message set, the field indexes and the error format, and fix the
   fixtures. One session, both agents, the owner decides the open
   points. Output: `pad-proto` types and fixtures that both repositories
   test against.
2. **Wave 1, host only, in parallel:** A, then B on top of it; C after
   the session. No hardware.
3. **Wave 2, firmware:** D and the firmware side of C, then E. Hardware
   round 8 (storage and profiles) and round 9 (the system layer).
4. **Wave 3:** F in gamepadii, then the exit test together.

Every hardware round takes the S16 through the hardware lease: message
gamepadii before a flash, and put the fork back after (from the full
backup, `~/.local/share/picopadii/backups/`), unless the owner keeps
the new firmware on it.

## Notes from part A (2026-10-26)

- **Key maps are laid over the model's defaults, key by key**, with
  explicit "none" entries. A record from an older firmware or for
  another model then still works: a key it does not name keeps its
  default. A `Put` stages a whole section; the overlay applies when the
  section is resolved.
- **The schema version** is in each record. Decode does not refuse a
  higher one (unknown fields are skipped); a save over a record from a
  newer firmware is refused unless forced (§8.7, rule 5). Part B and D
  build that check.
- **Turbo** moved into M2 (owner, 2026-10-26; built in round 12): the
  engine in `pad-core`, the profile's turbo keys (field 11), the global
  rate (field 13), Fn + key toggles, the turbo marks on the key map, and
  the zen mode on a Fn tap ([§7.4](design/configuration.md), "As built
  (round 12)").
- **The factory defaults** are written for the COSMOX board in
  `pad-config`'s `factory.rs`. They move into the board files when a
  second board comes (M4).
- The limits: Fn hold 0.5–10 s, LED brightness in percent (default 37),
  a slot with no meta is unnamed and enabled.

## Notes from part B (2026-10-26)

- A save of up to about 200 ms is accepted: the firmware does it in
  steps and runs the input between them, so the input waits one erase
  (about 45 ms) at most. Round 8 measures it.
- Wave 2 resets the input ticker after a flash step, so the loop does
  not run the missed passes back to back.
- Storage key `0xFFFE` is for the `storage-test` build only; the schema
  never uses it (pad-config keys are `0x01`–`0x3F` since part H).
- The RP2350 region assumes 4 MB of flash; detection of the real size
  waits for the RP2350 on hardware (M5).

## Notes from part H (2026-10-26)

- Schema only: the codes, the preset sections, the profile and global
  fields, `resolve_leds` and the cross-section check. The lights in
  `pad-rp` are unchanged (M3 builds the effects); until then the
  firmware runs `Pressed` for any choice (`LedEffect::implemented`).
- Field indexes: the profile's `leds` is **10**; **9 is now the profile's input mode (part D); it was kept for the
  profile's input mode** (part D). The global record gets 11 (`leds`)
  and 12 (`led_fallback`).
- Storage keys `0x30`–`0x3F` for the 16 presets; channel section
  `[6, n]`; error 216 `NoPreset`. Old pad-proto fixtures are unchanged
  (new ones added); pad-config's factory global fixture gained the two
  fields, and its old bytes are kept as a fixture that still decodes.
- Decided with gamepadii's review of pad-proto (2026-10-26, see
  [§8.10 as built](design/control-channel.md#as-built-m2-part-c-host-side-cratespad-proto-2026-10-26)):
  `ClearLedPreset { slot }` (message 19), the direct read
  `ListLedPresets { first }` (message 20, paged like `ListProfiles`:
  slot, name, hash), `Hello`'s `led_preset_count` (16), and capability
  13. For the firmware side: `Apply` refuses a config that names an
  empty preset slot (216, `check_presets` over the staged and live
  sections), and `ClearLedPreset` refuses a slot that a field names.

## Decisions for the owner

1. **The Fn key on the S16** (updated 2026-10-25). "Fn key" is only
   the design's name for a role; no key is printed "Fn". The S16 has a
   key printed **Turbo** on the plate. GP2040-CE reads it on GPIO 14
   (`GPIO_PIN_14 = BUTTON_PRESS_TURBO`), but its S16 screen layout does
   not draw it, and our board file has no GPIO 14 input: the firmware
   never sets a pull-up on it or reads it. That is why the M0 round
   ("20 of 20") and the learn wizard did not find it. Done: GPIO 14 is
   in the board file as `turbo` (input 20), and in the S16 model as a
   small key in the top row with Capture, Home, Back and Start, at
   the left end above Left (owner; no LED, not a common key). To do in the next round: confirm it on the S16 (learn mode,
   [M2 rounds](m2-rounds.md#round-8-the-turbo-key-and-the-fn-layer)).
   Then the turbo key is the Fn key, as §7.4 says. If it is not on
   GPIO 14, the fallback is S1 + S2 held for 1 s (§7.4).
2. **The theme in M2** (decided 2026-10-26, changed the same day): a
   global setting, set from gamepadii and in the small OLED menu
   (part G). No quick function by default: a
   theme changes rarely. `QuickFn::ThemeCycle` stays in the schema, so a
   user can put it on a key with gamepadii. The full OLED menu (M4) also
   sets it.
3. **Save key** (decided 2026-10-26): changes on the pad are RAM only
   until the save key (A2 in the layer). Until then the status bar
   shows an **unsaved icon**, not text: an 8 × 8 floppy disk (owner,
   2026-10-26), drawn for every theme and the icon sidebar.

## Latency check for the channel

The channel must not move the input timing. A hardware round with the
`measure` build checks it: the latency (M0 mean about 0.65 ms) and the
pass time with no host on the channel, then with a host that reads
`Status` 1000 times a second, then with the TUI's event stream. The
result must stay within the M0 numbers. A `Save` is the only accepted
pause (one erase at a time, about 45 ms), and only when the user asks.

## Risks

- **The flash write stops the input.** An erase stops both cores for
  about 45 ms. A save happens only when the user asks, so a report
  pause of that length is accepted. Measure it in round 8 (the measure
  build times the gap).
- **`sequential-storage` may erase during a write** (when a page is
  full). The host tests counted it: up to 4 erases in one save, when
  cold profiles are copied forward (configuration §7.2). The firmware
  yields to the input loop between flash steps, so the input stops for
  one erase at a time; the save itself takes up to about 200 ms.
- **A fifth interface in the XInput identity** (design §8.11): the
  channel's vendor interface. Windows and Linux must pass again with
  it. Fallback: a build option, and EP0 for that identity.
  *Happened (2026-10-27):* Windows refused it (Code 10). XInput is the
  four interfaces only, the channel on EP0, the serial number the
  passive mark `PADP` ([m2-rounds](m2-rounds.md#windows-checks-2026-10-27)).
- **The fork item that gated M2.** The roadmap says M2 waits for fork
  item 1 (config sections over the fork's channel), so gamepadii can
  pull the user's profiles before the switch. The S16 runs fork
  channel v1.16; confirm with gamepadii that item 1 has shipped.
- **RAM.** Only the active profile and the globals are decoded in RAM
  (about 2 KB); the others stay in flash. The M1 build uses 16 KB of
  264 KB.

## Part B: storage (done)

Built 2026-10-26, on host tests only (no hardware round yet):

- `crates/pad-store`: `Store::open` (formats a region that is not ours:
  blank, the GP2040-CE config, another layout version), `load`,
  `store`, `remove`, `format`. Keys are `u16`, values at most 1 KB; it
  does not know the schema. The region, its layout and the test results
  are in configuration §7.2.
- `pad-rp`: the `STORAGE` region in both memory layouts (the image ends
  below it; the linker and a build-time check in `storage.rs` hold the
  layout and `pad-store` to the same range), and `src/storage.rs`: the
  embassy-rp flash one step per call with a yield between steps, the
  one-save hand-off slot, and the core 0 task that saves.
- The `storage-test` build (UF2 `pad-rp-rp2040-m1-storage-test.uf2`):
  opens the storage at boot (the first boot over GP2040-CE formats it),
  and S2 + A2 held for 1 s saves a counter. The profile bar shows the
  counter read back from the flash and the save's time (`#3 4ms`), and
  the unsaved mark while the save runs. With a probe, the log has the
  longest flash step. Not flashed yet: the S16 is lent.

For wave 2 (D):

- Spawn the storage task in every build, open the store at boot, and
  give core 1 `request_save`. The test key `0xFFFE` stays reserved.
- After a save, reset the input task's ticker: after a 45 ms erase the
  embassy `Ticker` runs the missed passes back to back.
- Round 8 measures, with the `storage-test` and `measure` builds: the
  first-boot format time, the longest flash step (the input pause), and
  the report gap during a save.

The first two are done in part D.

## Part C: the control channel (done)

The host side (`crates/pad-proto`) and the firmware side, built
2026-10-26 on host tests and the virtual pad (the S16 is lent; the next
round tries it). Details in control channel
[§8.10](design/control-channel.md#as-built-m2-part-c-firmware-pad-rp-2026-10-26)
("As built (M2 part C, firmware)") and §8.11.

- **USB:** the vendor interface (`0xFF`/`0x70`/`0x02`, interrupt IN and
  OUT, 64 bytes, 1 ms) in HID and keyboard (interface 1 of two); MS OS
  2.0 (BOS, vendor code `0x71`) binds WinUSB to it only. Nothing for
  XInput (since 2026-10-27: the capture's four interfaces, the serial
  mark `PADP`; it was interface 4 of five, which Windows refused), the
  Switch and learn. The channel's EP0 requests in every identity but
  learn. The `no-channel-interface` feature builds HID and keyboard
  without it (the channel on EP0 only).
- **Firmware:** `front.rs` (the USB side: copies only), `channel.rs`
  (core 1: the work), `link.rs` (the shared state, the vendor tasks, the
  edge queue). Every message of §8.10, the reply cache, transactions,
  the overlay for other slots and the LED presets, the game slot, the
  tokens (`302`, `305`, `307`), the restarts through part E's hand-off,
  the event ring (64) with input edges and config events, pushed on the
  vendor interface.
- **Shift layer system actions** (open in part E): SOCD cycle, D-pad
  cycle, brightness up and down, LED effect cycle, profile next and
  previous. pad-config codes 4–10; run on core 1.
- **Core 0:** one compare per input pass; on a pass whose pins changed,
  a copy into the edge queue.
- **Sizes** (RP2040, release, default build): flash 171 272 → 261 192
  bytes (+89 920); static RAM 30 744 → 60 176 bytes (+29 432). See §8.10
  for what takes it.
- **Tests:** 23 channel host tests (`host-tests/tests/channel.rs`), the
  descriptor fixtures (`pad-identity/tests/channel.rs`), and the virtual
  pad's `channel_xinput` and `channel_hid` (`tools/vpad/README.md`).
- **Open:**
  - The overlay (writes to other slots and to the LED presets, not
    saved yet) is lost in a restart into another mode: the hand-off
    carries only the RAM config's unsaved parts. A host saves first.
  - The vendor outbox holds one reply: a host that sends a second
    request without reading the IN endpoint loses the first reply to
    the cache (its retry gets it).
  - A host's write to the active profile while the game slot runs
    changes the stored profile, not the game slot; the game slot keeps
    running.
  - Flash +90 KB: most of it is minicbor's derived code for the 56
    messages. Fine on 2 MB; a hand-written decoder for the requests
    would save some if the RP2040's flash ever gets tight.

**The hardware checklist** (next round, with the S16):

1. Windows: the XInput identity with five interfaces. Device Manager
   shows the Xbox 360 controller (xusb22) and a WinUSB device for
   interface 4; the controller works in a game (XInput test). gamepadii
   (or a WinUSB test) opens the interface by the GUID and gets `Hello`.
   *Failed (2026-10-27, Code 10).* Now: the four-interface XInput works
   as the Xbox 360 controller in a game; no channel on Windows in
   XInput.
2. Windows: the HID and keyboard identities, the same (HID plus WinUSB).
3. Linux: xpad binds interface 0 only; the pad works in evtest. In
   XInput (four interfaces since 2026-10-27) the serial reads `PADP`
   and gamepadii talks on EP0; in HID it talks to interface 1 and sees
   input events pushed.
4. Linux: `Status` on EP0 with nothing claimed (waybar's path).
5. The Switch (1, and 2 if at hand): the HORI identity is unchanged (no
   fifth interface, no BOS); the pad works in a game.
6. The shift layer: each system action on the S16; a profile switch
   with unsaved changes shows the message and does not switch.
7. A save from gamepadii while playing: no missed press (the input
   history), and the OLED shows the new profile.
8. `SetMode` and `Restart` from gamepadii: the pad comes back in the
   mode asked; `FactoryReset` with the token formats and reboots.

## Part D: profiles at run time (done)

Built 2026-10-26, on host tests only (the S16 is lent). Details in
configuration [§7.2](design/configuration.md#72-codec-and-storage) ("At
boot and at run time") and [§7.4](design/configuration.md#74-hotkeys-and-the-fn-key)
("As built", "Profile switch").

- **Schema:** the profile's optional input mode is field 9 of
  `ProfileRecord` (`Profile::mode`). Unset is not encoded, so the
  factory fixtures and the profile hash are unchanged; a new fixture
  (`profile-mode-switch-s16.cbor`) has a profile with a mode. pad-proto
  carries sections as bytes, so its CDDL and fixtures did not change.
- **Boot** (`pad-rp/src/config.rs`, pure, host-tested): every build
  opens the store, loads the global section and the default profile's
  meta and content; missing or broken sections are the factory default,
  logged, never a panic. The mode at plug-in: a boot key held, then the
  starting profile's mode, then the global default. The compiled M1
  constants in `profile.rs` stay as the reference that pad-config's
  factory default must equal (host tests).
- **Run time:** the input task holds the active `PinMap` and `Settings`
  (SOCD adapted to the host). Core 1's config service
  (`config_service.rs`) owns the RAM config; `request_profile(slot)`
  reads the slot (core 0 reads the flash, core 1 decodes), and the input
  task swaps the pin map and settings between two passes, keeping the
  pipeline's state. No USB restart: a profile mode that is not the
  running one is the snapshot's `pending_mode` flag.
- **Saving:** the storage task runs in every build; `request_save(force)`
  encodes the changed sections on core 1 and hands them to core 0 one
  at a time. A record from a newer firmware is not saved over unless
  forced. The snapshot has `config_gen` and `unsaved`. The input task
  resets its ticker after each flash step.
- **Sizes** (RP2040, release, default build): flash 78 272 → 127 380
  bytes (+49 108: `sequential-storage` about 18 KB, the schema's decode,
  resolve and encode the rest); static RAM 15 832 → 27 540 bytes
  (+11 708: the store and its 1 KB buffers, the request slot, the config
  service, the boot state kept in the main task's future). 264 KB of
  RAM and about 1.9 MB of flash are available.
- **Not yet:** nothing calls `request_profile` or `request_save` until
  the system layer (E) and the channel (C). Round 8 also checks: a boot
  with each kind of storage (blank, GP2040-CE, ours), and the boot time.

## Part E: the Fn key and the system layer (done)

Built 2026-10-26, on host tests only (the S16 is lent; round 9 tries
it). Details in configuration [§7.4](design/configuration.md#74-hotkeys-and-the-fn-key)
("As built (M2 part E)") and screen [§6.8.3](design/screen.md#683-the-system-layer-and-the-status-marks).

- **Model data:** `fn_key` in the model file (`fn_key = "turbo"` on the
  S16; none on the S13, which uses the S1 + S2 combo held 1 s).
- **Engine:** `pad_core::SystemKeys` (pure; 16 tests, timing edges and
  random sequences): long hold alone, Fn + S2, the shift layer, the tap
  (Turbo: data only, nothing visible), the combo, the neutral report,
  no key leaks on close or through a restart.
- **The layer:** `pad-rp/src/layer.rs` (pure; host tests): the fixed
  keys, the quick functions, the picker, the prompt, the labels.
  `config_service.rs` runs it on core 1 and carries out the outcome.
- **The input mode:** a watchdog reset with a RAM hand-off
  (`restart.rs`, `handoff.rs`, the `.handoff` NOLOAD region after the
  crash record): embassy-usb 0.6 cannot build its device again in
  place. The hand-off carries the mode, the slot and the unsaved
  sections; a power cut clears it.
- **Screen:** the which-key view, banners, text pages, the unsaved and
  pending icons (`pad-screen`'s `system.rs`, `icons.rs`); every shipping
  theme is in the firmware, chosen by the global setting (the
  `theme-tiny8` feature and UF2 are gone).
- **Sizes** (RP2040, release, default build, `arm-none-eabi-size`):
  flash 130 860 → 163 012 bytes (+32 152: the six more themes about
  10.7 KB, the layer, the which-key view, the hand-off and the engine
  the rest); static RAM 27 084 → 30 704 bytes (+3 620: the larger task
  futures and the layer view).
- **Open:** the shift layer cannot do system actions (SOCD, LEDs): the
  schema's key actions have no code for them, and adding one changes
  pad-proto's CDDL (done in part C). No turbo engine, so the S16's Fn tap does nothing.
  The Fn key on GPIO 14 is not confirmed on the S16 yet.

## Part G: the small menu (done)

Built 2026-10-26, on host tests only (the S16 is lent; the next round
tries it, [M2 rounds](m2-rounds.md#round-8-the-turbo-key-and-the-fn-layer),
G1–G11). Details in configuration [§7.4](design/configuration.md#74-hotkeys-and-the-fn-key)
("As built (M2 part G)") and screen [§6.8.3](design/screen.md#683-the-system-layer-and-the-status-marks).

- **The logic:** `pad-rp/src/menu.rs` (pure; host tests in
  `host-tests/tests/menu.rs`): the list, the four entries, the preview
  until A1, the BOOTSEL hold. `layer.rs` changes only at the A1 hook:
  the menu's state in the layer, its page's keys, and a `bootsel`
  outcome.
- **The screens:** `pad-screen`'s `menu.rs`: the list, the picker line
  (over the main screen, `MainScreen::draw_picker`, or under a text
  page), and the hold bar. Tests: every page fits in every shipping
  theme, on the S16 and the S13, with the bar normal and inverted.
  Previews: `overview-menu.png`, `overview-menu-pages.png`.
- **LED effects:** the entry offers only what the lights run ("From
  profile" and `Pressed` in M2); M3's effects join by themselves
  (`LedEffect::implemented`). A setting from gamepadii that the lights
  cannot show yet stays a choice, marked `M3`.
- **Core 0:** unchanged. The service on core 1 reads A1 from the
  snapshot each 20 ms, only while A1 is held on the BOOTSEL page. The
  BOOTSEL call moved to `restart.rs` (core 0's hotkey and the menu share
  it).
- **Sizes** (RP2040, release, default build, `arm-none-eabi-size`):
  flash 163 012 → 170 908 bytes (+7 896: the list, the picker line
  and its pages, the menu logic); static RAM 30 704 → 30 744 bytes
  (+40: the menu state in the layer and its view).
- **Open:** the list frames the selected line (the history's held
  mark); the round decides if it reads well, or an inverted line is
  wanted. The default mode entry does not re-enumerate (the layer's
  picker does).

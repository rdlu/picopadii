---
title: "Roadmap"
weight: 3
---

Status: decided (2026-10-18). This file gives the overview. The work items
are GitHub milestones and issues on
[rdlu/picopadii](https://github.com/rdlu/picopadii/milestones). The design
is in [the design](design/_index.md); this file replaces its old §11 phase plan.

## 1. Rules

- Each milestone ends with the S16 doing something new on the user's desk.
- Each milestone has an exit test. A milestone is done only when its exit
  test passes on hardware.
- Only M2 waits for the C++ fork: it needs fork item 1 (config sections
  over the channel, [the fork assessment](fork-assessment.md) §2). The
  other milestones do not wait for the fork.

## 2. Hardware

- The development board is a Pico (RP2040, the same chip as the S16), with
  buttons on its GPIOs and an SWD debug probe.
- The S16 has no SWD. It gets UF2 builds only, through BOOTSEL.
- A Pico 2 (RP2350) gets a build-only check from M0, so that the RP2350
  build does not rot. Tests on it start in M7 (Extras).
- There is no logic analyser and, for now, no spare board. The M0 spike
  uses the synthetic latency tests of [design §9.6](design/hard-parts.md#96-measuring-input-latency):
  self-timing, injected presses, and report rate and jitter with usbmon.
  An external tester on a spare Pico comes before a public announcement.

## 3. Milestones

| # | Name | Content | Exit test |
|---|---|---|---|
| M0 | Spike | Cargo workspace skeleton. embassy-rp and embassy-usb on a Pico. XInput enumerates and sends reports at 1 kHz. Core 1 drives the WS2812 chain from the snapshot, and an OLED smoke test (the I2C pins, SSD1306 or SH1106). The same binary runs as UF2 on the S16. The smallest XInput descriptors that work on Linux and Windows ([spike page](spike-m0.md)). | The S16 works as XInput on Linux and Windows. Loop time, binary size, RAM and latency are recorded against the C++ firmware. Decision: go or no-go for embassy. **Done 2026-10-25: go** ([decisions](decisions.md)). |
| M1 | Daily PC pad, and the Switch | `pad-core` (map, SOCD, D-pad modes, debounce, 4-way, invert). XInput, HID (DInput) and keyboard identities, and the Switch (HORI) identity, with capture tests. `pad-boards` with the COSMOX board file, the board/model split ([design §6.7](design/boards-and-models.md)) and `build.rs` validation. The learn identity and the learn wizard; the S16 model file, `measured`. The S13 model file, `unverified`, tested on the Pico with some pins not wired. A config compiled into the build. Boot-button mode selection. The BOOTSEL hotkey. A basic OLED status screen: the input mode, the profile, the pressed keys drawn from the model file (the learn wizard uses it too). | The S16 is the user's daily PC pad on picopadii. The HORI identity works on the Switch 1; the Switch 2 test says if it is enough there. |
| M2 | Configurable | `pad-config` schema and `sequential-storage`. Profiles and hotkeys (intents). The Fn key and the system layer of [design §7.4](design/configuration.md#74-hotkeys-and-the-fn-key): Fn + Start, the quick functions with their OLED labels, the input mode picker, the save key. A small OLED menu: theme (with the picker line), default input mode, LEDs (Left/Right the effect, Up/Down the brightness), BOOTSEL (added 2026-10-26). `pad-proto` EP0 framing with `Hello`, `Status`, `SetProfile`, `SetMode`, `Restart`, `GetSection`, `PutSection`, `Commit`. The gamepadii backend for v2. No GP2040-CE import: profiles move through the gamepadii library (see §6). | [Plan](m2-plan.md). gamepadii reads, changes and saves the S16 config. A power cut during a save keeps the last good config. **Done 2026-10-27** ([rounds](m2-rounds.md)). |
| M3 | Feedback | `pad-screen` polished main screen (Haute42 layout, status row). `pad-lights` with static, pressed, rainbow and chase, in the LED entry of the M2 menu. LED themes per profile ("From profile" in the menu), custom presets from gamepadii (a colour per key), built-in presets inspired by console colours (the SNES face buttons, the PlayStation symbols; neutral names, no trademarks), and a ripple effect: a press spreads to the keys around it, by distance from the model's key positions. Turbo keys blink their LED at the turbo rate while held (the S16's own Turbo key has no LED). Rumble as light (the pads have no motor): while the host asks for rumble, the LEDs blink to off or switch to another colour or effect than the current one, its strength from the rumble level; an option per profile. Brightness hotkeys. | [Plan](m3-plan.md), [rounds](m3-rounds.md). **Done 2026-10-30** (full gates pass on d0fb929; every hardware step passes). The old Phase 1 is complete. The C++ fork leaves the S16. |
| M4 | Switch Pro, Switch 2 Pro, and the config identity | XInput++ (owner, 2026-10-27; [decisions](decisions.md)): XInput with the control channel on Windows, under our own USB ID; the plain mode is renamed Xbox. The Switch Pro identity (Switch 1; moved from M5, owner 2026-10-27): the handshake, the device info and SPI calibration replies, the report modes, motion as zeros; HD rumble shown as light (the M3 rumble effect), the player lights. Reference captures from the owner's 8BitDo Pro, Pro 2, Pro 3 and Ultimate in Switch mode (all work on the console). Nintendo's USB IDs (057e:2009), borrowed like the Xbox ones. The Switch 2 Pro identity: the C button, GL/GR, wake, the Pro prompts (the owner wants it, 2026-10-25; HORI already works on the Switch 2). The config identity (bulk, WebUSB, MS OS 2.0) with the shared framing of [design §8.2](design/control-channel.md). Full backup and restore. The rest of the OLED menu (the theme picker is in M2: the whole main screen is the live preview in the selected theme, and the history line becomes the picker line, "◀ Tiny8 2/8 ▶ A1 keep"; Left/Right change, A1 keeps, S1 goes back; kept with the save key), the splash, the display saver, the input history. The other LED effects and the LED profiles. The buzzer and the on-board LED. Build the other five Haute42 boards, with the ADC sticks, and the other models of the six GP2040-CE Haute42 configs as `unverified` model files. Pill-shaped keys in the model format and on the OLED (the Haute42 Emotion-17: two large pills in the centre and pill L3/R3; its extra top key moves to the centre; a dedicated Fn key at the top left, with Turbo next to it). | [Plan](m4-plan.md) (draft). The Switch Pro identity works on the Switch with rumble shown as light; the Switch 2 Pro identity works on the Switch 2. |
| M5 | Documentation | Owner, 2026-10-30: the full documentation, in three parts, as sections of the Hugo site (`site/`). **Guide** (players): set-up, the boot keys, the menu, profiles, the modes for each console and PC, the LEDs, common problems. **Advanced** (power users): profile files, padctl, the game slot, key colours and custom presets, backup and restore, the console details. **Developers** (developers and hackers): the design pages (they move under this section), the protocol and field references, build and flash, a new board or model, the virtual pad, the hardware rounds. The guides describe the pad on its own: the keys, the menu and padctl, with no need for gamepadii (owner, 2026-10-30). gamepadii's own documentation links to these guides; they mention gamepadii only as an option. From M6 on, a milestone is done only when the guides cover its features. | The three sections exist and cover every feature of M1 to M4; the owner reads them. |
| M6 | Console authentication through relays | Owner, 2026-10-30 (was parked since 2026-10-25). The wire protocols are in [console authentication](design/console-auth.md) (§5.3, from a reading of GP2040-CE; every value to check). The USB host port on PIO (`rp-pio-usb-host`), owned by one embassy task, is the main risk (design §9.1, §10); every relay needs it. The order (owner, 2026-10-30): the PS3 first (no signer and no host port, so it can come before the host port); then the Xbox 360 (the owner gets a console with wired pads: the relay to a wired 360 pad, and the local XSM3 responder from the separate `xsm3` crate); then the PS4 (the owner buys a DualShock 4); then the Xbox One / Series (relay only); the PS5 last. The PS4 and Xbox One identities and the PS3 identity come with them. Each protocol is a state machine with no USB calls, tested on the host with captures. Captures before the code: a licensed PS4 stick, a wired 360 pad, an Xbox One controller (on a console and on Windows). Open owner decisions: the PS4 key material (where it lives, who can read it), the XSM3 keys before publication, the Xbox One USB identity, the PS5 "general" identity (low confidence). The PlayStation test is on a PS4 with the owner's DualShock 4 (owner, 2026-10-30): first the identity with no signer (about 8 minutes of play), then the DS4 as the relay signer (unproven: GP2040-CE lists it as not supported; the console decides), then the local signer with the DS4's keys if the relay fails. The relay logs the exchange, so it also gives the PS4 captures. The PS5 is low priority and comes last (later, with a Mayflash MagicBoots S5). The Xbox 360 test uses a wired 360 controller. | [Rounds](m6-rounds.md). Each relay works on its console with a licensed dongle on the host port; the guides cover it. |
| M7 | Extras | (Was M5, then M6 until 2026-10-30.) A per-profile look on the OLED (low priority, owner 2026-10-26; new optional profile fields and sections, so no schema change before): the OLED theme; the game's own action names, per logical button, not per key (for example "LP", "RK"; in Celeste, Jump on two buttons and Dash on two others): the input history shows the action whatever key or button gave it ("Dash+Jump"), and a full-screen map view labels each key through its mapping; a game icon (16×16, 1 bit, in the profile bar) and a splash (128×64, 1 bit, about 1 KB, shown on a profile switch), converted from an image by gamepadii. The user brings the images; gamepadii ships no game logos. Macros, focus mode, dual directional, tilt. Pico and Pico 2 board files. The RP2350 build on hardware. The WebUSB page moved to M6 (owner, 2026-10-27). **"Fun", micro games** (owner, 2026-11-03; low priority): the Konami code on the About page unlocks a "Fun" entry in the menu, saved (a new global field: a wire change). Four original games for this pad: a reaction test (the time in ms), light chase (a key lights; press it before it goes dark), pattern memory (repeat a growing pattern of lit keys) and a runner on the OLED. High scores in RAM only. No copies of known games. While a game runs, the host gets the neutral report. | Each item has its own test. The order follows demand. |
| M8 | The WebUSB page | Owner, 2026-10-27 (was M6, then M7 until 2026-10-30) ([proposal](decisions.md)). A static page on gamepadii.dlu.one talks to the pad through WebUSB, with `pad-proto` compiled to WebAssembly. It uses the existing channel and works while the user plays. The firmware adds only the WebUSB BOS capability; the pad serves nothing and has no network stack. | The page reads, changes and saves the S16 config in Chrome on Linux and Windows, in HID mode and in Xbox or XInput++ mode. |
| M9 | Kiosk, tournament, transparent and lockdown modes | Owner, 2026-10-27 (was M6, then M7, then M8 until 2026-10-30); the details are to be defined with the owner. Two channel levels, which the other two modes can use: *transparent* (no communication: the pad has no vendor interface and answers no channel request on EP0, so a host sees only the identity, as a real controller) and *lockdown* (read only: Hello, Status and the reads answer; every write, SetMode, Restart and FactoryReset is refused). A way back is needed for both (a key combo at plug-in, or the menu). Proposal for the other two: *kiosk* locks the pad for a shared or public pad: no menu, no quick settings, no profile switch, no writes from the PC without an unlock (a key combo or a PIN from gamepadii); the screen shows only what the owner chooses. *Tournament* gives a player no extra advantage: turbo and any other aid locked off, Home/Guide and Capture off or held-only, a fixed SOCD (rule-set presets), no accidental menu, a clear mark on the screen. It uses lockdown: the channel stays read only, so organizers and referees can read and check the config before the event and live during a match (a gamepadii check against the rule set). The firmware must be checked too. A hash that the firmware reports can be faked by a changed firmware, so the strong check reads the flash from outside: in BOOTSEL the RP2040 boot ROM (which cannot be changed) reads the image, and the hash is compared with the published release (needs reproducible builds and published hashes). On the RP2350, a signed image and secure boot give a real proof. Releases (owner, 2026-10-27): each release is a git tag on the public forge, with its UF2, the UF2's SHA-256 and the commit, signed with the owner's PGP key, in a public list. An *Info* page in the menu shows the version, the tag and the short commit and image hash, and the channel reports the same: an organizer reads them from the pad and compares them with the list (a fast check; the firmware reports them itself, so the BOOTSEL read is the proof). Both are settings, so they need the config schema and gamepadii support. | The four modes defined with the owner, then built and tested on the S16 and on a console. |
| M10 | Combo trainer | Owner, 2026-11-03. Train well-known combos and motions of well-known games on the pad, with its 1 ms input timing (a host program sees the input later and less exactly). **gamepadii supplies the combos:** each combo is data: its steps (for example ↓ ↘ → + Punch), the timing window of each step (in frames or ms, with the game's frame rate), its name, and the game it is from. The data is facts about a game, written as data; it copies no guide's text. **The pad guides:** the OLED shows the next step, and the LEDs light the keys to press (the light and screen parts of the "Fun" micro games). **The pad judges:** each step is in time, early, late or missed, with the exact ms; at the end a result and a streak. **Two ways to train:** *practice*, a page of the menu with no game (the host gets the neutral report); and *overlay*, during play: the pad stays a normal controller and the OLED judges the combo while the player does it in the real game. The overlay must not touch core 0's input path: it reads the edges on core 1, as the events do. **Storage, proposal:** first RAM only, as the game slot: gamepadii sends one combo or a small set; a restart clears it; no flash write and no schema change. Later a small library in flash (a storage record with a size limit) for training without a PC, for example at a console, when the RAM version shows what a combo needs. Open: the combo format in `pad-proto` (a wire change; gamepadii's side and its combo library), the judging rules (a step held or pressed, charge motions, negative edges, a buffer before the window), the overlay's place on the screen, and which games to start with. Comes after the About page. It needs a guide by lights and screen; the "Fun" games (M7, low priority) would build one too, so whichever comes first builds it. | Practice mode judges a combo from gamepadii on the S16, and the result agrees with a capture of the same inputs; the overlay works during play in a real game on the PC. |
| parked | PS5 "general" identity, wireless | The PS5's own identity (one adapter, low confidence; §5.3) and wireless (§5.1). | Picked up when there is a reason and a test device. |

## 4. Epics

Epics cross the milestones. Each epic is a GitHub label `epic:<name>`.

| Label | What it covers |
|---|---|
| `epic:tooling` | The workspace, CI, probe-rs and defmt, the UF2 runner |
| `epic:oracle` | The capture harness: usbmon captures of the C++ pad for each identity, kept as test fixtures |
| `epic:pipeline` | `pad-core`: the stages from the pin sample to the frame |
| `epic:identity` | `pad-identity`: descriptors, report encoders, feedback decoders |
| `epic:boards` | `pad-boards`: the board files and their validation |
| `epic:config` | `pad-config`: the schema, the codec, the flash storage, the import |
| `epic:channel` | `pad-proto`: the control channel and the config identity |
| `epic:lights` | `pad-lights`: the LED layout and the effects |
| `epic:screen` | `pad-screen`: the OLED screens |
| `epic:auth` | The host port and the authentication relays (M6) |

## 5. What starts first

These four items run in parallel:

1. **M0, tooling.** A workspace with empty `pad-core`, `pad-identity` and
   `pad-rp`. GitHub Actions runs `cargo test` on the host and builds for
   `thumbv6m-none-eabi` and `thumbv8m.main-none-eabihf`. probe-rs and
   defmt work on the Pico.
2. **M0, the spike.** XInput on the Pico, then on the S16 through UF2.
   WS2812 on core 1. The measurements go in `docs/spike-m0.md`.
3. **Oracle (it feeds M1).** A script that records usbmon captures of the
   S16 on the C++ firmware in the XInput, HID and keyboard modes:
   descriptors, and reports for known button states. This needs no new
   firmware.
4. **The fork, item 1.** Config sections over the channel. It gates M2.

## 6. Changes from the design draft

- Phase 1 of the old design §11 becomes M1, M2 and M3. Phases 2, 3 and 4
  become M4, M5 and M6.
- **Decided 2026-10-25:** no GP2040-CE config importer. The profiles
  move through the gamepadii library (`gamepadii library pull`, then a
  write to the new firmware); global settings are set again. The
  firmware needs no protobuf decoder. See [design §7.3](design/configuration.md).
- **Decided 2026-10-25:** Rust 1.99 everywhere: the toolchain is pinned,
  and every crate declares `rust-version = "1.99"`, the same as gamepadii.
  The two projects raise it together.

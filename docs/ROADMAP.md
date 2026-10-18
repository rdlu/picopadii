# picopadii roadmap: milestones, epics, and the order of work

Status: decided (2026-10-18). This file gives the overview. The work items
are GitHub milestones and issues on
[rdlu/picopadii](https://github.com/rdlu/picopadii/milestones). The design
is in [DESIGN.md](DESIGN.md); this file replaces its §11 phase plan.

## 1. Rules

- Each milestone ends with the S16 doing something new on the user's desk.
- Each milestone has an exit test. A milestone is done only when its exit
  test passes on hardware.
- Only M2 waits for the C++ fork: it needs fork item 1 (config sections
  over the channel, [FORK-ASSESSMENT.md](FORK-ASSESSMENT.md) §2). The
  other milestones do not wait for the fork.

## 2. Hardware

- The development board is a Pico (RP2040, the same chip as the S16), with
  buttons on its GPIOs and an SWD debug probe.
- The S16 has no SWD. It gets UF2 builds only, through BOOTSEL.
- A Pico 2 (RP2350) gets a build-only check from M0, so that the RP2350
  build does not rot. Tests on it start in M5.
- There is no logic analyser. The M0 spike measures latency with one of
  these methods: a second Pico pulses an input pin of the pad and the host
  timestamps the report with usbmon, or the pad pulses a spare GPIO when it
  queues the report.

## 3. Milestones

| # | Name | Content | Exit test |
|---|---|---|---|
| M0 | Spike | Cargo workspace skeleton. embassy-rp and embassy-usb on a Pico. XInput enumerates and sends reports at 1 kHz. Core 1 drives the WS2812 chain from the snapshot. The same binary runs as UF2 on the S16. | The S16 works as XInput on Linux and Windows. Loop time, binary size, RAM and latency are recorded against the C++ firmware. Decision: go or no-go for embassy. |
| M1 | Daily PC pad | `pad-core` (map, SOCD, D-pad modes, debounce, 4-way, invert). XInput, HID (DInput) and keyboard identities, with capture tests. `pad-boards` with the S16 file and `build.rs` validation. A config compiled into the build. Boot-button mode selection. The BOOTSEL hotkey. | The S16 is the user's daily PC pad on picopadii. |
| M2 | Configurable | `pad-config` schema and `sequential-storage`. Profiles and hotkeys (intents). `pad-proto` EP0 framing with `Hello`, `Status`, `SetProfile`, `SetMode`, `Restart`, `GetSection`, `PutSection`, `Commit`. The gamepadii backend for v2. The GP2040-CE config importer (proposal: in gamepadii, see §6). | gamepadii reads, changes and saves the S16 config. A power cut during a save keeps the last good config. |
| M3 | Feedback | `pad-screen` main screen (Haute42 layout, status row). `pad-lights` with static, pressed, rainbow and chase. Brightness hotkeys. | The old Phase 1 is complete. The C++ fork leaves the S16. |
| M4 | Consoles without authentication, and the config identity | Switch (Pokken), PS3, PS4 (no authentication). The config identity (bulk, WebUSB, MS OS 2.0) with postcard-rpc. Full backup and restore. The OLED menu, the splash, the display saver, the input history. The other LED effects and the LED profiles. The buzzer and the on-board LED. Build the other five Haute42 boards, with the ADC sticks. | The console tests pass on a Switch and a PS3. |
| M5 | Extras | Switch Pro. Turbo, macros, focus mode, dual directional, tilt. Pico and Pico 2 board files. The RP2350 build on hardware. The WebUSB page. | Each item has its own test. The order follows demand. |
| M6 | Authentication (low priority) | Host port spike (`rp-pio-usb-host`, a DualShock 4 as the dongle). PS4/PS5 dongle relay. Xbox One (GIP) with relay authentication. The keyboard on the host port. | The PS4/PS5 and Xbox tests pass with a dongle. |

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
| `epic:auth` | The host port and the authentication relays |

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

- Phase 1 of DESIGN.md §11 becomes M1, M2 and M3. Phases 2, 3 and 4
  become M4, M5 and M6.
- **Proposal, not decided:** the GP2040-CE config importer goes into
  gamepadii (std, with a full protobuf crate), not into the firmware. Then
  the firmware needs no protobuf decoder, and DESIGN.md §7.3 and the
  `micropb` entry in §10.5 become smaller. The user is the only user who
  migrates for now, so a host-side importer is enough.

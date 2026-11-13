---
title: "M4 plan"
weight: 20
---

The plan for M4, **Switch Pro, Switch 2 Pro, and the config identity**
([roadmap](roadmap.md)). Draft, 2026-10-30. The owner chose the Switch
Pro identity as the first part (2026-10-30). Part A's host side is
built ([as built](#as-built-part-a-host-side-2026-10-30)), and so is
its firmware wiring
([as built](#as-built-part-a-the-pad-rp-wiring-2026-10-30)); the
hardware round waits ([M4 rounds](m4-rounds.md)). Part F's board and model files
are built as `unverified` data
([as built](#as-built-part-f-boards-and-pills-host-side-2026-10-30)),
and the OLED draws pill keys
([as built](#as-built-part-f-pills-on-the-oled-2026-11-03)).
Part C's XInput++ is built in the firmware, and the config identity's
descriptors on the host
([as built](#as-built-part-c-xinput-and-the-config-identity-2026-10-30));
the Windows round waits. Part B's Switch 2 Pro is built from public
notes, unverified
([as built](#as-built-part-b-the-switch-2-pro-identity-2026-10-30));
its round waits for a Switch 2.

## Where we are (2026-10-30)

- M3 is done on the S16. The owner plays on it with no return to the
  C++ firmware (play test of 2026-10-29).
- The identities of M1 work: Xbox (XInput), HID, keyboard, Switch
  (HORI) and learn. The HORI identity works on the Switch 1 and the
  Switch 2 (round 4).
- The rumble as light (M3 part E) takes a rumble level of 0–255 from
  the snapshot. Today only XInput sends rumble.
- The channel answers on EP0 in every mode but learn. The HID and
  keyboard identities also have the vendor interface; Xbox has none
  (Windows fails a fifth interface).

## Goal and exit test

The S16 is a Pro Controller on the Switch 1 and on the Switch 2, with
rumble shown as light. Windows gets the channel in an XInput mode.

Exit test, on the S16 (from the roadmap):

1. The Switch Pro identity works on the Switch 1: the console takes it
   as a Pro Controller, every button and the D-pad work, the sticks
   rest at the centre, rumble shows on the LEDs.
2. The Switch 2 Pro identity works on the Switch 2: the C button and
   GL/GR work, the console shows the Pro prompts.
3. *(Proposal.)* XInput++ works on Windows: a game sees an Xbox pad,
   and gamepadii reads and writes the config at the same time.

## What M4 builds

| # | Part | Where | Depends on |
|---|---|---|---|
| A | **The Switch Pro identity** (Switch 1). The handshake, the device info, the SPI calibration replies, the report modes, motion as zeros; HD rumble as light; the player lights. `057E:2009`, borrowed (owner, 2026-10-27). | `pad-identity::switch_pro`, `pad-rp`, `pad-config` (a mode code) | – |
| B | **The Switch 2 Pro identity.** The C button, GL/GR, wake, the Pro prompts. | `pad-identity`, `pad-rp` | A (the report path) |
| C | **XInput++ and the config identity.** XInput with the channel on Windows, under our own ID; the plain mode becomes Xbox. The config identity: bulk, WebUSB, MS OS 2.0, the shared framing of design §8.2. | `pad-identity`, `pad-proto`, `pad-client`, `pad-rp` | – |
| D | **Full backup and restore.** | `pad-proto`, `pad-client`, padctl | – |
| E | **The menu and screen extras.** The rest of the OLED menu, the splash, the display saver, the input history. The other LED effects and the LED profiles. | `pad-screen`, `pad-lights`, `pad-rp` | – |
| F | **The other Haute42 boards and pill keys.** The other five boards with the ADC sticks; the other models of the six GP2040-CE Haute42 configs as `unverified` model files; pill-shaped keys in the model format and on the OLED (the Emotion-17). | `pad-boards`, `boards/`, `pad-screen` | – |
| G | **The buzzer and the on-board LED.** Parked (owner, 2026-10-30): no known Haute42 board has them. | `pad-boards`, `pad-rp` | – |

## Part A: the Switch Pro identity

**Host-testable.** Everything in the identity: the descriptors against
a capture, the handshake replies, the SPI image, the report encoder,
the rumble decode, the player lights. Built: see
[as built](#as-built-part-a-host-side-2026-10-30). The `pad-rp` wiring
and the wire change are built too: see
[as built](#as-built-part-a-the-pad-rp-wiring-2026-10-30). Next on the
host:

- A tool that plays the console's side of the handshake from a PC
  (hidapi on Linux): it sends the requests that the Switch sends and
  records the replies. The owner runs it with the 8BitDo pads; its
  records become the fixtures that replace the RE notes' values.

**Needs the owner.**

- A Switch 1 (the exit test) and a Switch 2 (does the Switch 2 take a
  Switch Pro identity too?).
- Captures from the 8BitDo Pro, Pro 2, Pro 3 and Ultimate in Switch
  mode: the descriptors (`lsusb -v`), and the replies to the handshake
  (the tool above, or usbmon while Linux's `hid-nintendo` binds them).
  The fixture README lists each value to check
  (`crates/pad-identity/tests/fixtures/README.md`).

**Open owner decisions.**

1. *Decided (owner, 2026-10-30):* **the boot key** is B1. The HORI
   mode moves to L2; it can go later if the Switch Pro keeps working
   well.
2. *Decided (owner, 2026-10-30):* **the name on the OLED** is `SwPro`,
   and `Switch` stays the HORI mode's name.
3. **The serial number string.** The capture's `000000000001`, or the
   channel's mark (`PADP…`) so that padctl and gamepadii find the pad
   before any request. The console may not care; to test.
4. **The report rate.** The capture's endpoints are 8 ms. A faster
   `bInterval` (1 ms, as HORI) may lower the latency, if the console
   polls faster. The design notes a 5 ms rate rule for the Pro
   (design §5). To test: 8 ms first, then 1 ms.
5. **The colours** that the console shows for the pad: a dark grey
   body and white buttons now. The S16's own colours?
6. **The Bluetooth address** that the pad reports: from the flash's
   unique ID, with the locally administered bit (proposal). Two pads
   then differ.
7. **The HORI mode** stays (it needs no handshake, and the Switch 2
   takes it).

**Open questions for the round.**

- A real Pro Controller has one interface. The channel stays on EP0,
  as in the Xbox mode: no vendor interface. A console sends no vendor
  request, so it should not see the channel. To check: the console
  takes the pad, and padctl still reaches it on Linux.
- When does a real pad start its full reports: after `80 04`, or only
  after subcommand `03 30`? The identity starts after either.
- The pairing subcommand (`01`): the console pairs a Pro Controller
  over the cable for later wireless use. The pad has no radio; its
  replies follow the RE notes. Does the console accept them, or show
  an error?
- Does the console need the MCU config reply (`21`) data? It is zeros.

**Hardware round steps:** in the [M4 rounds](m4-rounds.md) page.

## Part B: the Switch 2 Pro identity

**Built from public notes, unverified** ([as built](#as-built-part-b-the-switch-2-pro-identity-2026-10-30)).
The owner has no Switch 2 Pro Controller to capture, and the 8BitDo
pads show as a Switch 1 Pro Controller (owner, 2026-10-30). So every
value comes from public research ([§5.2](design/switch2-pro-notes.md)).
No authentication blocks the identity.

**Needs the owner.** A Switch 2 for the round
([M4 rounds](m4-rounds.md#the-switch-2-pro-round-waits-for-a-switch-2)).
The Joy-Con 2 over BLE can check the command set, not USB
([§5.2](design/switch2-pro-notes.md#the-joy-con-2-as-a-check-owners-question-2026-10-30)).

**Open owner decisions.** ~~Which S16 keys give C, GL and GR~~ (owner,
2026-10-30: no factory key; a profile map gives them, as logical
buttons `c`, `gripl`, `gripr`). The boot key (none now). The final
names.

## Part C: XInput++ and the config identity

**Host-testable.** The descriptors: a composite device (class 0), the
gamepad interface with the `XUSB10` compatible ID in its MS OS 2.0
function subset, so that Windows loads xusb22 on interface 0 alone,
and the channel's vendor interface with WinUSB. The config identity:
a bulk vendor interface, the WebUSB BOS capability, MS OS 2.0, the
framing of design §8.2. Fixtures from the specs (the MS OS 2.0
descriptor spec, the WebUSB spec); the vpad tests on Linux.

**USB IDs** (owner, 2026-10-30): pid.codes test IDs `1209:xxxx` for
now. `1209:0001`–`0004` are taken (HID, keyboard, learn, config).
*(Proposal: XInput++ is `1209:0005`.)* A real PID before a public
release.

**Needs the owner.** A Windows round: Device Manager shows no error
(no Code 10), a game sees an Xbox pad, gamepadii talks over WinUSB at
the same time. Linux's xpad matches by vendor, so it does not bind
XInput++: a Windows mode (decided 2026-10-27). *Correction
(2026-10-30):* xpad also matches vendor `1209` with class `FF`,
subclass `5D`, protocol `01` (its entry for the Ardwiino pads), so it
binds XInput++'s interface 0 on Linux too.

**Open owner decisions.** When the config identity is used (a boot
mode only, or a menu entry). *Decided (owner, 2026-10-30):* XInput++'s
boot key is R1, and its OLED name is `XIn++`.

**Hardware round steps:** in the [M4 rounds](m4-rounds.md) page (the
XInput++ round, Windows).

## Part D: full backup and restore

**Host-testable.** One backup file with every section of the config
(the global settings, the profiles, the presets), read over the
channel, and a restore that writes them back and checks them. Tests on
the host with pad-client against the virtual pad. padctl gets
`backup`/`restore` commands; gamepadii uses the same pad-client calls.

**Needs the owner.** The OK for each restore on the S16
(`pad:restore` overwrites the config). A round: a backup, a factory
reset, a restore, then the same config hash.

**Open owner decisions.** The file format (a CBOR bundle with a
version and a hash: proposal). Whether a backup of one model restores
on another. Whether the restore is one transaction (all or nothing).

**Hardware round steps:** [the config backup round](m4-rounds.md#the-config-backup-round-backup-factory-reset-restore-pass).

### As built: part D (2026-11-03)

pad-client reads the config (`Client::backup`) into a CBOR file and
writes one back (`Client::restore`): one transaction, a read-back of
the whole config hash, then one `Save`, or `Revert` on a failure.
padctl has `backup FILE` and `restore FILE` (`--other-model`,
`--batches`, `--force`). The three open decisions have builder's
defaults ([decisions](decisions.md), open proposals). No protocol
change. Design: [§8.12](design/control-channel.md#812-config-backup-and-restore-m4-part-d-2026-11-03).

## Part E: the menu and screen extras

**Host-testable.** Each page in `pad-screen`, with the screen tests
for every theme and `screen-preview` PNGs: the rest of the OLED menu,
the splash, the display saver, the input history. In `pad-lights`, the
other effects and the LED profiles, with golden frames.

**Needs the owner.** A look at the PNGs before a round, then a round on
the S16.

**Open owner decisions.** The list of menu entries. The display saver:
its time and what it shows. The splash: a fixed image, or one from
gamepadii. Which other LED effects.

**Hardware round steps:** to fill.

## Part F: the other Haute42 boards and pill keys

**Host-testable.** The board files and the model files: `build.rs`
checks them. The data of the six GP2040-CE Haute42 configs is a
reference only: each pin is checked against a second source where one
exists, and each model is `unverified`. The pill keys: a key shape in
the model format, and the OLED draws it (screen tests, PNGs). The ADC
sticks in `pad-core` with host tests.

**Needs the owner.** Only the S16 is on the desk; the other boards stay
`unverified` until a user with one tests it. A photo or a size of the
Emotion-17's keys, if the owner has one.

**Open owner decisions.** Which boards first. Whether an `unverified`
board goes in the release UF2 set.

**Hardware round steps:** to fill (the S16 only: no change to it).

### As built (part F, boards and pills, host side, 2026-10-30)

The board files, the model files, the pill shape and the analog stick
format are in `pad-boards`; the firmware does not change (it builds
the COSMOX and the S16 only). The details are in design
[§6.7](design/boards-and-models.md#67-boards-models-and-profiles-padii-boards).

**Sources.** GP2040-CE's six Haute42 configs at commit `0e33f08`
(read 2026-10-30): `configs/Haute42COSMOX`, `Haute42COSMOXCAS`,
`Haute42COSMOXCAT`, `Haute42COSMOXMLite`, `Haute42COSMOXMUltra` and
`Haute42COSMOXXAnalog`, the `BoardConfig.h` of each (the pin of each
default action, the LED pin, counts and data, the I2C pins, the analog
pins, the OLED layouts). Only the facts are taken. The GP2040-CE pill
drawing (`GPGFX_TinySSD1306::drawPill`) gave the meaning of a pill's
box and angle. No second source: every file is `unverified`.

**The grouping.** One board for each config, and one model for each
OLED layout of a config:

- Each config is one UF2 in GP2040-CE, with its own pins, LED chain or
  analog pins, so each is a board here.
- The COSMOX config's layouts are the cases of one PCB: the S16 (also
  G16), the S13 (also G13), the T16 (also M16 and M16+), the T13 (also
  M13 and M13+), the R16 and the E16 (a mirror image). The S16 and the
  S13 were there; the other four are new.
- The M Lite and the M Ultra have the COSMOX pins, with more LEDs in
  the case. They can be the COSMOX PCB; to check on a pad. Until then
  they are their own boards, because the LED chain is a board fact.
- The M Ultra config draws six layouts. Its layout names do not agree
  with its comments; the comments agree with the keys of each layout
  and with the LED data, so the files follow the comments: M Ultra,
  C16, C16-S, M Ultra Gen 2 and X-Move. The X-Move "+ WASD" and
  "+ Joystick" plates are left out (square keys, a lever).
- The X Series Analog config has the same name shift. Only its default
  layout (round keys, two analog sticks) is a model. Its "Standard"
  layouts put keys on GPIO 26 and 27, which its pin list gives to the
  analog sticks.

**What was built.**

- Ten new model files and five new board files: `haute42-cosmox`
  gets T16, T13, R16, E16; the new boards are `haute42-cosmox-cas`,
  `-cat`, `-m-lite`, `-m-ultra`, `-x-analog`.
- `KEY_NAMES` gets `r3b` (21) and `up3` (22), for the C-AT's second R3
  and third Up.
- The key shape (`round` by default, or a pill with a length and an
  angle). The C16-S has four pills; every other key is round.
- The analog stick format on the board (`[[stick]]`, an ADC pin and an
  inversion for each axis). The C-AS and the X Series Analog have two
  sticks each. The firmware reads no ADC yet; the ADC sticks in
  `pad-core` are the next step of this part.
- Tests: every board passes the build checks and `tests/key_names.rs`;
  each model's keys are on its board; the pill and stick parse and
  checks; the model IDs are unique across boards.

**Not built.** The OLED drawing of pills (a pill bitmap per size and
angle in `pad-screen`, with `screen-preview` PNGs): not small, so a
later step (built 2026-11-03, below). The shape and the sticks in the model data on the wire
(design §8.10): a wire change for later. The ADC read in the firmware.
Levers and square keys in the format.

### As built (part F, pills on the OLED, 2026-11-03)

pad-screen draws a pill key wherever it drew a round key: the same
four states, in every theme, at the key's place, length and angle
([§6.8.1](design/screen.md#681-the-main-screen),
[decisions](decisions.md), 2026-11-03).

- **Run time, not tables.** The bitmap of each pill is made with the
  layout (`keys::pill`): any angle and length, no flash for a model
  with no pill. The draw cost is about that of a round key.
- **The S16 does not change.** Its golden frames are the same; the
  golden test adds the C16-S (320 groups).
- **Sizes** (RP2040 default build, against `aa2ab26`): flash +5.6 KB
  (`.text` +4632, `.rodata` +996), RAM +424 bytes (`.bss`: the layout
  keeps the pill bitmaps). `MainScreen::new`'s stack frame is 3700
  bytes (under 3300 before); the stack-frame check passes.
- **Tests.** The pill bitmaps at each width, length and angle
  (symmetric, the ring's gap, the round case equal to the round shapes,
  the columns equal to the pixels); the C16-S in every theme (pills at
  the model's angle, in the key map, no overlap); every model of every
  board draws with its pills.
- **Preview.** `overview-c16-s.png` and `pill-states`; `screen-preview
  --model <id>` draws any model.
- **Known.** The C16-S's keys touch in 7 of 8 themes, round keys
  included, and its round Up and L1 overlap by a pixel in the shortest
  maps: its positions are unverified. Its pills lose 2 px in some
  themes. Correct data (owner decision 4 below, a learn round) can fix
  it.

**Open owner decisions (part F).**

1. **Which boards first**, and which of them a user can test (a
   friend's pad, a forum user). Only the S16 is checked.
2. **The Emotion-17.** GP2040-CE has no config for it. Its file needs
   the owner's data (a photo with sizes, or a learn round). The first
   pills come from the C16-S.
3. **The M Lite and the M Ultra:** the COSMOX PCB with a longer LED
   chain, or their own PCBs? If the same, they become models of the
   COSMOX board, and the LED count moves to the model.
4. **The C16-S's small keys:** the layout draws none. The file puts
   them in a top row (a guess). Where are they?
5. **The stick on a model:** a place and a size for each stick in the
   model file, for the OLED and gamepadii (proposal: a `[[stick]]` in
   the model with a side and a position).
6. **Levers and square keys** (the C-AS, the X-Move WASD plates): a
   `lever` and a `square` shape, or keys as now?
7. **The model data on the wire:** add the shape (and later the
   sticks) to `GetSection(Model)`, a wire change for gamepadii.

### As built (part F, the analog sticks, 2026-11-03)

The ADC sticks of the C-AS and the X Series Analog, in `pad-core` and
`pad-rp`. The details are in design
[§6.4](design/architecture.md#64-the-pipeline-padii-core), "The analog
sticks". **No board with sticks is built or tested on hardware**: the
firmware builds the COSMOX only, and the stick boards stay
`unverified`.

- `pad_core::analog`: from the raw 12-bit ADC values to the frame's
  stick (the hysteresis, the boot centre, the board's inversion, a
  radial dead zone, the scale), and `combine`, which puts the sticks
  next to the D-pad mode's stick per axis.
- `pad-rp/src/sticks.rs` (pure): the burst plan of a board (the ADC
  channels, the place of each axis) and the sticks' state.
  `pad-rp/src/adc.rs`: the ADC on core 0, one round-robin burst into
  the FIFO between two passes, no wait in the pass. Only on a board
  with sticks (`board::HAS_STICKS`, a const).
- The S16: no ADC code in its image. RP2040 text 417964 bytes before
  and after; RP2350 419420 → 419428 (register order in the input
  task); no change to the RAM.
- Tests: `pad-core` (the centre, the dead zone, the inversion, the
  extremes, noise at the centre, at full deflection and inside the
  hysteresis, the boot centre, a stick held at boot, the D-pad mode);
  `pad-identity/tests/analog_sticks.rs` (from the ADC to the bytes of
  XInput, the HID gamepad and the Switch Pro, against their specs);
  `pad-rp/host-tests/tests/sticks.rs` (the burst plan of the two
  stick boards, and their sticks).

**Not built.** A firmware build for a stick board: its LED pin (22) is
the S16's measure pin, and `main` takes typed pins of the COSMOX.
Profile fields for the tuning, and the sticks in the model data on the
wire (§8.10): later wire changes. A stored calibration. The sticks on
the OLED and in `InputState` (its fields 4–9 are kept for them).

**Open owner decisions (the sticks).** The five builder's choices in
[decisions](decisions.md) (2026-11-03, "The analog sticks"): the boot
centre, the dead zone and the full deflection, the hysteresis, the
D-pad mode rule, and the ADC read.

## Part G: the buzzer and the on-board LED

**Parked** (owner, 2026-10-30). No Haute42 board file has a buzzer pin
or a visible on-board LED. In GP2040-CE the buzzer is an add-on that a
user solders to a free GPIO. The part comes back if a supported board
has one, or if the owner adds a piezo.

**Host-testable.** The board file declares the buzzer pin and the LED
pin. The sounds are data (a tone list) with host tests. A service on
core 1 plays them; nothing on core 0.

**Needs the owner.** Does the S16 have a buzzer or a free on-board LED?
A round to hear and see them.

**Open owner decisions.** Which events beep (a profile switch, a save,
a mode change), and the default (off: proposal).

**Hardware round steps:** to fill.

## As built (part B, the Switch 2 Pro identity, 2026-10-30)

The firmware has the Switch 2 Pro as its eighth input mode. Every value
is from public sources ([§5.2](design/switch2-pro-notes.md)) and is
unverified until a round on a Switch 2.

- **The mode.** `InputMode::Switch2Pro`, code 7, key `switch2-pro`
  (`pad-config`, the CDDL, FIELDS.md). In `InputMode::MENU_ORDER` it
  is right after the Switch Pro (owner, 2026-10-30).
  `pad_proto::usb::IDENTITIES` has `057E:2069` `switch2-pro`, with no
  vendor interface. pad-client's `Identity::Switch2Pro` needs the serial
  mark `PADP`, as XInput and the Switch Pro do. padctl's `mode` and
  `set global default_mode` take `switch2-pro`. hwtest knows the ID.
- **The identity** (`pad_identity::switch2_pro`), a pure state machine
  with host tests. The device descriptor and the 80-byte configuration
  are S2's, but for the strings that embassy-usb cannot write
  (`iConfiguration` and `iInterface` are 0; the console reads no
  strings in S2). Interface 0 is HID (EP `0x81` IN, `0x01` OUT, 4 ms);
  interface 1 is vendor class with bulk `0x02` OUT and `0x82` IN. Each
  interface has an IAD (device class `EF/02/01`). The commands, the
  EP0 vendor requests, the flash image, the pairing (AES-128, the
  `aes` crate), report `0x09` and the rumble decode follow §5.2. The
  tests replay the console's sequence of S2 with S2's replies.
- **The firmware glue.** `usb.rs` makes one function for each interface
  when `Descriptors::iads` is set, and bulk endpoints when the data
  says so. A task in `pad-rp/src/switch2_pro.rs` reads each command on
  bulk OUT 2 and writes its reply on bulk IN 2 in 64-byte packets. The
  EP0 requests `C0 02`, `C0 03` and `40 04` go to the identity before
  the channel. The rumble report on OUT 1 goes into the snapshot, so
  the LEDs show it. The player lights from command `09 07` go into the
  snapshot. Since 2026-10-30 a suspend, a resume, a bus reset and a
  lost configuration keep the state: only a power-on clears it
  ([§5](design/platforms.md#the-switch-identities-across-a-sleep-2026-10-30)).
  Before, a bus reset and a lost configuration cleared it.
- **The reports.** After `03 0D` the pad streams report `0x09` at each
  4 ms poll, armed 2 ms after the host took the last one (as the Switch
  Pro). Before `03 0D` it sends nothing.
- **The names:** `Sw2Pro` on the sidebar, `Switch 2 Pro` in the menu
  lists (provisional). Both fit every theme, the 8 px fonts of DOS and
  Commodore included (screen-preview draws both lists with them). No
  boot key.
- **Size** (release, `llvm-size -A`, against main 9f0f920): RP2040
  `.text` +8 084, `.rodata` +76, `.data` +32, `.bss` +280; RP2350
  `.text` +8 220, `.rodata` +76, `.data` +32, `.bss` +288. Most of the
  text is the AES tables and the command table. The stack frames do not
  change (`tools/stack-frames.py`).

**Gaps** (each is documented, none blocks the round):

1. **C, GL and GR** stay released. `pad-core`'s `Buttons` has no logical
   button for them, and the action set has no free key code. A map needs
   an owner decision and a wire change (a new button code).
   **Closed (2026-10-30, after the first Switch 2 round):** logical
   buttons 14 `c`, 15 `gripl`, 16 `gripr` (the Linux names `BTN_C`,
   `BTN_GRIPL`, `BTN_GRIPR`). A profile map gives them; no factory key
   has them (owner: "Map them in profiles"). Only the Switch 2 Pro mode
   sends them.
2. **Motion** is off: report byte 15 (the motion data length) is 0.
   The feature commands (`0C`) answer "done", but the pad sends no
   motion data. A game that needs motion sees a still pad.
3. **The firmware update** (`0D`) and every flash command but the reads
   (`02 01`, `02 04`) answer "not done", so the console cannot write
   the pad (GP2040-CE notes the update as a risk).
   The first round showed an update offer: the pad reported S2's
   firmware 1.1.5. The pad now reports 3.0.0, above the highest public
   version (2.1.4); [§5.2](design/switch2-pro-notes.md#the-firmware-version-2026-10-30-after-the-first-switch-2-round)
   has the choice and its risk.
4. **The pairing.** The pad has a new random Bluetooth address at each
   boot, so the console must pair it again (`15 04`). The key stays in
   RAM across USB resets, not in the flash. If the console sends `15 02`
   with no key, the reply is "not done". S2 has no `15 04` (that
   controller was paired before): the round shows what a new address
   does.
5. **No vpad test.** Linux 7.3 (the owner's kernel) has no driver for
   `057E:2069`. Linux 7.4 adds one (S5); a vpad test can come then.
6. **The gamepadii udev rule** (`70-gamepadii.rules`) must list
   `057e:2069`, or padctl and gamepadii cannot open the pad in this
   mode on Linux.

## As built (part C, XInput++ and the config identity, 2026-10-30)

XInput++ is the seventh input mode of the firmware. The config
identity has its descriptors on the host only. The decisions log has
the summary ([2026-10-30](decisions.md#2026-10-30)).

- **The identity** (`pad_identity::xinput_plus`). `1209:0005`, the
  next free pid.codes test PID (`1209:0001`–`0004` are taken; owner,
  2026-10-30: test PIDs until a public release). A composite device:
  `bDeviceClass` 0, `bcdUSB` 2.10, two interfaces, no serial.
  Interface 0 is the gamepad interface of the 360 capture, byte for
  byte (`FF/5D/01`, the `0x21` descriptor, IN 1 and OUT 2). Interface 1
  is the channel's vendor interface, as in HID mode.
- **The MS OS 2.0 set** has one configuration subset with two function
  subsets: interface 0 with the compatible ID `XUSB10`, and interface 1
  with `WINUSB` and the channel's device interface GUID
  (`channel::ms_os_20_set_xusb`).
- **Why Windows should take it.** A device with class 0, more than one
  interface and one configuration gets the compatible ID
  `USB\COMPOSITE`, and Windows loads usbccgp for it when no INF matches
  the VID:PID. usbccgp makes a child device `USB\VID_1209&PID_0005&MI_nn`
  for each interface (Microsoft Learn, "Enumeration of USB composite
  devices" and "Standard USB Identifiers"). The MS OS 2.0 set gives a
  function a compatible ID (Microsoft OS 2.0 Descriptors
  Specification; Windows 8.1 and later). Only a Windows round can
  confirm that xusb22 binds interface 0 with no Code 10.
- **The mode.** `InputMode::XInputPlus`, code 6, key `xinput-plus`
  (`pad-config`, the CDDL, FIELDS.md); `Mode::XInputPlus` in `pad-rp`.
  The reports, the rumble, the player LED and the capabilities requests
  are XInput's. `pad_proto::usb::IDENTITIES` has `1209:0005`
  `xinput-plus` with the vendor interface; pad-client's
  `Identity::XInputPlus` needs the vendor interface, as HID does.
  padctl's `mode` and `set global default_mode` take `xinput-plus`.
- **The Xbox name.** The OLED and the menu call the XInput mode `Xbox`
  (decision 2026-10-27). The wire key stays `xinput`.
- **The menu** lists six modes; the Input mode and Default mode pages
  scroll.
- **Linux.** xpad binds interface 0 (its `1209` entry), and the vendor
  interface stays free. vpad has the `xinput-plus` identity, and
  `tools/vpad/tests/channel_xinput_plus.rs` checks xpad on interface 0,
  no driver on interface 1, the channel, and a press through xpad. Not
  run yet: it needs `mise run vpad-test`.
- **The config identity** (`pad_identity::config`, host side only).
  `1209:0004`, one interface `FF/71/02` with the string `pad-proto
  config channel`, bulk IN `0x81` and OUT `0x01` of 64 bytes. The MS OS
  2.0 set is at the device level (WinUSB, the channel's GUID): a
  function subset is for a composite device. The BOS has the WebUSB
  platform capability after the MS OS 2.0 one (the WebUSB API spec,
  vendor code `0x72`, no landing page). `Descriptors` has a `webusb`
  flag, and `pad-rp`'s `usb::build` adds the capability. No mode uses
  the identity: `Restart { into: ConfigIdentity }` still answers
  `NotSupported`.

**Decided** (owner, 2026-10-30):

- **The boot key** of XInput++ is R1 (the factory boot keys in
  `pad-config`; `pad-rp/src/profile.rs`, `BOOT_KEYS`).
- **The names:** `XIn++` on the sidebar (`Mode::name`), `XInput++` in
  the menu lists (`menu::mode_label`); `Xbox` for the XInput mode.

**Provisional choices** (until the owner decides; each is one line to
change):

1. **The PID** `1209:0005` (a test PID; a real PID before a public
   release).
2. **Two interfaces only:** no headset, module or security interface.
   Under usbccgp each one would be a child device with no driver. If
   xusb22 wants one of them, it goes after the gamepad, and the vendor
   interface moves.
3. **The product string** `picopadii XInput` (the pad shows `picopadii
   (S16) XInput`), no serial, `bcdDevice` 1.00, the capture's 500 mA
   and remote wakeup.
4. **XInput++ is last in the menu lists** (the order of the codes).
5. **The config identity is not used yet** (the open owner decision
   above). Its subclass `0x71`, its string, its endpoints and its
   product string `picopadii Config` are provisional too.

**Values from community notes only** (no Microsoft spec gives them; a
Windows round confirms them):

- that xusb22's INF matches the compatible ID `USB\MS_COMP_XUSB10`
  (the `USB\MS_COMP_` form itself is Microsoft's: the Extended Compat
  ID OS Feature Descriptor Specification);
- the ID `XUSB10` itself (the MS OS 1.0 compatible ID of a wired 360
  pad);
- that xusb22 also matches `USB\Class_FF&SubClass_5D&Prot_01`. If it
  does, Windows binds interface 0 even without the compatible ID;
- that xusb22 works on one function of a composite device.

## As built (part A, the pad-rp wiring, 2026-10-30)

The firmware has the Switch Pro as its sixth input mode. The decisions
log has the summary ([2026-10-30](decisions.md#2026-10-30)).

- **The mode.** `InputMode::SwitchPro`, code 5, key `switch-pro`
  (`pad-config`, the CDDL, FIELDS.md); `Mode::SwitchPro` in `pad-rp`.
  `pad_proto::usb::IDENTITIES` has `057E:2009` `switch-pro`, with no
  vendor interface. pad-client's `Identity::SwitchPro` needs the serial
  mark, as XInput does (`verdict`). padctl's `mode` and
  `set global default_mode` take `switch-pro`.
- **The reports** (`pad-rp/src/switch_pro.rs`, `main.rs`). `MAX_REPORT`
  is 64. One `SwitchPro` on core 0, behind a critical-section lock: each
  call is one step of the state machine, with no wait. The input loop
  sends a waiting reply first. While the host streams, it also sends a
  report on a change, and at each poll: it arms a report
  `REFRESH_US` (6 ms) after the host took the last one, so the report
  is at most about 2 ms old at the 8 ms poll. Before the handshake it
  sends nothing (a NAK).
- **The OUT endpoint** and a HID SET_REPORT of an output report go into
  `SwitchPro::output`. The rumble goes into the snapshot (`rumble`), as
  XInput's does, so the M3 rumble as light shows it. The player lights
  go into the snapshot (`player_lights`) for the OLED later. Since
  2026-10-30 a bus reset and a lost configuration drop only a waiting
  reply (`SwitchPro::bus_reset`); the handshake, the report mode and
  the player lights stay until a power-on
  ([§5](design/platforms.md#the-switch-identities-across-a-sleep-2026-10-30)).
- **The channel** stays on EP0, with no vendor interface: one interface,
  as a real Pro Controller. The embassy-usb interface count does not
  change (one interface, the feature allows six).
- **The menu** lists five modes: XInput, HID, Keyboard, Switch, Switch
  Pro (Input mode and Default mode). The sidebar shows `SwPro`.
- **vpad** has the `switch-pro` identity, and `tools/vpad/tests/switch_pro.rs`
  checks it through hid-nintendo (the kernel does the handshake first).
  Not run yet: it needs `mise run vpad-test`.

**Decided** (owner, 2026-10-30):

- **The boot key** of the Switch Pro is B1 (the factory boot keys in
  `pad-config`; `pad-rp/src/profile.rs`, `BOOT_KEYS`). The HORI mode
  moved to L2.
- **The names:** `SwPro` on the sidebar (`Mode::name`), `Switch Pro`
  in the menu lists (`menu::mode_label`). Both fit the 8 px fonts of
  DOS and Commodore (screen-preview). `Switch` stays the HORI mode's
  name.

**Provisional choices** (until the owner decides; each is one line to
change):

1. **The serial** is the mark `PADP` (`switch_pro::SERIAL`), so padctl
   and gamepadii find the pad before a request. The alternative is the
   capture's `000000000001` (`switch_pro::CAPTURE_SERIAL`); then
   pad-client's `verdict` must probe the Switch Pro, as the HORI pad.
2. **The report rate:** the capture's 8 ms `bInterval`; the pad sends
   a fresh report at each poll. The alternative is 1 ms (the
   descriptor's two endpoints; `REFRESH_US` becomes 0 by itself).
3. **The Bluetooth address:** from the flash's unique ID, with the
   locally administered bit (`switch_pro::address_from_uid`). The
   RP2350 has no unique-ID read: its address is `02:00:00:00:00:00`.
4. **The HORI mode** stays as it is, with its boot key L2 since
   2026-10-30 (B1 before). It can go later if the Switch Pro keeps
   working well (owner, 2026-10-30).

## As built (part A, host side, 2026-10-30)

`crates/pad-identity/src/switch_pro.rs` (with `switch_pro/spi.rs` and
`switch_pro/rumble.rs`). A pure state machine: bytes in, bytes out, no
timers. The firmware does not use it yet.

- **The descriptors** are the bytes of a real Pro Controller (tmk's
  capture, `ProCon.desc`): `057E:2009`, `bcdDevice` 2.10, one HID
  interface, interrupt IN 1 and OUT 1 at 8 ms, the 203-byte report
  descriptor. A test compares them with the fixture
  `switch-pro-tmk.bin`.
- **`SwitchPro::output`** takes an output report: the `0x80` USB
  commands (`01` status, `02` handshake, `03` baud, `04` no timeout,
  `05` timeout), the subcommands of report `0x01` (`02` device info,
  `03` report mode, `04` trigger times, `08` low power, `10` SPI read,
  `11`/`12` SPI write and erase, `01` pairing, `21`/`22` MCU, `30`/`31`
  player lights, `38` Home light, `40`/`41` IMU, `48` vibration, `50`
  voltage, every other ID a plain ACK), and the rumble of reports
  `0x01` and `0x10`. It returns a `Feedback`: the rumble levels and
  the player lights.
- **`SwitchPro::next_report`** gives the next 64-byte input report:
  the waiting reply (`0x81` or `0x21` with the state), else a full
  report `0x30` once the host asked for it (`80 04` or `03 30`). The
  IMU is zeros.
- **The SPI image** (`spi.rs`): the stick calibration declares the
  centre at `0x800` and `0x600` to each end, so the console reads a
  still stick at the centre and a D-pad stick mode at full deflection.
  `0x600` is above the console's sanity minimums of the RE notes. The
  user calibration has no magic, so the factory one is used. Every
  other address reads `0xFF`.
- **The rumble** (`rumble.rs`): the stronger band of each actuator, as
  an amplitude from the RE notes' table, scaled to 0–255. Zero until
  the host enables the vibration (subcommand `48`).
- **Sources:** the capture for the descriptors; the RE notes (dekuNukem
  et al.) and the kernel's `hid-nintendo.c` for the protocol. The
  fixture README lists each value that only the RE notes give.

## As built (the Switch state across a sleep, 2026-10-30)

After a console sleep and wake, both Switch modes worked, but the
console showed "Synchronized". The owner's 8BitDo did not show it
([M4 rounds](m4-rounds.md#the-sleep-and-wake-round-the-synchronized-message)).

- **Before.** `usb.rs` cleared the identity's state at each bus reset
  (`Handler::reset`) and at each lost configuration
  (`configured(false)`). After a bus reset the pad sent nothing until
  the host did the handshake or the init again.
- **Now.** A suspend, a resume, a bus reset and a lost configuration
  keep the state: the handshake, the report mode, the player lights
  and the Switch 2 Pro's pairing key. The pad streams as soon as the
  host polls again. A bus reset drops only the Switch Pro's waiting
  reply (`SwitchPro::bus_reset`). `Switch2Pro::reset` is removed. A new
  handshake or init works at any time, also in the stream.
- **The channel.** `Front::reset` at a bus reset stays as it was. The
  consoles do not use the channel.
- **vpad** calls `SwitchPro::bus_reset` at a bus reset, as the pad.
- **Tests** (`pad-identity`): after a bus reset the next poll gives a
  `0x30` report (Switch Pro) or a `0x09` report (Switch 2 Pro), with
  the timer or counter in sequence; a waiting reply goes at a bus
  reset; a new handshake or init in the stream gets its replies.
- **Unknown.** Whether the old reset caused the message.
  [§5](design/platforms.md#the-switch-identities-across-a-sleep-2026-10-30)
  has what embassy-usb calls for each bus event, and what is known of
  the real controllers.

## Order

5. Part A: the host side (built), then the wiring with the wire change,
   then a Linux check with `hid-nintendo`, then the Switch round.
   The owner's 8BitDo captures can come at any time; they replace the
   RE notes' values.
6. Part C (XInput++ built; the config identity's descriptors on the
   host), then its Windows round. Part D in parallel (host only until
   the restore round).
7. Part B when the research shows the protocol (a Switch 2 round).
8. Parts E, F and G as the owner wants them; they need no console.

---
title: "The Rust stack"
weight: 10
---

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

**embassy-rp is patched** (2026-11-02): `pad-rp/vendor/embassy-rp` is
0.10.0 with two changes in `src/usb.rs`, marked "picopadii patch".
`pad-rp/Cargo.toml` uses it through `[patch.crates-io]`. Send both
upstream, and remove the patch when a release has them.

1. **EP0** (2026-11-02). In 0.10.0 the EP0 control pipe waits for ever
   in a data or status stage when the host gives up the transfer (a
   cancelled URB, or a process that ends). Then EP0 stops, also for
   standard requests, until a re-plug; the other endpoints still work.
   With the patch, a new SETUP ends the waiting stage and drops the
   armed EP0 buffers.
2. **Remote wakeup** (2026-11-03). In 0.10.0 `Bus::remote_wakeup`
   returns `Unsupported`. With the patch it sets SIE_CTRL.RESUME
   ("Device: Remote wakeup", the USB registers of the RP2040 and RP2350
   datasheets), and the controller drives the resume signal (§5,
   "Remote wakeup").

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

The plan takes option 1 for the host port spike, if PlayStation or Xbox
leave the parked list (§5), and keeps option 2 as
the fallback. Nothing before that phase depends on the choice, and by
then the embassy host stack will have had a release or two.

### 10.4 Config transport

- One framing for both transports, ours, in `pad-proto` (§8.2). On EP0
  it rides on vendor control transfers; on the config identity, on the
  bulk endpoints. `postcard-rpc` was the first choice for the bulk side;
  it needs postcard, so it does not fit the CBOR decision of §8.4.
- Host side: the gamepadii usbfs transport for EP0 on Linux; `nusb`
  (pure Rust, no libusb) for the config identity on Linux, Windows and
  macOS; WebUSB from WebAssembly for a browser page.
- No IP stack: embassy-usb has CDC-NCM but no RNDIS, and NCM is not
  dependable on Windows 10. This confirms the decision of §8.

### 10.5 Storage and codec

- `sequential-storage` 8 (2026-10; 8.0.2 in `crates/pad-store`, M2): a
  key-value map over flash with wear levelling, CRC, power-fail safety,
  on `embedded-storage-async`. It
  replaces the hand-written two-slot design of §7.2 with less code and
  the same guarantees. Keys: one per config section, so a profile save
  rewrites one small record, not 27 KB.
- `minicbor` 2.3 with `minicbor-derive` 0.19 (no_std, no alloc,
  derive; licence BlueOak-1.0.0) for the record payloads and the
  channel messages (§8.4), with `heapless` 0.9 for the bounded strings
  and maps. minicbor has no `heapless` support, so `pad-config` encodes
  those types by hand (`WireText`, `KeyMap`). minicbor-derive 0.19.5
  loses the next field after an unknown `index_only` enum code in an
  `Option` field; `pad-config` decodes its enum fields with its own
  `lenient` function (a test covers it).
- No protobuf crate in the firmware: the GP2040-CE import is in
  gamepadii (§7.3).
- embassy-rp `Flash`: erase and program run from RAM, pause core 1 by
  themselves, and must be called from core 0 (checked in 0.10: core 1
  is paused through the SIO FIFO interrupt and spins with interrupts
  off; core 0 runs the step in a critical section; a call from core 1
  returns `InvalidCore`). So the `storage` service
  of §6.5 sends the bytes to core 0, which writes at the end of a
  pipeline pass. This inverts the direction described in §9.4; the
  effect is the same.

### 10.6 Peripherals

| Need | Crate | Status |
|---|---|---|
| WS2812 chain | `embassy_rp::pio_programs::ws2812` with DMA, `smart-leds` 0.4 | ready; colour order configurable |
| SSD1306 / SH1106 OLED | `embedded-graphics` 0.8 and our own driver (`pad-rp/src/screen.rs`: one page-write path for both, init bytes and the SH1106 column offset apart, only the changed columns sent; embassy-rp async I2C); `pad-screen` draws | the M1 main screen on the S16; `ssd1306` 0.10 was not used: it covers one of the two controllers and adds `display-interface` |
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

- Rust 1.99 everywhere (decided 2026-10-25): `rust-toolchain.toml` pins
  it, and every crate in the workspace declares `rust-version = "1.99"`.
  gamepadii uses the same version; the two projects raise it together.
- `probe-rs` 0.32 (RP2040 and RP2350), `defmt` 1.2 with RTT, `panic-probe`.
- UF2: `elf2uf2-rs` 2.2 as the cargo runner, `picotool` 2.3.1 for
  loading and for the binary info; `rp-binary-info` embeds the metadata
  (§10.11).
- `flip-link` for stack overflow protection on the RP2040; MSPLIM on the
  RP2350.
- Host tests: `cargo test` on the library crates, with property tests
  for SOCD and the pipeline; `insta` snapshots of report bytes.
- On-target tests: `embedded-test` 0.7 through probe-rs, for the flash,
  the PIO and the USB timing.
- Logs with no probe: the `Log` message of the control channel (§8.3),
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
5. The framing of the control channel (§8.2), one implementation for EP0
   and for the config identity.
6. Possibly an SH1106 driver; possibly fixes in `rp-pio-usb-host`.

### 10.11 The binary info of a UF2 file

Each image has the RP binary info (owner, 2026-11-03), so
`picotool info -a <file>.uf2` names the program without a pad.
gamepadii's firmware store reads it before a flash. It compares the
version with the pad's `Hello.build_id`, and refuses a file for another
board or chip. `pad-rp/src/build_info.rs` makes the entries;
`rp-binary-info` (the `binary-info` feature of embassy-rp) gives the
header and the entry types.

The entries (tag `RP` for all), as `picotool info -a` shows them:

| picotool label | ID | Value | Example |
|---|---|---|---|
| `name` | `ID_RP_PROGRAM_NAME` | always `picopadii` | `picopadii` |
| `version` | `ID_RP_PROGRAM_VERSION_STRING` | the build ID: the same const as `Hello.build_id` | `440046f32434`, `440046f32434+` |
| `build date` | `ID_RP_PROGRAM_BUILD_DATE_STRING` | the date of the build's commit, `YYYY-MM-DD`; `unknown` without git | `2026-11-03` |
| `web site` | `ID_RP_PROGRAM_URL` | the repository | `https://github.com/rdlu/picopadii` |
| `description` | `ID_RP_PROGRAM_DESCRIPTION` | for people only; tools do not parse it | `The picopadii firmware for the Haute42 COSMOX, model Haute42 S16` |
| `features` | `ID_RP_PROGRAM_FEATURE` | the target entry (below) | `board=haute42-cosmox model=haute42-s16 chip=rp2040` |
| `pico_board` | `ID_RP_PICO_BOARD` | the board ID, the same as `board=` | `haute42-cosmox` |
| `binary end` | `ID_RP_BINARY_END` | the end of the image in flash | `0x100660b8` |

**The target entry** is the contract with gamepadii:

- The image has one `ID_RP_PROGRAM_FEATURE` entry, and it is the
  target entry.
- The text is `board=<board> model=<model> chip=<chip>`: three
  `key=value` tokens, in this order, one space between them. A later
  version can add a token at the end. A reader ignores a key that it
  does not know.
- `board` is `Board.id` and `model` is `Model.id` of `pad-boards`: the
  same text as `Hello.board` and `Hello.model_id`. `chip` is `rp2040`
  or `rp2350`, the chip of the image (not the board file's chip: the
  RP2350 test build uses the COSMOX board).
- Each value has only `a`–`z`, `0`–`9` and `-`.
- A regex for the text: `^board=([a-z0-9-]+) model=([a-z0-9-]+) chip=(rp2040|rp2350)( .*)?$`.

picotool breaks a long value onto more lines at a space. A reader of
picotool's text joins those lines with one space. A reader of the UF2
bytes reads the entry's string directly.

**Why the commit date.** A build date of the build's time makes two
builds of one commit different files. The commit date keeps them the
same, so a compare of two UF2 files stays useful. The build ID already
names the source. A tree with changes (`+`) has the date of its commit.

**The placement.** On the RP2040, picotool looks for the binary info
header in the first 256 bytes after boot2. The header (`.boot_info`)
comes right after the vector table, at `0x100001C0`, and
`memory-rp2040.x` asserts that it ends below `0x10000200`. On the
RP2350, the header is in `.start_block` after the image definition (at
`0x10000114`); the bootrom still finds the image definition, and
picotool shows both. On both chips the entries (`.bi_entries`) follow
the code, and the image still ends below the settings storage.

**The checks.** A host test (`pad-rp/host-tests/tests/build_info.rs`)
checks each entry's text and the target entry's form.
`tools/check-binary-info.py` reads a file with `picotool info -a`. It
checks the name, the version against the tree's build ID, the date, the
target entry and the chip. `mise run uf2`, `mise run uf2:default` and
`mise run firmware` run it (`firmware` checks only the form of the
version: a docs change after the build makes the tree dirty).

---
title: "Switch 2 Pro notes"
weight: 3
---

## 5.2 The Switch 2 Pro Controller on USB (research, 2026-10-30)

The research for the Switch 2 Pro identity (M4 part B,
[M4 plan](../m4-plan.md)). The owner has no Switch 2 Pro Controller to
capture. The owner's 8BitDo pads show as a Switch 1 Pro Controller
(`057E:2009`), so they are not a source either (owner, 2026-10-30). This
page uses public sources only. **Every value here is unverified until a
Switch 2 takes the pad** (the round steps are in the
[M4 rounds](../m4-rounds.md)).

### The sources

| # | Source | What it gives | Confidence |
|---|---|---|---|
| S1 | ndeadly, [`switch2_controller_research`](https://github.com/ndeadly/switch2_controller_research) (GitHub; last commit 2026-09-08): `descriptors.md`, `commands.md`, `hid_reports.md`, `bluetooth_interface.md`, `memory_layout.md` | The USB descriptors of each controller, the command format and the command list, the report layouts, the pairing procedure, the flash map | High for the parts that come from sniffed console traffic; low for the commands found by fuzzing (the page says which) |
| S2 | The same repository, [`captures/usb/rumble-procon-gccon.pcapng.gz`](https://github.com/ndeadly/switch2_controller_research/tree/master/captures/usb): a Cynthion capture (Packetry 0.5.0) of a console with a Pro Controller 2 and a GameCube controller on USB | The console's side, byte for byte: the enumeration, the EP0 vendor requests, every bulk command with its reply, the input reports, the rumble reports | **The best source.** A real console and a real controller. One capture, one firmware (`bcdDevice` 1.01) |
| S3 | SDL, [`src/joystick/hidapi/SDL_hidapi_switch2.c`](https://github.com/libsdl-org/SDL/blob/main/src/joystick/hidapi/SDL_hidapi_switch2.c) (Valve; SDL 3.4) | An independent host: the bulk endpoints on interface 1, the init commands, the flash reads, the stick calibration format, the rumble encoding, the report `0x05` layout | High (it drives real controllers), but it is a PC host, not the console |
| S4 | [Switchbrew, "Switch 2: Pro Controller"](https://switchbrew.org/wiki/Switch_2:_Pro_Controller) (last edit 2025-08-07) | The command header and the `03 0D` init command | Medium (old, incomplete) |
| S5 | Phoronix, ["Linux 7.4 introduces new driver for the Nintendo Switch 2 controllers"](https://phoronix.com/news/Linux-7.4-HID) (2026-10-23) | A kernel driver is merged for Linux 7.4 (Valve, Vicki Pfau). Input only; the input on the HID interface, the rest on the "configuration" interface | Medium (a news report) |
| S6 | GP2040-CE, `src/drivers/switch2pro/` and its pull requests [#1745](https://github.com/OpenStickCommunity/GP2040-CE/pull/1745), [#1764](https://github.com/OpenStickCommunity/GP2040-CE/pull/1764), [#1787](https://github.com/OpenStickCommunity/GP2040-CE/pull/1787) (2026-10-11 to 2026-10-21) | Quirks only (rule: GP2040-CE is a reference for quirks, never for values): an RP2040 passes as a Pro Controller 2 on the console; the console pushes a firmware update when it thinks the controller is old | Low as data; useful as a sign of what can go wrong |
| S7 | Linux, [`drivers/hid/hid-nintendo.c`](https://github.com/torvalds/linux/blob/master/drivers/hid/hid-nintendo.c) (the Switch 2 part, Valve; the driver of S5; read 2026-10-30) | The layout of the `10 01` reply (`struct switch2_version_info`: major, minor, patch, type, then a DSP version); the Pro Controller's byte-5 bits (`NS2_BTN_PRO_HOME` 0, `_CAPTURE` 1, `_GR` 2, `_GL` 3, `_C` 4) and their Linux codes (`BTN_GRIPR`, `BTN_GRIPL`, `BTN_C`) | High (it drives real controllers) |
| S8 | Public emulators of the Pro Controller 2 (2026-04 to 2026-10): zhantss, `ESP32-BLE5-NSController-Emulator`, `main/src/controller/hid_controller_pro2.c` (commit 95034f4, 2026-04-25, comment "2.1.4 \| Pro2 \| 12.0.0 \| DSP 2.3.0"); GP2040-CE `Switch2ProDriver.cpp` (the same `02 01 04` bytes); GP2040-CE PR [#1766](https://github.com/OpenStickCommunity/GP2040-CE/pull/1766) (closed); LeonChrome, `XinHeLianSheng-Pro2-Bridge` (test fixtures of real `10 01` replies, 1.1.5 and 2.0.0) | The highest firmware version in a public source: **2.1.4** (`02 01 04`). PR #1766 reports that a console with the latest system took 2.1.4 as old, and that `20 00 00` (20.0.0) gave "All controllers are up to date" | Low as data (quirks only); the only public sign of how the console compares versions |

No code comes from these sources. The identity takes the facts, and its
tests take their expected bytes from S1 and S2.

### What is known

**The device (S2; S1 agrees).** `057E:2069`, `bcdUSB` 2.00, device class
`EF/02/01` (interface association descriptors), EP0 64 bytes,
`bcdDevice` 1.01 in the capture. Strings: "Nintendo", "Switch 2 Pro
Controller", serial "00" (S1). The console reads no string descriptor
and no HID report descriptor (S2).

**The configuration (S2).** 80 bytes, two interfaces, self-powered,
500 mA, `iConfiguration` 4:

| Interface | Class | Endpoints | Use |
|---|---|---|---|
| 0 | HID (`03/00/00`), HID descriptor 1.11, a 97-byte report descriptor (S1) | IN `0x81` and OUT `0x01`, interrupt, 64 bytes, `bInterval` 4 | The input reports (`0x09`), the rumble reports (`0x02`) |
| 1 | vendor (`FF/00/00`) | OUT `0x02` and IN `0x82`, bulk, 64 bytes | The commands and their replies |

Each interface has its own interface association descriptor. S1 shows a
newer firmware (`bcdDevice` 2.00) with three more interfaces for a
headset (USB audio, isochronous). The console in S2 took the
two-interface version, so the identity uses that one.

**The console's EP0 requests (S2).** After SET_CONFIGURATION, three
vendor requests to the device:

| Setup | Reply in S2 |
|---|---|
| `C0 03 0000 0000 0040` | 64 bytes: the factory data at flash `0x13000` (a version `01 00`, the serial, the VID and PID, `01 06 01`, four colours, then `FF`) |
| `C0 02 0000 0000 0010` | 16 bytes: `01 01 05 00 00 00 0C 00 00 00`, then the pad's Bluetooth address in reverse order. Bytes 0–2 are the firmware version, as in `10 01` (the pad reports its own; see "The firmware version" below) |
| `40 04 0276 0000 0000` | no data |

**The command format (S1, S2, S3).** A command goes on bulk OUT `0x02`;
its reply comes on bulk IN `0x82`. Both start with an 8-byte header:

| Byte | Request | Reply |
|---|---|---|
| 0 | the command | the command |
| 1 | `0x91` | `0x01` (done); `0x00` or `0x04` for a command the controller does not do (S2) |
| 2 | the transport: `0x00` USB, `0x01` Bluetooth | the same |
| 3 | the subcommand | the subcommand |
| 4 | `0x00` | `0x00` on USB (`0x10` on Bluetooth) |
| 5 | the data length | `0xF8` on USB (`0x78` on Bluetooth) |
| 6–7 | `00 00` | `00 00` |

**The console's sequence on USB (S2, Pro Controller 2).** About 30 ms
between two commands. Each reply in the table is S2's:

| Request | Reply data (after the header) | Meaning (S1) |
|---|---|---|
| `03 0D`: `01 00` and the console's address | `01 00 00 00` | Initialise USB. The input reports start after it |
| `07 01` | `00` | unknown |
| `16 01` | 24 zeros | unknown |
| `15 01`: the console's two addresses | `01 04 01` and the pad's address (reverse order) | Pairing: exchange the addresses |
| `15 02`: a 16-byte challenge | `01` and the 16-byte answer | Pairing: confirm the key (below) |
| `15 03` | `01` | Pairing: finalise |
| `09 07`: `00`, later `01` | none | The player lights: a bit pattern |
| `0C 02`: `27` | `00 00 00 00` | Set the feature mask |
| `03 0C`: `01` | none | unknown |
| `0A 02`: `03` | none | Play a vibration sample |
| `02 04`: a length and an address | the length, the address, the data | Read the flash: `0x13080` and `0x130C0` (the stick calibration at `+0x28`), `0x1FC040` (the user calibration, all `FF`), `0x13040`, `0x13100` (the motion calibration), `0x13060` (all `FF`) |
| `11 03` | 29 bytes | unknown |
| `0A 08`: 20 bytes | none | Send vibration data |
| `11 01` | `03 00 00 00` | unknown |
| `0C 06` (four times) | 40 bytes, mostly zeros | Configure the features |
| `0C 04`: `27` | `00 00 00 00` | Enable the features |
| `03 0A`: `09` | none | Select the input report `0x09` |
| `10 01` | `01 01 05 02 0C 00 00 00 FF FF FF FF` | The firmware information: firmware 1.1.5, type `02` (Pro Controller), Bluetooth patch 12.0.0, no DSP version (S1, S7) |
| `01 0C` | `61 12 50 10` | NFC, unknown |
| `18 01` | none, reply byte 1 `0x00` | unknown; the controller does not do it |

In S2 the console does not send `15 04`: that controller was paired
before. In S1's Bluetooth sequence of a first pairing, `15 04` comes
between `15 01` and `15 02`.

**The pairing key (S1, `bluetooth_interface.md`).** It is not an
authentication of the controller:

1. The console sends its 16-byte key A1 (`15 04`).
2. The controller answers with its key B1. S1 says that B1 is always
   `5C F6 EE 79 2C DF 05 E1 BA 2B 63 25 C4 1A 5F 10`.
3. Both sides take the LTK = A1 XOR B1.
4. The console sends a challenge A2 (`15 02`); the controller answers
   with AES-128 (ECB) of A2 under the LTK. On the wire, the key and
   the challenge are byte-reversed before the encryption; the answer
   is not. S1's example: A1 `35 03 E9 29 82 87 71 24 BE A8 0C 66 46 15
   83 4B`, A2 `6F C6 DF 8A D8 FE DF 15 BB 8C 15 E9 1F 32 05 44`, the
   answer `13 4C 97 F5 11 B9 B6 DD 4D 86 FD 40 F5 36 E9 ED`. The
   identity's test checks this vector.
5. `15 03` stores the console's addresses and the LTK.

Command `03 07` gives the console's address and an LTK directly (S1).
S1 says that the console needs a good pairing to finish the
initialisation.

**The input report `0x09` (S1 `hid_reports.md`; S2 agrees).** 64 bytes
with the ID, every 4 ms:

| Byte | Field |
|---|---|
| 0 | `0x09` |
| 1 | a counter, +1 for each report |
| 2 | power: bit 0 external power, bit 1 charging, bits 2–5 the battery level (0–9). S2: `0x23` |
| 3 | B, A, Y, X, R, ZR, Plus, R-stick (bit 0 first) |
| 4 | Down, Right, Left, Up, L, ZL, Minus, L-stick |
| 5 | Home, Capture, **GR, GL, C**, –, –, – |
| 6–8, 9–11 | the left and the right stick: two 12-bit values each (X, then Y; up is a larger Y, S3) |
| 12 | `0x38` when feature bit 5 is on, else `0x30` |
| 13 | the NFC state (0 idle) |
| 14 | the headset state (0 none) |
| 15 | the length of the motion data that follows (0, 30 or 40) |
| 16–55 | the motion data (an unknown packed format) |

S2 shows Home (`0x01`) and GR (`0x04`) in byte 5, and every bit of
bytes 3 and 4. It shows no press of C or GL: their bits come from S1,
and S7 has the same bits (GL `0x08`, C `0x10`). The pad sends them when
a profile map gives a key the logical button `c`, `gripl` or `gripr`
(owner, 2026-10-30; no factory key has them).

**The stick calibration (S3; S2's bytes agree).** 9 bytes at `+0x28` of
the blocks `0x13080` (left) and `0x130C0` (right): three pairs of
12-bit values, packed as the stick bytes: the centre, the range above
the centre, the range below it.

**The rumble report `0x02` (S3; S2 agrees).** 64 bytes on OUT `0x01`,
about every 4 ms while a game rumbles. Byte 1 is `0x50` plus a 4-bit
sequence number. Bytes 2–6 are the left actuator: a high frequency
(10 bits), a high amplitude (10 bits), a low frequency (10 bits), a low
amplitude (10 bits). Bytes `0x11`–`0x16` repeat the same for the right
actuator. Before the init, the console sends zeros and empty packets.

### What is unknown

- Most command meanings: `07 01`, `16 01`, `11 01`, `11 03`, `03 0C`,
  `0C 06`, `01 0C`, `18 01`. The identity answers with S2's bytes.
- What the console does with each reply. Which ones it checks (the
  factory data, the firmware information, the `C0 02` reply) is not
  known.
- Whether the console does `15 04` for an unknown address. S1's
  Bluetooth sequence of a first pairing has it; S2 (a known controller)
  does not.
- Whether the console checks the pairing answer, and what it does when
  the answer is wrong.
- The firmware update. The console has an "Update controllers"
  function (commands `0D`). S6 reports that the console streamed a
  firmware image to its pad and then waited forever. Which firmware
  version the console takes as current is not known (below).
- What the console does after a sleep: a suspend, a bus reset, or the
  init again. The pad keeps its state across each bus event and takes a
  new init at any time
  ([§5](platforms.md#the-switch-identities-across-a-sleep-2026-10-30)).
- The motion data format. The identity sends no motion data (length
  0).
- What the serial number in the factory data must look like.
- The report descriptor: the console does not read it (S2); the
  identity serves S1's bytes for other hosts.
- The string `iConfiguration` and the interface strings: embassy-usb
  writes no configuration string. The console reads no string (S2).

### The firmware version (2026-10-30, after the first Switch 2 round)

On build a8c0a46 the console offered a controller firmware update to
the pad ([M4 rounds](../m4-rounds.md)). The pad reported S2's version,
1.1.5.

**The encoding (S1 `commands.md`, "Command 0x10 - Firmware Info"; S7
`struct switch2_version_info`).** The `10 01` reply data:

| Byte | Field |
|---|---|
| 0–2 | the firmware version: major, minor, patch, one byte each (`01 01 05` is 1.1.5) |
| 3 | the type: `00` Joy-Con L, `01` Joy-Con R, `02` Pro Controller, `03` GameCube |
| 4–6 | the Bluetooth patch version (`0C 00 00` is 12.0.0) |
| 7 | pad |
| 8–11 | the DSP version; `FF FF FF FF` when the firmware has none (S1: "only present on Pro Controller with updated firmware") |

Bytes 0–2 of the `C0 02` reply are the same version. The rest of
`C0 02` has no public description. The factory data at `0x13000` holds
no firmware version: S1 names its `01 00` "unknown", and the update
does not change the factory block. `bcdDevice` (1.01 in S2) is not the
firmware version.

**The versions in public sources.** Nintendo publishes no version
numbers for controller firmware: its Switch 2 system update history
names a controller update (21.0.0, 2025-11-11: the audio mode of the
Pro Controller 2) but no number. The controllers' own replies show
1.0.14 (S1's example), 1.1.5 (S2), 2.0.0 (a Pro Controller 2 in a
public test fixture) and 2.1.4 (S8, 2026-04-25). S8's PR #1766 says
that a console with the latest system took 2.1.4 as old, so a newer
version exists. No public source gives its number.

**The choice: 3.0.0** (`03 00 00`, in `10 01` and in `C0 02`;
`switch2_pro::FIRMWARE_VERSION`). The current version is not known, so
the pad reports a high but plausible value: one major version above
the highest public one. A 2.x version can be lower than the current
one. PR #1766 reports that 20.0.0 stopped the offer, so the console
takes a higher version as current (a quirk, not a test of ours). The
other bytes stay S2's: type `02`, Bluetooth 12.0.0, no DSP version.
`bcdDevice` stays 1.01, with the two interfaces of S2.

**The risk.**
- The console can compare for equality, not "higher or the same". Then
  only the real current version stops the offer.
- The console can take the missing DSP version as old, and offer a DSP
  update.
- A version of 2.0.0 or more can tell the console that the controller
  has newer functions (S1: the headset audio is "only from controller
  firmware 2.0.0+"). The pad has no audio interface.
- A later real version above 3.0.0 brings the offer back.

The pad still refuses an update (`0D`: "not done"), so an offer does
no harm: the owner dismisses it. The round decides
([M4 rounds](../m4-rounds.md)). If the offer stays, the next steps are:
the DSP bytes of a 2.x reply (`00 02 03 00`, S8), then `bcdDevice` 3.00.

### Can we fake it? Yes: no authentication

The console asks for nothing that the pad cannot give:

- The pairing uses a key that both sides compute from public data (B1 is
  a constant). AES-128 is a public algorithm. It is not a signature, and
  no secret of Nintendo's is in it.
- No other command in S2 carries a challenge. The flash reads are
  factory data (the serial, the colours, the calibration).
- S6 reports that an RP2040 passes as a Pro Controller 2 on the console
  (a quirk, not a test of ours).

So the identity is worth building. **The console decides**: until a
round on a Switch 2, this is a proposal.

### Linux

Linux 7.4 has a driver for the Switch 2 controllers (S5). The owner's
kernel is 7.3, so no driver binds the bulk interface today; hid-generic
can take interface 0. So there is no vpad test now. When the owner's
kernel has the driver, a vpad test can check the init and the report
through it.

### The Joy-Con 2 as a check (owner's question, 2026-10-30)

The owner has Joy-Con 2, but no charging grip, so a capture of them on
Linux is on Bluetooth LE only.

**What they share with the Pro Controller 2 (S1).** The same command set
and header (`0x91` requests, the same command and subcommand numbers);
on Bluetooth the commands go to GATT handle `0x0016` and the replies come
on `0x001E`, with transport `0x01` and `10 78` in reply bytes 4–5. The
same pairing (`15 01`, `15 04`, `15 02`, `15 03`), with the same fixed
B1. The same flash map (`0x13000` factory data, `0x13080` calibration).
The common input report `0x05`.

**What differs.** The Joy-Con 2 has its own report (`0x07` left, `0x08`
right) and its own rumble report (`0x01`, one actuator). The Pro
Controller's report `0x09` and its button bits cannot come from a
Joy-Con.

**A capture that checks our values.** A Python script with `bleak`
(Linux, BlueZ) that plays the console's side to one Joy-Con 2:

1. Scan for the Joy-Con (Nintendo company ID `0x0553` in the
   advertisement, S1); connect; do not start a BlueZ pairing (SMP makes
   the controller disconnect, S1).
2. Enable notifications on handle `0x001E` (the command replies).
3. Send these to `0x0016`, and record each reply with its time:
   `02 04` reads of `0x13000`, `0x13080`, `0x13040`, `0x13100`; `10 01`;
   `15 01`; `15 04` with S1's A1; `15 02` with S1's A2; `15 03`.
4. Send `15 02` again with a new random A2 and record the answer.

What it checks: the reply header bytes; that B1 is S1's constant; that
the answer to S1's A2 is S1's answer (the identity's test vector); that
the answer to a new A2 is AES-128 under the LTK, as the identity
computes it (a host test can take the record as a fixture); the factory
data and the calibration format. It does not check USB, the report
`0x09` or the C, GL and GR bits. A `btmon` log during the script keeps
the raw packets. Caution: `15 03` writes a pairing entry into the
Joy-Con's flash; the Joy-Con keeps two entries (S1), so pair it with the
Switch 2 again after the capture.

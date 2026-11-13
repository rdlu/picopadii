---
title: "The console details"
weight: 5
description: "What each mode reports to the host: the USB IDs, the interfaces, the report, the control channel, the rumble, the remote wakeup, the Switch 2 Pro's firmware version, and the Xbox 360 key file."
keywords: [USB ID, VID, PID, XInput, XInput++, HID, keyboard, HORI, Switch Pro, Switch 2 Pro, PS3, DualShock 3, interfaces, serial, PADP, EP0, vendor interface, remote wakeup, firmware version, XSM3, key file]
---

Each mode of the pad is a USB **identity**: a USB device of its own,
with its own IDs, interfaces and reports. This page tells what each
identity reports to the host. The [modes](../guide/modes/_index.md)
pages of the guide tell which mode to use on which console.

## The identities

| Mode (menu) | padctl key | Boot key | USB ID | Product string | For |
|---|---|---|---|---|---|
| XInput++ | `xinput-plus` | R1 | `1209:0005` | the pad's name | Windows and Linux, with the channel on Windows |
| Switch Pro | `switch-pro` | B1 | `057E:2009` | `Pro Controller` | Switch 1 (the Switch 2 takes it too) |
| Switch 2 Pro | `switch2-pro` | none | `057E:2069` | `Switch 2 Pro Controller` | Switch 2 |
| Xbox | `xinput` | B2 | `045E:028E` | `Controller` | Windows, Linux, Steam |
| HID | `hid` | B3 | `1209:0001` | the pad's name | any PC, with no driver |
| Keyboard | `keyboard` | R2 | `1209:0002` | the pad's name and ` Keyboard` | a PC, a BIOS, a KVM switch |
| Switch | `switch` | L2 | `0F0D:0092` | `POKKEN CONTROLLER` | Switch 1 and Switch 2 (HORI) |
| PS3 | `ps3` | none | `054C:0268` | `PLAYSTATION(R)3 Controller` | PS3 (not tested yet) |
| Learn | `learn` | R3 | `1209:0003` | `picopadii (S16) Learn` | the learn tool on a PC |

- The order is the menu's order. Learn mode is a tool mode: it is not
  in the menu, and it is for one boot only.
- Hold the boot key at plug-in to start in that mode for one boot
  ([boot keys](../guide/boot-keys.md)).
- `045E:028E`, `0F0D:0092`, `057E:2009`, `057E:2069` and `054C:0268`
  are **borrowed IDs** of real products (Microsoft, HORI, Nintendo,
  Sony). The consoles and
  the drivers know them. `1209:000x` are pid.codes test IDs.
- `1209:0004` is kept for the config identity (M8). No mode uses it yet.
- **The pad's name** is the product string of HID, XInput++ and the
  keyboard. A new name shows there after the next plug-in. The borrowed
  identities keep the string of the real product.

## The interfaces

| Mode | Device class | Interfaces | Serial |
|---|---|---|---|
| XInput++ | `00` (composite), USB 2.1 | 0: the gamepad, `FF/5D/01`. 1: the vendor interface, `FF/70/02` | none |
| Switch Pro | `00`, `bcdDevice` 2.10 | 0: HID, IN `0x81` and OUT `0x01`, 8 ms | `PADP` |
| Switch 2 Pro | `EF/02/01`, `bcdDevice` 1.01 | 0: HID, IN `0x81` and OUT `0x01`, 4 ms. 1: the command interface `FF/00/00`, bulk `0x02` and `0x82`. An IAD for each | `PADP` |
| Xbox | `FF/FF/FF`, `bcdDevice` 1.14 | 0: the gamepad `FF/5D/01`. 1: `FF/5D/03`. 2: `FF/5D/02`. 3: the security interface `FF/FD/13` | `PADP` |
| HID | `00`, USB 2.1 | 0: HID gamepad, IN `0x81`, 1 ms. 1: the vendor interface, `FF/70/02` | none |
| Keyboard | `00`, USB 2.1 | 0: HID boot keyboard (`03/01/01`), IN `0x81`, 1 ms. 1: the vendor interface, `FF/70/02` | none |
| Switch | `00` | 0: HID, IN `0x81` and OUT `0x02`, 1 ms | none |
| PS3 | `00`, `bcdDevice` 1.00 | 0: HID, OUT `0x02` and IN `0x81`, 1 ms | none |
| Learn | `00` | 0: HID, IN `0x81`, 1 ms | none |

**The Xbox mode has the four interfaces of a real Xbox 360 pad, and no
more.** With a fifth interface (the vendor interface), Windows gave the
whole device to its Xbox 360 driver, and the driver failed with Code
10. So the Xbox mode has no vendor interface. XInput++ is the answer for
Windows. It has its own ID, so Windows makes it a composite device. The
channel then gets an interface of its own.

## What each mode reports

| Mode | The report | From the host |
|---|---|---|
| XInput++ | the Xbox 360 report, 20 bytes | rumble, the player LED |
| Switch Pro | the full report `0x30`, 64 bytes, with the motion data as zeros | HD rumble, the player lights |
| Switch 2 Pro | the report `0x09`, with C, GL and GR; no motion data | rumble, the player lights |
| Xbox | the Xbox 360 report, 20 bytes | rumble, the player LED |
| HID | 9 bytes: 14 buttons, a hat, two sticks, two triggers | nothing |
| Keyboard | the 8-byte boot report: the modifiers and six keys | the keyboard LEDs (Caps Lock and the others) |
| Switch | 8 bytes: the buttons (Home and Capture too), a hat, two sticks | nothing (an 8-byte report that the pad drops) |
| PS3 | the DualShock 3 report, 49 bytes: the buttons, the sticks, a pressure for each button (0 or 0xFF), a pad at rest; and the feature reports on EP0 | rumble (SET_REPORT on EP0), the player LEDs (dropped) |

- **Rumble as light.** The pad shows the host's rumble strength on its
  LEDs. Each profile sets how ([key colours](key-colours.md#the-lights-under-rumble)).
- **The Switch face buttons go by position**: South is B, East is A,
  West is Y, North is X.
- **C, GL and GR** are in the Switch 2 Pro report only. No factory key
  sends them: a profile's key map gives them. In the other modes, a key
  mapped to them sends nothing. In the owner's round, C opened
  GameChat, and the Test Input Devices screen showed C, GL and GR
  ([M4 rounds](../m4-rounds.md#results-2026-11-04-build-d9dac03-the-owner)).
- **The Switch Pro address** comes from the flash's unique ID, so it
  is the same at each plug-in. The Switch 2 Pro gets a new random
  address at each boot.
- **The HID gamepad** gives each button the Linux code that xpad gives
  an Xbox 360 pad, so SDL maps it with no database entry. The button
  numbers that Windows shows are not checked yet.
- **The keyboard** sends six keys at once. With a seventh key, the six
  key bytes read `ErrorRollOver`, and the host keeps the keys it had.

### Where each mode was tested

| Mode | Tested on |
|---|---|
| XInput++ | Windows (pass, 2026-10-30); Linux with xpad |
| Switch Pro | Switch 1 (Super Smash Bros. Ultimate) and Switch 2 (Hollow Knight: Silksong), with rumble as light; Linux with hid-nintendo |
| Switch 2 Pro | Switch 2, with rumble as light, C, GL and GR |
| Switch (HORI) | Switch 1 and Switch 2 |

The [M4 rounds](../m4-rounds.md) page has the results.

## The control channel in each mode

The control channel is how padctl and gamepadii talk to the pad. It
answers in every mode but learn mode, next to the controller: the pad
stays a controller while a program uses the channel ([what picopadii adds](../guide/what-picopadii-adds.md#settings-from-a-program-while-you-play)).
A program first looks for a passive mark, so that it sends no request
to a real product with the same ID.

| Mode | Where the channel answers | The passive mark |
|---|---|---|
| XInput++, HID, keyboard | EP0, and the vendor interface (`FF/70/02`, IN `0x87`, OUT `0x07`, 64 bytes, 1 ms) | the vendor interface and its string `pad-proto control channel` |
| Xbox, Switch Pro, Switch 2 Pro | EP0 only | the serial number `PADP` |
| Switch (HORI), PS3 | EP0 only | none: a program sends `Hello` |
| Learn | none | none |

- On EP0, a request is a vendor request: `bRequest` `0x70`, `wIndex`
  `0x70nn`. The kernel driver of the pad stays bound.
- On Windows, WinUSB binds the vendor interface through the Microsoft
  OS 2.0 descriptors. The device interface GUID is
  `{322E3D9D-9982-41F8-9303-AB4256016C2F}`. Windows reaches the channel
  in XInput++ and HID, not in the Xbox mode.
- No driver matches subclass `70`, so xpad and usbhid leave the vendor
  interface free.

## Remote wakeup

A press of **Home** (Guide on Xbox) wakes a host that suspended the USB
bus. Three things must be true:

1. **The identity declares remote wakeup.** XInput++, the Xbox mode and
   the Switch Pro do, as the real controllers do. The Switch 2 Pro does
   not: the real Pro Controller 2 declares none. HID, the keyboard, the
   HORI mode, the PS3 mode and learn mode do not.
2. **The host enabled it** before the suspend.
3. **Home went down during the suspend.** No other key wakes the host,
   so a bumped pad does not wake a PC.

A Home press stays in the reports until the host has read one of them.
So a short tap is not lost.

**In a suspend** the pad goes dark: 1.5 s after the host suspends the
bus, the LEDs and the OLED go off. They come back at the resume. A Home
press in a suspend shows a sign for 1.5 s. The OLED shows `Wake / sent`,
`Wake / refused` or `Wake / off` (no wake possible). The keys blink
white 3 times.

What the rounds found ([M4 rounds](../m4-rounds.md#the-sleep-and-wake-round-the-synchronized-message)):

| Host | Result |
|---|---|
| Linux PC, Switch Pro mode | pass: Home sends the wake, and the host resumes the port. Linux allows the wake only while a program holds the pad's input device open |
| Switch 1, Switch Pro mode | the console does not enable remote wakeup. It wakes by itself, reads the report, and finds Home. After a short wait, two Home presses wake it |
| Switch 2 | the console cuts the power of its USB ports in a deep sleep, with any device. So the pad cannot wake a Switch 2 from a deep sleep. A Home press in the first seconds of a sleep wakes it |

**On Linux**, the kernel lets a USB device wake the PC only when the
device's `power/wakeup` file says `enabled`. For most devices the
default is `disabled`. As root:

```sh
# Find the pad: the file idProduct holds 028e in the Xbox mode.
grep -l 028e /sys/bus/usb/devices/*/idProduct
echo enabled > /sys/bus/usb/devices/<pad>/power/wakeup
```

The USB controller must also be allowed to wake the PC
(`/proc/acpi/wakeup`, the firmware setup).

## The Switch 2 Pro's firmware version

A Switch 2 reads the firmware version of a Pro Controller, and offers
an update when it takes the version as old. In the first round, the pad
reported 1.1.5, and the console offered an update. Now the pad reports firmware
**3.0.0** (`03 00 00`) in the replies to `10 01` and `C0 02`. The pad
refuses a firmware update (command `0D`): nothing on the pad changes.

In the owner's round 2 ([M4 rounds](../m4-rounds.md#the-switch-2-pro-round-2-the-firmware-version-c-gl-gr)):

- At plug-in, the console offered no update.
- The first "Update Controllers" check said that the controllers are
  up to date.
- A later check offered an update. "Yes" failed with a general message,
  because the pad refuses it. The pad worked after it.

> [!NOTE]
> If the console offers a controller update for the pad, you can
> dismiss it. If you accept it, the update fails, and the pad stays as
> it is. This item is open, with low priority.

## The Xbox 360 key file

> [!IMPORTANT]
> **M6, not yet tested on a console.** This part is for the Xbox 360
> console, with the xsm3 build of the firmware only. The default
> firmware does not have it.

An Xbox 360 console checks a wired controller (XSM3). The xsm3 build of
the firmware answers that check in the Xbox mode. To answer, it needs
the **key material**: four keys, an S-box and a table, 448 bytes.

**The keys are your own.** The repository does not have them, and
never will. You give them to the pad in a **key file**. The pad keeps
them in its flash, and never sends them back.

### The key file

A text file. One line for each part: the part's name, white space, and
the part's bytes in hex, with no spaces between the digits. A line that
starts with `#` is a comment. A blank line is skipped. Each part comes
once, in any order:

| Part | Bytes |
|---|---|
| `k_1d` | 16 |
| `k_1e` | 16 |
| `k_root_23` | 16 |
| `k_root_24` | 16 |
| `sbox` | 256 |
| `table` | 128 |

```text {filename="xsm3-keys.txt"}
# My XSM3 key material. Never share this file.
k_1d      <32 hex digits>
k_1e      <32 hex digits>
k_root_23 <32 hex digits>
k_root_24 <32 hex digits>
sbox      <512 hex digits>
table     <256 hex digits>
```

An error in the file names the line and the part, never a value.

### The commands

| Command | What it does |
|---|---|
| `padctl xsm3 load FILE` | checks each part and its length, writes the key material to the pad's flash, and reads back its CRC-32. The pad uses it from the next plug-in in the Xbox mode |
| `padctl xsm3 status` | stored or not, the CRC-32, whether the responder runs, its answers and refusals since the boot, the last refusal, the longest step. Only reads |
| `padctl xsm3 status FILE` | the same, and whether the pad has the key material of FILE (by the CRC-32) |
| `padctl xsm3 erase` | erases the key material from the pad's flash. The responder stops at the next plug-in |

A wrong key file loads with no error: the pad cannot check the keys.
The console's check then fails, and `xsm3 status` shows a `mac`
refusal. Compare with `padctl xsm3 status FILE`.

> [!WARNING]
> - **Never share the key file.** Never put it in a repository, an
>   issue or a log.
> - **Never share a flash backup** of a pad with the key material
>   ([backup and restore](profile-files.md#the-flash-backup)). A config
>   backup does not have it.
> - **Do not share the xsm3 UF2.** It is built from the xsm3 crate,
>   which is not published. It does not have the keys.
> - **A factory reset erases the key material.** Load it again after
>   one. A firmware flash keeps it.

More: [design §5, remote wakeup](../design/platforms.md#remote-wakeup-2026-11-03),
[design §5.2](../design/switch2-pro-notes.md#the-firmware-version-2026-10-30-after-the-first-switch-2-round),
[design §5.3, the XSM3 responder](../design/console-auth.md#441-as-built-m6-2026-11-04),
[design §8.6 and §8.11](../design/control-channel.md),
[the protocol reference](../../crates/padii-proto/PROTOCOL.md).

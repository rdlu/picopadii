---
title: "Set-up"
weight: 3
description: "The first plug-in of the pad, the parts of the Haute42 S16, the names of its keys, and a firmware update in BOOTSEL."
---

This page tells you how to connect the pad for the first time. It also
gives the names of the keys, the screen and the LEDs, and tells you how
to update the firmware.

Is picopadii not on the pad yet? Then [install it](install.md) first.

![The Haute42 S16 with picopadii, connected to a PC by its USB cable](images/photos/s16-on-desk.jpg)

## The first plug-in

{{% steps %}}

### Connect the cable

Connect the pad to the PC or to the console with a USB cable. Use a
cable that carries data: a cable for a charge only does not work. On a
Switch, connect the pad to the dock.

### Look at the screen

For about a second the screen shows the name of the pad. Then it shows
the main screen. The first line of the sidebar, at the right, shows the
mode: `Xbox` in the factory settings.

### Select the mode for your console

The factory default mode is Xbox, for a PC. For a Switch, hold
<kbd>B1</kbd> while you connect the pad: the pad starts as a Switch Pro
Controller. The [boot keys](boot-keys.md) page has all the keys. The
[modes](modes/_index.md) page tells you which mode to use on each
console and PC.

### Play

The pad needs no program on the computer and no driver. The
[menu](menu.md) changes the settings on the pad itself.

{{% /steps %}}

## The parts of the pad

![The Haute42 S16: the name of each key, and the Xbox button under it](images/layout/s16-layout.svg)

| Part | What it does |
|---|---|
| 16 large keys | The game keys. Each large key has an LED under it. |
| 5 small keys, in the top row | <kbd>TURBO</kbd>, <kbd>A2</kbd>, <kbd>A1</kbd>, <kbd>S1</kbd> and <kbd>S2</kbd>. They have no LED. |
| The Fn key | The <kbd>TURBO</kbd> key is also the Fn key. Hold it to open the menu and the layers. See [the menu](menu.md). |
| The screen (OLED) | 128 × 64 pixels. It shows the profile, the keys, the mode and the last inputs. See [the OLED screens](oled.md). |
| The LEDs | One LED under each large key. See [the LEDs](leds.md). |
| The USB port | The pad gets its power and its data through the USB cable. It has no battery. |

![The S16 from the front: the screen at the left, the 16 large keys, and the 5 small keys in the top row](images/photos/s16-keys.jpg)

## The names of the keys

The guide uses the names that the screen shows. A game sees a different
name for each key, from the mode:

| Key | Xbox modes (Xbox, XInput++, HID, Keyboard) | Switch modes | PlayStation name |
|---|---|---|---|
| <kbd>B1</kbd> | A | B | Cross |
| <kbd>B2</kbd> | B | A | Circle |
| <kbd>B3</kbd> | X | Y | Square |
| <kbd>B4</kbd> | Y | X | Triangle |
| <kbd>L1</kbd> / <kbd>R1</kbd> | LB / RB | L / R | L1 / R1 |
| <kbd>L2</kbd> / <kbd>R2</kbd> | LT / RT | ZL / ZR | L2 / R2 |
| <kbd>S1</kbd> | Back | − (Minus) | Select |
| <kbd>S2</kbd> | Start | + (Plus) | Start |
| <kbd>A1</kbd> | Guide | Home | PS |
| <kbd>A2</kbd> | (no button) | Capture | |
| <kbd>L3</kbd>, <kbd>L3B</kbd> | LS (left stick click) | LS | L3 |
| <kbd>R3</kbd> | RS (right stick click) | RS | R3 |
| <kbd>LEFT</kbd>, <kbd>DOWN</kbd>, <kbd>RIGHT</kbd>, <kbd>UP</kbd>, <kbd>UP2</kbd> | the D-pad | the D-pad | the D-pad |

- The Switch modes use the Switch's positions: <kbd>B1</kbd>, at the
  bottom left of the four, is B on the Switch, as on a Nintendo pad.
- <kbd>UP</kbd> is the large thumb key. <kbd>UP2</kbd> is the second Up
  key, above the left hand. Both send Up.
- <kbd>L3</kbd> and <kbd>L3B</kbd> both send the left stick click.
- The PlayStation names are for reference only: the pad has no
  PlayStation mode yet. See [the modes](modes/_index.md).
- A profile can change what each key sends. The table shows the factory
  profile.

## A firmware update (BOOTSEL)

The pad gets a new firmware in **BOOTSEL**, the USB boot mode of its
chip. In BOOTSEL the pad is a USB drive on the computer. It is not a
controller, and its keys do nothing.

The firmware file comes from GitHub releases (to come). Until then,
build it: see Developers → [Build and flash](../developers/build-and-flash.md#5-make-the-uf2-files).

To put the pad into BOOTSEL, do one of these:

| How | When |
|---|---|
| Hold <kbd>S1</kbd> + <kbd>S2</kbd> while you connect the pad | The pad is not connected. |
| Hold <kbd>S1</kbd> + <kbd>S2</kbd> + <kbd>A1</kbd> for 2 seconds | The pad runs. This works in every page and layer. |
| The menu: **Maintenance**, **BOOTSEL**, then hold <kbd>S2</kbd> for 2 seconds | The pad runs. See [the menu](menu.md#bootsel). |
| `padctl bootsel` on the computer | The pad runs and is connected to a computer. See [padctl](../advanced/padctl.md). |
| Hold the BOOT button on the bottom of the pad while you connect it | Always: also when the firmware does not start. See [the BOOT button](install.md#the-boot-button). |

Then update the firmware:

{{% steps %}}

### Find the drive

The computer shows a new USB drive. On the RP2040 (the S16) its name is
`RPI-RP2`.

### Copy the UF2 file

Copy the firmware file (a `.uf2` file for your pad's chip) to the drive.

### Wait

The pad writes the file, then starts the new firmware by itself. The
drive goes away, and the screen shows the name of the pad.

{{% /steps %}}

{{< callout type="info" >}}
A firmware update keeps your settings and your profiles.
{{< /callout >}}

To keep a copy of them first, see
[profile files, backup and restore](../advanced/profile-files.md).

To leave BOOTSEL with no update, disconnect the pad and connect it
again. The firmware on the pad does not change.

More: [design §6.7, the boards and the models](../design/boards-and-models.md),
[design §7.4, the hotkeys and the Fn key](../design/configuration.md#74-hotkeys-and-the-fn-key).

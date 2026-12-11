---
title: "Install picopadii"
weight: 2
description: "Install the picopadii firmware with BOOTSEL: on a pad that has GP2040-CE, on a pad with no firmware, and back to GP2040-CE."
keywords: [install, BOOTSEL, UF2, RPI-RP2, GP2040-CE, web-config, backup, first start]
---

This page tells you how to put picopadii on your pad for the first time.
You need no program: the computer's file manager is enough.

{{< callout type="warning" >}}
picopadii does not read the GP2040-CE settings. At its first start it
erases them. Make a backup of your GP2040-CE settings first (step 1
below).
{{< /callout >}}

## What you need

| What | Note |
|---|---|
| The pad | Today the firmware is for the Haute42 COSMOX S16 only. Do not install it on another pad. |
| A USB cable that carries data | A cable for a charge only does not work. |
| A computer | Windows, macOS or Linux. It needs no driver. |
| The firmware file | A `.uf2` file for the S16. Download `picopadii-<version>-s16-rp2040.uf2` from the latest [GitHub release](https://github.com/rdlu/picopadii/releases/latest). To build it yourself, see [build and flash](../developers/build-and-flash.md#5-make-the-uf2-files). |

Each install uses **BOOTSEL**, the USB boot mode of the pad's chip. The
chip has it in its read-only memory, so no firmware can remove it. In
BOOTSEL the pad is a USB drive named `RPI-RP2`, and its keys do nothing.

## From GP2040-CE

Most Haute42 pads come with GP2040-CE, or with Haute42's own build of
it.

{{% steps %}}

### Make a backup of your GP2040-CE settings

1. Hold <kbd>S2</kbd> while you connect the pad. GP2040-CE starts its
   web-config mode.
2. On the computer, open `http://192.168.7.1` in a browser.
3. Open **Data Backup and Restoration**, then **Backup To File**.
4. Keep the file. picopadii cannot read it, but you need it to go back
   to GP2040-CE.

### Put the pad into BOOTSEL

Do one of these. All three are GP2040-CE functions:

| How | Note |
|---|---|
| Hold <kbd>S1</kbd> + <kbd>S2</kbd> + <kbd>UP</kbd> while you connect the pad | The easiest way. |
| In the web-config page: **Reboot**, then **USB (BOOTSEL)** | When the page is open after step 1. |
| Release all keys, then hold <kbd>S1</kbd> + <kbd>B3</kbd> + <kbd>B4</kbd> for 4 seconds | While GP2040-CE runs as a controller. |
| Hold the **BOOT button** on the bottom of the pad while you connect it | When the key combos do not work. See [the BOOT button](#the-boot-button). |

The screen goes dark, and the computer shows the `RPI-RP2` drive.

### Copy the firmware file

Copy the picopadii `.uf2` file to the `RPI-RP2` drive.

### Wait for the first start

The pad writes the file and starts picopadii by itself. The drive goes
away. At the first start picopadii erases the GP2040-CE settings, and
starts from its factory settings. The screen shows the name of the pad,
then the main screen in the Xbox mode.

{{% /steps %}}

Continue with [the set-up](set-up.md).

### Your GP2040-CE profiles

picopadii does not copy your GP2040-CE settings: the button maps, the
LEDs, the hotkeys. Set your profiles again with [the menu](menu.md) or
with [profile files](../advanced/profile-files.md). A transfer of the
GP2040-CE backup into picopadii profiles is a job for gamepadii, the
configuration program. Its guide for this is to come.

## On a pad with no firmware

A new RP2040 board with an empty flash has no firmware to start. It goes
to BOOTSEL by itself when you connect it.

1. Connect the pad. The computer shows the `RPI-RP2` drive.
2. Copy the picopadii `.uf2` file to the drive.
3. Wait. The pad starts picopadii from its factory settings.

A pad with an other firmware: use the BOOTSEL method of that firmware,
or [the BOOT button](#the-boot-button). Then do steps 2 and 3.

## The BOOT button

The S16 has a small **BOOT button** on its bottom. It is the BOOTSEL
button of the chip, so it works with every firmware, and with a
firmware that does not start.

1. Disconnect the pad.
2. Hold the BOOT button.
3. Connect the pad, then release the button. The computer shows the
   `RPI-RP2` drive.

A press while the pad runs does nothing: hold it at plug-in. We do not
know if the other Haute42 models have this button.

## Back to GP2040-CE

You can go back at any time.

{{% steps %}}

### Put the pad into BOOTSEL

Hold <kbd>S1</kbd> + <kbd>S2</kbd> while you connect the pad. Other ways
are in [the set-up](set-up.md#a-firmware-update-bootsel).

### Copy the GP2040-CE file

Get the GP2040-CE `.uf2` file for the Haute42 COSMOX from the GP2040-CE
releases. Copy it to the `RPI-RP2` drive.

### Restore your GP2040-CE settings

GP2040-CE does not find its settings, so it starts from its factory
settings. Hold <kbd>S2</kbd> while you connect the pad, open
`http://192.168.7.1`, then **Data Backup and Restoration** and
**Restore From File**. Select the backup from the first step of the
install.

{{% /steps %}}

GP2040-CE checks its settings with a checksum, so it does not read the
picopadii settings. An erase of the whole flash before the change is
not necessary.

More: [design §7.3, the import from GP2040-CE](../design/configuration.md#73-import-from-gp2040-ce).

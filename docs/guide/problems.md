---
title: "Common problems"
weight: 21
description: "Fixes for the pad: the console or PC does not see it, a setting does not stay, the Switch 2 update offer and the Synchronized message, sleep and wake, the crash page, BOOTSEL, and dark LEDs."
---

## The console or PC

### The console or PC does not see the pad

- Look at the first line of the sidebar: is the mode correct for this
  console? See [which mode to use](modes/_index.md#which-mode-to-use).
  Connect the pad again with the correct [boot key](boot-keys.md) held.
- Look at the right end of the top line. `no USB` means that the host
  does not read the pad in this mode. Try another mode.
- Use a USB cable that carries data, not a charge-only cable.
- A PlayStation or an Xbox console does not accept the pad yet. See
  [PlayStation and Xbox consoles](modes/_index.md#playstation-and-xbox-consoles).

### The game gets no input

- Is the menu or a layer open? While one is open, the game gets no
  input. Press <kbd>A1</kbd> to close it.
- Is the screen dark? The zen off state turns off the screen and the
  LEDs, but the keys still work. Tap <kbd>TURBO</kbd> to go back to
  normal.
- Does the screen show `RELAY`? The relay sends only the controller on
  the host port, not the S16's keys. See
  [an added controller](added-controller.md#common-problems).

### The pad starts in the wrong mode

- With no boot key, the pad starts in the default mode, or in the mode
  of the profile that starts. See [which mode starts](boot-keys.md#which-mode-starts).
- Two or more boot keys held at plug-in count as none.
- After a crash, the pad does not read the boot keys.

## Settings

### A change is gone after a plug-out

The change was not saved. A floppy disk in the top line shows unsaved
settings. Save in the menu (**Save**) or with <kbd>A2</kbd> in a layer.
See [keep and save](menu.md#keep-and-save).

### The mode changes back at the next plug-in

The **Input mode** entry and the mode picker make the new mode the
default mode in RAM only. Save after the restart. A boot key never
changes the default mode.

### The pad starts with P1, not with the profile that I used

A profile switch on the pad lasts until the plug-out. The profile at
plug-in is the default profile. See [the profile at plug-in](profiles.md#the-profile-at-plug-in).

### A key presses again and again

Turbo is on for that key: the key has a ring inside its circle on the
screen. Hold <kbd>TURBO</kbd> and press the key to turn turbo off. See
[turbo](turbo-and-zen.md).

### The screen and the LEDs go dim or off when I tap TURBO

A tap of <kbd>TURBO</kbd> starts the zen mode. Tap again to go on to off
and then normal. To stop this, set the menu's **Zen** page, **Turbo
tap** row, to `Off`. See [the zen mode](turbo-and-zen.md#the-zen-mode).

### The menu opens when I hold TURBO for a long time

Fn held alone opens the menu after the menu hold time (3 seconds). Make
the time longer on the menu's **Turbo** page, **Menu hold** row (up to
10 seconds).

### The LEDs are off or very dark

- The brightness is 0: the sidebar shows `LED off`. Press
  <kbd>RIGHT</kbd> (LED) in the quick settings, or set the brightness in
  the menu's **LEDs** page.
- The brightness is low. Below 20 % the LEDs show few colours.
- In the zen mode, the state Zen shows the LEDs at 10 %, and the state
  Off turns them off.
- The Home key (<kbd>A1</kbd>) and the other small keys have no LED.

## Nintendo Switch 2

### "Update Controllers" offers an update for the pad

In the Switch 2 Pro mode the console can offer a controller update. If
you select it, the update fails with a short message. This does no
harm: the pad refuses the update and stays as it is. Dismiss the offer.

### The console shows "Synchronized" after a wake

In the Switch 2 Pro mode the console shows "Synchronized" when it wakes.
The pad works as before. This message does no harm.

## Sleep and wake

### The pad goes dark when the console sleeps

This is correct. 1.5 seconds after the console or PC sleeps, the pad
turns off its LEDs and its screen. They come back at the wake.

### Home does not wake the console

| Console | What to do |
|---|---|
| Switch | Press Home (<kbd>A1</kbd>) a few times, with a short pause. In the owner's test in the [Switch Pro](modes/switch.md) mode, two presses woke it. |
| Switch 2 | A wired pad cannot wake the Switch 2 from a deep sleep: the console turns its USB ports off. Only a Home press in the first seconds of a sleep wakes it. Use the console's power button. See [Switch 2 Pro](modes/switch-2.md#sleep-and-wake). |
| PC | The PC must allow the controller to wake it. On Linux this is usually off. Only the Xbox, XInput++ and Switch Pro modes can wake a PC. See [remote wakeup](../design/platforms.md#remote-wakeup-2026-11-03). |

The screen shows `Wake` / `off` when the host did not allow the wake
signal.

## Crashes and BOOTSEL

### The screen shows a crash page

The firmware crashed and the pad restarted. The crash page shows for 8
seconds, then the pad works again. It started in the default mode: it
does not read the boot keys after a crash.

1. Take a photo of the crash page. It tells the developers where the
   crash came from.
2. Send the photo, the mode, and what you did before the crash to the
   developers.

A plug-out clears the crash record. The developers can also read the
record from a computer before a plug-out: see
[build and flash](../developers/build-and-flash.md).

### The pad is a USB drive and does not start

After 3 crashes with no read of the crash record, the pad does not
start the firmware again. It goes to BOOTSEL, so that a crash loop
stops. The computer shows the pad as a USB drive (`RPI-RP2` on the S16),
and no crash page shows.

- Disconnect the pad and connect it again. A plug-out clears the crash
  count, and the firmware starts.
- If the crashes come again, update the firmware (see
  [a firmware update](set-up.md#a-firmware-update-bootsel)), and report
  the problem.
- If the firmware does not start and no key combo works, hold the
  BOOT button on the bottom of the pad while you connect it. See
  [the BOOT button](install.md#the-boot-button).

### Start again from the factory settings

Make a config backup first, if you can: see
[profile files, backup and restore](../advanced/profile-files.md).

- **On the pad:** open the menu, select **Maintenance**, then
  **Factory reset**, and hold <kbd>S2</kbd> for 5 seconds. See
  [the menu](menu.md#factory-reset).
- **On a computer:** `padctl factory-reset --yes`. See
  [padctl](../advanced/padctl.md).

Both erase all the settings, the profiles, the presets and the XSM3
keys. Then the pad restarts with the factory settings.

More: [design §6.8.7, the crash page](../design/screen.md#687-the-crash-page-2026-11-04),
[design §5, remote wakeup](../design/platforms.md#remote-wakeup-2026-11-03).

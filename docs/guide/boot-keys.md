---
title: "The boot keys and the modes"
weight: 5
description: "Hold a key while you connect the pad to select its mode for that connection. With no key, the pad starts in the default mode."
---

The pad is a different controller in each mode. The key that you hold
while you connect the pad selects the mode for that connection. With no
key held, the pad starts in the default mode.

![The boot keys of the S16: the mode on each key](images/layout/s16-boot-keys.svg)

## The boot keys

| Hold at plug-in | Mode | The screen shows | For |
|---|---|---|---|
| no key | the default mode (factory: Xbox) | | |
| <kbd>B1</kbd> | Switch Pro | `SwPro` | [Nintendo Switch and Switch 2](modes/switch.md) |
| <kbd>B2</kbd> | Xbox | `Xbox` | [the PC (XInput)](modes/xinput.md) |
| <kbd>B3</kbd> | HID | `HID` | [the PC, a generic gamepad](modes/hid.md) |
| <kbd>L2</kbd> | Switch (HORI) | `Switch` | [Switch and Switch 2, as a HORI pad](modes/hori.md) |
| <kbd>R1</kbd> | XInput++ | `XIn++` | [Windows, with the pad's own tools](modes/xinput-plus.md) |
| <kbd>R2</kbd> | Keyboard | `Kbd` | [the PC, as a keyboard](modes/keyboard.md) |
| <kbd>R3</kbd> | Learn | `Learn` | a tool for developers (below) |
| <kbd>S1</kbd> + <kbd>S2</kbd> | BOOTSEL | (dark) | [a firmware update](set-up.md#a-firmware-update-bootsel) |
| a boot key + <kbd>L3</kbd> | that key's mode and a capture | `REC` | [a log of the USB host, for developers](#a-capture-of-the-usb-host) |

{{% steps %}}

### Hold the key

Hold one boot key. Do not hold other keys.

### Connect the pad

Connect the USB cable while you hold the key.

### Release the key

Release the key when the main screen shows. The first line of the
sidebar shows the mode.

{{% /steps %}}

- **One connection only.** A boot key does not change the default mode.
  At the next plug-in with no key, the pad starts in the default mode
  again.
- **Two or more boot keys** held at once count as none: the pad starts
  in the default mode.
- The **Switch 2 Pro** and **PS3** modes have no boot key. Select them
  in the menu (below).
- **Learn** mode is for the learn tool, which makes a model file of a
  new pad. It has no Fn key and no menu. To leave it, disconnect the pad
  and connect it again. See [a new board or model](../developers/new-board.md).

## A capture of the USB host

A capture is a log of what the console or the PC does to the pad's USB
side. A developer reads it to find a problem. The pad keeps it on its
flash. Read it on the PC with `padctl capture get`
([the capture log](../advanced/padctl.md#the-capture-log)).

<kbd>L3</kbd> is the key above X (B3). It is not <kbd>L3b</kbd>, the
thumb key at the left of Up.

- **With a boot key:** hold the boot key and <kbd>L3</kbd> while you
  connect the pad. For example, <kbd>B2</kbd> + <kbd>L3</kbd> is Xbox
  with a capture.
- **Alone:** hold <kbd>L3</kbd> only. The pad starts in the mode that it
  starts in with no key, with a capture.
- **For the next connection:** in the menu, select **Maintenance**,
  then **Capture**, then press <kbd>S2</kbd>. The page shows `Armed`.
  The next connection makes a capture in its mode. Use this for the
  Switch 2 Pro and PS3 modes, which have no boot key. `padctl capture
  arm` does the same from the PC.

The screen shows `REC` and a count in place of the profile name. About
30 seconds after the host connects, the pad saves the log: `REC saved`.
`REC next` shows that the next connection makes a capture. Learn mode
never makes a capture. A new capture erases the last one.

## The default mode

The default mode is the mode for a plug-in with no key held. The
factory default mode is Xbox. To change it:

1. Hold <kbd>TURBO</kbd> (the Fn key) for 3 seconds. The menu opens.
2. Select **Default mode**, then the mode. Press <kbd>S2</kbd> to keep it.
3. Select **Save** in the menu.

The menu's **Input mode** entry restarts the pad in a mode now. See
[the menu](menu.md).

![The menu's Default mode page](images/oled/menu-mode.png)

## Which mode starts

At plug-in the pad uses the first of these:

1. the boot key that you hold;
2. the mode of the profile that starts, if the profile has a mode;
3. the default mode.

A profile can have its own mode. The pad's keys do not set it: a
profile file or gamepadii does (see [profile files](../advanced/profile-files.md)).
When the active
profile's mode is not the running mode, the screen shows an hourglass
after the mode: the mode is **pending**. The pending mode starts at the
next plug-in. See [profiles](profiles.md).

{{< callout type="info" >}}
After a crash, the pad restarts and does not read the boot keys. It
starts in the default mode.
{{< /callout >}}

See [the crash page](problems.md#the-screen-shows-a-crash-page) in the
common problems.

## Change the mode while the pad runs

A mode change makes the pad leave the USB bus and come back as another
controller. So the pad restarts to change the mode. Two ways:

- **The quick settings layer**: hold <kbd>TURBO</kbd>, press
  <kbd>S2</kbd>, then press <kbd>UP2</kbd> (Mode). The screen shows a mode on each
  boot key. Press a key to restart the pad in that mode.
- **The menu**: **Input mode**, then the mode.

Both also make the new mode the default mode, in RAM. Save to keep it
after a plug-out.

More: [design §7.4, the boot keys](../design/configuration.md#74-hotkeys-and-the-fn-key).

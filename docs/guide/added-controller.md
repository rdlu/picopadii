---
title: "An added controller"
weight: 16
description: "A Switch Pro controller or an 8BitDo receiver on the S16's second USB port: the relay sends that controller to the console or PC through the pad, and the merge adds it to the S16's keys. The host-port build only."
keywords: [added controller, host port, relay, merge, 8BitDo, Pro 3, USB Adapter 2, Switch Pro Controller, gyro, rumble, host-port build]
---

The S16 has a second USB port, the **host port**. You can connect a
controller to it: this is the **added controller**. With the **relay**,
the pad sends that controller to the console or the PC. The console or
the PC sees one Switch Pro Controller: the controller on the host port,
with its sticks, its buttons, its gyro and its rumble.

{{< callout type="warning" >}}
The added controller needs the **host-port build** of the firmware.
The normal firmware has no host port: it has no Controller entry in
the menu, and the pad ignores a controller on the port. See
[get the host-port build](#get-the-host-port-build).
{{< /callout >}}

## What the relay does

- The pad restarts as a **Switch Pro Controller**. Use it on a Switch
  or a PC.
- The pad sends a copy of each report of the added controller. The
  sticks, the buttons, the gyro and the battery come from that
  controller.
- **The S16's own keys are not in the report.** <kbd>TURBO</kbd> (the
  Fn key) still opens the menu.
- **Rumble** from the game goes to the added controller.
- While the menu is open, the console or the PC gets no input.

The pad is not a USB hub. The console or the PC never sees the added
controller itself, only the S16 as a Pro Controller.

**Merge** is the other mode: the added controller's buttons, sticks,
gyro and rumble go together with the S16's keys, in the S16's own mode.
See [Merge](#merge) below.

## The controllers that work

These were tested on the S16:

| Device | Result |
|---|---|
| The **8BitDo Pro 3** with its USB receiver | Works. The relay on a Linux PC: every button, both sticks, the gyro and the rumble. |
| The **8BitDo USB Adapter 2** with a **Switch Pro Controller** over Bluetooth | Works, on a Linux PC and on a Switch 1 in its dock. Press the sync button on the adapter **and** on the controller, each time that you connect the adapter. |
| A **Switch Pro Controller** on a USB cable | Works on a PC. On a Switch dock's USB port it can take too much power: in one test the S16 went off. Use the Adapter 2 on a console. |
| The **8BitDo Ultimate** with its receiver | Worked in one desk test with the relay. Not tested more. |

Other controllers are not tested. The pad talks only to a device that
shows itself as a Switch Pro Controller. A USB keyboard shows as `USB`
on the screen, and the pad does not use it.

What is not tested:

- The Switch 2, Windows and macOS with the relay.
- The gyro and the rumble on a Switch console. The Switch 1 test used
  the buttons and the sticks.

## Turn the relay on and off

On the pad, use the menu:

{{% steps %}}

### Open the Controller page

Hold <kbd>TURBO</kbd> for 3 seconds to open the [menu](menu.md).
Select **Controller** (after **Rumble**), then **Mode**.

### Pick the mode

The page shows **Off**, **Merge** and **Relay**. A check mark is on the
mode now. Move with <kbd>UP</kbd> and <kbd>DOWN</kbd>, then press
<kbd>S2</kbd> or <kbd>B1</kbd>.

### Wait for the restart

The pad restarts. With **Relay**, it starts again as a Switch Pro
Controller. With **Off**, it starts again in the mode that it had
before the relay.

{{% /steps %}}

The change is unsaved: the floppy disk shows. To keep the relay after a
plug-out, save it (**Save** in the menu). With the relay saved, each
plug-in with no boot key starts the relay. A [boot key](boot-keys.md)
held at plug-in wins: the pad starts in that key's mode, and the relay
waits.

The bottom line of the Mode page says `Relay on or off restarts`. There
is no second question: the restart comes at once.

### From the PC

With [padctl](../advanced/padctl.md):

```sh
padctl set global added=relay            # the relay on, saved
padctl set global added=off              # the relay off, saved
padctl set global --no-save added=relay  # the relay on until the next plug-out
```

The pad restarts about 0.3 seconds after the command, at most
2 seconds after it.

### The Device and Test pages

The Controller entry has two more lines:

- **Device** shows the controller: its name, its state, its battery,
  its firmware and its report rate. With no controller: `None`.
- **Test** shows the controller's sticks, buttons and gyro, live. Press
  <kbd>B1</kbd> or <kbd>S2</kbd> on the pad: the controller buzzes for
  0.3 seconds.

The Device and Test pages stay open while you use the controller. Press
<kbd>S1</kbd> (Back) to go back.

## Merge

With Mode **Merge**, the S16 stays in its own mode (XInput, Switch Pro,
HID and the others). The added controller joins the S16's keys:

- **The buttons go by position.** The controller's B is the S16's south
  button, A east, Y west, X north. A press on the S16 or on the
  controller counts. The S16's SOCD setting applies to both.
- **The sticks.** Out of the dead zone, the controller's stick wins.
  Inside it, the S16's own stick or D-pad-as-stick counts.
- **The gyro** goes to the console or the PC in the Switch Pro mode only.
  The other modes have no motion.
- **Rumble** from the game goes to the controller.
- **No macro plays** while Mode is Merge.

Merge needs no restart: pick it on the Mode page. If the controller
stops for 0.1 seconds, its input goes. The S16's keys keep working.

### The merge's settings

The Controller entry has five more lines, after Test. They are the
active profile's settings, so each profile can have its own:

| Line | Values | At first |
|---|---|---|
| **Buttons** | On, Off: the controller's buttons and D-pad | On |
| **Sticks** | On, Off, Swap (the left stick goes to the right and back) | On |
| **Dead zone** | 0 % to 50 %, in steps of 5 % | 10 % |
| **Gyro** | On, Off | On |
| **Rumble** | On, Off | On |

Select a line, then press <kbd>LEFT</kbd> or <kbd>RIGHT</kbd> (or
<kbd>S2</kbd>, <kbd>B1</kbd>) to change it. The change counts at once.
It is unsaved: save it with **Save** in the menu. From the PC:
`padctl set profile 1 added_sticks=swap` ([host port](../advanced/host-port.md#the-merges-profile-fields)).

## The screen

### The relay screen

While the relay runs, the screen shows the relay in place of the key
map:

- The top line: `RELAY`.
- The middle: the controller, live. The two sticks, the buttons and a
  bar for the gyro move with the controller.
- Under it: the controller's name. Or one of these notes:

  | Note | What it means | What to do |
  |---|---|---|
  | `Wait for link` | The device is there, but it has no controller yet (the Adapter 2 with no link). | Press the sync button on the adapter and on the controller. |
  | `Press a button` | The device does not answer (a controller that sleeps). | Press a button on the controller. |
  | `REC 123` | A capture runs (for developers). | Nothing. |

- The column on the right: `Live` when the reports come, `Wait` when
  they stop; the battery; the reports in each second.

The screen shows every controller with the 8BitDo Pro 3's layout. The
pad cannot tell the controllers apart.

### The mark in the sidebar

The last row of the sidebar shows the host port. In the other modes too.

| Mark | What it means |
|---|---|
| no mark | Nothing on the port, or the port is off (Mode Off). |
| `USB` | A device that is not a controller, for example a keyboard. |
| the mark blinks | A controller connects. |
| `Pad+` and the battery | A controller sends its reports, Mode Merge. |
| `RLY` and the battery | The relay runs. |
| `Pad!` | The controller stopped. Connect it again. |

A short message also shows: `Pro Controller linked` (the controller's
name), `Controller lost`, and `Relay on` after the relay's restart.

More about the marks and the relay screen, with images:
[design §6.8.9](../design/screen.md#689-the-added-controller-built-2026-11-08-not-tested-on-the-s16).

## The latency

The relay adds a small delay to the controller's own delay. On a Linux
PC with the 8BitDo Pro 3 receiver, the pad added about **4 ms** in the
mean and **8.5 ms** at most. With the Adapter 2 it was 2.5 ms in the
mean and 8.3 ms at most.

Most of it is the wait for the console or the PC: it reads a Switch Pro
Controller only each 8 ms. The S16's own keys keep their 1 ms in the
other modes. In a play test on a Switch 1 the relay felt the same as a
controller on the console, or one or two frames later: the tester was
not sure.

## Common problems

### The relay screen says `Press a button`

The controller sleeps and does not answer. Press a button on it. The pad
tries again each 2 seconds, with no limit.

### The relay screen says `Wait for link`

The Adapter 2 has no controller. Press the sync button on the adapter,
then on the controller. Do this each time that you connect the adapter:
it does not link again by itself.

### The mark shows `Pad!`, or the controller does not come back

- Disconnect the controller (or its receiver) from the host port, and
  connect it again.
- **A controller that stays on through a restart of the S16** may not
  answer again. This was seen with the Switch Pro Controller on a cable,
  after Mode Off and then Merge. Disconnect it and connect it again.

### The S16 goes off when the controller connects

The controller takes too much power. A Switch Pro Controller on a cable
charges its battery from the port. On a Switch dock's USB port this
was too much. Use the 8BitDo USB Adapter 2 with the controller over
Bluetooth.

### The pad has no Controller entry

The firmware is the normal build. The menu has the Controller entry in
the host-port build only. See [get the host-port build](#get-the-host-port-build).

### The S16's keys do nothing in the game

The relay sends only the added controller. Turn the relay off (Mode
Off) to use the S16's keys.

## Get the host-port build

The host port is not in the normal firmware yet. It goes in when its
last test, a long run with no crash, passes. Until then, use the
**host-port build**:

{{% steps %}}

### Build the file

In the repository, run `mise run uf2:host-port`. The file is
`pad-rp/target/uf2/pad-rp-rp2040-m1-host-port.uf2`. See
[build and flash](../developers/build-and-flash.md) for the tools.

### Copy it to the pad

Put the pad into BOOTSEL and copy the file, as for a
[firmware update](set-up.md#a-firmware-update-bootsel). The settings
stay.

{{% /steps %}}

The host-port build runs the chip at 132 MHz in place of 125 MHz. The
host port is off until you pick Merge or Relay: with Mode Off, the build
works as the normal firmware. To go back, copy the normal UF2 file.

More for power users: [the host port with padctl](../advanced/host-port.md).

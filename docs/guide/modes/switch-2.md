---
title: "Switch 2 Pro"
weight: 2
description: "The Switch 2 Pro mode: the pad is a Nintendo Switch 2 Pro Controller, with the C, GL and GR buttons. How to select it, the update offer, and sleep and wake."
---

In the Switch 2 Pro mode the pad is a Nintendo Switch 2 Pro Controller
on USB (`057E:2069`). Use it on the Nintendo Switch 2. It has the three
buttons that only the Switch 2 Pro Controller has: C, GL and GR.

| | |
|---|---|
| Boot key | none: select it in the menu |
| The sidebar shows | `Sw2Pro` |
| Works on | Switch 2 (tested with Hollow Knight: Silksong) |
| Rumble | yes, as light on the LEDs |
| C, GL, GR | yes, when a profile puts them on keys |
| Wakes the console | only in the first seconds of a sleep, see below |

The [Switch Pro](switch.md) and [Switch (HORI)](hori.md) modes also work
on the Switch 2, but without C, GL and GR.

## Select the mode

The Switch 2 Pro mode has no boot key. Select it in the menu:

{{% steps %}}

### Open the menu

Hold <kbd>TURBO</kbd> (the Fn key) for 3 seconds.

### Restart in the mode now

Select **Input mode**, then **Switch 2 Pro**, and press <kbd>S2</kbd>.
The pad restarts as a Switch 2 Pro Controller.

### Keep it as the default

The pad now has the Switch 2 Pro as its default mode, in RAM. Select
**Save** in the menu to keep it after a plug-out. See
[the default mode](../boot-keys.md#the-default-mode).

{{% /steps %}}

## C, GL and GR

- **C** (the chat button) opens GameChat on the Home screen.
- **GL** and **GR** are the grip buttons at the back of the real
  controller.

No key sends them in the factory profile. A profile must put them on
keys: gamepadii does this. Only the Switch 2 Pro mode sends them. In the
other modes those keys send nothing.

The other buttons are the same as in the
[Switch Pro mode](switch.md#the-buttons).

## The controller update

In **System Settings** → **Controllers** → **Update Controllers**, the
console can offer an update for the pad. If you select the update, it
fails with a short message. This does no harm: the pad refuses the
update and stays as it is. Dismiss the offer, or let it fail.

## Sleep and wake

When the console sleeps, the pad goes dark after 1.5 seconds: the LEDs
and the screen turn off.

{{< callout type="warning" >}}
A wired pad cannot wake the Switch 2 from a deep sleep. In the first
seconds of a sleep the console turns its USB ports off and on, then gives
power only. It does not talk to USB devices after that.
{{< /callout >}}

- **In the first seconds of a sleep**, a press of Home (<kbd>A1</kbd>)
  wakes the console. This helps when you put the console to sleep by
  mistake. The console then shows "Synchronized" for the pad. This is
  normal for the pad; it does no harm.
- **After that**, wake the console with its power button or with
  another controller.
- The Switch 2 Pro mode does not ask for the wake signal, so the wake
  sign shows `Wake` / `off`. See [the wake sign](switch.md#sleep-and-wake).

More: [design §5.2, the Switch 2 Pro notes](../../design/switch2-pro-notes.md),
[remote wakeup](../../design/platforms.md#remote-wakeup-2026-11-03).

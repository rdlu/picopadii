---
title: "Switch Pro"
weight: 1
description: "The Switch Pro mode: the pad is a Nintendo Switch Pro Controller, for the Switch and the Switch 2. Rumble shows on the LEDs, and Home wakes the console."
---

In the Switch Pro mode the pad is a Nintendo Switch Pro Controller on
USB (`057E:2009`). Use it on the Nintendo Switch. It also works on the
Switch 2.

| | |
|---|---|
| Boot key | <kbd>B1</kbd> |
| The sidebar shows | `SwPro` |
| Works on | Switch (tested with Super Smash Bros. Ultimate), Switch 2 (tested with Hollow Knight: Silksong) |
| Rumble | yes, as light on the LEDs |
| Motion (gyro) | no: the pad sends no motion |
| Wakes the console | with Home (<kbd>A1</kbd>), see below |

## Connect

{{% steps %}}

### Dock the console

Connect the pad to a USB port of the dock.

### Hold B1 and connect

Hold <kbd>B1</kbd> while you connect the pad. The sidebar shows `SwPro`.
To make the Switch Pro the default mode, see [the default mode](../boot-keys.md#the-default-mode).

### Press a key

The console shows the pad as a Pro Controller.

{{% /steps %}}

## The buttons

The Switch modes name the buttons by their position, as on a Nintendo
pad:

| Key | Switch button |
|---|---|
| <kbd>B1</kbd> <kbd>B2</kbd> <kbd>B3</kbd> <kbd>B4</kbd> | B A Y X |
| <kbd>L1</kbd> <kbd>R1</kbd> <kbd>L2</kbd> <kbd>R2</kbd> | L R ZL ZR |
| <kbd>S1</kbd> <kbd>S2</kbd> | − + |
| <kbd>A1</kbd> <kbd>A2</kbd> | Home, Capture |
| <kbd>L3</kbd> <kbd>L3B</kbd> <kbd>R3</kbd> | left stick click, left stick click, right stick click |

The OLED history shows the Switch names: `B`, `ZL`, `(-)`, `Home`.

- **SOCD.** The Switch must not get two opposite directions at once.
  So in a Switch mode the SOCD setting "off" works as "neutral".
- **Rumble** shows as light: the LEDs blink while the game rumbles. The
  menu's **Rumble** entry sets the effect. See [the LEDs](../leds.md#rumble).

## Sleep and wake

When the console sleeps, the pad goes dark after 1.5 seconds: the LEDs
and the screen turn off. They come back when the console wakes.

To wake the console, press Home (<kbd>A1</kbd>). On the Switch, a few
presses can be necessary: in the owner's test two presses woke it. At
the first press in a sleep the screen shows a **wake sign** for 1.5
seconds, and every key blinks white 3 times (the S16's Home key has no
LED). With the LED brightness at 0, the keys do not blink.

| Wake sign | Meaning |
|---|---|
| `Wake` / `sent` | The pad sent the wake signal. |
| `Wake` / `off` | The console did not allow a wake signal. The pad keeps the Home press until the console reads it. |
| `Wake` / `refused` | The USB part of the pad refused the signal. |

On the Switch the sign is `Wake` / `off`: the console wakes when it
reads the Home press, not from a signal.

On the Switch 2, see [Switch 2 Pro: sleep and wake](switch-2.md#sleep-and-wake):
the same limits apply.

More: [design §5, the platforms](../../design/platforms.md),
[remote wakeup](../../design/platforms.md#remote-wakeup-2026-11-03).

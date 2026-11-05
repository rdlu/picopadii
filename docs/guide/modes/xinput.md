---
title: "Xbox (XInput)"
weight: 4
description: "The Xbox mode: the pad is a wired Xbox 360 controller (XInput) for Windows and Linux. The factory default mode. Not for the Xbox consoles."
---

In the Xbox mode the pad is a wired Xbox 360 controller (`045E:028E`).
Windows and Linux know this controller with no extra driver, and most PC
games read it. It is the factory default mode.

| | |
|---|---|
| Boot key | <kbd>B2</kbd>, or no key (the factory default mode) |
| The sidebar shows | `Xbox` |
| Works on | Windows ("Xbox 360 Controller for Windows"), Linux (the `xpad` driver) |
| Rumble | yes, as light on the LEDs |
| Wakes the PC | with Guide (<kbd>A1</kbd>), when the PC allows it (not yet tested in this mode) |
| Xbox consoles | no: see [PlayStation and Xbox consoles](_index.md#playstation-and-xbox-consoles) |

## The buttons

| Key | Xbox button |
|---|---|
| <kbd>B1</kbd> <kbd>B2</kbd> <kbd>B3</kbd> <kbd>B4</kbd> | A B X Y |
| <kbd>L1</kbd> <kbd>R1</kbd> | LB RB |
| <kbd>L2</kbd> <kbd>R2</kbd> | LT RT (full press) |
| <kbd>S1</kbd> <kbd>S2</kbd> | Back, Start |
| <kbd>A1</kbd> | Guide |
| <kbd>A2</kbd> | nothing: the Xbox 360 controller has no such button |
| <kbd>L3</kbd> <kbd>L3B</kbd> <kbd>R3</kbd> | LS, LS, RS (the stick clicks) |

The D-pad keys are the D-pad. The menu's **D-pad** entry can make them
the left stick or the right stick. See [the menu](../menu.md).

## XInput++ or Xbox

On Windows, the Xbox mode has no interface for the pad's own tools
(padctl, gamepadii). [XInput++](xinput-plus.md) is the same controller
with that interface. Use XInput++ on Windows when you use those tools.
On Linux the tools also work in the Xbox mode.

## Wake the PC

When the PC sleeps and allows the controller to wake it, a press of
Guide (<kbd>A1</kbd>) wakes the PC. Only Guide wakes it: a key that you
touch by accident does not. The screen shows the
[wake sign](switch.md#sleep-and-wake). On Linux the PC must allow the
wake first: see [remote wakeup](../../design/platforms.md#remote-wakeup-2026-11-03).
The owner's test on Linux passed in the Switch Pro mode; the Xbox mode
uses the same rule, but no test has checked it yet.

More: [design §5, the platforms](../../design/platforms.md).

---
title: "XInput++"
weight: 5
description: "The XInput++ mode: the Xbox 360 controller of the Xbox mode, plus an interface for the pad's own tools on Windows, under the pad's own USB ID."
---

XInput++ is the [Xbox mode](xinput.md) with one more part: an interface
for the pad's own tools (padctl, gamepadii). On Windows the Xbox mode
cannot have that interface, so use XInput++ on Windows when you use
those tools. The pad has its own USB ID in this mode (`1209:0005`).

| | |
|---|---|
| Boot key | <kbd>R1</kbd> |
| The sidebar shows | `XIn++` |
| Works on | Windows (tested), Linux (the `xpad` driver; tested) |
| Rumble | yes, as light on the LEDs |
| The buttons | the same as the [Xbox mode](xinput.md#the-buttons) |
| Wakes the PC | with Guide (<kbd>A1</kbd>), when the PC allows it (not yet tested in this mode) |
| Xbox consoles | no: see [PlayStation and Xbox consoles](_index.md#playstation-and-xbox-consoles) |

## Xbox or XInput++

| You want | Use |
|---|---|
| Play on Windows, and use padctl or gamepadii while the pad is connected | XInput++ |
| Play on Windows, with no tools | Xbox or XInput++ |
| Play on Linux | Xbox (the tools work in it on Linux) |

On Linux the owner used gamepadii over this interface for 30 seconds of
changes while a player pressed keys: no input was late, and the pad did
not disconnect.

More: [design §8.1, the control channel](../../design/control-channel.md),
[decisions](../../decisions.md).

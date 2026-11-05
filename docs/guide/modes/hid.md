---
title: "HID"
weight: 6
description: "The HID mode: the pad is a generic USB gamepad (often called DInput) for the PC, with no special driver."
---

In the HID mode the pad is a generic USB gamepad (`1209:0001`). Every
PC knows this kind of gamepad with no extra driver. Other firmwares call
this mode DInput. Use it for a game or a program that does not read an
Xbox controller.

| | |
|---|---|
| Boot key | <kbd>B3</kbd> |
| The sidebar shows | `HID` |
| Works on | Windows (shows as picopadii), Linux (all 20 keys tested) |
| Rumble | no |
| Wakes the PC | no |

## The buttons

The gamepad has 14 buttons, a hat (the D-pad), two sticks and two
triggers. On Linux each key gives the same button code as on an Xbox
360 controller, so games and SDL know the buttons with no setup:

| Key | Linux button |
|---|---|
| <kbd>B1</kbd> <kbd>B2</kbd> <kbd>B3</kbd> <kbd>B4</kbd> | South, East, West, North (A B X Y) |
| <kbd>L1</kbd> <kbd>R1</kbd> | TL, TR |
| <kbd>L2</kbd> <kbd>R2</kbd> | TL2, TR2, and a full press of the trigger axis |
| <kbd>S1</kbd> <kbd>S2</kbd> | Select, Start |
| <kbd>A1</kbd> | Mode (Guide) |
| <kbd>A2</kbd> | an extra button (`BTN_TRIGGER_HAPPY1` on Linux) |
| <kbd>L3</kbd> <kbd>L3B</kbd> <kbd>R3</kbd> | ThumbL, ThumbL, ThumbR |

On Windows a game shows the buttons by number. The numbers are not
checked yet: map the buttons in the game.

More: [design §5, the HID identities](../../design/platforms.md#the-hid-identities-m1).

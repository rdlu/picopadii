---
title: "Keyboard"
weight: 7
description: "The keyboard mode: the pad is a USB keyboard, and each key types a key. For games and programs that read only the keyboard."
---

In the keyboard mode the pad is a USB keyboard (`1209:0002`). Each key
of the pad types a key of the keyboard. Use it for a game or a program
that reads only the keyboard.

| | |
|---|---|
| Boot key | <kbd>R2</kbd> |
| The sidebar shows | `Kbd` |
| Works on | Windows, Linux (all 20 keys tested) |
| Keys at once | 6 |
| Rumble | no |

## The keys

| Pad key | Keyboard key |
|---|---|
| <kbd>UP</kbd> <kbd>UP2</kbd> <kbd>DOWN</kbd> <kbd>LEFT</kbd> <kbd>RIGHT</kbd> | the arrow keys |
| <kbd>B1</kbd> <kbd>B2</kbd> <kbd>B3</kbd> <kbd>B4</kbd> | <kbd>Z</kbd> <kbd>X</kbd> <kbd>A</kbd> <kbd>S</kbd> |
| <kbd>L1</kbd> <kbd>R1</kbd> <kbd>L2</kbd> <kbd>R2</kbd> | <kbd>Q</kbd> <kbd>W</kbd> <kbd>E</kbd> <kbd>R</kbd> |
| <kbd>S1</kbd> <kbd>S2</kbd> | <kbd>Esc</kbd> <kbd>Enter</kbd> |
| <kbd>L3</kbd> <kbd>L3B</kbd> <kbd>R3</kbd> | <kbd>C</kbd> <kbd>C</kbd> <kbd>V</kbd> |
| <kbd>A1</kbd> <kbd>A2</kbd> | <kbd>F1</kbd> <kbd>F2</kbd> |

These are the keys of the factory profile: each key sends its button,
and each button types the key in the table. A profile that moves a
button to another key moves the keyboard key too. The firmware cannot
change the keyboard keys yet.

With more than 6 keys held, the pad sends an error for all of them, as
a real keyboard does. The computer keeps the keys that it had.

The OLED history shows the Xbox names of the buttons (`A`, `LB`), not
the keyboard keys.

More: [design §5, the HID identities](../../design/platforms.md#the-hid-identities-m1).

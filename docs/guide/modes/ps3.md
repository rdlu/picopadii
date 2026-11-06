---
title: "PS3"
weight: 8
description: "The PS3 mode: the pad is a wired DualShock 3 for the PlayStation 3. Not tested on a console yet."
---

In the PS3 mode the pad is a wired **DualShock 3** (`054C:0268`), the
PlayStation 3 controller. The menu and the sidebar call the mode
**PS3**.

{{< callout type="warning" >}}
The PS3 mode is new and **not tested on a PS3 yet**. Its data comes
from public sources. Use it, and tell us what the console does.
{{< /callout >}}

| | |
|---|---|
| Boot key | none: select it in the [menu](../menu.md) or with padctl |
| The sidebar shows | `PS3` |
| Works on | PS3 (not tested yet); a Linux PC (hid-sony) |
| Rumble | shows as light |
| Wakes the console | no |

## Select the PS3 mode

The PS3 mode has no boot key. Select it in one of these ways:

- In the [menu](../menu.md): **Input mode**, then **PS3**. The pad
  restarts in the PS3 mode for this connection.
- In the menu: **Default mode**, then **PS3**, then **Save**. The pad
  starts in the PS3 mode at each plug-in with no key held.
- On a PC: `padctl mode ps3`, then `padctl restart`
  ([padctl](../../advanced/padctl.md)).

Then connect the pad to the PS3 with a USB cable, and press **PS**
(<kbd>A1</kbd>).

## The buttons

The PlayStation names go by position:

| Key | PS3 button |
|---|---|
| <kbd>B1</kbd> <kbd>B2</kbd> <kbd>B3</kbd> <kbd>B4</kbd> | Cross, Circle, Square, Triangle |
| <kbd>L1</kbd> <kbd>R1</kbd> <kbd>L2</kbd> <kbd>R2</kbd> | L1 R1 L2 R2 |
| <kbd>S1</kbd> <kbd>S2</kbd> | Select, Start |
| <kbd>A1</kbd> | PS |
| <kbd>L3</kbd> <kbd>L3B</kbd> <kbd>R3</kbd> | L3, L3, R3 |

- <kbd>A2</kbd> (Capture) sends nothing: the DualShock 3 has no such
  button.
- **Pressure.** A DualShock 3 button reports how hard it is pressed.
  The pad's keys are digital, so a button is always a full press.
- **SOCD.** In the PS3 mode the SOCD setting "off" works as "neutral",
  as in the Switch modes.
- The OLED history shows the DualShock 3 names: `X O [] /\` for the
  face buttons, and `Select` and `Start` for S1 and S2.

## On a PC

Linux takes the pad as a DualShock 3 (the hid-sony driver). The
[control channel](../../advanced/console-details.md#the-control-channel-in-each-mode)
answers on EP0, so padctl and gamepadii reach the pad in the PS3 mode.
For play on a PC, use the [Xbox](xinput.md) or [XInput++](xinput-plus.md)
mode.

More: [design §5.4, the PS3 identity](../../design/ps3-notes.md).

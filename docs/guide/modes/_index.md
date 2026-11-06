---
title: "The modes for each console and PC"
weight: 6
description: "The input modes of the pad: which mode to use on each console and on the PC, and what the PlayStation and Xbox consoles need."
---

The pad is a different controller in each mode. Select the mode for your
console or PC with a [boot key](../boot-keys.md) at plug-in. The
[menu](../menu.md) sets the default mode, for a plug-in with no key held.

## Which mode to use

| Console or PC | Best mode | Boot key | Other modes that work |
|---|---|---|---|
| Nintendo Switch | [Switch Pro](switch.md) | <kbd>B1</kbd> | [Switch (HORI)](hori.md) |
| Nintendo Switch 2 | [Switch 2 Pro](switch-2.md) | (menu only) | [Switch Pro](switch.md), [Switch (HORI)](hori.md) |
| Windows | [XInput++](xinput-plus.md) or [Xbox](xinput.md) | <kbd>R1</kbd> or <kbd>B2</kbd> | [HID](hid.md), [Keyboard](keyboard.md) |
| Linux | [Xbox](xinput.md) | <kbd>B2</kbd> | [XInput++](xinput-plus.md), [HID](hid.md), [Keyboard](keyboard.md) |
| A game that reads the keyboard only | [Keyboard](keyboard.md) | <kbd>R2</kbd> | |
| PlayStation 3 | [PS3](ps3.md) (not tested yet) | (menu only) | |
| PlayStation 4, 5 | none yet | | see below |
| Xbox 360, Xbox One, Xbox Series | none yet | | see below |

The menu lists the modes in this order, from the best supported to the
least: XInput++, Switch Pro, Switch 2 Pro, Xbox, HID, Keyboard, Switch,
PS3.

## The names

| Mode | The menu shows | The sidebar shows | The pad is |
|---|---|---|---|
| XInput++ | XInput++ | `XIn++` | an Xbox 360 gamepad with the pad's own USB ID |
| Switch Pro | Switch Pro | `SwPro` | a Nintendo Switch Pro Controller |
| Switch 2 Pro | Switch 2 Pro | `Sw2Pro` | a Nintendo Switch 2 Pro Controller |
| Xbox | Xbox | `Xbox` | a wired Xbox 360 controller (XInput) |
| HID | HID | `HID` | a generic USB gamepad |
| Keyboard | Keyboard | `Kbd` | a USB keyboard |
| Switch | Switch | `Switch` | a HORI Pokkén pad for the Switch |
| PS3 | PS3 | `PS3` | a wired DualShock 3 for the PlayStation 3 |

{{< cards >}}
  {{< card link="/guide/modes/switch/" title="Switch Pro" subtitle="The Nintendo Switch, and the Switch 2." >}}
  {{< card link="/guide/modes/switch-2/" title="Switch 2 Pro" subtitle="The Nintendo Switch 2: C, GL and GR." >}}
  {{< card link="/guide/modes/hori/" title="Switch (HORI)" subtitle="A simple wired pad for both Switch consoles." >}}
  {{< card link="/guide/modes/xinput/" title="Xbox (XInput)" subtitle="The PC: Windows and Linux." >}}
  {{< card link="/guide/modes/xinput-plus/" title="XInput++" subtitle="XInput on Windows, with the pad's own tools." >}}
  {{< card link="/guide/modes/hid/" title="HID" subtitle="A generic USB gamepad." >}}
  {{< card link="/guide/modes/keyboard/" title="Keyboard" subtitle="Each key types a key." >}}
  {{< card link="/guide/modes/ps3/" title="PS3" subtitle="The PlayStation 3, as a DualShock 3. Not tested yet." >}}
{{< /cards >}}

## PlayStation and Xbox consoles

The pad has no mode for the PS4, the PS5 and the Xbox consoles. These
consoles accept a controller only after an **authentication**: the
console sends a challenge, and only a licensed controller can give the
correct answer. The pad cannot give it yet. The PS3 asks a wired pad
for no authentication: use the [PS3](ps3.md) mode.

- The **Xbox** mode is for the PC. An Xbox 360 console does not accept
  it.
- The **Switch** mode is the HORI pad for the Switch. It is not a
  PlayStation mode.

Console authentication is the next milestone, M6. The plan: the pad
passes the challenge to a licensed controller or adapter on a second USB
port, and sends its answer back to the console. This is not done. See
the [roadmap](../../roadmap.md) and
[design §5.3, console authentication](../../design/console-auth.md).

More: [design §5, the platforms](../../design/platforms.md).

---
title: "Turbo and the zen mode"
weight: 13
description: "Turbo on a key with Fn + the key, the turbo rate, and the zen mode: a tap of Fn makes the screen quiet and the LEDs dim, then off."
---

**Turbo** makes a held key press and release again and again. The
**zen mode** makes the screen quiet and the LEDs dim, or turns both off.
Both use the <kbd>TURBO</kbd> key, which is also the Fn key.

## Turbo

{{% steps %}}

### Turn turbo on

Hold <kbd>TURBO</kbd> and press the key, for example <kbd>B1</kbd>. The
screen shows `Turbo` / `B1: on`. Release both keys.

### Play

Hold the key. The pad presses and releases it at the turbo rate. The
first press comes at once. The key's LED blinks with the presses.

### Turn turbo off

Hold <kbd>TURBO</kbd> and press the key again. The screen shows
`Turbo` / `B1: off`.

{{% /steps %}}

- **Every key** can have turbo, the directions too, but not
  <kbd>S1</kbd>, <kbd>S2</kbd>, <kbd>A1</kbd>, <kbd>A2</kbd> and the Fn
  key.
- **The turbo keys are part of the profile.** A change is unsaved until
  you save (the floppy disk shows). See [the menu](menu.md#keep-and-save).
- **The rate** is 10 presses a second in the factory settings. Change it
  on the menu's **Turbo** page, **Rate** row: 2 to 30 a second. The rate
  is the same for every key and every profile.
- **SOCD** sees the held key, not the turbo presses. So a turbo
  direction does not let the opposite direction through between its
  presses.
- When a profile gives Fn + a key another action, Fn + that key does
  that action, not turbo. See [the Fn layer](profiles.md#the-fn-layer).

### Turbo on the screen

![Turbo on four keys; the history counts the presses](images/oled/turbo.png)

- A key with turbo on has a ring inside its circle on the main screen.
- The history line shows a held turbo key once, with its count of
  presses: `A×12`. The count goes up while you hold the key. After 99 it
  starts again at 0.

![The Turbo page of the menu: the rate and the menu hold](images/oled/menu-turbo.png)

## The zen mode

Tap <kbd>TURBO</kbd> alone (press and release within 0.3 seconds). Each
tap goes to the next state:

| State | The screen | The LEDs |
|---|---|---|
| Normal | the main screen | as set |
| Zen (first tap) | only the profile name and the mode | 10 % |
| Off (second tap) | off | off |
| Normal (third tap) | the main screen | as set |

![The zen screen](images/oled/zen.png)

- The zen state is not saved. At plug-in the pad starts in normal.
- In zen and off, the menu and the layers open as usual. While one is
  open, the screen and the LEDs are normal. When it closes, the zen
  state comes back.
- A message (for example after Fn + a key) shows for 1.5 seconds over
  the zen screen, also in off. The LEDs stay as they are.
- In zen the LEDs show 10 %, but never more than the brightness setting.
  With the LEDs off, they stay off.

Two other ways to change the zen state:

- The quick settings: hold <kbd>TURBO</kbd>, press <kbd>S2</kbd>, then
  <kbd>R3</kbd> (ZEN). The screen shows `Zen` / `on`, `off` or `normal`.
- The menu's **Zen** page, **Now** row: Normal, Zen or Off. The state
  shows when the menu closes.

### Turn the tap off

![The Zen page of the menu](images/oled/menu-zen.png)

When a tap of <kbd>TURBO</kbd> starts zen by mistake, turn the tap off:
the menu's **Zen** page, **Turbo tap** row, `Off`. Then save. The ZEN
key and the Zen page still work.

More: [design §7.4, turbo and the zen mode](../design/configuration.md#74-hotkeys-and-the-fn-key),
[design §6.8.3, the zen screen](../design/screen.md#683-the-fn-keys-layers-the-menu-and-the-status-marks).

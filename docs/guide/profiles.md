---
title: "Profiles and the Fn layer"
weight: 12
description: "The 16 profiles of the pad: what a profile holds, how to switch, and what the Fn key does with each key (the Fn layer)."
---

A **profile** is a set of game settings: what each key sends, SOCD,
the D-pad mode, the turbo keys and more. The pad keeps 16 profiles, P1
to P16. One profile is **active** at a time. The top line of the screen
shows its number and name, for example `P1 Default`.

## What a profile holds

| In each profile | Global (the same for every profile) |
|---|---|
| What each key sends (the key map) | The default mode and the boot keys |
| SOCD and the D-pad mode | The quick settings keys |
| The turbo keys | The turbo rate and the menu hold |
| Fn + key and the Fn tap (the Fn layer, below) | The LED brightness |
| A mode (optional) | The theme of the screen |
| The LED effect and colours (when the global setting is "From profile") | The zen tap |
| The rumble effect, colour and speed | The profile at plug-in |
| The key colours | The name of the pad |

The factory profile is P1, `Default`. The other slots are empty. A new
profile comes from the computer: gamepadii makes one, or see
[profile files](../advanced/profile-files.md). The pad's keys switch
profiles and change their settings, but they do not make a new one.

## Switch the profile

![The Fn layer of the S16: the blue keys open a page](images/layout/s16-fn-layer.svg)

Hold <kbd>TURBO</kbd> (the Fn key) and press <kbd>A2</kbd>. The
**profiles** layer opens: each key is one profile slot.

| Slot | Key |
|---|---|
| P1 P2 P3 P4 | <kbd>B3</kbd> <kbd>B4</kbd> <kbd>R1</kbd> <kbd>L1</kbd> |
| P5 P6 P7 P8 | <kbd>B1</kbd> <kbd>B2</kbd> <kbd>R2</kbd> <kbd>L2</kbd> |
| P9 P10 P11 | <kbd>LEFT</kbd> <kbd>DOWN</kbd> <kbd>RIGHT</kbd> |
| P12 | no key: on the Profiles page only (below) |
| P13 P14 | <kbd>L3</kbd> <kbd>R3</kbd> |
| P15 | <kbd>UP2</kbd> |
| P16 | <kbd>L3B</kbd> |
| `List` | <kbd>UP</kbd> (the thumb key): opens the Profiles page |

- The screen shows `P1` to `P16` at the keys, and `List` on
  <kbd>UP</kbd>. The active profile is underlined. An empty slot shows
  a short dash.
- Press a slot's key to switch to it. The layer closes.
- An empty slot shows `Profiles` / `P5: empty`, and the layer stays.
- <kbd>A1</kbd> closes the layer, <kbd>S2</kbd> opens the menu,
  <kbd>A2</kbd> saves.

### The Profiles page

The menu's **Profiles** page lists P1 to P16 with their names, and
marks the active one with a check. <kbd>UP</kbd> in the profiles layer
opens it, and the menu's **Profiles** entry opens it too. It is the
only way to P12 on the pad.

- Up and Down move the cursor. <kbd>B1</kbd> or <kbd>S2</kbd> (OK)
  switches to the slot, as its key does in the layer.
- Back goes back to the profiles layer when <kbd>UP</kbd> opened the
  page. It goes back to the menu's list when the list opened it.

![The Profiles page of the menu](images/oled/menu-profiles.png)

### Unsaved changes

A switch drops the unsaved changes of the active profile. So when the
active profile has unsaved changes, the screen asks first:

![The unsaved-changes prompt](images/oled/layer-prompt.png)

- <kbd>A2</kbd> saves the changes, then switches.
- The same slot's key again drops the changes, then switches.
- Any other key cancels.

Unsaved global settings stay after a switch.

### The profile at plug-in

At plug-in the pad starts with the **default profile**: P1 in the
factory settings. A switch with the keys changes the active profile
only until the next plug-in. The pad's keys do not change the default
profile: padctl does (`padctl set global default_profile=2` starts
with P3: padctl counts from 0), and gamepadii does. See [padctl](../advanced/padctl.md).

A key that you hold during a switch keeps its old action until you
release it.

## The Fn layer

The <kbd>TURBO</kbd> key is also the **Fn key**. It sends nothing to the
game. It does these things:

| Gesture | What it does |
|---|---|
| Hold Fn alone for 3 seconds | Opens the [menu](menu.md). |
| Fn + <kbd>A1</kbd> | Opens the menu at once. |
| Fn + <kbd>S2</kbd> | Opens the [quick settings](menu.md#the-quick-settings-layer). |
| Fn + <kbd>A2</kbd> | Opens the profiles layer (above). |
| Fn + <kbd>S1</kbd> | Opens the variant layer. See [variants](variants.md). |
| Fn + another key | Turbo on that key, on or off. See [turbo](turbo-and-zen.md). |
| Tap Fn alone | The next zen state. See [the zen mode](turbo-and-zen.md#the-zen-mode). |

- **Fn + key is part of the profile.** In the factory profile, Fn +
  a key turns turbo on or off for that key. A profile can give Fn + a
  key another action: a button, a direction, or nothing. gamepadii sets
  it.
- **The Fn tap is part of the profile.** In the factory profile, a tap
  is the zen cycle. A profile can make the tap a button press instead.
  A tap is a press and a release within 0.3 seconds, so the button
  comes when you release Fn, not when you press it.
- Hold Fn first, then the other key. A key that you held before Fn
  stays a game key.

More: [design §7.4, the Fn key](../design/configuration.md#74-hotkeys-and-the-fn-key),
[design §7.1, the schema](../design/configuration.md#71-schema).

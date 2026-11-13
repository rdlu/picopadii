---
title: "The menu"
weight: 11
description: "The OLED menu of the pad: how to open it, the keys in it, each entry, how to save, and the quick settings layer."
---

The menu changes the settings of the pad on the pad itself, with its
keys and its screen. You need no computer. While the menu is open, the
game gets no input from the pad.

## Open and close the menu

| To | Do |
|---|---|
| Open the menu | Hold <kbd>TURBO</kbd> (the Fn key) alone for 3 seconds. |
| Open the menu at once | Hold <kbd>TURBO</kbd> and press <kbd>A1</kbd>. |
| Open the menu from a layer | Press <kbd>S2</kbd>. |
| Close the menu | Press <kbd>A1</kbd> (Exit). |

The menu closes by itself 10 seconds after the last key press. The
Stats and Credits pages stay open until you go back.

The time to hold <kbd>TURBO</kbd> is the **menu hold**. Change it on the
menu's **Turbo** page, from 0.5 to 10 seconds.

![The menu keys of the S16](images/layout/s16-menu-keys.svg)

## The keys in the menu

| Key | In the list | On an entry's page | In a value list |
|---|---|---|---|
| <kbd>UP</kbd> <kbd>UP2</kbd> <kbd>DOWN</kbd> | move | select a row or a line | move |
| <kbd>LEFT</kbd> <kbd>RIGHT</kbd> | <kbd>RIGHT</kbd> opens the entry | change the value of the row | |
| <kbd>B1</kbd> (OK) | open the entry | open the value list of the row, or keep | pick the value and keep it |
| <kbd>S2</kbd> (OK) | open the entry | keep the choice | pick the value and keep it |
| <kbd>S1</kbd> <kbd>B2</kbd> <kbd>L3</kbd> <kbd>L3B</kbd> <kbd>R3</kbd> (Back) | back, or close | back to the list, the change not kept (from the Profiles or the Variant page: back to the layer, when its `List` key opened the page) | back to the row, no change |
| <kbd>L1</kbd> <kbd>R1</kbd> | | the page of the previous or next entry | |
| <kbd>L2</kbd> <kbd>R2</kbd> | a page up or down | a page up or down in a list | a page up or down |
| <kbd>A1</kbd> (Exit) | close | close, the change not kept | close, no change |

- **Hold a direction** to repeat it, as on a keyboard: one step at the
  press, another after 0.4 seconds, then about 12 steps a second.
- **A page shows a preview.** The LEDs and the screen show a choice
  while you move through the values. Nothing changes until you keep it.
- **A value list** opens with <kbd>B1</kbd> on the Effect and Colours
  rows of the LEDs page, the Effect and Colour rows of the Rumble page,
  and the Theme row. The value that you pick in the list is kept at
  once, also when you then go back.

![The menu list](images/oled/menu-list.png)

## Keep and save

A choice that you keep changes the settings in RAM. The pad uses it at
once, and the screen shows a floppy disk in the title bar: the settings
are **unsaved**. A plug-out loses unsaved settings.

To save, do one of these:

- Select **Save** in the menu and press <kbd>S2</kbd>. The screen shows
  `Save` / `done`.
- Press <kbd>A2</kbd> in a layer.

The floppy disk goes away. When you change a value back to its saved
value, the floppy disk also goes away: "unsaved" means "not the same as
the saved settings".

## The entries

| Entry | What it does | Saved in |
|---|---|---|
| **Profiles** | Switch to another profile, P1 to P16. See [profiles](profiles.md). | |
| **Variants** | Pick the running profile's variant, and its favourites. See [variants](variants.md#the-variant-page). | the profile (the favourites) |
| **Input mode** | Restart the pad in another mode now. That mode also becomes the default mode. See [the boot keys](boot-keys.md). | the global settings |
| **SOCD** | What the pad sends when you hold two opposite directions (below). | the profile |
| **D-pad** | The D-pad keys as the D-pad, the left stick, or the right stick. | the profile |
| **Turbo** | **Rate**: the turbo speed, 2 to 30 presses a second. **Menu hold**: the time to hold Fn for the menu. See [turbo](turbo-and-zen.md). | the global settings |
| **LEDs** | The effect, the colours and the brightness. See [the LEDs](leds.md). | the global settings |
| **Rumble** | How the LEDs show rumble. See [the LEDs](leds.md#rumble). | the profile |
| **Controller** | Only in the host-port build. **Mode**: Off, Merge or Relay; Relay on or off restarts the pad. **Device** and **Test**: the controller on the host port. See [an added controller](added-controller.md). | the global settings (the mode) |
| **Zen** | The zen state now, and the Fn tap. See [the zen mode](turbo-and-zen.md#the-zen-mode). | the global settings (the tap) |
| **Theme** | The look of the screen: the theme, the title bar and the sidebar. See [the OLED](oled.md#themes). | the global settings |
| **Default mode** | The mode for a plug-in with no boot key. It applies at the next plug-in. | the global settings |
| **Save** | Save the settings now. | |
| **Maintenance** | The entries that you do not use frequently: **Stats**, **Credits**, **BOOTSEL** and **Factory reset** (below). | |

### SOCD

SOCD is what the pad sends when you hold two opposite directions, for
example <kbd>LEFT</kbd> and <kbd>RIGHT</kbd>.

| Value | The pad sends | Sidebar |
|---|---|---|
| Neutral | no direction for that pair | `SOCD:N` |
| Last wins (factory) | the direction pressed last | `SOCD:L` |
| Up priority | Up for Up + Down; no direction for Left + Right | `SOCD:U` |
| First wins | the direction pressed first | `SOCD:F` |
| Off | both directions | `SOCD:-` |

![The SOCD page of the menu](images/oled/menu-socd.png)

In the Switch modes "Off" works as "Neutral": the Switch must not get
two opposite directions.

To set the SOCD and the D-pad of a profile from the computer, use
padctl. For example, `padctl set profile 2 dpad_mode=left-stick
socd=neutral` sets P3 (padctl counts from 0). See
[padctl](../advanced/padctl.md#change-a-profile).

### Maintenance

The Maintenance entry is the last entry of the menu. It opens a short
list of four entries that you do not use frequently:

- **Stats**: the firmware, the pad and its state now (below).
- **Credits**: the fonts, the libraries and the thanks (below).
- **BOOTSEL**: restart in BOOTSEL, for a firmware update.
- **Factory reset**: erase all the settings and the game screens, and
  start again from the factory settings.

The list opens on Stats. To get to the factory reset, press
<kbd>UP</kbd> (the cursor goes around to the last entry), then
<kbd>S2</kbd>. Back goes back one level: from an entry's page to the
Maintenance list, on that entry, and from that list to the menu.
<kbd>L1</kbd> and <kbd>R1</kbd> do nothing here, and they skip
Maintenance on the other pages.

![The Maintenance list of the menu](images/oled/menu-maintenance.png)

### Factory reset

The Factory reset page (in **Maintenance**) erases all the settings of the pad. The page
tells you what goes:

- every profile, P1 to P16, with its name,
- the global settings (the default mode, the theme, the LEDs, the menu
  hold and the others),
- the LED presets,
- the game slot,
- the XSM3 keys.

Hold <kbd>S2</kbd> for 5 seconds: a bar fills, the screen shows
`Factory reset` / `erasing`, then the pad restarts with the factory
settings. Release <kbd>S2</kbd> before that, or press Back, and nothing
happens: Back goes to the Maintenance list. <kbd>B1</kbd> does not
start the hold.

![The Factory reset page of the menu](images/oled/menu-factory-reset.png)

{{< callout type="warning" >}}
You cannot undo a factory reset. Make a config backup first.
{{< /callout >}}

To keep a copy of the settings first, see
[profile files, backup and restore](../advanced/profile-files.md). If
the screen shows `Factory reset` / `failed`, the pad did not restart:
the settings in RAM stay, and the saved settings can be partly erased.

### BOOTSEL

The BOOTSEL page (in **Maintenance**) restarts the pad in BOOTSEL, for a
[firmware update](set-up.md#a-firmware-update-bootsel). Hold
<kbd>S2</kbd> for 2 seconds: a bar fills, then the pad restarts. Release
it before that, or press Back, and nothing happens: Back goes to the
Maintenance list.

![The BOOTSEL page of the menu](images/oled/menu-bootsel.png)

### Stats

The Stats page (in **Maintenance**) shows the firmware version and
build, the name of the pad, its model, its chip and its unique ID.
Then come the memory rows and the state now: the mode, the USB state,
the time since the pad started and the wake counts. Use <kbd>UP</kbd>
and <kbd>DOWN</kbd> to scroll. The page changes nothing.

The **Memory** group shows how much of each area is in use, as
`used/size KB`:

- **Firmware**: the firmware in the flash.
- **Variants**, **Images** and **Storage**: the variants, the game
  screen images and the settings.
- **Capture**: the saved capture log, or `empty`, `armed` (the next
  plug-in records) or `recording`.
- **RAM**: the RAM that the firmware keeps for itself.
- **Stack 0** and **Stack 1**: the most of each core's stack that the
  pad used since it started. The value shows `?` for a moment when the
  page opens.

![The Stats page, the memory rows](images/oled/menu-stats-memory.png)

![The Stats page, the state now](images/oled/menu-stats-now.png)

### Credits

The Credits page (in **Maintenance**) shows the fonts and the main
libraries of the firmware, with their licences, and the thanks. Use
<kbd>UP</kbd> and <kbd>DOWN</kbd> to scroll. The page changes nothing.
The [credits](../credits.md) page has the full list.

![The Credits page, the fonts](images/oled/menu-credits.png)

## The quick settings layer

Hold <kbd>TURBO</kbd> and press <kbd>S2</kbd>: the **quick settings**
layer opens. Each key does one thing, and the screen shows a label on
each key. While the layer is open, the game gets no input from the pad.

![The quick settings of the S16](images/layout/s16-quick-layer.svg)

| Key | Label | What it does |
|---|---|---|
| <kbd>LEFT</kbd> | SOCD | The next SOCD mode. |
| <kbd>DOWN</kbd> | Dpad | The D-pad as the D-pad, the left stick, or the right stick. |
| <kbd>RIGHT</kbd> | LED | The LEDs on or off. |
| <kbd>UP</kbd> | Efx | The next LED effect. |
| <kbd>UP2</kbd> | Mode | The input mode picker (below). |
| <kbd>R3</kbd> | ZEN | The next zen state: zen, off, normal. |
| <kbd>B1</kbd> <kbd>B2</kbd> | Col- Col+ | The previous or next LED colours. |
| <kbd>R2</kbd> <kbd>L2</kbd> | Bri- Bri+ | The LED brightness down or up. |
| <kbd>A2</kbd> | Save | Save the settings. |
| <kbd>S2</kbd> | Menu | Open the menu. |
| <kbd>S1</kbd> | Back | Go back, or close. |
| <kbd>A1</kbd> | Exit | Close the layer. |

- After each key, the screen shows the new value for 1.5 seconds, for
  example `SOCD` / `last wins`.
- The layer stays open after a change, so you can press a key again.
  The ZEN key closes it. The layer closes by itself 10 seconds after the
  last key.
- The changes are unsaved until you press <kbd>A2</kbd>.

![The quick settings layer on the screen](images/oled/layer-keys.png)

### The input mode picker

Press <kbd>UP2</kbd> (Mode) in the quick settings. The screen shows a
mode on each boot key: <kbd>B1</kbd> `SwPro`, <kbd>B2</kbd> `Xbox`,
<kbd>B3</kbd> `HID`, <kbd>L2</kbd> `Switch`, <kbd>R1</kbd> `XIn++`,
<kbd>R2</kbd> `Kbd`. The running mode is underlined.

- Press another mode's key: the pad restarts in that mode. That mode
  also becomes the default mode, unsaved.
- Press the running mode's key: it becomes the default mode, unsaved.
- When the mode is pending (an hourglass after the mode), <kbd>UP2</kbd>
  shows `Now`. Press it to restart in the pending mode now.

Save after the restart to keep the default mode.

More: [design §6.8.3, the menu](../design/screen.md#683-the-fn-keys-layers-the-menu-and-the-status-marks),
[design §7.4, the Fn key](../design/configuration.md#74-hotkeys-and-the-fn-key).

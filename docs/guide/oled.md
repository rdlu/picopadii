---
title: "The OLED screens"
weight: 15
description: "The screen of the pad: the main screen, the marks, the messages, the themes, the zen screen and the crash page."
---

The pad has a small screen (OLED, 128 × 64 pixels). It shows the active
profile, the keys, the mode and your last inputs. It also shows the
[menu](menu.md) and the layers.

## At plug-in

For about a second the screen shows the name of the pad and the screen
chip that the pad found (for example `SH1106 0x3C`). Then the main
screen shows. After a crash, the [crash page](#the-crash-page) shows
first.

## The main screen

![The main screen in the Modern B theme](images/oled/normal.png)

On the pad, the screen is under the acrylic top, at the left of the
keys. This photo shows profile 2 (`SilkSong`) in the XInput++ mode:

![The main screen on the pad: P2 SilkSong, XIn++, SOCD:L, DPAD and LED 20%](images/photos/s16-oled-main-screen.jpg)

| Part | What it shows |
|---|---|
| The top line | The profile number and name: `P1 Tekken`. With a [variant](variants.md), the variant's name takes turns with the profile's name; a long name scrolls. A floppy disk after it: some settings are unsaved. At the right end: `USB` when the host reads the pad, `no USB` when it does not. |
| The keys (left) | A circle for each key, at its place on the pad. A pressed key is filled. A key with turbo has a ring inside. |
| The sidebar (right) | The mode (`Xbox`, `SwPro`, `XIn++`, `Kbd`…), the SOCD mode (`SOCD:L`), the D-pad mode (`DPAD`, `LS` or `RS`), the LED brightness (`LED 60%` or `LED off`). |
| The history (bottom) | Your last inputs, the newest at the right. |

### The history

- **Directions** are arrows, diagonals too: `↓ ↘ →`.
- **Buttons** have the names that the game gets, in the running mode:
  `A` and `LB` in the Xbox modes, `B` and `ZL` in the Switch modes.
  When a profile moves a button to another key, the history shows the
  button, not the key.
- **Keys pressed together** (within 50 ms) are one entry: `↓+LB`.
- **A frame** around an entry: you still hold those keys.
- **A count** after a turbo key: its presses, `A×12`.
- Old entries go away after about 2 seconds.

### The marks

| Mark | Where | Meaning |
|---|---|---|
| Floppy disk | the top line, the title bars | Some settings are unsaved. See [keep and save](menu.md#keep-and-save). |
| Hourglass | after the mode in the sidebar | The mode is pending: the active profile has another mode. It starts at the next plug-in. See [which mode starts](boot-keys.md#which-mode-starts). |
| Triangle with "!" | before an LED brightness of 1 % to 19 % | The LEDs show few colours at this level. See [the brightness](leds.md#the-brightness). |

![The unsaved mark and the pending mark](images/oled/status.png)

## Messages

After a key in a layer, the screen shows a message for 1.5 seconds: a
title and the new value.

![A message](images/oled/layer-banner.png)

| Message | Comes from |
|---|---|
| `SOCD` / `last wins`, `LED brightness` / `60%`… | a key of the quick settings |
| `Turbo` / `B1: on` | Fn + a key |
| `Save` / `done` or `failed` | a save |
| `PC` / `saved`, `profile P2`, `mode HID`… | a change from the computer (padctl or gamepadii) |
| `Wake` / `sent`, `off` or `refused` | Home while the console or PC sleeps. See [sleep and wake](modes/switch.md#sleep-and-wake). |

## Themes

A theme is the look of the screen: its fonts and its style. The pad has
8 themes. The factory theme is **Modern B**.

![The 8 themes, left to right and top to bottom: Mac, DOS, Unix, Modern A, Modern B, Commodore, Tiny8, Arcade](images/oled/themes.png)

| Theme | Look |
|---|---|
| Mac | The classic Mac and iPod |
| DOS | The PC text screen |
| Unix | The X11 terminal fonts |
| Modern A, Modern B | Modern pixel fonts |
| Commodore | The Commodore 64 look |
| Tiny8 | Large capitals and icons, for children who do not read yet |
| Arcade | The arcade game look |

Change the theme in the menu: **Theme**. The page has three rows:

| Row | Values |
|---|---|
| Theme | the 8 themes |
| Bar | Auto, Normal, Inverted: the top line in dark or light |
| Sidebar | Auto, Text, Icons: the sidebar in words or in small pictures |

"Auto" is the theme's own choice. The whole page shows in the theme
that you select. <kbd>B1</kbd> on the Theme row opens a list in which
each theme's name is in its own font. <kbd>S2</kbd> keeps the three
values. The quick settings have no theme key in the factory settings.

![The Theme page](images/oled/menu-theme.png)

The icon sidebar shows a gamepad for the mode, arrows for SOCD, a cross
for the D-pad and a sun for the LEDs:

![The icon sidebar](images/oled/icons.png)

## The zen screen

In the zen mode the screen shows only the profile name and the mode. A
second tap of Fn turns the screen off. See [the zen mode](turbo-and-zen.md#the-zen-mode).

## The crash page

When the firmware crashes, the pad restarts. Then for 8 seconds the
screen shows the **crash page** in place of the name of the pad:

![A crash page](images/oled/crash-stall.png)

- `Crash 2: panic`: the number of crashes since the last read, and the
  kind of crash.
- `Uptime`: the time from the start to the crash.
- The message: where the crash came from.

Take a photo of the page and send it to the developers. See
[common problems](problems.md#the-screen-shows-a-crash-page).

More: [design §6.8, the screen](../design/screen.md).

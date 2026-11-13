---
title: "What picopadii adds"
weight: 4
description: "For players who know GP2040-CE: the features that picopadii has and GP2040-CE does not have, or has in a different form. Rumble as light, profiles with the keys and the lights, and settings from a program while you play."
keywords: [GP2040-CE, differences, rumble as light, profiles, control channel, padctl, gamepadii, game slot, themes, which-key view, zen mode, crash page]
---

This page is for players who know GP2040-CE. It shows what picopadii
does that GP2040-CE does not do, or does in a different form.

picopadii is a clean rewrite in Rust. GP2040-CE is the open firmware for
arcade pads that made it possible: it showed what a pad can do and what
each console expects (see [the credits](../credits.md)). GP2040-CE also
has much that picopadii does not have. The [last section](#what-gp2040-ce-has-and-picopadii-does-not)
lists it.

{{< callout type="info" >}}
Each GP2040-CE fact on this page comes from its source code, as of
GP2040-CE v0.7.12 and its main branch at commit `8013b41` (2026-10-14).
A later version can be different.
{{< /callout >}}

## Rumble as light

The S16 has no motor. So when a game rumbles, the LEDs under the keys
show it. The strength of the rumble changes the light.

- **The rumble effects:** Dim, Colour, Blink (with three styles), Blink
  dim, Fast rainbow, Fast chase, Earthquake, Lightning, Fire and Glacier
  melt, or Off.
- **The colour:** the effect's own colour, or one of eleven colours. On
  the computer, any colour (`#RRGGBB`).
- **The speed:** 0 to 100.
- **Each profile has its own rumble lights.** A fighting game can blink
  red, and a racing game can show fire.
- The menu's **Rumble** page shows the choice on the LEDs as under a
  strong rumble. You can see it with no game.

Rumble works in the Xbox, XInput++, Switch Pro and Switch 2 Pro modes.

![The Rumble page of the menu](images/oled/menu-rumble.png)

**GP2040-CE:** it gets rumble from the host in some modes. Its rumble
add-on drives two motors through a DRV8833 motor driver
(`src/addons/drv8833_rumble.cpp`). That add-on is the only part that
uses the rumble. The LEDs do not show rumble.

More: [the LEDs, rumble](leds.md#rumble),
[the lights under rumble](../advanced/key-colours.md#the-lights-under-rumble).

## Profiles with the keys and the lights

The pad keeps **16 profiles**. A profile holds the game settings and the
lights together:

| The keys | The lights |
|---|---|
| What each key sends (the key map) | The LED effect and colours |
| SOCD and the D-pad mode | The key colours: a colour for each key, at rest and under a press |
| The turbo keys | The rumble lights (above) |
| The Fn layer and the Fn tap | |
| A mode (optional) | |

So one profile switch changes the keys and the lights at the same time.
Hold <kbd>TURBO</kbd> and press <kbd>A2</kbd>, then press the key of a
slot. The menu's **Profiles** page does the same.

The LED effect and colours come from the profile in the factory
settings. A global setting can give all profiles the same effect or the
same colours.

![The Fn layer of the S16: the blue keys open a page](images/layout/s16-fn-layer.svg)

**GP2040-CE:** it has up to 6 pin-mapping profiles: the base map and 5
more (`ProfileOptions` in `proto/config.proto`). Each one is a map of
the pins to actions, with a name. Its LEDs have 4 profiles of their own,
with an effect and a colour for each button at rest and under a press
(`AnimationOptions`; `MAX_ANIMATION_PROFILES` in
`headers/animationstation/animationstation.h`). Their own hotkeys
switch them. A change of the pin-mapping profile does not change the LED
profile.

More: [profiles and the Fn layer](profiles.md),
[key colours](../advanced/key-colours.md).

## Settings from a program, while you play

The pad has a **control channel** on its USB cable, next to the
controller. A program on the computer uses it to read and change the
settings at any time. The pad stays a controller: a game that runs
keeps its input.

- **padctl** is the command-line tool (Linux). For example,
  `padctl set profile 0 led_effect=rainbow` changes the effect now.
- **gamepadii** is the configuration program with a window. It is a
  separate project.
- **The game slot:** a program, for example a game launcher, puts a
  profile on the pad for one game. It runs from RAM, so the 16 saved
  profiles do not change. A plug-out clears it.
- **Save and revert:** a change goes into RAM first. Save it, or revert
  to the copy in the flash.
- **Backup and restore:** `padctl backup` copies all the settings to a
  file, and `padctl restore` puts them back.
- **Your own program:** the protocol is open. The
  [protocol reference](../../crates/padii-proto/PROTOCOL.md) gives every
  message.

The channel answers in every mode but learn mode. On Windows, use the
XInput++ or the HID mode: Windows does not let a program reach the
channel in the Xbox mode.

**GP2040-CE:** its configuration is a web page in the browser. For it,
the pad restarts in its web-config mode: then it is a USB network
device, not a controller (`src/drivermanager.cpp`: the config mode uses
`NetDriver`). After the changes, the pad restarts as a controller. Its
backup page saves the settings to a JSON file in that mode
(`www/src/Pages/BackupPage.jsx`). The on-pad menu (below) changes some
settings while it plays.

More: [padctl](../advanced/padctl.md), [the game slot](../advanced/game-slot.md),
[backup and restore](../advanced/profile-files.md),
[the control channel in each mode](../advanced/console-details.md#the-control-channel-in-each-mode),
[XInput++](modes/xinput-plus.md).

## A menu for the lights and the screen

Hold <kbd>TURBO</kbd> for 3 seconds to open the menu on the screen. It
has the game settings and also the LEDs, the rumble lights, the zen
mode, the theme, the default mode, a factory reset and BOOTSEL. A page
shows each choice on the LEDs or the screen before you keep it.

![The menu list](images/oled/menu-list.png)

**GP2040-CE:** its on-pad menu has the input mode, the D-pad mode, the
SOCD mode, the profile and turbo, and then save or exit
(`headers/display/ui/screens/MainMenuScreen.h`).

More: [the menu](menu.md).

## Labels at the keys

When a layer is open (the quick settings or the profiles), the screen
shows the pad. Each key with a function has its label at its place:
`Bri+`, `SOCD`, `P3`. You can see what each key does before you press
it. This is the **which-key view**.

![The quick settings layer on the screen](images/oled/layer-keys.png)

**GP2040-CE:** its screen shows the button layout, the input history
and its menu (`src/display/ui/screens/`). Its hotkeys have no labels on
the screen.

More: [the quick settings](menu.md#the-quick-settings-layer),
[profiles and the Fn layer](profiles.md).

## Eight themes for the screen

The screen has 8 themes, each with its own bitmap fonts: Mac, DOS, Unix,
Modern A, Modern B, Commodore, Tiny8 and Arcade. The sidebar can show
words or small pictures.

![The 8 themes](images/oled/themes.png)

**GP2040-CE:** its screen has one look with its own fonts
(`headers/display/fonts/`). You can select the button layout, the splash
image and an inverted screen (`DisplayOptions` in
`proto/config.proto`). It has no theme setting.

More: [the OLED, themes](oled.md#themes).

## The zen mode

Tap <kbd>TURBO</kbd> alone. The LEDs go to 10 % and the screen shows
only the profile name and the mode. Tap again: the LEDs and the screen
go off. Tap again: all is normal. You can do it at any time, also in a
game.

![The zen screen](images/oled/zen.png)

**GP2040-CE:** it has hotkeys for the LED brightness, an LED auto-off
after a time with no input (`autoDisableTime`), and a screen saver
after a time (`displaySaverTimeout`). No hotkey dims the LEDs and the
screen together (`GamepadHotkey` in `proto/enums.proto`).

More: [the zen mode](turbo-and-zen.md#the-zen-mode).

## The crash page

When the firmware crashes, the pad restarts and keeps a record of the
crash. For 8 seconds the screen shows the crash page: the number of
crashes, the kind, the time from the start, and where it came from. A
photo of the page helps the developers.

![A crash page](images/oled/crash-stall.png)

**GP2040-CE:** we found no crash record in its source: it sets no fault
handler, and it keeps no data about a crash after the restart.

More: [the OLED, the crash page](oled.md#the-crash-page).

## A save that a power cut cannot break

The pad writes each save as a new record with a check sum. If the power
goes off during a save, the pad keeps the old settings or the new ones,
never a broken mix. Host tests cut the power at every step of a save.

**GP2040-CE:** each save erases its 32 KB settings area, then writes it
again (`lib/FlashPROM/src/FlashPROM.cpp`). A power cut between the two
steps can leave no settings.

More: [design §7.2, the codec and the storage](../design/configuration.md#72-codec-and-storage).

## What GP2040-CE has and picopadii does not

picopadii is smaller on purpose. GP2040-CE has these, and picopadii does
not:

- PlayStation and Xbox console modes, with the authentication those
  consoles need, and more input modes (`src/drivers/`).
- Many add-ons: macros, analog inputs, rotary encoders, a USB host for
  a keyboard or a controller, a rumble motor and more (`src/addons/`).
- Many boards, not only the Haute42 pads.
- A configuration web page that is part of the firmware.

If you need one of these, GP2040-CE is the right firmware for you.

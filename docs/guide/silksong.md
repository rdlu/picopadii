---
title: "Silksong: Sea of Sorrow"
weight: 17
description: "The owner's Silksong profile for the Sea of Sorrow expansion: the key map, the LED colour of each action, the game screen on the OLED, and the padctl commands that put it on the pad."
keywords: [Silksong, Sea of Sorrow, Hollow Knight, game profile, game screen, key colours, padctl image, example]
---

This page is an example of a **game profile**: a profile with its own
screen, its own key map and an LED colour for each action. It is the
owner's profile for Hollow Knight: Silksong and its expansion Sea of
Sorrow (2026-12-11), on the Haute42 S16. Use it as it is, or as a start
for a profile of your own game.

![The owner's S16 with the Silksong profile (P2) on the screen](images/photos/s16-oled-main-screen.jpg)

{{< callout type="info" >}}
The art on the screen is our own. It is drawn from lines and curves in
`tools/padctl/game-screen/make.py`. It is not art from the game.
{{< /callout >}}

## What the profile shows

### The game screen

A game profile shows the **game screen** in place of the main screen.
The bar has the game's icon (a harpoon over a wave), the name and the
mode. Under the bar, a box for each action. A pressed action shows its
box inverted. The history at the bottom shows the actions, not the
buttons: `Jump`, not `A`.

![The game screen: Jump and Attack pressed](images/silksong/game-screen.png)

Each [theme](oled.md#themes) draws the game screen in its own fonts:

![The game screen in each theme](images/silksong/game-screen-themes.png)

{{< callout type="info" >}}
These pictures come from `mise run screen-preview:game`. The preview
names the bar `Silksong` and the mode `xbox`. On the pad, the bar shows
the profile's name and the running mode.
{{< /callout >}}

### The splash

At plug-in, the pad shows the splash for about a second: the title, "SEA
OF SORROW", the harpoon and the waves.

![The splash: SILKSONG, SEA OF SORROW, the harpoon over the waves](images/silksong/splash.png)

### The zen logo

The [zen screen](turbo-and-zen.md#the-zen-mode) shows the profile's logo
in place of the keys: the harpoon, its thread and the sea. The picture
is 8 times the size of the pixels.

![The zen logo: the harpoon, its thread falling into the waves](images/silksong/zen-logo.png)

## The keys and the actions

The labels use the Xbox names of the buttons. The profile assumes the
game's default controller bindings. Check them in the game's controls
menu: if your bindings are different, change the key map or the game.

| Key on the S16 | Button (Xbox) | Action in the game | LED colour |
|---|---|---|---|
| <kbd>UP</kbd> | A | Jump | `#9CE6FF`, foam |
| <kbd>B3</kbd> | X | Attack | `#D01828`, red |
| <kbd>B4</kbd> | RT | Dash / Sprint | `#10C8B0`, teal |
| <kbd>R1</kbd> | Y | Bind | `#FFE4C0`, silk |
| <kbd>R2</kbd> and <kbd>L3</kbd> | RB | Tool / Silk Skill | `#FF7010`, orange |
| <kbd>B1</kbd> | LT | Harpoon | `#2058FF`, blue |
| <kbd>B2</kbd> | LB | Needolin | `#7840FF`, violet |
| <kbd>L1</kbd> | B | (no label) | `#04141E`, deep sea |
| <kbd>L2</kbd> and <kbd>S1</kbd> | Back | Map | `#102838` |
| <kbd>S2</kbd> | Start | Pause | `#102838` |
| <kbd>LEFT</kbd>, <kbd>DOWN</kbd>, <kbd>RIGHT</kbd>, <kbd>UP2</kbd> (the second Up) | the D-pad | Move | `#0A3A4A` |

Every other key is deep sea, `#04141E`. A pressed key shows white, one
[brightness step](../advanced/key-colours.md#the-brightness-steps) up:
the foam on the wave.

Map and Pause have no box on the game screen. They show in the history
only.

## The other settings

| Setting | Value |
|---|---|
| Name | `SilkSong` (slot 1, `P2` on the screen) |
| Mode | the global default mode. The owner plays on a PC in XInput++. Xbox works too. |
| SOCD | last wins |
| D-pad | digital, 8 directions |
| Turbo | none |
| The Fn layer | none. A tap of Fn is turbo, the zen cycle (the factory value). |
| LED effect | ripple, speed 60. The key colours give each key its colour. (The owner's profile also names custom preset 0; the key colours paint over it.) |
| Rumble lights | earthquake, the effect's own colour, the factory speed |

## Put the profile on your pad

You need [padctl](../advanced/padctl.md) and a copy of this repository.
The files are in `tools/padctl/game-screen/`. The commands use slot 1
(`P2` on the screen); use any slot.

{{% steps %}}

### Make the profile

The name, the key map and the settings. `--new` gives an empty slot the
factory profile first. Leave it out if the slot holds a profile.

```sh
padctl set profile 1 --new "name=SilkSong" socd=last-wins dpad_mode=digital \
  key=up:south key=b3:west key=b4:tr2 key=r1:north \
  key=r2:tr key=l3:tr key=b1:tl2 key=b2:tl key=l1:east \
  key=l2:select key=s1:select key=s2:start key=up2:dpad-up \
  led_effect=ripple:60 rumble_effect=earthquake
```

### Put the key colours

```sh
padctl set profile 1 "key_colours=$(cat tools/padctl/game-screen/silksong-key-colours.txt)"
```

### Put the game screen

The labels, the icons with the zen logo, and the splash. The pad writes
them to its flash at once, with no save.

```sh
padctl image put labels 1 tools/padctl/game-screen/silksong-labels.cbor
padctl image put screen 1 tools/padctl/game-screen/needle-screen.cbor
padctl image put splash 1 tools/padctl/game-screen/needle-splash.bin
```

### Check it

`padctl profiles` shows the hashes of the three images in slot 1.
`padctl get profile 1` shows the fields. Select the profile on the pad
(the [Profiles page](profiles.md#the-profiles-page) of the menu): the
game screen shows.

{{% /steps %}}

To use the profile for one game session only, with no change to the
flash, put it as the [game slot](../advanced/game-slot.md):
`padctl game put profile 1`.

## Make a profile for your own game

`tools/padctl/game-screen/make.py` makes the files on this page. Copy it
and change the labels, the art and the colours:

- **The labels** (`labels(...)`): each action has a button code, a
  short label for its box and a long label for the history. At most
  about 8 boxes fit.
- **The art**: the 10 × 10 and 8 × 8 icons, the 64 × 32 zen logo and
  the 128 × 64 splash, 1 bit for each pixel.
- **The colours** (`KEY_COLOURS`): the
  [key colours](../advanced/key-colours.md#the-syntax) syntax.

Run it with `python3 -I make.py`. Then put the files with the commands
above. More: [the game slot](../advanced/game-slot.md#the-game-slots-game-screen)
and [design §6.8.8](../design/screen.md#688-the-game-screen-2026-11-06).

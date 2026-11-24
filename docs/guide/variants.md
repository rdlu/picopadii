---
title: "Variants"
weight: 12
description: "A variant is a named list of macros, for example the moves of one character. Pick a variant on the pad with Fn + Select."
---

A **variant** is a named list of up to 16 macros: for example the
special moves of one fighting game character. A profile can name many
variants. You change the variant during play, and the keys stay the
same: Fn + <kbd>B1</kbd> stays "special move 1" for each character.

- A **profile** is the set-up for a game: the mode, the keys, the
  LEDs. See [profiles](profiles.md).
- A **variant** is the moves: one character, one class, one weapon.
  A variant can also change some keys (below).

The pad keeps up to 256 variants in their own part of the flash. A
firmware update keeps them.

## Make variants

gamepadii makes variants and puts them on the pad. With padctl, do
these steps:

1. Make a variant file. `macros=` takes the macros of a profile (from
   `padctl macros get SLOT FILE`). `short=` is the name on the
   variant layer's key, at most 6 letters.

   ```sh
   padctl macros get 5 moves.cbor
   padctl variant make scorpion.cbor "Scorpion" short=Scorp macros=moves.cbor
   ```

2. Put the file on the pad as variant 1 (an ID from 0 to 255). The pad
   writes it to its flash at once.

   ```sh
   padctl variant put 1 scorpion.cbor
   ```

3. Give a profile its variants, in the order of its list. The first one
   is the profile's default variant. `set profile` saves the change.
   The slot numbers of padctl start at 0: slot 5 is P6 on the screen.

   ```sh
   padctl set profile 5 variants=1,2,3 favourites=1,2
   ```

When a profile has a variant list, the active variant's macros replace
the profile's own macros. A profile with no list uses its own macros,
as before.

## Change keys with a variant

A variant can also hold a **key map overlay**: new actions for some
keys. While the variant is active, each key in the overlay does the
overlay's action. The other keys do the profile's actions. Use it for
a version of a game with another layout, for example the "Modern"
controls of a fighting game.

- `key=KEY:ACTION` changes the key's action. `shift=KEY:ACTION` changes
  its action with Fn held. The actions are the same as in
  [profiles](profiles.md).
- SOCD, the D-pad mode and the Fn tap stay the profile's.
- The Fn key cannot be in an overlay.
- A variant can have an overlay and no macros.

```sh
padctl variant make modern.cbor "SF6 Modern" key=b1:north key=r2:none shift=b2:macro-0
padctl variant put 2 modern.cbor
```

The game screen's labels still show the profile's actions. See [padctl](../advanced/padctl.md#the-variants) for all the
commands.

## Pick a variant

Hold Fn and press <kbd>S1</kbd> (Select). The **variant layer** opens.
Each key shows the short name of its variant. The active variant is
underlined.

| Key | What it does |
|---|---|
| <kbd>B3</kbd>, <kbd>B4</kbd>, <kbd>R1</kbd>, <kbd>L1</kbd>, <kbd>B1</kbd>, <kbd>B2</kbd> | The favourites 1 to 6: a press picks that variant. |
| <kbd>R2</kbd> | The last variant before the active one. |
| <kbd>L2</kbd> | The variant before that one. |
| Up (`List`) | Opens the **Variant page**: all the profile's variants. |
| <kbd>S2</kbd> | Opens the [menu](menu.md). |
| <kbd>S1</kbd>, <kbd>A1</kbd> | Close the layer. |

A pick closes the layer and shows the variant's name. The pick is in
RAM only: a profile switch or a new plug-in starts with the profile's
default variant again. A restart in another mode keeps it.

## The Variant page

The Variant page lists the profile's variants by name. The active one
has a check, a favourite has a star. The menu's **Variants** entry
also opens it.

- Up and Down move the cursor. <kbd>L2</kbd> and <kbd>R2</kbd> move a
  page.
- <kbd>B1</kbd> or <kbd>S2</kbd> (OK) picks the variant.
- Y (<kbd>B4</kbd>) adds the variant to the favourites or takes it out.
  At most 6 favourites. A favourite is a profile setting: save it as
  the other settings.
- A Back key (<kbd>S1</kbd>, <kbd>B2</kbd>) goes back to the variant
  layer when Up opened the page. It goes back to the menu's list when
  the list opened it. See
  [the keys in the menu](menu.md#the-keys-in-the-menu).

## On the screen

The top line shows the profile's name and the variant's name in turns:
each one for about 3 seconds. A long name scrolls, and the other name
comes after the scroll. After a pick, the new variant's name shows at
once. See [the OLED](oled.md).

## Back up the variants

`padctl backup FILE` keeps every variant with the settings (format 4),
and `padctl restore FILE` writes them back. See
[backup and restore](../advanced/profile-files.md).

## Tournament mode

Tournament mode turns off every macro, the variants' macros too. It
is not in the firmware yet.

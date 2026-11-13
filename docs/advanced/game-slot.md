---
title: "The game slot"
weight: 3
description: "The game slot: a profile in RAM that a program on the computer puts on the pad for one game. It is never saved; a plug-out clears it."
keywords: [game slot, profile, RAM, padctl game, game launcher, key colours, ProfileRecord]
---

The **game slot** is a profile that runs from RAM. A program on the
computer puts it on the pad for one game, for example a game launcher at
the start of a game. While the game slot is set, it runs in place of
the active profile. It is never saved, so the 16 profile slots in the
flash stay as they are.

The game slot has all the fields of a profile: the key map, the SOCD
mode, the turbo keys, the LEDs, the rumble lights and the key colours.
It has **no name**.

## Put a game slot

padctl puts a game slot from a profile slot of the pad, or from a file:

```sh
padctl game put profile 1      # the profile in slot 1 (P2 on the screen)
padctl game put ~/game.cbor    # a file with a profile record (CBOR)
```

padctl checks the profile against the pad's model first. A profile that
does not fit is not sent. Then padctl writes it, and reads it back.

```sh
padctl game get      # the game slot's fields, or "not set"
padctl status        # `flags` has `game-slot` while it runs
padctl game clear    # the active profile runs again
```

What the pad shows:

- The profile bar of the OLED shows the game slot's settings, for
  example its SOCD mode. The name of the active profile stays on the
  screen.
- `padctl status` has the flag `game-slot`. It does not list the game
  slot as unsaved: it is never saved.
- `game clear` shows the banner `game slot off` on the OLED.

## What clears it, what keeps it

| Clears the game slot | Keeps the game slot |
|---|---|
| `padctl game clear` | a restart in another mode (the menu's Input mode, `padctl restart`) |
| a profile switch | `padctl save`: a save does not write it |
| `padctl revert` | |
| a change from the pad's own keys | |
| BOOTSEL, a factory reset | |
| a plug-out or a power cut | |

After a restart in another mode, the game slot runs as before. It stops
then only if it names a custom LED preset that is gone. The game slot's
`mode` field does not restart the pad.

The owner's rounds checked these: a game slot through a restart in the
menu and from the PC, a clear, and a plug-out
([M3 rounds](../m3-rounds.md#results-the-game-slot-and-key-colours-with-the-owner-2026-10-30-build-81d2a81)).

## The game slot's game screen

The game slot can have the three sections of a game screen: the
labels, the screen part (the icons and the zen logo) and the splash
(2026-11-06). They stay in RAM with the game slot. Every clear of the
game slot clears them. A restart in another mode keeps the game slot,
but not its images.

```sh
padctl image put labels game ~/silksong-labels.cbor
padctl image get labels game ~/labels-copy.cbor
padctl image clear splash game
```

`padctl image` also writes a profile slot's sections (`SLOT` 0–15 in
place of `game`). The pad writes those to its flash at once, with no
save; the slot must hold a profile. `padctl status` shows the CRC-32 of
each game slot section (`game images`).

## Colours for a game

A game slot carries its colours in its **key colours**
([key colours](key-colours.md)), not in a custom LED preset. A preset
that is not saved is gone after a restart, and then the game slot
drops. The key colours are part of the profile, so they go with it.

An example from the owner's round. It makes a profile in slot 1 with
only B1 (red) and B2 (blue) lit, and puts it as the game slot. Nothing
is saved:

```sh
padctl set profile 1 "key_colours=default:off;b1:#FF2020;b2:#2020FF" --no-save --new
padctl game put profile 1
```

Use `--new` only if slot 1 is empty. After the test, `padctl game clear`
and `padctl revert` drop both.

## For a program

A program that puts a game slot uses the control channel: it writes the
section `[3]`, the game slot, in one transaction (`Begin`, `Put`,
`Apply`), and clears it with `ClearGameSlot`. The pad must have the
`GameSlot` capability (`Hello`). gamepadii is such a program: it is an
option.

More: [design §8.10, the game slot](../design/control-channel.md),
[design §7.4](../design/configuration.md#74-hotkeys-and-the-fn-key),
[the protocol reference](../../crates/padii-proto/PROTOCOL.md).

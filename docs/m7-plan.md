---
title: "M7 plan"
weight: 3
---

The plan for M7, **Extras** ([roadmap](roadmap.md)). Each item has its
own test, and the order follows demand. The first item is the game
screen. The other items of the roadmap's M7 row get a part here when
they start.

## Macros

A key plays a list of steps (owner, 2026-11-10;
[decisions](decisions.md#2026-11-10);
[configuration §7.1.1](design/configuration.md#711-macros-2026-11-10)).

| Phase | What | Status |
|---|---|---|
| 1 | The wire and the storage: the sections `[0x70, n]` and `[0x71]`, the action `Macro(n)`, the hashes, padctl `macros get\|put\|clear` | Built 2026-11-10, not tested on the S16 |
| 2 | The player in pad-core, at pipeline stage 2: it ORs the step's inputs with the live keys before the direction modifiers and SOCD, with no turbo, timed from the input pass timestamps. One macro at a time; a switch stops it | To do |
| 3 | The hardware round, and the macros in a config backup (format 3) | To do |

## The game screen

A profile with action labels or a game icon gets its own main screen:
the labels in boxes, the icon in the bar, the long labels in the
input history, a zen logo and a splash. The owner approved it on
2026-11-06 (option F, free positions;
[decisions](decisions.md#2026-11-06)). The design is
[screen §6.8.8](design/screen.md#688-the-game-screen-built-2026-11-06-not-tested-on-the-s16).

| Step | What | Status |
|---|---|---|
| 1 | pad-screen: the checks, the placement, the drawing, `render_game` for gamepadii's simulator | Built 2026-11-06 |
| 2 | The image region: 64 KB below the settings, one 4 KB sector for each slot ([configuration §7.2.1](design/configuration.md#721-the-image-region-built-2026-11-06-not-tested-on-the-s16)) | Built 2026-11-06, not tested on the S16 |
| 3 | The wire sections `labels[n]`, `screen[n]`, `splash[n]` and the game slot's, at `Apply` ([control channel §8.10](design/control-channel.md#810-the-m2-message-set-joint-session-draft-2026-10-26)) | Built 2026-11-06, not tested on the S16 |
| 4 | The firmware shows it: the game screen, the pressed boxes, the long labels in the history, the name scroll, the splash, the zen logo | Built 2026-11-06, not tested on the S16 |
| 5 | The hardware round on the S16 (below) | To do |

### Step 4 as built

- **The choice.** A stored slot's sections come from the image region,
  the game slot's from the config service's RAM. With labels or an
  icon, and a mode that is not learn mode, core 1 draws the game screen
  in place of the main screen. Data that does not decode or place shows
  the main screen, and the screen counts and logs it once.
- **Pressed.** The boxes follow the pipeline's output: the buttons after
  the map and the directions after SOCD, the same values as the
  history. A press shorter than a frame shows for one frame. In a D-pad
  mode that sends a stick, a direction's box does not invert.
- **The history** shows an action's long label (else its short label)
  in place of the input's name, a history-only action's too.
- **The name scroll** runs at the frame rate: 50 Hz, 1 px a frame.
- **The splash** shows for 1.5 s at a switch to a profile with a
  splash, and when the active stored slot's splash changes. A new key
  press ends it. A put of the game slot never shows it: only the start
  of the game slot does, with the splash of that first `Apply`.
- **The game slot** has no name: its game screen shows `Game`.
- **The cost.** On the host the game screen with 28 labels takes 2.7
  times the main screen's draw, with 9 labels 1.6 times. The firmware
  draws it in three parts, with core 1's other tasks between them.

### Round 1: the game screen on the S16 (2026-11-06: pass, two findings, fixed in round 2)

Build: the default UF2 of the step 4 commit (`mise run uf2:default`).
The example files are in `tools/padctl/game-screen/` (original art, made
with `python3 -I tools/padctl/game-screen/make.py`): the Silksong labels,
labels at fixed places, the icons and the zen logo, and two splashes.

**Before the round.** Make sure that the gamepadii session is not in a
live test on the pad. Pick a slot *N* that holds a profile and is not
the active one. The steps that write the pad's flash say **Owner's
OK**. The factory reset is not part of this round. Build padctl once:
`cargo build -q -p padctl`; the steps write `padctl` for
`target/debug/padctl`.

| Step | What to do | What to expect |
|---|---|---|
| G1 | `mise run pad:config-backup` (read only; it names its new file in `~/.local/share/picopadii/backups/`). Flash the default UF2 (`mise run pad:flash`). `mise run pad:hello`. | The pad answers. The main screen is as before: no profile has images yet. |
| G2 | **Owner's OK.** `padctl image put labels N tools/padctl/game-screen/silksong-labels.cbor`, then `screen` with `needle-screen.cbor`, then `splash` with `needle-splash.bin`. | Each line says "… bytes in the flash in *T* ms, read back". Write down the three times. The screen does not change: slot *N* is not active. |
| G3 | Switch to slot *N* (the menu, **Profiles**). | The splash shows (a frame, a needle, `SPLASH`) for about 1.5 s. Then the game screen: the needle icon at the left of the bar, the slot's name, the mode at the right; `JUMP ATK DASH BIND` and `TOOL HARP NDLN` in two rows; the history band at the bottom. |
| G4 | Switch to another slot and back to *N*. Press a key while the splash shows. | The splash shows again, and the key press ends it at once. |
| G5 | Press A (the South button), then the button of each other label. Hold two at a time. Tap A as fast as you can. | Each box inverts while its button is held. Two held: two boxes. A short tap still inverts its box for a frame. |
| G6 | Look at the history while you press A, Select, Start and a button with no label (for example L3). | The history shows `Jump`, `Map` and `Pause`; L3 keeps its name. The directions keep their arrows. |
| G7 | Tap Fn (zen). Tap it again (zen off), and again (normal). | Zen: the needle logo on the top half, the slot's name and the mode under it. Zen off: the panel is dark. Normal: the game screen again. |
| G8 | **Owner's OK.** With slot *N* active: `padctl image put splash N tools/padctl/game-screen/thread-splash.bin`. Then the same command again. Then `padctl image put labels N tools/padctl/game-screen/fighter-labels.cbor`. | The first put shows the new splash (`THREAD`) for 1.5 s. The second put shows no splash: the splash is the same. The labels put shows no splash and no blank frame; the screen then shows `LP MP HP PARR` and `LK MK HK` at fixed places, in the small font. Down shows `Crouch` in the history. |
| G9 | `padctl game put profile N`. Then `padctl image put labels game tools/padctl/game-screen/silksong-labels.cbor`, then `screen` with `needle-screen.cbor` and `splash` with `needle-splash.bin`, each to `game`. | `game put` prints "put in *T* ms": write it down. After `game put` the main screen shows (no images yet). After the labels put the game screen shows, named `Game`, with no blank frame. The splash put shows no splash. |
| G10 | Put the game slot's labels 20 times, 2 to 4 times a second, the two label files one after the other: `for i in $(seq 10); do padctl image put labels game tools/padctl/game-screen/silksong-labels.cbor; padctl image put labels game tools/padctl/game-screen/fighter-labels.cbor; done`. Press keys meanwhile. | The screen changes between the two layouts. No blank frame, no splash, no flicker of the whole screen. The boxes still invert. Each put prints its time. |
| G11 | `padctl game clear`. | Slot *N* runs again: its splash shows (a switch), then its game screen with the fighter labels. |
| G12 | **Owner's OK.** `padctl image clear labels N`, then `screen` and `splash`. | The main screen of slot *N* shows again. |
| G13 | `mise run pad:config-backup` again, then `cmp` the two new files. | No difference: the settings did not change, and no slot keeps images. |

Not in this round: a long name's scroll needs a slot with a long name
(about 12 characters or more in the bar's font). If slot *N* has one,
the name scrolls in G3: it holds 1.5 s, moves 1 px each frame, holds
1.5 s at its end, then jumps back. One action on two keys (one box
inverts for both) needs a key map with two keys on one button.

**Results:** to do.

#### Results (2026-11-06, build `124d26e026d0`, slot N = 5, the screen's P6)

| Step | Result |
|---|---|
| G1 | Pass. Backup `s16-config-20261106-193807.cbor` (hash `0xa33f67b7`); the settings are the same after the flash. |
| G2 | Pass. Labels 153 B in 107 ms, screen 295 B in 115 ms, splash 1024 B in 196 ms, each read back. |
| G3–G7 | Pass (the owner). P6 runs the Switch 2 Pro mode, so the bar shows that mode. |
| G8 | **Fail, findings 1 and 2.** The new splash (`THREAD`, 232 ms) shows only for a blink, not 1.5 s. The same splash again: no splash (pass). The fighter labels (170 ms): pass, `Crouch` in the history. A "PC applied" banner shows at each put. |
| G9 | Pass. `game put profile 5`, then labels 93 ms and screen 118 ms in RAM; the splash put (178 ms) shows no splash, as designed. The first splash put was refused: a virtual pad of another session's vpad test was on dummy_hcd, and padctl saw two pads (correct). |
| G10 | Pass, except finding 1. 20 label puts, 20 read back, about 3 to 5 a second: the layout changes with no blank frame, the boxes invert, the history shows the long labels (`Light Punch`). The "PC applied" banner shows at each put. |
| G11 | **Fail, finding 2.** After `game clear` (two tries), slot 5's splash does not show; the "PC applied" banner shows. |
| G12 | Pass. Each part cleared in 102 to 158 ms. |
| G13 | Pass. Backup `s16-config-20261106-195052.cbor`: the same config hash `0xa33f67b7`; the files differ only in the build ID. |

**Finding 1.** Each Apply of image sections shows the "PC applied"
banner. In a live preview (2 to 4 puts a second) it shows all the time.
Image-only Applies must not show it.

**Finding 2.** The splash shows for 1.5 s at a switch from the menu
(G3, G4), but not when a host request starts it: a new splash of the
active slot (G8: a blink) and the switch back after `game clear` (G11:
none). In both cases the "PC" banner shows at the same time. Not yet
known why.


### Round 2: the two findings of round 1 (to do)

Build: the default UF2 of the fix commit (`mise run uf2:default`). The
same slot *N* (5) and files as round 1. Before the round, make sure
that the gamepadii session is not in a live test on the pad.

**The cause of finding 2** (from the code, frame by frame; the
round checks it). The splash logic and its draw are correct: the same
path passes at a menu switch. The "PC" banner is drawn over the centre
of the splash in each frame, and both last 1.5 s from almost the same
time (`SPLASH_MS`, `MESSAGE_MS`). In G8 the splash starts when core 0
ends the write; the banner comes one to three frames later, at the end
of the config service's pass: a clean splash only for those frames.
In G11 the source change and the banner reach the screen in the same
pass: the splash never shows without the box. Also fixed: a splash
hash read while a sector changed is not used (it could start a false
splash during a write).

**The changes.**

- An `Apply` of image sections only shows no banner (finding 1). An
  `Apply` with a config section, and `game put`, still show it.
- No banner goes over the splash. A banner that comes during the
  splash shows for 1.5 s after it (finding 2).
- An `Apply` with the game slot's profile (`game put`) clears the game
  slot's images, except the parts in the same `Apply` (with gamepadii).

| Step | What to do | What to expect |
|---|---|---|
| R1 | `mise run pad:config-backup`. Flash the default UF2 (`mise run pad:flash`). `mise run pad:hello`. Make another slot active (the menu). | The pad answers. Slot *N* has no images (G12 cleared them). |
| R2 | **Owner's OK.** As G2: `padctl image put labels N tools/padctl/game-screen/silksong-labels.cbor`, then `screen` with `needle-screen.cbor`, then `splash` with `needle-splash.bin`. Then switch to slot *N* (the menu). | No banner at the three puts. At the switch: the needle splash for 1.5 s, then the game screen. |
| R3 (G8) | **Owner's OK.** With slot *N* active: `padctl image put splash N tools/padctl/game-screen/thread-splash.bin`. Then the same command again. Then `padctl image put labels N tools/padctl/game-screen/fighter-labels.cbor`. | The first put: the `THREAD` splash for 1.5 s with no banner on it, then the game screen. No banner at any of the three puts. The second put: no splash. The labels put: no splash, no blank frame, the fighter labels. |
| R4 | `padctl game put profile N`. | The "PC applied" banner (a config change). The main screen, named `Game`: the game slot has no images. |
| R5 (live preview) | `for i in $(seq 10); do padctl image put labels game tools/padctl/game-screen/silksong-labels.cbor; padctl image put labels game tools/padctl/game-screen/fighter-labels.cbor; done`. Press keys meanwhile. | The two layouts in turn, with no banner at any put, no blank frame and no splash. The boxes invert. |
| R6 | `padctl image put splash game tools/padctl/game-screen/needle-splash.bin`. Then `padctl game put profile N` again. | The splash put: no splash and no banner. The second `game put`: the banner, then the main screen: the new profile cleared the game slot's labels and splash. |
| R7 (G11) | `padctl image put labels game tools/padctl/game-screen/fighter-labels.cbor`. Then `padctl game clear`. Do R4, R7 again (two tries). | At `game clear`: slot *N*'s `THREAD` splash for 1.5 s with no banner on it. Then its game screen with the fighter labels, and the "PC / game slot off" banner for 1.5 s. |
| R8 | **Owner's OK.** As G12: `padctl image clear labels N`, then `screen` and `splash`. Then `mise run pad:config-backup` and `cmp` it with R1's file. | No banner at the clears; the main screen of slot *N*. The two backups differ only in the build ID. |

**Results:** to do.

#### Round 2 results (2026-11-06, build `1394dd5dc591`, slot N = 5, P6)

| Step | Result |
|---|---|
| R1 | Pass. Backup `s16-config-20261106-202546.cbor` (hash `0xa33f67b7`), flash, hello. |
| R2 | Pass. Three puts to the inactive slot 5 (102 to 178 ms): no banner and no change on P1. The switch to P6 shows `SPLASH` for 1.5 s. |
| R3 | Pass (round 1's finding 2a fixed). With P6 active, the `THREAD` put (223 ms) shows the splash for 1.5 s, with no banner. The first try went to slot 5 while P1 was active: no change, which is correct. |
| R4 | Pass. `game put profile 5`: the main screen with P6's settings (no images yet). |
| R5 | Pass (finding 1 fixed). 20 label puts to the game slot, twice: the layout changes, with no banner, no blank frame and no splash. |
| R6 | Pass. A game splash put shows nothing. `game put` again shows "PC applied" (a config change) and clears the game images (`labels game: none`), so the main screen shows. |
| R7 | Pass (finding 2b fixed). `game clear` shows `THREAD` for 1.5 s, then the banner. |
| R8 | Pass. Slot 5's parts cleared (96 to 148 ms). Backup `s16-config-20261106-203236.cbor`: the same hash `0xa33f67b7`; the files differ only in the build ID (11 bytes). |

The game screen works on the S16. Step 5 is done.

#### gamepadii's first test on the S16 (2026-11-06, build `1394dd5dc591`)

Reported by gamepadii (its docs/gui/implementation.md §9w), with the
owner present, after a backup:

- `play "Silksong G7"` put the profile and its game screen into the
  game slot (RAM only).
- The live preview (`pad screen … --game-slot`) changed one label, from
  JUMP to HOP, in 0.13 s. The owner saw HOP with no blink and no
  splash. The owner rule for a game-slot put holds.
- No stored slot was written. The game slot holds Silksong G7 until a
  `play --clear` or an unplug.

#### gamepadii's second test on the S16 (2026-11-07, build `1394dd5dc591`)

Reported by gamepadii (wishlist W1.14), with the owner present and
backups first:

- `play` after `play --clear` showed the splash for about 1.5 s, then
  the game screen: the icon, the name, the mode, and 7 Cozette flow
  labels in 2 rows. A pressed key inverted its box. The history showed
  the long labels (Jump, Needolin, Map, Pause).
- An image-only put with 2 changes took 0.175 s. The new labels showed
  in the new flow order, with no banner, no blank frame and no splash.
- Slot 2: the three parts went to flash. A read gave the same 9 actions
  and 4 images back. Then a clear.
- The last backup has the same data in each section as the first,
  except the game slot (now clear).

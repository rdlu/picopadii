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
| 1 | The wire and the storage: the sections `[0x70, n]` and `[0x71]`, the action `Macro(n)`, the hashes, padctl `macros get\|put\|clear` | Built 2026-11-10. Passed on the S16 2026-11-10 (Round M) |
| 2 | The player in padii-core, at pipeline stage 2: it ORs the step's inputs with the live keys before the direction modifiers and SOCD, with no turbo, timed from the input pass timestamps. One macro at a time; a switch stops it | Built 2026-11-10. Passed on the S16 2026-11-10 (Round M) |
| 3 | The hardware round (Round M, below), and the macros in a config backup (format 3) | Round M passed 2026-11-10. Format 3 built and tested on the S16 2026-11-10 (Round B passed) |

### Phase 2 as built

The rules, the time, the route to core 0 and the cost are in
[architecture §6.4](design/architecture.md#64-the-pipeline-padii-core)
("Macros"). In short:

- **The player** is `padii_core::macros`, in the pipeline: its inputs go
  in after the map, so invert, 4-way, SOCD and the D-pad mode act on
  them, and turbo does not. Golden tests by hand from the owner's rules
  (`crates/padii-core/src/macros/tests.rs`).
- **The time.** A play keeps the schedule of its first pass. A late pass
  moves to the step that its time is in: no step plays again, and the
  macro does not get longer.
- **A stop**: a change of the maps or the macro keys, or other macros
  (a switch, the game slot, an `Apply` or a `Revert` of the running
  macros). Not a change of SOCD or of a global setting.
- **Off in the relay**: the host gets the added controller there, not
  the pad's frame. `MacroPlayer::set_enabled` is the one call for M9's
  tournament rule.
- **padctl** has `profiles` (`ListProfiles`, with the macros hash) and
  `set profile SLOT key=KEY:ACTION shift=KEY:ACTION|KEY:default` (a key
  of the map or of the shift layer), for the round.
- **The cost**: with no macro and no macro key held, two ANDs, two ORs
  and two compares a pass, and one atomic load for the hand-off. RP2040:
  4076 bytes more code, 1480 bytes more `.bss`.

### Round M: the macros on the S16 (passed 2026-11-10)

Build: the default UF2 of the phase 2 commit (`mise run uf2:default`).
The macro files are in `tools/padctl/macros/` (`make.py` writes them):
`round.cbor` has six macros, `other.cbor` one.

| Macro | Key | Steps | Mode |
|---|---|---|---|
| macro-0, slow | R3 | South 300 ms, wait 300; Right 300, wait 300; pause 300; South + Right 300 (1.8 s) | once |
| macro-1 | L3 | Up 300 ms, wait 300 | repeat |
| macro-2 | L3b | South 300 ms, wait 300; Down 300 (0.9 s) | once, queue |
| macro-3, fireball | Fn + B1 | Down, Down + Right, Right + West (X), 17 ms each | once |
| macro-4 | Up2 | Right 1000 ms | once |
| macro-5, long | Fn + B2 | South 300 ms, wait 300, eight times (4.8 s) | once |

**Before the round.** Make sure that the gamepadii session is not in a
live test on the pad. The owner names a test slot *N*: a slot that
holds a profile, is not the active one and is not one the owner plays
with. The steps that write the pad's flash say **Owner's OK**. Open an
input viewer on the PC (XInput mode): `evtest` on the pad's event
device shows the times. Build padctl once: `cargo build -q -p padctl`;
the steps write `padctl` for `target/debug/padctl`.

| Step | What to do | What to expect |
|---|---|---|
| M1 | `mise run pad:config-backup` (read only). Flash the default UF2 (`mise run pad:flash`). `mise run pad:hello`. `padctl status`, `padctl profiles`, `padctl get profile N`. Open the menu's Stats page (Maintenance, Stats). | The pad answers. `status` has no unsaved section (else stop: `revert` in M3 drops every unsaved change). Write down the `storage` line, slot *N*'s `profiles` line (`macros -`) and its `map` and `shift` lines (the entries of r3, l3, l3b, up2, b1, b2). The Stats page's `Storage` row has the same numbers as the `storage` line. |
| M2 | `padctl macros put N tools/padctl/macros/round.cbor`. `padctl macros get N`. `padctl profiles`. `padctl status`. | Both print `171 bytes, CRC-32 0x…` and six lines, macro-0 to macro-5, as in the table. Slot *N*'s `macros` hash is that CRC-32. `status` names slot *N* as unsaved, and the OLED shows the unsaved mark. The `storage` line has not changed. |
| M3 | `padctl revert`. `padctl macros get N`. `padctl profiles`. | `macros N: none`. Slot *N*'s `macros -`. No unsaved section and no unsaved mark. |
| M4 | **Owner's OK.** `padctl macros put N tools/padctl/macros/round.cbor`, then `padctl save`. `padctl status`. Open the Stats page again. | No unsaved mark after the save. The `storage` line's used bytes are up by about 181 (the 171 bytes and a record head of 10). The Stats page's `Storage` row shows the new value. `padctl profiles`: the same CRC-32 as in M2. |
| M5 | **Owner's OK.** `padctl set profile N key=r3:macro-0 key=l3:macro-1 key=l3b:macro-2 key=up2:macro-4 shift=b1:macro-3 shift=b2:macro-5` (it saves). | The read back shows the six entries in its `map` and `shift` lines. |
| M6 | On the pad: the menu, Profiles, P*N+1*. | The main screen shows P*N+1*. |
| M7 | Tap R3 (macro-0). | South 0.3 s, nothing 0.3 s, Right 0.3 s, nothing 0.6 s, South + Right 0.3 s: 1.8 s in all, also with the key up early. The OLED history shows South, Right and South + Right, with no turbo count. |
| M8 | Hold R3 for 3 s, then release it and tap it again. | One play while it is held, then nothing. The tap plays it again. |
| M9 | Tap R3, then tap it again 0.5 s later (`ignore`). | One play only. |
| M10 | Tap R3; 0.5 s later hold L3 for 3 s. | Macro-0 alone: no Up while it plays, and no Up after its end while L3 stays down. Release L3 and press it: Up starts. |
| M11 | Hold L3 for 2 s (repeat). Do it again and release L3 while Up shows; again and release it in a gap. | Up 0.3 s, nothing 0.3 s, again and again while held. Released while Up shows: that Up ends at its 0.3 s, then nothing. Released in a gap: no more Up. |
| M12 | Tap L3b three times, 0.3 s apart (`queue`). Then tap it once. | Two plays back to back (South, gap, Down, South, gap, Down: 1.8 s), not three. The single tap: one play. |
| M13 | `padctl get profile N`: note `socd`. Hold Left; tap Up2 (Right 1 s); keep Left 2 s. | For 1 s, what the SOCD mode gives for Left + Right: `neutral` or `up-priority` nothing on the X axis, `last-wins` Right, `first-wins` Left. Then Left. |
| M14 | Fn + R3 (turbo on R3: its turbo ring shows). Tap R3. Fn + R3 again. | The South and Right steps hold 0.3 s each, with no pulses; the history shows no turbo count. Turbo off again; no unsaved mark. |
| M15 | `evtest` on the pad's event device. Hold Fn, tap B1, five times. | Each time: Down, then Down + Right after 17 ms (16 to 18 ms), then Right + X (West) after 17 ms more, then all up 17 ms later. B1's turbo does not change (B1 has a shift entry now). |
| M16 | Hold Fn, tap B2 (macro-5: South blinks for 4.8 s). While it blinks: `padctl macros put N tools/padctl/macros/other.cbor`. Then tap R3, and Fn + B2. Then `padctl revert`, and tap R3. | The blinks stop at once. `padctl profiles`: slot *N*'s macros hash is new; the unsaved mark shows. R3 gives North 0.3 s; Fn + B2 nothing. After the revert: R3 plays macro-0 again; no unsaved mark. |
| M17 | Fn + B2; while it blinks: `padctl game put profile N`. Tap R3. `padctl macros put game tools/padctl/macros/round.cbor`; `padctl status`; tap R3. Fn + B2; while it blinks: `padctl game clear`. Tap R3. | The game slot stops the blinks at once. R3 then does nothing: the game slot has no macros yet. `status` shows the game macros hash (the CRC-32 of M2), and R3 plays macro-0. `game clear` stops the blinks at once, and R3 plays slot *N*'s macro-0. |
| M18 | **Owner's OK.** `padctl set profile N` with the M1 entries back (`key=r3:… key=l3:… key=l3b:… key=up2:…`, and `shift=b1:…`, `shift=b2:…`, or `shift=KEY:default` for no entry). `padctl macros clear N`; `padctl save`. On the pad, switch back to the owner's profile. `padctl status`, `padctl profiles`, `padctl get profile N`, the Stats page. | Slot *N*'s `profiles` line, `map` and `shift` lines are as in M1. The `storage` line and the Stats page are back to about the M1 values. No unsaved section. |

Not in this round: the relay (it turns the macros off: the host-port
build and a Pro Controller), and a late pass (host-tested: the time of
a flash erase cannot be chosen by hand).

**The first try** (2026-11-10, the host-port build of 1e91e2e). In M2,
`padctl macros put` reset the pad: a HardFault in
`decode_section::<MacrosRecord>`, uptime 92 s. Cause: core 1's stack
overflowed into its stack guard. The decode copied the 1.6 KB record by
value, on a chain of 33.7 KB. The fix decodes in place, and a gate
checks core 1's deepest chain
([§10.9.1](design/rust-stack.md#1091-core-1s-stack-2026-11-10)). Run
the round again from M1 with the fixed build.

**The second try** (2026-11-10, the host-port build of d6693b1, test
slot 5, the screen's P6). All steps pass.

| Step | Result |
|---|---|
| M1 | Pass. Settings and config hash (0xa33f67b7) as before the flash. `storage`: 0.7 of 56.0 KB. |
| M2 | Pass. 171 bytes, CRC-32 0x7d09f556 in `macros get` and `profiles`; slot 5 unsaved; storage unchanged. No fault. |
| M3 | Pass. `macros 5: none`, no unsaved section. |
| M4 | Pass. Saved; storage 0.7 → 0.9 KB; the same CRC-32. |
| M5 | Pass. The six entries in `map` and `shift`. |
| M6–M14 | Pass (the owner, by eye). |
| M15 | Pass. `evtest`, seven fireballs: each step 15.7 to 18.0 ms (17 ms asked; the PC's 1 ms poll). |
| M16 | Pass. The put came 31 ms after macro-5's first South; South went up 96 ms into its 300 ms, with no more blinks. R3 gave North; Fn + B2 nothing. After the revert, the CRC-32 0x7d09f556 again. |
| M17 | Pass. `game put profile` stopped macro-5 (South up 138 ms in). R3 did nothing, then played macro-0 after `macros put game`. `game clear` at the second blink stopped it (South up 54 ms in); then R3 played slot 5's macro-0: 300 / 300 / 300 / 600 / 300 ms, exact. |
| M18 | Pass. Slot 5's hash 0xee7ad894 as in M1, no macros, nothing unsaved, storage 0.7 KB. |

Notes:
- A trigger script ran the writes of M16 and M17 at a South press
  (`evtest`), as a human cannot hit a 4.8 s window by hand. Its first
  M17 run fired on a 2 ms South: run again with a trigger on the second
  South.
- Two 2 ms presses (West, South) showed in `evtest` during the round.
  The owner did not see them; they look like light touches. Not
  followed up.
- After the M16 revert, Fn + R3 put turbo on R3 again (RAM only). The
  M18 revert dropped it.
- padctl: `game clear` prints "game-slot flag on" just after the clear;
  a `status` a moment later shows the flag off. padctl reads the flag
  back too early. To fix in padctl.

### Phase 3 as built: the macros in the config backup

The rules are in [control channel §8.12](design/control-channel.md#812-config-backup-and-restore-m4-part-d-2026-11-03)
and in [decisions](decisions.md#2026-11-10). In short:

- **Format 3**: the file holds each stored slot's macros (`[0x70, n]`,
  when the slot has some). Not the game slot's.
- **A restore of format 3** makes each slot of the file have the file's
  macros: a write when the hash differs, an empty section (removed)
  when the file has none. A slot that the file lacks is cleared, and
  its macros go with it. The macros go in the same transaction as the
  profiles, before the `Save`.
- **A restore of format 1 or 2** leaves the pad's macros and prints
  `note: the file has no macros (format 2): the pad's macros stay as
  they were`.
- **A pad with no macros** gives format 1 or 2. It refuses a file with
  macros, before anything is sent.
- **Tests**: padii-client, the format 3 golden fixture
  (`tests/fixtures/config-backup-v3.cbor`, written by hand) and the
  plan; vpad (`tests/config_backup.rs`), backup, restore, backup gives
  the same file, and the format 2, older pad and cleared slot cases.

### Round B: the macros in a config backup on the S16 (passed 2026-11-10)

Test slot 5 only (the screen's P6). The owner's slots 0 to 4 keep their
content: a restore writes them again with the bytes that they have.
`round.cbor` is `tools/padctl/macros/round.cbor` (Round M: 171 bytes,
CRC-32 0x7d09f556).

| Step | What to do | What to expect |
|---|---|---|
| B1 | `mise run pad:hello`. `padctl status`. `padctl profiles`. `mise run pad:config-backup` (read only; file *A*). | The pad answers. No unsaved section. Slot 5 holds a profile with `macros -`. *A*'s summary: `macros: slots none`, `format: 3`. Write down *A*'s config hash. |
| B2 | **Owner's OK.** `padctl macros put 5 round.cbor`, then `padctl save`. `padctl profiles`. | Saved, no unsaved mark. Slot 5's macros hash is 0x7d09f556. |
| B3 | `padctl backup B.cbor` (read only). | The summary: `macros: slots 5`, `format: 3`. |
| B4 | **Owner's OK.** `padctl macros clear 5`, then `padctl save`. `padctl profiles`. | Slot 5: `macros -`. No unsaved mark. |
| B5 | **Owner's OK.** `padctl restore B.cbor`. `padctl profiles`. `padctl status`. | `wrote the macros of slots (or removed them): 5`, then `restored and saved in 1 transaction`, with B's config hash. Slot 5's macros hash is 0x7d09f556 again. No unsaved section. |
| B6 | `padctl backup C.cbor` (read only). `cmp B.cbor C.cbor`. | The same bytes: backup, restore, backup gives the same file. |
| B7 | **Owner's OK**, only when *A*'s config hash is Round M's M1 hash (0xa33f67b7); else skip this step. `padctl restore` of Round M's M1 file (format 2, in `~/.local/share/picopadii/backups/`). `padctl profiles`. | The summary says `macros: not in this file (format 1 or 2)`. The restore prints `note: the file has no macros (format 2): the pad's macros stay as they were`. Slot 5's macros hash is still 0x7d09f556. |
| B8 | **Owner's OK.** `padctl macros clear 5`, then `padctl save`. `padctl profiles`. `padctl backup D.cbor` (read only). | Slot 5: `macros -`. *D*'s config hash is *A*'s. |

**Result** (2026-11-10, padctl of 73baece, the pad on the host-port build
of 20b20be). All steps pass.

| Step | Result |
|---|---|
| B1 | Pass. File *A*: format 3, `macros: slots none`, config hash 0xa33f67b7 (Round M's M1 hash). |
| B2 | Pass. Saved; slot 5's macros hash 0x7d09f556; nothing unsaved. |
| B3 | Pass. `macros: slots 5`, format 3, config hash 0xf3573066. |
| B4 | Pass. Slot 5: `macros -`. |
| B5 | Pass. `wrote the macros of slots (or removed them): 5`; one transaction; hash 0xf3573066; slot 5's macros 0x7d09f556 again; nothing unsaved. |
| B6 | Pass. `cmp` B and C: the same bytes. |
| B7 | Pass. Round M's M1 file is format 1 (made before format 3), hash 0xa33f67b7. The note printed with "format 1"; slot 5 kept 0x7d09f556. |
| B8 | Pass. Slot 5: `macros -`; file *D*'s hash 0xa33f67b7, *A*'s. The owner's settings unchanged. |

### The macro mark (2026-11-10, checked on the S16)

The history's dashed mark for a macro entry
([screen §6.8.1](design/screen.md#681-the-main-screen), "The macro
mark"). Host-tested; one short check on the pad. Test slot 5 only (the
screen's P6), with Round M's files.

| Step | What to do | What to expect |
|---|---|---|
| K1 | `padctl get profile 5` (read only). **Owner's OK.** As Round M's M2 and M5 on slot 5: `padctl macros put 5 tools/padctl/macros/round.cbor`, `padctl set profile 5 key=r3:macro-0 shift=b1:macro-3` (it saves). | Write down the r3 entry of `map` and the b1 entry of `shift`. The read back shows the two new entries. |
| K2 | Tap R3 (macro-0) and watch the history. | A, then →, then →+A, each in a dashed frame while it is held (0.3 s), then with a dashed underline until it fades. |
| K3 | Hold B1 (live A), then tap R3 while B1 stays down. | The live A has the solid frame. The macro's first A shows no new entry (B1 holds A); its → has the dashed frame. |
| K4 | Fn + B1 (macro-3, the fireball, 17 ms steps). | The fireball's entries have dashed underlines and no solid mark. Its steps are shorter than a screen frame, and inputs within 50 ms join one entry. |
| K5 | The owner picks dashes or dots from `overview-macro.png` and `overview-macro-dots.png`. | A decision line in [decisions](decisions.md#2026-11-10). |
| K6 | **Owner's OK.** As Round M's M18: the K1 entries back on slot 5 (`key=r3:…`, `shift=b1:…`, or `shift=b1:default`), `padctl macros clear 5`, `padctl save`. | Slot 5 as before K1. |

Results (2026-11-10, S16, host-port build of `d2dacba`):

| Step | Result |
|---|---|
| K1 | Pass. Slot 5 hash 0x6a23ba10 after the put and the save. |
| K2 | Pass (owner). |
| K3 | Pass (owner). |
| K4 | Fail. The owner: "sometimes it shows diagonal X, sometimes the diagonal X right, sometimes is just right X". The entries changed at each press. Fixed in Round K-fix. |
| K5 | Dashes (owner). |
| K6 | Done after Round K-fix (KF6). |

### Round K-fix: each macro step is an entry (2026-11-10, checked on the S16)

K4 on the S16 (owner): the fireball showed "sometimes diagonal X,
sometimes the diagonal X right, sometimes just right X". The screen
reads the snapshot each 20 ms and joins inputs within 50 ms, so the
17 ms steps joined or went. The fix: core 0 logs a *step event* at the
start of each step, and each event is a macro entry of its own
([screen §6.8.1](design/screen.md#681-the-main-screen), "Each step is an
entry"). Host-tested (`a_fireball_shows_each_step` at all 20 phases of
the frames). Build: the default UF2 of the fix commit. Test slot 5 only
(the screen's P6), with Round M's files.

| Step | What to do | What to expect |
|---|---|---|
| KF1 | `mise run pad:flash` with the default UF2. `padctl get profile 5` (read only). | The pad answers. Slot 5 has K1's entries (`r3` macro-0 in `map`, `b1` macro-3 in `shift`). If not, do K1 again (**Owner's OK**). |
| KF2 | As K2: tap R3 (macro-0). | A, then →, then →+A: three entries, each with the dashed frame while held (0.3 s), then a dashed underline until it fades. |
| KF3 | As K3: hold B1 (live A), then tap R3 while B1 stays down. | The live A keeps its solid frame while B1 is down. The macro gives two → entries with dashed marks, and no new A entry. |
| KF4 | As K4: Fn + B1 (macro-3, the fireball). Do it five times, with a pause of 3 s or more between. | Each time three entries, in this order: ↓, ↘, →+X. Each has a dashed underline (the steps are too short for the held frame), and none has a solid mark. |
| KF5 | Fn + B1, then at once press and hold a live LB. | The fireball's three dashed entries. LB is an entry with the solid frame while held, or, when it came within 50 ms of →+X, it joins that entry, which keeps its dashed mark. |
| KF6 | **Owner's OK.** As K6: the K1 entries back on slot 5, `padctl macros clear 5`, `padctl save`. | Slot 5 as before K1. |

Results (2026-11-10, S16, host-port build of `8458cb5`; the settings were the same after the flash):

| Step | Result |
|---|---|
| KF1 | Pass. Slot 5 had K1's entries. |
| KF2–KF5 | Pass. The owner: "now it looks great". |
| KF6 | Pass. Slot 5 hash 0xee7ad894, `macros -`, nothing unsaved. |

## The game screen

A profile with action labels or a game icon gets its own main screen:
the labels in boxes, the icon in the bar, the long labels in the
input history, a zen logo and a splash. The owner approved it on
2026-11-06 (option F, free positions;
[decisions](decisions.md#2026-11-06)). The design is
[screen §6.8.8](design/screen.md#688-the-game-screen-2026-11-06).

| Step | What | Status |
|---|---|---|
| 1 | padii-screen: the checks, the placement, the drawing, `render_game` for gamepadii's simulator | Built 2026-11-06 |
| 2 | The image region: 64 KB below the settings, one 4 KB sector for each slot ([configuration §7.2.1](design/configuration.md#721-the-image-region-2026-11-06)) | Built 2026-11-06. Passed on the S16 2026-11-06 (rounds 1 and 2) |
| 3 | The wire sections `labels[n]`, `screen[n]`, `splash[n]` and the game slot's, at `Apply` ([control channel §8.10](design/control-channel.md#810-the-m2-message-set-joint-session-draft-2026-10-26)) | Built 2026-11-06. Passed on the S16 2026-11-06 (rounds 1 and 2) |
| 4 | The firmware shows it: the game screen, the pressed boxes, the long labels in the history, the name scroll, the splash, the zen logo | Built 2026-11-06. Passed on the S16 2026-11-06 (rounds 1 and 2) |
| 5 | The hardware round on the S16 (below) | Passed 2026-11-06 (rounds 1 and 2) |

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


### Round 2: the two findings of round 1 (passed 2026-11-06)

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

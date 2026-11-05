---
title: "M2 rounds"
weight: 14
---

The hardware rounds of M2 ([plan](m2-plan.md)), on the S16. The M1
rounds, and the boot keys, the modes and the sizes they describe, are in
the [M1 rounds](m1-rounds.md) page. Since 2026-10-27 the manager
flashes from the PC (`mise run pad:flash`, through the channel).

## Round 8: the Turbo key and the Fn layer

The S16 has a small key printed Turbo at the left end of the small-key
row, above Left. GP2040-CE reads it on GPIO 14, but the board file had
no GPIO 14 input, so the firmware never pulled the pin up or read it:
M0's "20 of 20" and round 6's wizard missed it. Now the board file has
input 20, `turbo`, on GPIO 14, and the S16 file a small key at (30, 30)
mm with no LED and no label. It is not a common key (the S13 file leaves
it out), and the board's `inputs` and the S16's `keys` are `unverified`
until this round.

The firmware: the pin gets its pull-up and is read with the others.
Since M2 part E it is the S16's Fn key (`fn_key = "turbo"`): in the game
modes it never reaches the host, a tap does nothing visible (the tap is
Turbo, and there is no turbo engine yet), and the key map draws it when
held. In learn mode there is no Fn key: it is bit 14 of the report and
`TURBO` in the history.

| Step | Action | Expected |
|---|---|---|
| T1. Learn mode | unplug; hold R3; plug in; release; press Turbo | the key map lights the small key above Left; the history shows `TURBO`; `evtest`: 0x13E (`BTN_THUMBR`, 0x130 + 14) |
| T2. The wizard | `mise run learn -- --base s16`; press Turbo; Enter, Enter | GPIO 14, name `turbo`; then press the other 20 keys: "the same keys on the same GPIOs", never pressed: none |
| T3. Game modes | XInput (no key at plug-in); tap Turbo; then hold it 2 s | no button in `evtest`/`jstest`; the key map draws Turbo held; the history shows nothing; nothing opens before 5 s |
| T4. Every COSMOX case | (if an S13 or another case is at hand) T1 there | whether GPIO 14 is on every model: then `turbo` joins `common_keys` |

If T1 and T2 pass: set `inputs = "verified"` in `board.toml` and
`keys = "measured"` in `s16.toml` again (and the tests in
`crates/pad-boards/tests/s16.rs` that pin them). If GPIO 14 gives
nothing: find the pin with the wizard (any pin it reports that the board
does not have), and the Fn key falls back to S1 + S2 held for 1 s
(configuration §7.4).

Then, on the same flash, the system layer (M2 part E; configuration
§7.4, "As built"). Only after T1–T3 pass: the layer needs the Fn key.
The default UF2 (`pad-rp-rp2040-m1.uf2`), XInput, `evtest` open, a game
key held where a step says so.

| Step | Action | Expected |
|---|---|---|
| L1. Long hold | hold Turbo alone 5 s | at 5 s the OLED shows the which-key view (labels at the keys, P1 underlined); `evtest` shows nothing at any time |
| L2. Fn + Start | close (S2); hold Turbo, press S2 | the layer opens at once; release both: nothing reaches the host |
| L3. Start first | hold S2, then press Turbo | no layer; Start reaches the host as usual |
| L4. Neutral | hold B1 (A); open the layer with Turbo + S2 | `evtest`: A goes up when the layer opens; nothing while it is open; close with S2 while B1 is still held: A does not come back until B1 is released and pressed again |
| L5. Shift layer | hold Turbo, press B1, release | B1 sends its own button (the factory shift layer is empty); no layer |
| L6. Cycle keys | open; Left (SOCD) | banner "SOCD / <next>" 1.5 s; the layer closes; the floppy icon in the bar; SOCD works the new way |
| L7. Brightness | open; R2 (Bri−) a few times, L2 (Bri+); Right (LEDs) twice | the LEDs dim, brighten, go off and come back; banners say the value |
| L8. Colour, effect | open; B1 (Col−); open; thumb Up (Efx) | "LED colour: not yet"; "LED effect: Pressed only"; nothing else changes |
| L9. Save | open; A2 | "Save: done"; the floppy goes; unplug, plug in: the change is still there |
| L10. Favourites | change SOCD (L6, no save); open; R1 (P3) | the prompt "Unsaved changes / A2: save / P3 again: discard"; R1 again: switches to P3, the change gone; repeat with A2: saved, then switched; with B1: back to the keys |
| L11. Picker | open; extra Up (Mode) | B1 Switch, B2 XInput (underlined), B3 HID, R2 Kbd; B2: "Default mode: XInput", layer closes |
| L12. Restart | open; Mode; B3 (HID) | the pad leaves the bus and comes back as the HID gamepad (`lsusb`: `1209:0001`) within about 2 s; keys held through it send nothing until released; the profile and any unsaved change are kept (floppy) |
| L13. Default mode | after L12: A2 in the layer; unplug, plug in with no key | the pad starts in HID; set XInput back the same way |
| L14. Power cut | after a restart (L12), unplug and plug in | the saved default mode, not the restart's |
| L15. Menu | open; A1; Down, Up, thumb Up, extra Up; S1; A1; S2 | the list (Theme, Default mode, LEDs, BOOTSEL, with icons); the frame moves and wraps around; S1 back to the keys; A1 the list again; S2 closes |
| L16. BOOTSEL | hold S1 + S2 + A1 2 s | BOOTSEL, as before (the S16 has a Fn key, so S1 + S2 is no combo) |

Then the menu (M2 part G; configuration §7.4, "As built (M2 part G)";
screen §6.8.3). The same UF2.

| Step | Action | Expected |
|---|---|---|
| G1. Theme | open; A1; A1 (Theme); Right a few times; press B1 and Down | the whole screen redraws in each theme, the line "◀ Tiny8 7/8 ▶ A1 keep"; the pressed keys show in the key map; `evtest` shows nothing |
| G2. Theme back | in G1: S1 | the list in the old theme; no floppy |
| G3. Theme keep | Theme; Right; A1 | the list in the new theme, the floppy in its bar; S2: the main screen in it; A2 in the layer saves it (plug in again: kept) |
| G4. Bar settings | with an inverted bar or the icon sidebar set from gamepadii (or after G3 on Tiny8) | the preview keeps them in every theme |
| G5. Default mode | Default mode; Left, Right; A1 on HID | "Running now: XInput"; the line "◀ HID ▶ A1 next plug-in"; no re-enumeration (`lsusb`); A2, unplug, plug in: HID; set XInput back |
| G6. LEDs | LEDs; Up, Down; Left/Right | the LEDs change at once in 10 % steps (0: off); the line "◀ Pressed ▶ ▲▼ 60% A1 keep"; Left/Right: From profile and Pressed only |
| G7. LEDs back | in G6: S1, then again with S2 | the LEDs go back to the old brightness at once; no floppy |
| G8. LEDs keep | LEDs; Up twice; A1 | the list shows the new level; the floppy; the sidebar's `LED` line after S2 |
| G9. BOOTSEL, let go | BOOTSEL; hold A1 1 s, let go | the bar fills, then empties; nothing else |
| G10. BOOTSEL | BOOTSEL; hold A1 2 s | the pad goes to BOOTSEL (`picotool info`), as with the hotkey |
| G11. Reading | each page in each theme (G1) | log any text that is cut or hard to read, and how the frame of the list reads |

Log anything that leaks into `evtest`, a label that is hard to read,
and the restart time.

## Round 8 results (2026-10-26, M2 parts A, B, D, E, H)

The S16 now belongs to picopadii (owner). First flash over the fork:
the storage was formatted, and the factory default runs.

| Step | Result |
|---|---|
| T1. Turbo in learn mode | the history shows `TURBO`: GPIO 14 is the Turbo key. The board's inputs are `verified` (21), the S16's keys `measured` again |
| T3. Turbo in XInput | nothing in `evtest`. The key map does **not** draw Turbo held (expected it to): to fix, the Fn key should show while held |
| L1. Long hold | the layer opens at 5 s; Bri− and LEDs off work |

Changes from the owner's feedback (2026-10-26): adjust keys (brightness
±, colour ±, the SOCD, D-pad and LED effect cycles) keep the layer open;
the go keys (P1–P4, the mode picker, save) close it; the layer closes
by itself after 10 s with no key. The keep-open setting then also keeps
it open after the go keys.

| L2. Fn + Start | pass |
| L3. Start first | pass |
| L4. Neutral | `evtest` correct (A up while the layer is open and after the close, until released and pressed again); the OLED shows A down: to check whether the key map (physical key, by design) or the history (should follow the host) |
| L6. SOCD cycle | pass |
| L9. Save | pass, kept over a replug |
| L4 (OLED) | the key map shows B1 held: by design (the map shows the physical keys); the history is right |
| L10. Unsaved prompt | pass |
| L11. Mode picker | pass |
| L12. Restart into HID | pass |
| L13. Default mode saved | pass |
| L14. Back to XInput | pass |
| L16. BOOTSEL hotkey | pass (used to flash the part G build) |
| G1. Theme picker | works, but not obvious that the screen is a preview: the bar should say so. Fix: during the preview the profile bar shows "Theme: Mac" (the theme's name) in place of the profile name |
| G3. Theme keep | pass |
| G5. Default mode | works; the page reads badly (the choice is the smallest text) |
| G6. LEDs | works; the page reads badly |
| G7. LEDs back | works; the page reads badly |

Owner (2026-10-26): the main menu list "looks beautiful"; the submenus
become classic full-screen lists in the same style, not a main-screen
preview with the choice on the history line. The theme list draws each
name in its own font, and the whole page redraws in the highlighted
theme as the preview. LEDs: two rows (effect, brightness bar).

## Round 9: the entry points, the layers, the menu pages

What changed since round 8 (configuration §7.4, "As built (round 8)";
screen §6.8.3): the Fn key's entry points (Fn held 3 s or Fn + Home: the
menu; Fn + Start: the quick settings; Fn + Select: the user layer, to be
defined; Fn + Capture: the profiles, P1–P4), the fixed keys (Start
confirms, Home exits, Back goes back, Capture saves), the adjust keys
keep a layer open, a layer closes 10 s after the last key, each layer
has a badge, and the menu's entries are full-screen pages. The Fn key
shows on the key map while held (T3). The default UF2
(`pad-rp-rp2040-m1.uf2`), XInput, `evtest` open.

### Size (RP2040, release, `arm-none-eabi-size`)

| Build | Round 8 (4686d5a): text, data, bss | Now: text, data, bss | Change |
|---|---|---|---|
| default | 261 624, 0, 60 176 | 266 380, 0, 60 240 | +4 756 text, +64 bss |

### Step by step

| Step | Action | Expected |
|---|---|---|
| N1. Fn on the key map | hold Turbo 1 s, let go | the key map draws Turbo held while it is down; `evtest` shows nothing |
| N2. Long hold | hold Turbo alone 3 s | at 3 s the menu: "≡ Menu", Theme, Default mode, LEDs, BOOTSEL; `evtest` nothing |
| N3. Fn + Home | hold Turbo, press A1 | the menu at once; Back (S1): closed |
| N4. Fn + Start | hold Turbo, press S2; let both go | "Quick settings" with the gauge badge, no P1–P4; the menu does **not** open from that Start; press S2 again: the menu; Back: the quick settings again |
| N5. Fn + Select | hold Turbo, press S1 | "User layer", the person badge, "to be defined"; only the fixed keys do something |
| N6. Fn + Capture | hold Turbo, press A2 | "Profiles", the list badge, P1–P4 (P1 underlined); R1: switches to P3, closes |
| N7. Adjust keys | Fn + Start; Left, R2, Right twice | each shows its banner and the layer stays open; Home: closed |
| N8. Go keys | Fn + Start; A2 | "Save: done", the layer closes; again with keep-open on (gamepadii): it stays |
| N9. Idle | Fn + Start; touch nothing 10 s | the layer closes by itself; same from the menu's LEDs page with a changed level: the LEDs go back |
| N10. Hotkey from a layer | Fn + Select open; hold S1 + S2 + A1 2 s | BOOTSEL; nothing else happens on the screen before |
| N11. Fn + hotkey | hold Turbo, then S1 + S2 + A1 together 2 s | no layer opens; BOOTSEL at 2 s |
| N12. Fn + key | hold Turbo, press B1 | B1's Fn + key action (the factory map is empty: its own button); no layer |
| N13. Theme list | menu; Start on Theme; Down through all eight | each name in its own font, the page in that theme, the scroll mark moves, a check on the configured one; Start keeps (floppy), Back drops |
| N14. Default mode | menu; Default mode | XInput tagged "now" and checked; "applies at next plug-in"; Start on HID: the check moves after reopening, no re-enumeration |
| N15. LEDs | menu; LEDs; Down; Right twice; Up; Right | the frame moves between "Effect" and "Brightness"; the LEDs follow the level at once; Start keeps both; again with Back: the LEDs go back |
| N16. BOOTSEL page | menu; BOOTSEL; hold Start 1 s, let go; then 2 s | the bar fills and empties; at 2 s BOOTSEL |
| N17. Reading | N4–N16 in Modern B and Tiny8 (and the others if time) | log any text cut or hard to read, and where the badge sits |

Log anything that reaches `evtest` while a layer is open.

### Results (2026-10-26)

First flash: the pad went to BOOTSEL right after boot. The crash record
(`picotool save -r`) showed embassy-usb's "interface list full": XInput
has 5 interfaces with the channel, embassy-usb allowed 4 (fixed:
`max-interface-count-6`). Linux: 5 interfaces, xpad on interface 0
only, the vendor interface ff/70/02 unbound.

| Step | Result |
|---|---|
| N1. Fn on the key map | pass: Turbo shows while held; `evtest` quiet (T3 fixed) |
| N2. Long hold | opens at 5 s, not 3: the global saved in round 8 (L9) holds 5000, because a save writes every field (`resolve.rs`), so a new factory default never reaches a saved pad. Fix: a save writes only the fields that differ from the defaults |
| N3. Fn + Home | pass |
| N4. Fn + Start | pass. Owner: with the layer's name in the bar, the icon goes left of the title in every layer; no badge at the bottom right |
| N5. Fn + Select | pass (the same note) |
| N6. Fn + Capture | works; owner: more profiles, P1–P4 alone at the bottom looks odd. Fix: P1–P16 on the 16 keys that are not the special four |
| N7. Adjust keys | pass |
| N8. Go keys | pass |
| N9. Idle | pass |
| N10. Hotkey from a layer | pass |
| N13. Theme list | pass. Owner: menu navigation should also confirm with A and the big Up, and go back with B, L3 and R3 |
| N14. Default mode | pass. Owner: the main menu should also hold everything in the quick settings (a full menu for people used to menus) |
| N15. LEDs | works, but changing the effect changes the page's font: a bug |
| N11. Fn + hotkey | pass |
| N16. BOOTSEL page | pass |

Owner decision on N13: the big Up is not a confirm key (some models,
e.g. the S12 Pro, have no second Up), so it stays Up on every model;
confirm is A and Start, back is B, L3, R3 and Back. N15: the page took
its font from the shown effect's name.

## Round 10: the layer icons, P1–P16, the full menu, sparse saves

What changed since round 9 (configuration §7.1 "Sparse saves", §7.4
"As built (round 9)"; screen §6.8.3): each layer's icon left of its
title (no badge), the profiles layer P1–P16 on the 16 keys that are not
Start, Back, Home, Capture or Fn (empty slots dotted), the menu with
Profiles, Input mode, SOCD, D-pad, LEDs, Theme, Default mode, Save,
BOOTSEL, the menu keys (A confirms; B, L3, R3 back), the LEDs page font
fixed, a save writes only what differs from the defaults, and a stack
frame check in `mise run firmware`. The default UF2
(`pad-rp-rp2040-m1.uf2`), XInput, `evtest` open.

The S16 keeps its Fn hold of 5000 ms: the round 8 save stored it, and a
stored value is a setting (no migration). Step R2 sets it back.

### Size (RP2040, release, `arm-none-eabi-size`)

| Build | Round 9 (de06a01): text, data, bss | Now: text, data, bss | Change |
|---|---|---|---|
| default | 266 940, 0, 84 824 | 272 180, 0, 84 832 | +5 240 text, +8 bss |

The largest stack frame (`tools/stack-frames.py`): 16 292 B, the config
service task's future at spawn, unchanged since round 9; the limit is
16 384 B (half of core 1's 32 KB).

### Step by step

| Step | Action | Expected |
|---|---|---|
| R1. Icons | Fn + Start, Fn + Select, Fn + Capture; in the quick settings, Up2 (the picker) | the gauge, the person, the list left of the title in the bar; nothing at the bottom right |
| R2. Hold back to 3 s | with gamepadii (or `hwtest`), set `fn_hold_ms` 3000, Save; replug; hold Turbo | the menu at 3 s; the stored global has no `fn_hold_ms` (GetSection still reads 3000) |
| R3. Sparse save | Fn + Start, Bri+, A2; replug | the brightness kept; the rest from the defaults |
| R4. Profiles layer | Fn + Capture | P1 underlined on B3; P2–P16 dotted (only slot 0 holds a profile); P16 on the second L3 |
| R5. Empty slot | Fn + Capture, B1 (P5) | the banner "P5: empty", the layer stays |
| R6. A second profile | with gamepadii, write slot 3; Fn + Capture | P4 (L1) drawn plain; L1 switches to it and closes |
| R7. Menu list | hold Turbo 3 s; Down through all | nine entries, the list scrolls, the values at the right where they fit |
| R8. Menu keys | in the menu: B1 on Theme, B2; B1 on SOCD, L3; R3 on the list | B1 opens like Start; B2, L3, R3 go back like Back; the big Up moves up |
| R9. Profiles page | menu, Profiles; Down to P4; B1 | the names, `empty` tags, a check on P1; switches to P4 |
| R10. Input mode page | menu, Input mode; Down to HID; Start | the pad restarts as HID; back with the picker or the page |
| R11. SOCD, D-pad | menu, SOCD, Up priority, Start; D-pad, Left stick, Start | the banner-free change, the unsaved icon; `evtest` shows the new behaviour |
| R12. Save entry | menu, Save, Start | "Save: done", the menu stays |
| R13. LEDs font (N15) | menu, LEDs; Left/Right on the effect | the page's font stays the same |
| R14. Dotted labels | R4 in Modern B and Tiny8 | do the empty slots read as dim, or should they be left out? Result: garbled; now a short dash |
| R15. Reading | R1–R13 in Modern B and Tiny8 (and others if time) | log any text cut or hard to read |

### Results (2026-10-27)

| Step | Result |
|---|---|
| R1. Layer icon | pass (left of the title) |
| R14. Empty slots | dotted text looked garbled; now a short dash (0d4cec9) |
| R2. Quick settings | pass |
| R5. Empty slot | pass |

`pad:flash` from XInput with no key press works (padctl: Hello, Restart
into BOOTSEL, picotool), first used to flash e6ecef9.
| R6. Menu list | pass |
| R7. Menu keys | pass |
| R8. LEDs font | pass |
| R9. SOCD page | pass |
| R4. Profiles layer | pass |
| R10. Input mode page | works; the floppy showed after coming back to XInput (R9's SOCD change was still unsaved then: to recheck after a save) |
| R12. Save entry | pass |
| R3. Sparse save | pass |
| R15. Reading | pass |
| R10 (recheck) | pass after the hand-off fix: HID and back to XInput leaves nothing unsaved |

Owner (2026-10-27): the menu's Theme page should also set the inverted bar.

## Round 11: the Theme page's rows, unsaved against the flash, the stack

What changed since round 10 (configuration §7.1 and §7.4 "As built
(round 11)"; screen §6.8.3): the menu's Theme page is three rows
(Theme, Bar, Sidebar) in the LEDs page's style, the whole page drawn in
the chosen look; a part of the config is unsaved only while it differs
from the flash (a change and its undo leave no floppy); a switch to a
slot with channel writes waiting takes them into the RAM config; the
channel's state is a static, so the config service's spawn frame on core
1 is 1 724 B (was 16 292 B, 92 B under the limit). The default UF2
(`pad-rp-rp2040-m1.uf2`), XInput, `evtest` open.

### Size (RP2040, release, `arm-none-eabi-size`)

| Build | Round 10 (251673d): text, data, bss | Now: text, data, bss | Change |
|---|---|---|---|
| default | 272 032, 0, 84 832 | 276 772, 0, 85 848 | +4 740 text, +1 016 bss |

The bss: the channel's state (17 304 B) is a static now, and the config
service's task storage shrank to 4 920 B; the reply buffer no longer
shares the future's space with other states (+2 KB), the baseline copies
add about 350 B. The largest stack frame (`tools/stack-frames.py`):
6 540 B, the main task (core 0); the config service's spawn frame
1 724 B.

### Step by step

| Step | Action | Expected |
|---|---|---|
| T1. Theme page | menu, Theme | three rows: `Theme ◀ Modern B ▶`, `Bar ◀ Theme ▶`, `Sidebar ◀ Theme ▶`; the Theme row framed; `Start keep · Back` |
| T2. Rows | Down, Down, Down; Up | the frame moves Theme, Bar, Sidebar, Theme; Up goes back (both Up keys) |
| T3. Live theme | on Theme, Right through all, Left | the whole page redraws in each theme; the name in its own font; DOS, Commodore, Arcade with Tiny8 labels |
| T4. Live bar | on Bar, Right: Normal, Inverted, Theme | the bar normal, inverted, then the theme's own; the labels do not move or change font |
| T5. Sidebar | on Sidebar, Right: Text, Icons | the gamepad before `Icons`; in Tiny8 also before `Theme` |
| T6. Back drops | change all three, Back (and once B, once Home) | the menu (or the main screen) in the old look, no floppy |
| T7. Keep | Tiny8, Inverted, Text; A | the menu and the main screen in Tiny8, the bar inverted, the text sidebar; the floppy |
| T8. Not set kept | Theme page, all three back to Modern B, Theme, Theme; Start | no floppy (the flash's again); after a save, `padctl` GetSection global has no `inverted_bar`, no `sidebar` |
| U1. Undo is clean | menu, SOCD, Up priority, Start; SOCD, the old mode, Start | the floppy, then none |
| U2. Save, then change | Save; LEDs brightness +10 %, keep; back to the saved value | none after the save; the floppy; none again |
| U3. Hand-off | change SOCD (floppy); Input mode HID; back to XInput | the floppy across both restarts; SOCD back, floppy gone |
| S1. Stack | none: the build prints the frames | config service spawn 1 724 B; boot and the menu as before |

## Round 12: turbo, Fn + key, the zen mode

What changed since round 11 (configuration §7.4 "As built (round 12)";
screen §6.8.3): the turbo engine; Fn + a key toggles that key's turbo
in the active profile (unsaved until A2, the banner "Turbo / B1: on");
the turbo keys have the inner ring on the key map; a quick Fn tap
(under 300 ms) cycles zen (name and mode only, LEDs at a tenth), off
(OLED and LEDs dark) and normal. Not saved: a replug starts normal.
The default UF2 (`pad-rp-rp2040-m1.uf2`), XInput, `evtest` open (and a
turbo tester, e.g. a 60 fps game's input display, if at hand).

### Size (RP2040, release, `arm-none-eabi-size`)

| Build | Round 11 (88db292): text, data, bss | Now: text, data, bss | Change |
|---|---|---|---|
| default | 276 772, 0, 85 848 | 282 344, 0, 87 128 | +5 572 text, +1 280 bss |

The bss: the turbo phases in the input task (48 × 4 B and the masks),
the profiles' turbo sets (8 B each), the zen byte. The largest stack
frame: 6 948 B, the main task (core 0); the config service's 2 868 B.

### Step by step

| Step | Action | Expected |
|---|---|---|
| Z1. Toggle on | hold Turbo (Fn), press B1, let go of both | the banner "Turbo / B1: on"; the floppy; B1 on the key map has an inner ring; `evtest` shows nothing for B1 during the toggle |
| Z2. Turbo runs | hold B1 2 s | `evtest`: BTN_SOUTH 1/0 about 10 times a second, the first press at once; the key map: B1 filled with a dark ring; the history one "A" entry |
| Z3. Release | let go of B1 mid-way | BTN_SOUTH 0 at once |
| Z4. Two keys | Fn + B2; hold B1 and B2 | each pulses on its own phase |
| Z5. Directions | Fn + Left; hold Right, then also Left; then let go of Left | ABS_HAT0X goes -1, 0, -1, … (never +1) while Left is held; +1 again when Left is let go |
| Z6. Plain again | Fn + B1 | "Turbo / B1: off"; B1 plain; with Z1's toggle undone and nothing else changed, no floppy |
| Z7. Special keys | Fn + Start, Fn + Select, Fn + Home, Fn + Capture | each opens its layer as before; no turbo banner |
| Z8. Save | Fn + B1 on, Fn + Capture, A2 (save), Home; replug | B1 still turbo after the replug (ring on the key map) |
| Z9. Layer | hold B1 (turbo), Fn + Start | the report neutral at once (no more pulses); after the close, B1 waits for its release, then pulses again |
| Z10. Zen | tap Turbo (quick) | only the profile name and the gamepad with "XInput", centred; the LEDs much dimmer; the pad still plays (`evtest`) |
| Z11. Off | tap Turbo again | the OLED blank, the LEDs off; the pad still plays |
| Z12. Normal | tap Turbo again | the main screen and the LEDs as before |
| Z13. Slow tap | hold Turbo about 1 s, let go | nothing (no zen step, no menu) |
| Z14. Layers from zen | in zen: Fn + Start; Home; in off: hold Turbo 3 s; Home | the layer and the menu as usual (LEDs normal while open); back to zen / off after the close |
| Z15. Toggle in zen | in zen: Fn + B2 | the banner over the zen screen |
| Z16. Replug | in zen or off, replug | normal |
| Z17. Reading | Z1, Z2, Z10 in Modern B and Tiny8 | the ring readable on large and small keys; the zen text centred |

### Results (2026-10-27)

| Step | Result |
|---|---|
| Z1–Z9 | pass (about 10 presses a second; directions never give the opposite) |
| Z10–Z16 | pass |

Owner: the history shows a held turbo key as one entry; it should show
the count, `A×12`, counting up while held (`A×99+` at most).
| T1–T7 | pass. The bar icons (the lead icon and the floppy) are not vertically aligned with the title in some themes; in Tiny8 the gauge touches the bar's rule |
| U1–U3 | pass: a change and its undo leave nothing unsaved, also across a mode restart |

## Round 13: the bar icons, the turbo count, the Turbo page, the panel off

What changed since round 12 (configuration §7.4 "As built (round 13)";
screen §6.8.3): every bar icon (the lead one and the unsaved floppy) is
centred on the title's capitals and clear of the bar's rule, in every
theme and both bars; each menu page has its icon left of its title; a
held turbo key's history entry shows its pulses (`A×12`, `A×99+` at
most); the menu has a Turbo entry (the rate, 2–30 a second); zen off
turns the OLED off with its own command. The default UF2
(`pad-rp-rp2040-m1.uf2`), XInput, `evtest` open.

### Size (RP2040, release, `arm-none-eabi-size`)

| Build | Round 12 (677b8ec): text, data, bss | Now: text, data, bss | Change |
|---|---|---|---|
| default | 282 344, 0, 87 128 | 286 676, 0, 87 264 | +4 332 text, +136 bss |

The bss: the pulse counts in the snapshot (32 + 4 bytes, and the last
output), the history's copy of them. The largest stack frame: 6 948 B,
the main task (core 0), unchanged; the config service's 2 908 B; the
screen's draw 4 844 B.

### Step by step

| Step | Action | Expected |
|---|---|---|
| B1. Tiny8 bars | Theme Tiny8 (bar Theme, then Inverted); Fn + Start, Fn + Capture, the menu, LEDs; change SOCD for the floppy | the gauge, the list, ≡, the sun and the floppy centred on the capitals (as many rows above as below), none touching the bar's line; the same in the inverted bar |
| B2. Other themes | B1 in Mac, Modern B, Unix, Arcade (and the others if time) | the icons no longer sit low next to the title |
| B3. Page icons | the menu: each entry (Profiles, Input mode, SOCD, D-pad, Turbo, LEDs, Theme, Default mode, BOOTSEL) | each page's icon left of its title, the same icon as in the list |
| C1. Turbo count | Fn + B1 (turbo on); hold B1 3 s | one entry, `A×` and a count going up about 10 a second while held |
| C2. Frozen | let go of B1 | the count stays (about 30), the entry fades as usual |
| C3. Plain press | tap B2 (no turbo) | `B`, no count |
| C4. 99+ | hold B1 15 s | `A×99+` from 100 on |
| C5. Direction | Fn + Left; hold Left 2 s | `←×` and a count |
| R1. Turbo entry | the menu: Down to Turbo | the bolt, `Turbo`, the value `10/s` where the values fit |
| R2. Rate | Turbo; Right ×5; Back | the row reads `15/s`; back: the list says `10/s`, no floppy |
| R3. Keep | Turbo; Right ×10; Start; hold B1 | `20/s` in the list, the floppy; `evtest`: BTN_SOUTH about 20 times a second |
| R4. Ends | Turbo; Right until it stops; Left until it stops | stops at `30/s` and at `2/s` (no wrap) |
| R5. Undo | Turbo back to `10/s`, Start | no floppy (the flash's again) |
| O1. Panel off | tap Turbo twice (zen, off) | the OLED dark, as in round 12; the pad still plays |
| O2. Back on | tap Turbo again | the main screen, with no flash of an old frame |
| O3. Layers from off | in off: Fn + Start; Home; hold Turbo 3 s; Home | the layer and the menu light the panel; dark again after the close |
| O4. Banner in off | in off: Fn + B2 | the banner "Turbo / B2: on" for 1.5 s, then dark |
| O5. Reading | C1, R1–R3 in Modern B and Tiny8 | the ×, the count, the Rate row readable |

Owner (round 13): the User layer and the Menu titles are big, the other layers small; every layer and menu title should be small, only the main screen profile bar big.
| B1–B3 | pass: the icons are centred and each page has its icon |
| C1–C3 | pass |
Owner (R2): held Left/Right should keep changing the value, like keyboard auto-repeat (also Up/Down in lists).
| R1–R5 | pass (the rate wants auto-repeat, see above) |
| O1–O4 | pass |

## Round 14: the small title bars, five lines, auto-repeat

What changed since round 13 (configuration §7.4 "As built (round 14)";
screen §6.8.3): every layer's and menu page's bar is in one small title
font (the theme's small font, else Tiny8 3 × 5 in DOS and Commodore);
only the main screen's profile bar keeps the big bar font. The menu's
lists show five lines (four before). In the menu, a held direction
repeats like a keyboard: the press, 400 ms, then every 80 ms, stopping
at the release, a page change and the ends (no wrap on a repeat). The
default UF2 (`pad-rp-rp2040-m1.uf2`), XInput, `evtest` open.

### Size (RP2040, release, `arm-none-eabi-size`)

| Build | Round 13 (8d2e235): text, data, bss | Now: text, data, bss | Change |
|---|---|---|---|
| default | 286 676, 0, 87 264 | 287 532, 0, 87 288 | +856 text, +24 bss |

The bss: the layer's repeat state. The largest stack frame: 6 948 B,
the main task (core 0), unchanged; the config service's 2 924 B (+16);
the screen's draw 4 212 B.

### Step by step

| Step | Action | Expected |
|---|---|---|
| T1. Same bars | Modern B: Fn + Start (quick settings), Fn + Select (user layer), Fn + Capture (profiles), the menu, then Profiles, SOCD, Turbo, LEDs, Theme, BOOTSEL | every title the same small size and the same bar height; the icons centred on the capitals, clear of the line |
| T2. Main bar | Home to the main screen | the profile name still big, as before |
| T3. Tiny8, DOS | T1 in Tiny8 and DOS (bar Theme, then Inverted) | all titles in the 3 × 5 font, the same height; the inverted bar the same |
| T4. Five lines | the menu; Down to the end and back | five lines, the frame clear of the bar's line, the scroll mark at the right; SOCD's page shows all five modes |
| A1. Repeat a value | Turbo; hold Right 3 s | `11/s` at the press, a short pause, then up about 12 a second; stops at `30/s` |
| A2. Release | Turbo at `10/s`; hold Left about half a second, let go | it stops at once (about `7/s`), no step after the release |
| A3. One press | Turbo; tap Right five times | five steps, no repeat |
| A4. Lists | the list; hold Down | the cursor runs down and stops at BOOTSEL (no wrap); a new Down goes to Profiles |
| A5. Profiles | Profiles; hold Down | P1 to P16, then it stops |
| A6. LEDs | LEDs, Brightness row; hold Left, then Right | the cells empty to `off`, then fill to `100%`; the lights follow |
| A7. Page change | Turbo; hold Right and press Back | the list; holding Right does nothing more |
| A8. Layers | Fn + Start; hold Left (SOCD) | one change only, no repeat |
| T1–T2 (round 14) | pass: small titles, five lines |

Owner (round 14): zen in the main menu and in the quick settings; an option whether a Turbo tap cycles zen. The turbo count starts again from 0 after 99 (b976549).
| A1–A3 (round 14) | pass: auto-repeat on values and lists; the menu opens at 3 s after `padctl set global fn_hold_ms=default` |

## Round 15: the menu hold on the Turbo page; zen in the menu and the quick settings

What changed since round 14 (configuration §7.4 "As built (round 15)";
screen §6.8.3): the Turbo page has a second row, `Menu hold ◀ 3.0 s ▶`, the
time Fn held alone takes to open the menu (0.5–10 s in 0.5 s steps).
A new menu entry, Zen: the state now (Normal, Zen, Off) and Tap
(whether a Fn tap cycles zen, a new global setting, field 14). The
quick settings have a ZEN key on R3. A wire change: Global field 14
`zen_tap`, quick function code 12, the factory quick table (R3).
The default UF2 (`pad-rp-rp2040-m1.uf2`), XInput.

### Size (RP2040, release, `arm-none-eabi-size`)

| Build | Round 14: text, data, bss | Now: text, data, bss | Change |
|---|---|---|---|
| default | 287 532, 0, 87 288 | 290 176, 0, 87 288 | +2 644 text |

The largest stack frame: 6 932 B, the main task (core 0); the config
service's 2 948 B (+24); the screen's draw 4 212 B, unchanged.

### Step by step

| Step | Action | Expected |
|---|---|---|
| H1. Two rows | the menu, Turbo | `Rate ◀ 10/s ▶` framed, `Hold ◀ 3.0 s ▶` under it; the font the same as before |
| H2. Hold | Down, then Left three times | `1.5 s`; holding Left repeats and stops at `0.5 s`, holding Right at `10.0 s` |
| H3. Keep | at `1.5 s`, Start, then Home | the floppy shows; hold Fn alone: the menu opens after about 1.5 s; a quick tap is still a tap (zen) |
| H4. Back | Turbo, change both rows, Back | nothing kept: the list's Turbo line the same rate, Fn held still 1.5 s |
| H5. Restore | Turbo, Hold back to `3.0 s`, Start | the floppy goes away if the rate is the flash's too |
| Z1. Zen page | the menu, Zen | the moon in the bar; `Now ◀ Normal ▶`, `Turbo tap ◀ On ▶` |
| Z2. Now | Right to `Zen`, Start, then Home | the menu stays normal until Home; then the zen screen and the dim LEDs |
| Z3. Off | Fn held (the menu), Zen, `Off`, Start, Home | the panel and the LEDs go off after the close; a Fn tap brings normal back |
| Z4. Tap off | Zen, Down, Right to `Off`, Start, Home | the floppy; a Fn tap now does nothing |
| Z5. ZEN key | Fn + Start, R3 (`ZEN` on the key map) | the layer closes, the banner "Zen / on", then the zen screen; again from the layer: off; again: normal. Also with the tap off |
| Z6. Tap on | Zen, Tap back to `On`, Start | the floppy goes away; a Fn tap cycles zen again |

### Power-cut loop (M2 exit test 3, 2026-10-27)

The normal firmware (f4d127d) with the PC saving real config in a loop
(`padctl set global led_brightness=20/30`, about 6 saves a second, 1689
saves), and the owner pulling the cable 11 times at random. Some cuts
hit a Put, an Apply or a Save (USB errors 71 and 108 in the log). After
every replug the pad came up, Global decoded and the next save
succeeded; at the end every setting was intact (theme, bar, sidebar,
hold, mode, turbo rate, zen tap), the brightness one of the two values,
and no crash record. Pass.

The `storage-test` build's combo (Start + Capture held) did nothing on
the S16 (`#0`, no save, no floppy): not found yet; it was never run on
hardware before. Its own loop is not needed for this test.

| Round 15 | Result |
|---|---|
| H1–H5. Hold row | pass |
| Z1–Z6. Zen page, tap setting, ZEN key | pass |

### Windows checks (2026-10-27)

| Check | Result |
|---|---|
| XInput with the channel interface | **fail**: "Xbox 360 Controller for Windows" Code 10, one entry, no `MI_00` hardware id (xusb22 took the whole device); the same after an uninstall and a replug |
| HID | pass (shows as picopadii) |
| Switch identity on Windows | shows as the HORI Pokkén pad, as expected |
| Keyboard | pass |
| Turbo | pass |

Fix: XInput without the vendor interface (23896f0), the channel on EP0
as in Switch mode; to check on Windows. XInput++ for the channel on
Windows ([decisions](decisions.md)).

Follow-up (17eb501): the four-interface set is the XInput identity
everywhere (pad-identity's `xinput::DESCRIPTORS`, pad-proto's
`IDENTITIES`, vpad); the MS OS 2.0 CCGP code is gone. XInput's serial
string is now `PADP` (`pad_proto::usb::SERIAL_MARK`), a passive mark
that padctl reads in sysfs before any request on 045e:028e; to check on
Windows that xusb22 still takes the pad with the new serial.

Windows again with 9af7a9a (four interfaces, serial `PADP`): the Xbox
360 Controller for Windows starts with no warning and works (owner,
2026-10-27). Pass.

### The lint branch (8738e03, 2026-10-27)

The workspace lints and the `#[allow]` reasons, no logic change: the four
modes, SOCD, the screen and the menu, the quick settings, zen and turbo
work on the S16 (owner). Pass.

## Round 16: Auto on the Theme page; a change from the PC shows

What changed since round 15 (configuration §7.4 "As built (round 16)";
screen §6.8.3; owner decisions of 2026-10-27): the Theme page's unset
Bar and Sidebar value reads `Auto` (it read `Theme`). A change from the
PC over the control channel (gamepadii, padctl) shows a 1.5 s banner
titled `PC` (`applied`, `saved`, `reverted`, `profile P2`, `mode HID`,
...), in normal, in zen (over the zen screen) and in off (the panel
lit for the banner, then off again; the LEDs stay off). The zen state
does not change. Reads show nothing. No wire change. The default UF2
(`pad-rp-rp2040-m1.uf2`), XInput; padctl run by the manager.

`pad:set` applies, then saves: two banners in a row, so `PC / saved`
is the one that stays (1.5 s from the save); with `--no-save` it is
`PC / applied`.

### Size (RP2040, release, `arm-none-eabi-size`)

| Build | Round 15 (5180351): text, data, bss | Now: text, data, bss | Change |
|---|---|---|---|
| default | 291 432, 0, 87 344 | 292 436, 0, 87 392 | +1 004 text, +48 bss |

The bss: most likely the layer view static (what the screen reads), whose
banner (the message and its end) is now one 8-byte aligned struct. The
largest stack frame: 6 940 B, the main task (core 0), unchanged; the
config service's 2 996 B (+48); the screen's draw 4 244 B (+32); all
far under the 16 384 B limit.

### Step by step

| Step | Action | Expected |
|---|---|---|
| A1. Auto | the menu, Theme | `Bar ◀ Auto ▶`, `Sidebar ◀ Auto ▶` where unset; the rows and the font as in round 15 |
| A2. Cycle | Down, Right three times; Down, Right three times | Auto → Normal → Inverted → Auto; Auto → Text → Icons → Auto; Back |
| A3. Other themes | A1 in DOS, Commodore, Tiny8 | `AUTO` in the small caps fonts, the arrows in place; in Tiny8 the gamepad before `AUTO` (its own choice is icons) |
| P1. Normal | main screen; manager: `mise run pad:set led_brightness=40` | the banner `PC` / `saved` for about 1.5 s over the main screen; the LEDs at 40 % |
| P2. Read | manager: `mise run pad:get`, then `mise run pad:hello` | no banner |
| P3. Zen | a Fn tap (zen: the name and the mode, LEDs dim); manager: `mise run pad:set led_brightness=60` | `PC` / `saved` over the zen screen for about 1.5 s, then the zen screen; the LEDs stay dim (a tenth of 60 %) |
| P4. Off | a second Fn tap (the OLED and the LEDs off); manager: `mise run pad:set led_brightness=40` | the panel lights with `PC` / `saved` on a blank screen for about 1.5 s, then goes off again; the LEDs stay off throughout |
| P5. Off, read | still off; manager: `mise run pad:get` | nothing: the panel stays off |
| P6. Off stays off | a third Fn tap | normal: the main screen and the LEDs at 40 % (the state was still off before the tap) |
| P7. No save | manager: `mise run pad:set --no-save led_brightness=30` | `PC` / `applied`; the floppy shows; then `cargo run -q -p padctl -- revert`: `PC` / `reverted`, the floppy goes away, the LEDs back at 40 % |
| P8. Menu open | open the menu; manager: `mise run pad:set led_brightness=40` | the banner over the menu page; the menu stays open |

### Round 16 results (2026-10-27, build 0c1bffc)

| Step | Result |
|---|---|
| A1–A3. Auto on the Theme page | pass |
| P1. Normal, a PC save | pass |
| P2. Reads | pass: no banner |
| P3. Zen, a PC save | pass |
| P4. Off, a PC save | pass: the panel lights for the banner, then off; the LEDs stay off |
| P5. Off, a read | pass |
| P6. Off stays off | pass |
| P7. No save, then revert | `PC` / `applied` and the floppy pass; **`padctl revert` gets no reply** (three times, also with nothing unsaved; padctl gives up after 15 s): a firmware bug, a fix is in work |
| P8. Menu open | pass |

## Round 16b: Revert

The fix for P7 of round 16 (`padctl revert` got no reply). The cause
was time, not a lost reply: padctl's "no reply to message 11" comes
only after 2000 Collects that all answered Pending (about 10 s of
5 ms pauses, 15 s with the transfers). A lost reply would have
answered `103` or `104`, and the next request would have stalled with
`300 Busy` if the work had never ended; `hello` and `get global` worked
right after.

`Revert` reloaded the globals and the active slot, then rebuilt the
whole slot index as the boot does: 67 loads on core 0 (3, then the
content twice and the meta once for each of the 16 slots, then the 16
LED presets). Most were of keys the store does not have (empty slots,
no presets), and pad-store's cache only knows where the stored keys
are, so each of those loads scans the whole map: two reads per record
(the header, then the data and its CRC) over all 15 pages, with a
yield after each read, and the input loop runs a pass (20 kHz) between
them. After the power-cut loop (1689 saves of Global) every page is
full of old records. The 10 s or more over about 55 such loads makes
about 200 ms or more per load of a missing key.

Now `Revert` reads the globals and the active slot (3 loads, and the
active slot's index entry comes from them), then refreshes only the
profile slots and LED presets that the overlay held: 2 loads per slot,
1 per preset. Every other change to the index goes through the
overlay or a switch. A slot refresh reads the content once (it read it
twice), so the boot's index is 48 loads (was 64). The reply is the
same; only the time changes. No wire change.

Probe log lines (defmt, seen only with a probe): `channel: slot index
in N ms` at boot, and `channel: seq S took N ms (result C)` for any
request that takes 100 ms or more. Open: the boot's index has the same
cost per empty slot (48 loads, most of missing keys), and `Hello`
answers `300 Busy` until it is built; on this pad that may be several
seconds after a plug-in. The probe line measures it; a fix (pad-store
remembering which keys it has) waits for that number.

Tests (`pad-rp/host-tests/tests/channel.rs`): `revert_reads_only_what_it_must`
(3 loads with nothing unsaved; 3 + 2 × 2 + 1 with a cleared slot, a new
slot and a new preset in the overlay; the index after it equals a
fresh boot's) and `revert_is_pending_while_it_reads_then_answers` (a
Collect at each load answers Pending for the request's token and seq;
one serve answers `Done`). Both fail on the old code (67 loads).

### Size (RP2040, release, `arm-none-eabi-size`)

| Build | Round 16 (391d7f1): text, data, bss | Now: text, data, bss | Change |
|---|---|---|---|
| default | 292 564, 0, 87 392 | 294 156, 0, 87 392 | +1 592 text |

The text: the two log lines and the revert's own refresh loops. The
largest stack frames are unchanged: the main task 6 940 B, the config
service 2 996 B.

### Step by step

The default UF2 (`pad-rp-rp2040-m1.uf2`), XInput; padctl run by the
manager.

| Step | Action | Expected |
|---|---|---|
| R1. Revert | manager: `mise run pad:set --no-save led_brightness=30`, then `cargo run -q -p padctl -- revert` | `PC` / `applied` and the floppy; then within about a second `PC` / `reverted` on the OLED and `reverted` from padctl; the floppy goes away; the LEDs back at the saved brightness |
| R2. Nothing unsaved | manager: `time cargo run -q -p padctl -- revert` again | `reverted` within about a second (was 15 s and no reply) |
| R3. Reads after | manager: `mise run pad:hello`, `mise run pad:get` | as before; the brightness is the saved one |
| R4. Plug-in | unplug, plug in; manager: `mise run pad:hello` at once | the reply (padctl asks again for 2 s while the pad is busy); if it says "the pad stayed busy", note it: the boot's index is slow too (the open point above) |

### Round 16b results (2026-10-27, build 1959f55)

| Step | Result |
|---|---|
| R1. Revert | pass: `padctl revert` answers in 0.4 s (15 s and no reply before); `PC` / `applied` with the floppy, then `PC` / `reverted`, the floppy gone, the LEDs back at the saved 10 % |

## Round 17: storage

The fix for the open point of round 16b: a slow boot index. A hardware
baseline (manager, build 1959f55, the store after about 1 700 saves of
the globals): after `padctl restart`, `padctl hello` every 100 ms gets
its first reply after 15 927 ms. That includes the USB enumeration
(about 1–2 s), so the boot's index cost about 14 s: about 290 ms per
load over 48 loads.

The cause: pad-store's cache knew where the stored keys were, not which
keys were missing. A load of a missing key read every record of the map
(two reads each, a yield after each read). Now pad-store keeps the
stored keys (configuration §7.2, "The stored keys"):

- The open finds them with one pass over the map, then loads each once,
  so the map's cache knows where each newest record is. The firmware
  opens the store before the input task runs: plain XIP reads.
- A load of any other key answers "none" with no flash read: the empty
  slots of the boot's index, of `ClearLedPreset` (it loads all 16
  slots) and of `GetSection` of an empty slot.
- The set comes from the flash at each open. A save adds its key before
  it writes; a removal takes its key out after it is done; a format
  empties it. After a failed save the key may stay in the set with no
  value (its load then scans and answers none), never the reverse.
- The map's cache holds 64 keys (it held 24), so a load of a stored key
  reads its record only (two reads).
- `sequential-storage` 8.0.2's record iterator does not repair the map
  after a power cut (a `?` inside its repair block returns first). When
  the open's pass fails, the open loads key `0xFFFF` (a full scan that
  repairs) and runs the pass again. If it fails twice, every load scans,
  as before. The power-cut tests reach this path 20 times; a cut at each
  step of that repair (80 cuts) leaves the right keys and values.
- The map does not grow with the saves: a full page makes the next save
  collect the oldest page, so the map is 15 pages after any number of
  saves, and a load is at most one pass.

The probe line at the open now shows the key count:
`storage: Valid in N ms, Some(k) keys` (`None`: the store does not know
all its keys). No wire change; the flash layout is the same (no format
at the first boot).

Flash reads on the host (`crates/pad-store/tests/keys.rs`,
`the_boot_index_on_a_worn_store`: the model, slot 0 and slot 3, then
1 700 saves of a 180-byte globals record):

| Work | Round 16b | Now |
|---|---|---|
| Load of a missing key | 596 | 0 |
| Boot: `config::boot` (3 loads), then the slot index (48 loads) | 28 521 | 14 |
| The open: the pass over the keys, then one load of each stored key | 0 | 626 + 2 818 (before the input runs) |
| Revert with nothing unsaved (3 loads) | 6 | 6 |

At the baseline's rate (14 s for about 27 000 reads with the input
running), the index should now take a few ms of flash reads plus 48
hand-offs to core 0. The open's 3 444 reads run before the input task,
so they do not wait for input passes. Their time is not measured
(estimated tens of ms); the probe line shows it.

Tests: `crates/pad-store/tests/keys.rs` (a missing key reads nothing;
the set after saves, removals, a reopen and a format; more keys than
the set holds; a failed save; the worn store above). `power_cut.rs`:
after each cut, every key with a value is in the open's set (an
uncached map on a copy of the flash is the reference), and the open's
repair is cut at each of its steps. `pad-rp/host-tests`:
`the_boot_index_and_revert_read_only_stored_keys` (on the worn store,
the boot's 3 + 48 loads read the flash at most 6 times; a revert at
most 2).

### Size (RP2040, release, `arm-none-eabi-size`)

| Build | Round 16b (37586c2): text, data, bss | Now: text, data, bss | Change |
|---|---|---|---|
| default | 294 140, 0, 87 392 | 298 148, 0, 89 672 | +4 008 text, +2 280 bss |

The bss: the store's key set (130 B) and its larger cache (+320 B), in
the main task and in the storage task, and the open's pass in the main
task's state. The stack: the main task's frame (core 0) is 10 772 B
(was 6 940 B): about 2.8 KB for the open's pass over the keys, 1 KB for
the loads after it. Core 1's frames are unchanged (the config service
2 996 B); the check's limit is 16 384 B.

### Step by step

The default UF2 (`pad-rp-rp2040-m1.uf2`), XInput; padctl run by the
manager. Do not clear the storage before the round: the worn store is
the test.

| Step | Action | Expected |
|---|---|---|
| S1. Plug-in to Hello | manager: `padctl restart`, then `padctl hello` every 100 ms; note the time to the first reply | the first reply within about 2–3 s (the USB enumeration); was 15 927 ms |
| S2. Probe lines | with the probe build: read the boot log | `storage: Valid in N ms, Some(k) keys`: N under about 100 ms, k the count of stored sections; `channel: slot index in N ms`: N under about 100 ms |
| S3. Revert | manager: `time cargo run -q -p padctl -- revert` | `reverted` within about a second, as in round 16b |
| S4. Profile switch | owner: switch to another profile on the pad, then back | each switch shows the profile's name on the OLED; the keys work at once |
| S5. Save and replug | manager (with the owner's OK for the save): `mise run pad:set led_brightness=40`; unplug, plug in; `mise run pad:get`; then set it back to 10 | after the replug `led_brightness` is 40 and the LEDs are at 40 %; then 10 again |
| S6. Plug-in again | unplug, plug in; manager: `mise run pad:hello` at once | the reply at once (padctl does not report "the pad stayed busy") |

### Round 17 results (2026-10-27, build 81029e8)

| Step | Result |
|---|---|
| S1. Restart to Hello | pass: 895, 902, 905 ms (was 15 927 ms) |
| S2. Probe lines | not run (no probe build this round) |
| S3. Revert | pass: 29 ms (0.4 s in round 16b) |
| S4. Profile switch | pass |
| S5. Save and replug | pass: 40 % after the replug, then 10 again |
| S6. Hello after a plug-in | pass: 7 ms |

### M2 exit test 1: gamepadii writes a profile (2026-10-27, build 81029e8)

gamepadii (pin 93963c9), with the owner's OK: a backup; the owner's
unsaved P1 change dropped first (owner's choice); the GP2040-CE
SilkSong profile converted and written into P2 (slot index 1) with
Begin, Put and Apply in RAM; the read back equal to the record; the
Apply hash 6813e827 equal to the ListProfiles hash. The owner switched
to P2 and checked the keys ("keys ok"), then gamepadii saved: Done with
config_gen 8, ListProfiles 2 "SilkSong" 6813e827, unsaved no. Pass.
M2's exit test is complete.

After the exit test, gamepadii wrote the owner's other GP2040-CE profiles
(Celeste in P3, DKC in P4, TGX in P5); the owner checked the keys and
saved them. The pad's list: 1 Default, 2 SilkSong, 3 Celeste, 4 DKC, 5 TGX.

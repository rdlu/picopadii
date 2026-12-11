---
title: "The screen"
weight: 6
---

## 6.8 The screen (padii-screen)

The S16 has a 128 × 64 monochrome OLED on I2C. The screen is a service on
core 1: it reads the snapshot and never touches the input path (§6.5).
All drawing comes from the model file (§6.7): key positions and printed
labels. Decided 2026-10-25, except the parts marked proposal or open.

### 6.8.1 The main screen

```
 128 × 64
┌──────────────────────────────────┐
│ P1 Tekken *                      │  top, 8 px: the profile only
├──────────────────────┬───────────┤
│  ○ ○ ○     ● ○ ○ ○   │ XInput    │
│     ○      ○ ○ ○ ○   │ SOCD:L    │  middle, about 46 px:
│        ○             │ DPAD      │  left about 88 px: the key map
│                      │ LED 60%   │  right about 40 px: the sidebar
├──────────────────────┴───────────┤
│ ↓ ↘ → A   ↓+LB                   │  bottom, about 10 px: the history
└──────────────────────────────────┘
```

- **Top:** the profile only: its number and name. A `*` shows that some
  settings are changed in RAM and not saved (§7.4, the save key).
- **Key map (middle, left):** one shape per key at the model's position,
  scaled to the area. Small, large and jumbo keys (§6.7) have
  different sizes: 5 px small keys, 7 or 9 px large keys, and the shape
  above large (9 or 11 px) for jumbo keys, with the 1 px gap kept
  between keys. The map is scaled for the small and large shapes, so a
  jumbo key changes nothing else: one at the edge of the area moves in
  by a pixel. If a theme has no room for the jumbo shape, jumbo keys
  are drawn as large keys, and the preview log says so. Today every
  shipping theme draws the S16's thumb Up key at 9 px; the S13, whose
  small keys touch anyway, gets the fallback. The
  shapes must be symmetric (owner feedback on the M0 smoke test: plain
  `embedded-graphics` circles look unbalanced on the panel): odd
  diameters or hand-drawn bitmaps. Each key shows its state:

  | State | Drawing |
  |---|---|
  | normal | outline |
  | pressed | filled |
  | turbo on (round 12) | outline and an inner ring |
  | turbo on, pressed | filled, the inner ring inverted |

  So the key size must leave room for an outline, a gap and an inner
  ring.

  ![The four key states at 11, 9, 7 and 5 px](screen-images/key-states-x4.png)

  **Pill keys (M4 part F, 2026-11-03).** A key with the pill shape
  (§6.7) is drawn as a pill, in the same four states, at its place,
  its length and its angle from the model:

  - The width is the round shape of the key's size (7 or 9 px for a
    large key). The length is that width times the model's length over
    the key's diameter, to the nearest odd number: the C16-S's 39 mm
    pills on 24 mm keys are 15 px long at 9 px, 11 px at 7 px. The
    longest pill is 23 px.
  - The pixel rule is the one of the round shapes: a pixel is inside
    when its centre is near enough the long axis. So a pill as long as
    it is wide is the round shape, and its turbo ring is the pill two
    pixels narrower, less every pixel next to the outline (the gap).
  - padii-screen makes the bitmap when the layout is made
    (`keys::pill`), not from tables made at compile time: a model can
    give any angle and length. Keys with the same width, length and
    angle share one bitmap; a layout keeps at most 4 different pills
    (a key over the limit is drawn round).
  - The layout treats a pill as a key that reaches further: one at the
    edge of the map moves in, and the gap test uses its real pixels.
    When no shapes keep the gap, the pills get 2 px shorter and the
    layout tries again, down to round. With no gap at all, the longest
    pills that overlap no key stay (`Pills::trim`; the preview log says
    "pills N px shorter").

  The C16-S is the only model with pills today. Its keys touch in 7 of
  the 8 themes, its round keys too: its positions are unverified (a
  layout drawn at 3 mm per pixel), and its small keys are a guess. In
  the shortest maps its round Up and L1 overlap by a pixel. In some
  themes its pills are 2 px shorter.

  ![The C16-S in each theme, and the pill states](screen-images/overview-c16-s.png)

  `cargo run -p screen-preview -- --model <id>` draws this overview for
  any model (`--model list` names them).
- **Sidebar (middle, right):** short status lines, about 6 or 7
  characters each. Proposal, in this order: the input mode (`XInput`,
  `HID`, `Kbd`, `Switch`), SOCD (`SOCD:N` neutral, `SOCD:L` last wins, the default,
  `SOCD:U` up priority, `SOCD:-` off, …), the D-pad mode (`DPAD`, `LS`, `RS`), the LED
  state (`LED 60%`, `LED off`). What does not fit is left out; the order
  is a setting later.
- **History (bottom):** the last inputs, newest on the right, about 10 to
  12 entries.
  - Directions are arrows, diagonals included (`↘`), after SOCD and the
    D-pad mode, as the host sees them.
  - Buttons are named by the **action the host receives**, for the
    active platform, not by the key (owner, 2026-10-25): what the
    profile's map sends, after the pipeline. Two keys mapped to one
    button (the S16's L3 and L3B) show the same name, and a remapped key
    shows its new action. The key map above keeps showing the physical
    keys. The names are padii-screen's (`names.rs`), by logical button
    (§4.1), in the fonts' ASCII:

    | Platform | B1 B2 B3 B4 | L1 R1 L2 R2 | S1 S2 | L3 R3 | A1 A2 |
    |---|---|---|---|---|---|
    | Xbox (XInput, HID, keyboard) | `A B X Y` | `LB RB LT RT` | `Back Start` | `LS RS` | `Guide A2` |
    | Switch (by position, as the HORI identity) | `B A Y X` | `L R ZL ZR` | `(-) (+)` | `LS RS` | `Home Capture` |
    | PS3 (DualShock 3) | `X O [] /\` | `L1 R1 L2 R2` | `Select Start` | `L3 R3` | `PS A2` |
    | PS (PS4, later) | `X O [] /\` | `L1 R1 L2 R2` | `Share Options` | `L3 R3` | `PS A2` |
    | neutral (no platform) | `B1 B2 B3 B4` | `L1 R1 L2 R2` | `S1 S2` | `L3 R3` | `A1 A2` |

    The Switch's − and + are in parentheses: a bare `+` reads as the
    joiner (`↓++`). A2 has no Xbox 360 button (XInput drops it; the HID
    gamepad sends it as button 14) and no DualShock 3 button (the PS3
    identity sends nothing for it), so it keeps its logical name there. The keyboard mode shows the Xbox names for now,
    not the keys it types. **Learn mode** has no map, so no action: the
    history names the keys by the board's input names (`B1`, `L1`,
    `L3B`) and has no directions.

    ![The history names of each platform, and learn mode (Modern B)](screen-images/modern-b-names-x4.png)

    The band is as tall as the ink of every name of the platform; an
    entry wider than the screen (many buttons at once) shows alone, cut
    at the right edge.
  - Keys pressed together (within 50 ms, three game frames) form one
    entry joined with `+`: `↓+LB`. The first proposal, 16 ms, split real
    combos on the S16 (round 5): people press "together" 20 to 50 ms
    apart, and the screen samples each 20 ms.
  - An entry that is still held is marked, so the line also shows what
    is held now. Inverted with the box tight on the ink was hard to read
    in every font; decided: a one pixel frame one pixel away from the
    ink (the mockups compare tight, padded, frame and underline).

    ![Held-entry marks: tight, padded, frame, underline](screen-images/modern-b-held-x4.png)

    Entries older than a time (proposal: 2 s) fade out; a new input
    after a pause starts with a gap.
  - **The macro mark** (owner, 2026-11-10: "a different one, like dots
    or dashes"; dashes picked by the manager, the owner chose them from
    the previews). The history marks a *macro entry*: an entry that a
    macro started. The mark is dashed, 2 px on and 1 px off, each side
    lit from its corner:

    | Held mark | Live entry, held | Macro entry, held | Macro entry, released |
    |---|---|---|---|
    | Framed (every shipping theme) | 1 px frame | dashed frame | dashed underline |
    | Underlined | 1 px underline | dashed underline | dashed underline |
    | Tight, Padded | inverted box | dashed frame 1 px from the ink, text lit (a fill cannot be dashed) | dashed underline |

    A released live entry has no mark, as before. A released macro
    entry keeps a dashed underline until it fades: a macro step is
    often shorter than a screen frame (a fireball's steps are 17 ms),
    so a mark only while held is seldom seen. In Underlined, a held and
    a released macro entry look the same. In Tight, the dashed frame's
    top is the row under the rule (the band has no row above the ink).
    No shipping theme uses Tight, Padded or Underlined.

    *The rule.* An entry is a macro entry when every input that started
    it came from the macro: each bit of its new direction, and each
    newly pressed button. The entry keeps this from its start: a live
    key that joins it later (within 50 ms) leaves it a macro entry, and
    a macro input that joins a live entry leaves that a live entry. An
    input that a live key (or the Fn tap) also gives in the same pass
    is not a macro input, so a live input never becomes a macro entry.
    The directions are the host's, after SOCD: a live Left and the
    macro's Right under last-wins give Right, a macro entry; a live
    Down and the macro's Right give ↘, a live entry.

    *Each step is an entry* (round K4, owner, 2026-11-10: "each step of
    a macro gets its own entry"). The screen reads the snapshot each
    20 ms, and inputs within 50 ms join one entry: a fireball's 17 ms
    steps (↓, ↘, →+X) showed as one or two entries, different each time.
    So core 0 logs a *step event* at the pass where a macro step starts:
    the macro adds a button that the host did not have, or changes the
    host's direction to a new one of its own. The event holds the
    macro's state (its buttons and its direction) and the time in ms.
    Each event is a macro entry of its own with that state: it never
    joins the entry before it, and a later step or direction never
    joins it. A live button can join it, as above. The frame's state
    then starts no entry for the macro's inputs, so its entries are live
    entries. A fireball now shows ↓, ↘, →+X, in order, at every phase of
    the frames. The log holds 8 events a frame (steps of 2.5 ms); when it
    is full, a new event takes the place of the newest, so the last
    entry shows the macro's state now.

    *The route.* `Pipeline::macro_only` (padii-core) is what only the
    macro gave in the pass: its buttons, and its directions after
    invert. Core 0 ORs it into the snapshot (`Snapshot::macro_seen`,
    sticky over a screen frame, as the buttons are): two ANDs, an
    invert and two ORs a pass. Core 0 also logs the step events
    (`Snapshot::macro_steps`, a `padii_screen::MacroSteps`): one compare a
    pass while the macro's inputs do not change. The screen feeds both
    to `History::update_with_steps` and clears the log
    (`snapshot::take`); the entry has `from_macro`.
    `History::update_with_macro` (no events) keeps the rule above for a
    frame's state. `MainScreen::macro_dash` is the pattern
    (`Dash::MACRO`; the previews also draw `Dash::DOTS`, 1 px on and
    1 px off). Learn mode has no macros. Tests: the rule
    (`macro_entries_are_the_ones_the_macro_starts`,
    `macro_only_is_what_no_live_key_gives`), the steps
    (`a_fireball_shows_each_step`, `a_slow_macro_shows_each_step`,
    `a_live_key_under_a_macro_keeps_its_entry`,
    `a_full_step_log_keeps_the_newest_event`,
    `the_step_log_takes_what_the_macro_adds`), the dashed pixels in every
    theme and mark (`a_macro_entry_has_the_dashed_mark`), and golden
    frames (`macro <theme>`). `mise run screen-preview` writes
    `overview-macro.png` and `overview-macro-dots.png`.
- **Later, as an option:** fighting-game numpad notation for the history
  (`236A`: 2 = down, 3 = down-right, 6 = right; 5 = neutral).

### 6.8.2 Themes

Decided 2026-10-25: the firmware ships several screen themes, and the
user picks one (a global setting, through gamepadii and later the OLED
menu). A theme is a pair of bitmap fonts (bar; sidebar and history) and
small style choices (normal or inverted profile bar). A font ships only
with a licence that allows it in an MIT firmware; each one is credited
in a third-party notice, and a share-alike font stays in its own file
under its own licence. Each font costs a few KB of flash.

| Theme | Fonts (bar / small) | Status |
|---|---|---|
| iPod / classic Mac (`mac`) | ChiKareGo2 / Pixel Operator 8 | CC Attribution (version to confirm) / CC0: ships with credit |
| DOS (`dos`) | IBM VGA 8×14 / IBM BIOS 8×8 (Oldschool PC Font Pack) | CC BY-SA 4.0: ships with credit, in its own file |
| Unix (`unix`) | misc-fixed 6x13B / 5x8 | public domain: ships |
| Modern A (`modern-a`) | Departure Mono / Tiny5, with the built-in arrows (Tiny5's look odd) | OFL 1.1: ships with credit, in its own file |
| Modern B (`modern-b`) | Cozette / Spleen 5x8 | MIT / BSD 2-Clause: ships with credit |
| Commodore (`commodore`) | BESCII Mono (both) | CC0: ships; a C64 lookalike that keeps about half of the ROM glyphs, the ROM belongs to Amiga Corporation (small risk, see `FONTS.md`) |
| Tiny8 (`tiny8`) | PICO-8 ×2 / PICO-8 ×1 (3×5) | CC0 (Lexaloffle FAQ): ships (about 1.7 KB of flash); the kids' theme, capitals only (lowercase draws as the capitals, as on PICO-8), icon sidebar by default. Named Tiny8, not PICO-8 (owner, 2026-10-25): the PICO-8 FAQ asks a separate product to write to Lexaloffle before using the *name*; to do later. The credit names PICO-8. |
| Arcade (`arcade`) | Arcade (derived from Press Start 2P) / PICO-8 | OFL 1.1 with a Reserved Font Name: ships (about 1.7 KB, 1 KB more with `tiny8`); the converted copy is a Modified Version, so it is called Arcade, never "Press Start 2P"; own file under the OFL |
| Amiga | — | dropped (owner, 2026-10-25): the only free Topaz keeps the Kickstart glyphs pixel for pixel, owned by Amiga Corporation and not licensed |
| Mac, first fonts (`mac-original`) | ChiKareGo2 / FindersKeepers | no licence found for FindersKeepers: preview only |
| Commodore, Pet Me (`commodore-petme`) | Pet Me 64 / Pet Me | not allowed (no derivatives, no selling): preview only |

**Icon sidebar** (owner, 2026-10-25): small pixel icons with a short
value in place of the sidebar words, for children who do not read yet:
a gamepad and `X`/`HID`/`KB`/`SW` for the mode, arrows meeting for SOCD,
a cross for the D-pad, a sun and five bars for the LEDs. A
sidebar style that works with every theme; the default in Tiny8.

The default theme is **Modern B** (owner, 2026-10-25): it reads well
and has the simplest licences (MIT, BSD).

**The mockups.** Drawn by `padii-screen` itself, the code the firmware
runs, so they show what the panel shows (at 4×, one square per pixel).
`mise run screen-preview` writes them to `target/screen-preview/`; `mise
run screen-preview:docs` copies these into the docs.

The themes that ship, text sidebar (normal bar, inverted bar, held marks):

![The shipping themes](screen-images/overview.png)

The same themes with the icon sidebar:

![The shipping themes with the icon sidebar](screen-images/overview-icons.png)

Preview only (no licence that allows them in the firmware):

![The preview-only fonts](screen-images/overview-preview-only.png)

Fonts list and licence quotes: `tools/screen-preview/FONTS.md`.

**Licence data in the font** (2026-11-03, gamepadii C18): each shipped
`padii_screen::Font` has `licence` (an SPDX ID, or a `LicenseRef-` ID when
none fits), `credit` (the header's "Font:" line without its period),
`source` (the URL only) and `licence_file` (a file in
`crates/padii-screen/fonts-licences/`). `tools/screen-fonts` writes them
with the header lines, and a host test checks that the two agree.

**All the shipping themes are in the firmware** (M2 part E): the theme,
the inverted bar and the sidebar style are global settings, and the
screen builds its layout again when they change. The six themes beyond
Modern B and Tiny8 cost about 10.7 KB of flash. The `theme-tiny8` build
is gone.

### 6.8.3 The Fn key's layers, the menu and the status marks

Built in M2 part E and part G, reshaped in round 8 and round 9
(configuration §7.4, "As built (round 8)" and "As built (round 9)");
round 13 lines the bar icons up and gives the menu's pages theirs
("As built (round 13)"); round 14 gives every layer and menu page the
same small title bar, five lines to the menu's lists, and auto-repeat
to the menu's keys ("As built (round 14)").

*The title bars* (round 14, owner on the panel: the User layer's and
the menu's titles were big, the other layers' small). Every bar of a
layer (the quick settings and its input mode picker, the variant
layer, the profiles) and of the menu (the list and every entry's page) is in
one title font per theme (`screen::title_font`): the theme's small
font where every title (`screen::TITLES`, the longest `Quick
settings`) fits in it with the widest bar icon and the floppy, else
Tiny8's 3 × 5 (DOS and Commodore: their small fonts are 8 px wide;
Tiny8 and Arcade have it as their small font). Only the main screen's
profile bar keeps the theme's bar font. The bar heights: 8 rows in
Tiny8's 3 × 5 (DOS, Commodore, Tiny8, Arcade), 9 in misc-fixed 5 × 8
and Tiny5 (Unix, Modern A), 10 in Spleen 5 × 8 and Pixel Operator 8
(Modern B, Mac), against 10 to 14 for the profile bar. The icons take
their smaller drawings (the capitals are 5 to 7 rows), still centred on
the capitals and a blank row clear of the rule. Tests:
`layer_and_menu_bars_are_small_and_the_main_bar_big` (every theme, both
bars, both sidebar styles, S16 and S13: the profile bar in the bar font,
the title font the small one or Tiny8 and lower),
`every_menu_page_has_the_small_title_bar` (the list and each kind of
page draw their rule at the title bar's height) and the which-key test
(each layer page's bar in the title font, its rule there); the icon
test checks each title in the font its bar uses.

**The which-key view.** While a layer is open (the quick settings, the
variant layer, the profiles) the whole screen is the pad under a bar with
the layer's icon and name (and the unsaved icon): each key with a function shows its label (at most six
letters: `P1`, `Bri+`, `SOCD`, `XInput`) at the key's place, scaled from
the model's positions to 128 × 64. The main screen's key circles are too
small for text, and the keys are too close for labels at their exact
places, so the labels move apart where they would touch: labels whose
rows overlap form a band, and in a band they keep their left-to-right
order and are pushed apart by a pixel (`padii-screen`'s `system.rs`). The
theme's small font is tried first, then Tiny8's 3 × 5 (most themes need
it for the quick settings' thirteen labels and the profiles' twenty);
the bar is the title bar of every layer and menu page (round 14, see
above). The active profile and the running mode are underlined (inverted or
framed labels were hard to read in the 3 × 5 font); an empty profile
slot is a short dash (3 px) where its label would be.
Tests check that every page fits, with nothing overlapping, on the S16
and the S13 in every shipping theme, with the bar normal and inverted.

*The layer's icon* (owner, round 9; it replaces the badge at the bottom
right of round 8): left of the title in the bar, as the menu's ≡ before
"Menu": a gauge (quick settings and its input mode picker), a person
(variant layer), a list (profiles); Cozette U+F0E4, U+F007, U+F03A.
The variant layer shows "no variants" in its largest free band when the
profile has no variant list. Its keys show the variants' short names in
boxes placed for six wide letters, so the layout does not change with
the names (2026-11-11, configuration §7.1.2).

*The bar icons line up* (round 13, owner on the panel: the lead icon
and the floppy sat a row low, and in Tiny8 the gauge touched the bar's
rule). Every icon in a bar, the lead one and the unsaved floppy, in
every bar (the main screen's profile bar, the layers, the menu and its
pages; normal and inverted), is drawn by one function
(`screen::draw_bar_lead`, placed by `bar_icon`): each `BarIcon` has the
same drawing at a few heights, and the bar takes the tallest one that
is no taller than its font's capitals (`H`), centred on them (cap
height to baseline; descenders do not count). The capitals' rows are
inside the bar with a blank row above the rule, so the icons are too.
Since round 14 the layers' and the menu's bars are in the small title
font, so they take the smaller drawings.
Heights: ≡ 7 and 5; the gauge 6 and 5; the person 7 and 5; the list 7
and 5; the floppy 8, 7 and 5; the display, the sun, the D-pad cross 7
and 5; the gamepad 6 and 5; SOCD 5; the chip 7 and 5; the bolt 8, 7
and 5. In Tiny8 (all capitals) the capitals are the whole ink: 10 rows
in its bar font, 5 in the 3 × 5 title font.
A test (`every_bar_icon_is_centred_on_the_capitals`) draws every title
in every theme, both bars, in the font its bar uses (round 14: the
profile in the bar font, the others in the title font), and checks
that each icon's ink rows are centred on the title's capitals within
±1 px, at least a row below the top, and a blank row clear of the
rule.

*The profiles layer* (round 9): P1–P16 on the 16 keys that are not
Start, Back, Home, Capture or Fn (configuration §7.4, "As built (round
9)", for the order): all 16 on the S16, P1–P15 on the S13. Since
2026-11-11, Up shows `List` (it opens the Profiles page) and P12 has no
key: 15 slots on the S16, 14 on the S13. A dash, not
left out, for an empty slot: the page then shows where each slot is
before gamepadii fills it. Dotted text was tried first and looked
garbled on the panel (owner, round 10).

![The which-key pages: quick settings on the S16, with the other bar, the picker, the S13; the profiles on the S16, with the other bar, on the S13](screen-images/overview-system.png)

**Messages and text pages.** After an adjust key (or the save key) a
framed banner over the screen shows the title and the new value for
1.5 s. A change from the PC (gamepadii or padctl over the control
channel; owner, 2026-10-27) shows the same way, titled `PC`: `applied`
(a transaction), `saved`, `reverted`, `profile P2`, `mode HID` (the next
plug-in's), `P3 renamed`, `P3 cleared`, `preset cleared`, `game slot
off`. The reads show nothing. The unsaved-changes prompt is a text page, centred, in the small
font (Tiny8 when a line does not fit).

The brightness banner (Bright+, Bright−, the shift layer's brightness
actions) has the dim warning before a value of 1 % to 19 % (owner,
2026-10-29; the LEDs page below has the same mark): `LED brightness` /
`⚠ 15%`. Not at `off`, not from 20 %, and not in zen or off (a shift
action can show the banner over the zen screen; zen's 10 % is on
purpose). The mark is the tallest `WARN_BAR` drawing that fits the
value font's capitals (`draw_banner_marked`).

![A banner, the dim warning in the brightness banner (2026-10-29), the unsaved-changes prompt, the variant layer and the Variant page (2026-11-11)](screen-images/overview-system-pages.png)

**The menu** (Fn held, Fn + Home, or Start in a layer; configuration
§7.4, "As built (round 8)" and "(round 9)"). Pad-screen's `menu.rs`
draws every page in one style (owner, 2026-10-26; the picker line of
part G is gone):

- *The bar*: ≡ (Cozette U+2630; 5 × 5 where the bar's capitals are
  shorter than 7 rows), the title, the unsaved icon; normal or inverted
  as the user set it; in the small title font (round 14), as the
  layers' bars. Each entry's page (round 13) has its list icon
  left of its title, as the layers do: the list (Profiles), the gamepad
  (Input mode, Default mode), the SOCD arrows, the D-pad cross, the
  bolt (Turbo), the sun (LEDs), the rumble sign (Rumble, 2026-10-29),
  the moon (Zen, round 15), the display (Theme), the warning sign
  (Factory reset, 2026-11-05: `WARN`, `WARN_BAR`), the chip (BOOTSEL),
  the information sign (Stats and Credits; 2026-11-03 for the About
  page: a solid circle with an "i" cut out, 7 × 7 and 5 × 5; `INFO`,
  `INFO_BAR`), the wrench
  (Maintenance, 2026-11-05: an open jaw on a handle down to the left,
  drawn by hand, 6 × 7 and 5 × 5; `WRENCH`, `WRENCH_BAR`).
- *The list*: one line per entry: the icon, the label, and the value at
  the right (`Modern B`, `XInput`, `60%`) when every value fits; with the
  8-pixel fonts none do, and the list shows the labels alone. The
  selected line is in a 1 px frame, 1 px away from the ink (inverted
  text did not read well in the 3 × 5 font). Five lines show under the
  title bar in every theme (round 14; four before, under the big bar),
  10 rows apart, the frame a blank row clear of the bar's rule (`rows`
  keeps a blank row of gap between a frame and the next line only
  where that and a blank row under the bar both fit: no theme has the
  room for both with five lines of the 8-row icons); the list (round 9: Profiles, Variants (2026-11-11), Input mode,
  SOCD, D-pad, Turbo (round 13), LEDs, Rumble (2026-10-29), Controller
  (only in a build with the host port, 2026-11-08), Zen (round 15),
  Theme, Default mode, Save, Maintenance (2026-11-05; About before it
  from 2026-11-03 to 2026-11-10); 13 entries, 14 with the host port; on
  a model with no Fn key the quick settings come first, one entry more;
  `pad-rp/src/menu.rs`)
  scrolls, with a dotted track and a 2 px thumb at the right edge. The
  icons: the list, the gamepad (both modes), the SOCD arrows, the
  D-pad cross, the bolt (Cozette U+F0E7), the sun, the rumble sign
  (drawn by hand, 8 × 7: a pad's body with a zigzag on each side, the
  usual sign of a device that vibrates; value the style's kind, `Blink
  off`), a crescent moon
  (after Cozette U+F186; Zen, value the state now), the display, a
  floppy disk (Save), the wrench (Maintenance).
- *Profiles* (round 9): sixteen lines `P3 Tekken`, an empty slot `P5`
  tagged `empty`, a check on the active one; it scrolls, five lines at
  a time (round 14). SOCD's five modes now show without scrolling.
- *Input mode*, *SOCD*, *D-pad* (round 9): list pages in the same
  style; the running mode tagged `now` and the note "restarts the pad";
  the profile's SOCD and D-pad mode checked. The modes are in the menu order
  (owner, 2026-10-30; configuration §7.4): XInput++, Switch Pro, Xbox,
  HID, Keyboard, Switch (HORI).
- *Theme* (round 11, owner: in the style of the LEDs page; the
  scrolling theme list of round 8 is gone): three rows, `Theme ◀ Modern
  B ▶`, `Bar ◀ Normal ▶`, `Sidebar ◀ Icons ▶`, the selected one framed,
  and the bottom line `Start keep · Back`. The bar and sidebar values
  are Auto (not set: the theme's own choice; "Theme" before 2026-10-27),
  Normal, Inverted and Auto, Text, Icons. The whole page is drawn in the chosen theme with
  the chosen bar; the sidebar is not on the page, so where the chosen
  style is the icon sidebar the Sidebar value has the gamepad before it
  (8 × 5, the 8 × 8 one without its grips' row). The theme's name is in
  its own small font; the labels and the other values in the theme's
  small font, else Tiny8 (DOS, Commodore, Arcade: their small fonts are
  8 px wide), the same for every value of a row (N15). Tests: every
  theme, both bars, both sidebar styles, every row and value fit, with
  the frame and the bottom line; the labels' pixels do not change with
  the Bar and Sidebar values; each name in its own font where the page
  is in the theme's small font. The page does not depend on the model
  (the same on the S13).
- *Turbo* (round 13; round 15: two rows, as the LEDs page): `Rate ◀
  10/s ▶` and `Menu hold ◀ 3.0 s ▶` (how long the Fn key held alone opens
  the menu, 0.5–10 s in steps of 0.5 s), the selected one framed, and
  `Start keep · Back`. A value page (`draw_value_page`, rows of `label
  ◀ value ▶`): the font is chosen from every value of every row
  (`value_page_font`; pad-rp passes all 29 rates and all 20 holds), so
  it stays while Left/Right change a value. The label was `Hold` first;
  the owner wanted `Menu hold`, which with `10.0 s` does not fit the 8 px
  small fonts of DOS and Commodore, so their page uses Tiny8. Tests: every theme, both bars, both sidebar
  styles, either row selected, every rate and every hold fit in the
  theme's own small font, with the frame and the bottom line; the
  labels' pixels do not change with the value.
- *Zen* (round 15): a value page, `Now ◀ Normal ▶` (Normal, Zen, Off)
  and `Turbo tap ◀ On ▶` (whether a Fn tap cycles zen; DOS and
  Commodore use Tiny8 for it), the bar's icon the moon (6 × 7 and 5 × 5).
  The state kept here shows once the menu closes. The same tests as
  Turbo.
- *Default mode*: the six modes in the menu order (as the Input mode
  page; 2026-10-30), the running one tagged `now`, the saved default
  checked, and one small bottom line "applies at next plug-in".
- *LEDs*: three rows (round 18), `Effect ◀ Pressed ▶`, `Colours ◀
  Lavender ▶` and `Brightness`, a bar of ten 11 × 5 cells and the
  percent; the selected row framed. Bottom line: `Start keep · Back`.
  The font is the one that fits every effect name the row offers, so
  Left/Right do not change it (round 9, N15: it changed with the name;
  a test checks the labels' pixels).
  *The dim warning* (owner, 2026-10-29): "add some sort of warning
  symbol if the led brightness is less than 20% (the colors start to
  use only the basic RGB, losing fidelity), but it's still useful for
  zen mode". Before a level of 1 % to 19 % the Brightness row shows a
  warning mark: a solid triangle with a "!" cut out (Cozette U+F071,
  7 × 7, and a 5 × 5 redraw for the short capitals; `WARN_BAR`), 2 px
  before the percent. Not at 0 (off), not from 20 %
  (`layer::DIM_WARNING_BELOW`), not in zen or off (zen's 10 % is on
  purpose; `layer::dim_warning`). The page's font fits the mark with
  each of `1%` to `19%` (`menu::DIM_TEXTS`), so the font does not
  change when the mark comes. The page is drawn by `draw_level_page`
  (it was `draw_leds_page`), with a `Level` row.
- *Rumble* (owner, 2026-10-29; pad-rp's `menu/rumble.rs`): the active
  profile's rumble lights, three rows in the LEDs page's style:
  `Effect ◀ Blink ▶`, `Colour ◀ None ▶` and `Speed`, the number over
  ten cells (the effect and the colour split, owner, 2026-10-29: "the
  same problem as the themes"). Bottom line `Start keep · Back`; in a
  mode with no rumble (HID, keyboard, HORI Switch, learn; XInput, XInput++
  and the Switch Pro have rumble) `Mode has no rumble`, and the page still edits the profile. The
  effect list (A on the Effect row, titled `Effect`) has 13 lines: Off,
  Dim, Colour, Blink, Blink rate, Blink depth, Blink dim, Fast rainbow,
  Fast chase, Earthquake, Lightning, Fire, Glacier melt (`Unknown` at
  the end for a code this firmware does not know). The colour list
  (titled `Colour`) has the own colour first (`None` for the blink,
  `Default` for Colour and Lightning), `Custom` for an exact colour from
  the PC, then Teal, White, Red, Orange, Yellow, Green, Cyan, Blue,
  Indigo, Purple, Pink. For an effect that uses no colour (Fire,
  Glacier melt, Dim, the fast effects) the Colour row shows `-` and
  Up/Down skip it. The speed goes 0–100 in steps of 10. The font fits
  every effect name, every colour text and `100` (N15). While the page
  (or its list) shows, the lights show the chosen effect, colour and
  speed as under a rumble of 75 %.
- *Maintenance* (owner, 2026-11-05; padii-screen's
  `draw_titled_menu_list`): the list's lines under the wrench and the
  title "Maintenance": Stats and Credits (the information sign; owner,
  2026-11-10), BOOTSEL (the chip) and Factory reset (the warning sign).
  It opens on Stats. Up on Stats goes around to Factory reset; the 5 s
  hold still protects the reset. Four lines, no scroll; the font as the
  list's, from its labels. A test draws it in every theme, both bars,
  each cursor.
- *BOOTSEL*: the title, "Hold Start 2 s" in the bar font where it fits,
  a 100 × 6 bar that fills while Start is held, and "Back to leave".
- *Factory reset* (owner, 2026-11-05; padii-screen's
  `draw_warning_hold_page`): the title with the warning sign, three
  lines that say what the reset erases (`menu::RESET_LINES`: "Erases
  profiles, images, / the settings, presets, / game slot, XSM3 keys";
  the images since 2026-11-06), the
  same bar as BOOTSEL, and "Hold Start 5 s · Back". The lines are in
  the small font where they fit, else in Tiny8 (DOS, Commodore and the
  other 8 px fonts), in one font for the three.
- *Stats* and *Credits* (owner, 2026-11-10: "can we move this about to
  the maintenance submenu and split into the stats and the credits?";
  before, one About page on the main list, owner, 2026-11-03: "a new
  info page on the main menu will be useful. it's like the About on
  several apps, with version and other minimal information about the
  firmware and the device"; padii-screen's `menu/about.rs`, pad-rp's
  `about.rs`): the first two lines of the Maintenance submenu. Each is
  a read-only page of short rows that scrolls, in groups, each under a
  heading with a rule after it. Its title bar has the information sign
  and "Stats" or "Credits".

  The Stats page (`AboutPage::Stats`):
  - *Firmware*: `picopadii` and the version (`CARGO_PKG_VERSION`), the
    build ID (`PAD_BUILD_ID`, `+` for a tree with changes).
  - *Device*: the name (the effective name: Hello's `name`, the
    splash's), the model, the chip (RP2040 or RP2350, from the build's
    feature), `UID` (the board's unique ID, 16 lower-case hex digits, as
    `padctl hello` prints `uid`).
  - *Memory* (owner, 2026-11-13): the flash areas in address order,
    then the RAM. Each value is `used/size KB`: the used KB with one
    decimal below 100 KB, else whole; `?` while the pad does not know
    it.
    - `Firmware`: the program in the flash (boot2 and the image, to
      the linker's `__flash_binary_end`) against the flash below the
      variants area (1760 KB on the RP2040, 3808 KB on the RP2350).
    - `Variants`: the variants map's live records against what the map
      holds (`padii_store::Usage`, 120 KB of the 128 KB area).
    - `Capture`: `recording` while this boot's capture is not on the
      flash yet; else the saved log against the 32 KB area
      (`4.8/32 KB`); else `armed` (the next plug-in records); else
      `empty`.
    - `Images`: the header and the parts of each slot with good images
      against the 64 KB region.
    - `Storage`: the settings map's use (`31.2/56 KB`, 2026-11-10).
    - `RAM`: the static RAM against the RAM (256 KB on the RP2040, 512
      KB on the RP2350; the 8 KB of the crash record and the hand-off
      are not in it). The static RAM is everything below the end of
      `.uninit` (cortex-m-rt's `__euninit`): the code in RAM, `.data`, `.bss` (with core 1's
      32 KB stack, a static) and `.uninit`. The rest of the RAM is core
      0's stack.
    - `Stack 0` and `Stack 1`: the most of each core's stack used since
      the boot (its high-water mark) against the stack. See "The stack
      high-water mark" below.
  - *Now*: the mode, `Host` `USB` or `no USB` (as the main screen), the
    channel's version (`2.0`, padii-proto's `MAJOR.MINOR`), the uptime
    (`h:mm:ss`, to `9999:59:59`), the wake rows (§5). The page is drawn
    each frame, so the uptime moves.

  The Credits page (`AboutPage::Credits`):
  - *Fonts*: each font of the build (`fonts::shipped`), its credit, then
    its licence (an SPDX ID), indented. CC-BY and CC-BY-SA ask for
    credit; the pad gives it here.
  - *Code*: the main libraries (pad-rp's `about::CODE`, 14 crates: the
    embassy crates, with embassy-rp `git main` (a `patched copy` until
    2026-12-11), embedded-graphics (a `patched copy` since 2026-12-11),
    heapless, minicbor, cortex-m, cortex-m-rt, defmt, portable-atomic,
    smart-leds): the name and version, then the licence. A host test
    checks each against `pad-rp/Cargo.lock`, and `tools/credits.py
    --check` each licence against `cargo metadata`.
  - *Thanks*: `GP2040-CE, the inspiration` (owner, 2026-11-03).

  The planned "Fun" unlock (M7, the roadmap) takes the Konami code on
  the Credits page.

  A row is `label … value`, the value at the right, where both fit;
  else the value wraps on the rows under its label, indented. Free text
  wraps at a space, else after `-`, `/` or `,`, else at the last
  character that fits: no text is cut. A page with no cursor: the frame
  would only cover a row of text.

  The font (N15), for each page alone: the theme's small font, else
  Tiny8, the first in which every heading of the page and each value of
  the page that changes while it shows fits on its row at its widest.
  On the Stats page those are every mode name, `no USB`, the longest
  uptime, the storage use and the wake counts. The other memory rows
  (2026-11-13) never change the font: where all their widest values
  fit beside the label, the value is there, else it is always on the
  row under the label (`Fit::Stable`), so the row count does not
  change either. Only Mac puts values under their labels: `Firmware`,
  `Variants` and `Stack 0`. The build ID, the name,
  the UID and the credits do not change while the page shows; they
  wrap where they do not fit, so they never decide the font. On the
  Stats page DOS and Commodore use Tiny8 (`Mode` with `Switch 2 Pro`
  and `Uptime` with `9999:59:59` do not fit their 8 px fonts); the
  other themes keep their small font. The Credits page has only its
  headings to fit: every theme keeps its small font there, DOS and
  Commodore too (2026-11-10). The rows are the font's ink apart, with
  one blank row (two in Tiny8): 4 to 7 rows show. The text ends before
  the scroll mark, which always shows.

  Keys: Up/Down a row (with the auto-repeat), L2/R2 five rows; both stop
  at the ends. Back goes back to the submenu, the cursor on the page's
  line; Home exits. L1/R1 do nothing, as on the other pages of the
  submenu. Start, A, Left, Right and Capture do nothing. No key changes
  a setting or writes the flash. Only the screen knows the font, so
  only it can count the rows: each time it draws a page it stores the
  page's last first row (`config_service::ABOUT_LAST`, a byte), and the
  menu stops there (`Ctx::about_last`). The idle close (10 s with no
  key) does not close these pages (owner, 2026-11-03: "keep About open
  until Back"): the credits take longer to read. Back to the submenu,
  the idle close counts again.

The other pages keep their rows (Theme 3, LEDs 3, Rumble 3, Turbo 2, Zen 2, the
lists of 3 or 4 with a note) and centre them in the extra rows the
small bar leaves; nothing is stretched. In the 3 × 5 font a list page
could show six lines, but every list scrolls by the same five (pad-rp's
`menu::VISIBLE` equals padii-screen's; a host test checks it).

*Auto-repeat* (round 14, owner: like a keyboard): in the menu a held
Up/Down (the list, Profiles, Input mode, SOCD, D-pad, Default mode) or
Left/Right on a value row (Turbo's rate and hold, Zen's two rows, the
LEDs' effect and brightness, the Rumble page's three rows, the Theme
page's theme, bar and sidebar)
steps at the
press, again 400 ms later, then every 80 ms (12.5 a second:
`menu::REPEAT_DELAY_MS`, `REPEAT_EVERY_MS`), until the release, another
key, another page, or an end of the value: a repeat never wraps around
(a new press still does where the row wraps), so a held Down stops at
the last entry and a held Right at `30/s`. Not Up/Down between the
rows of a page (Turbo, Zen, LEDs, Rumble, Theme), and not in the layers (their keys are functions).
Core 0 sends presses only; the config service ticks the repeat each
20 ms with the held keys from the snapshot, as for the BOOTSEL hold.

*Value lists, groups and pages* (owner, 2026-10-28, in the style of
ES-DE; [decisions](../decisions.md)). The keys in the menu:

| Key | On the list of entries | On an entry's page | In a value list |
|---|---|---|---|
| Up/Down | move (wrap, repeat) | the row, or the line of a list page | move (wrap, repeat); the preview follows |
| Left/Right | Right opens | the row's value (repeat) | nothing |
| A (B1) | opens | a row with a value list: opens it; else confirms | picks and keeps that row, back to the row |
| Start (S2) | opens | confirms | picks and keeps that row, back to the row |
| Back, B (B2), L3, R3 | back to the layer, or out | back to the list; the Left/Right changes not kept, a picked value stays | back to the row, the value from before, no change |
| L1 / R1 | nothing | the previous / next entry's page, around; nothing kept | as back, then as on the page |
| L2 / R2 | a page up / down | a list page: a page up / down; else nothing | a page up / down |
| Home (A1) | out | out, nothing kept | out, nothing kept |
| Capture (A2) | nothing | nothing | nothing |

Before this change, L1, R1, L2 and R2 did nothing in the menu, and A
confirmed on every page. Only A on the three rows with a value list
changed.

*A pick keeps* (owner, 2026-10-29, on 0a4f0cb: "if I select an item
with A, then I press B to go back, it should keep the item I selected";
[decisions](../decisions.md)). A or Start in a value list keeps the
picked value at once, with one edit, as Start on the page does: the
LEDs' effect and colours and the theme with one `edit_global`, the
rumble effect or colour with one `edit_profile` on the active profile. The value
is unsaved until a save. A back key, L1/R1 or Home on the page after
that does not drop it. A pick of the value that the setting has
already makes no edit. Only the picked row is kept: the other rows'
Left/Right changes stay a preview, Start keeps them and a back key
drops them. So a pick never keeps a value that the user did not look
at in the list. A rumble effect keeps the profile's colour, and a
colour the profile's effect. The preview shows the page, so it shows the
picked value; the theme list's pick changes the theme at once, and the
screen keeps it after Back (`pad-rp/src/menu/pick.rs`).

- *A value list*: the LEDs' Effect and Colours rows, the Rumble page's
  Effect and Colour rows (2026-10-29) and the Theme page's Theme row
  (`MenuPage::pick_list`). The list is a list page
  (`draw_list_page`) with the row's name as the title (`Effect`,
  `Colours`, `Theme`, the page's icon): every value, the value from
  before checked, the cursor framed, the scroll mark at the right. The
  font is the first that fits every value of the list (with DOS and
  Commodore, `Clear Purple` fits the 8 px font), so it does not change
  as the cursor moves. The list opens with the value at the bottom of
  the window when it is past the first lines.
- *The theme list* (owner, 2026-10-28, on 846204e: "can the themes list
  use the fonts of each one"): a font picker. Each theme's name is in
  that theme's bar font (`Row::font`). The bar font is the theme's
  largest and most different font; the small fonts look much the same.
  All lines have one height, the tallest name's ink (Tiny8 ×2, 10 px),
  so no line moves while the cursor moves. Four lines show
  (`PREVIEW_VISIBLE`, pad-rp's `THEME_LIST_VISIBLE`), not five; the
  scroll window and an L2/R2 page are four lines there. The title bar,
  the check, the frame and the scroll mark are in the theme from before
  (the checked one, with the page's bar and sidebar), not in the theme
  under the cursor: the names are the preview, and a title bar whose
  height changes with the cursor would move the lines. The Theme page
  shows the new theme after A.
  The style marks (the inverted bar, the sidebar) are not on the lines:
  a line has no place for them.
- *A group*: an entry of the list that opens a page. L1/R1 skip Save
  and the layers' entries. The list's cursor follows, so Back goes back
  to the list at the new entry.
- *A page* (L2/R2): the lines that show (five; four in the theme
  list). The cursor and the window move by that many and stop at the ends (ES-DE's `IList::scroll`
  stops there too when it moves more than one line). No repeat.

Tests of the Stats and Credits pages: padii-screen's
`menu/about_tests.rs` (every theme, both bars: every row of each page
fits, no ink at the right edge in every window, each page's groups,
the Stats page's font and row count the same for every mode, USB
state, uptime, wake count and memory value, only Mac with memory
values under their labels, the font the same for every name and
build ID, DOS and Commodore in Tiny8 on the Stats page only, every
word of every credit on a row of the Credits page in order, the last
window ends at the last row, at most 255 windows) and
`pad-rp/host-tests/tests/menu_about.rs` (no About entry on the list
of both models, Stats and Credits the first lines of the submenu, the
scroll and its ends on each page, Back to the submenu on the page's
line, Home exits, no config change and no unsaved mark, a window past
the end comes back, the repeat stops at the end, no idle close, the
uptime, UID and memory texts, the libraries against `Cargo.lock`)
and `stack_mark.rs` (the scan finds the lowest changed word in steps
of its budget, the mark only goes down).
`menu_reset.rs` checks the submenu's order, that it opens on Stats,
the cursor after Back from each page, and that no two key presses
from the list reach the reset.

Tests: `pad-rp/host-tests/tests/menu_rumble.rs` (the Rumble page: the
rows, keep and drop, one profile edit, the effect and colour lists, an
exact colour and an unknown code kept, the preview, the
speed steps and repeat, a mode with no rumble; the dim warning),
padii-screen's `menu/rumble_tests.rs` (the Rumble page, the two lists,
the warning on the LEDs page and in the banner, every theme),
`pad-rp/host-tests/tests/menu_lists.rs` (the keys, the preview,
the ends, the groups on both list kinds, the repeat in a list),
`pad-rp/host-tests/tests/menu_pick.rs` (a pick keeps, for each list:
one edit, the unsaved part, a later back key, B in the list, a pick of
the value now, only the picked row) and
padii-screen's `the_value_lists_fit_in_every_theme` (every list, every
cursor, every theme, both bars: it fits, the font stays, the scroll
mark shows) and `a_list_with_own_fonts_scrolls_in_every_theme` (the
theme list around every theme, every checked theme, every cursor: four
lines of one height, each name's ink inside its line, the frame and
the thumb).

The bottom hints are in the theme's small font, else Tiny8. ◀ ▶ and the
middle dot are drawn (the fonts are ASCII). Tests check that every page
fits, inside the screen, in every shipping theme, with the bar normal
and inverted.

![The menu in each theme's own bar (round 14: the small title bar, five lines): the list, the Theme page, the default mode, Profiles, Input mode, SOCD, D-pad, Turbo (both rows, round 15), Zen (both rows, round 15), the LEDs (all three rows, and 15 % with the dim warning, 2026-10-29), Rumble (each row; the speed row in HID, 2026-10-29), the Maintenance list, BOOTSEL, Factory reset (2026-11-05), the value lists of Effect, Colours, Theme (2026-10-28) and the rumble effects (2026-10-29); each page with its icon (round 13)](screen-images/overview-menu.png)

![The same pages with the other bar](screen-images/overview-menu-pages.png)

![A model with no Fn key: the list with the layers, scrolled, the other bar](screen-images/overview-menu-s13.png)

![The Theme page in each theme: its own look, the other bar, the other sidebar style, both](screen-images/overview-menu-theme.png)

The `Storage` row (2026-11-10; in the Memory group since 2026-11-13) shows the settings
map's use, `31.2/56 KB` (configuration §7.2.2). A save can change it
while the page shows, so the font fits its widest value, `99.9/99 KB`.
It changes the font of no theme: DOS and Commodore use Tiny8 on the
Stats page already.

**The stack high-water mark** (2026-11-13, pad-rp's `memory.rs` and
`stack_mark.rs`). The boot paints the free part of each stack with
the word `0xC1C1C1C1`. Core 0: the first step of `main` after the copy
of the code in RAM paints from the end of `.uninit` up to the stack
pointer (not from cortex-m-rt's `_stack_end`: in the RP2350's layout
`.end_block` follows `.uninit`, so `_stack_end` is in the flash there)
to 256 bytes under the stack pointer (the function can push its own
registers after it reads the stack pointer; the RP2350 build does);
no interrupt is on yet, and nothing is below `main`'s frame. Core 1:
`main` paints its whole stack before `spawn_core1` (the stall watch
reads the same paint). A stack grows down, so the lowest word that
does not hold the paint is the mark. The Stats page's draw (core 1,
the screen task, each 20 ms frame while the page shows) reads at most
1024 words (4 KB) of each stack from the bottom up. A pass ends at the
first changed word, or at the last pass's mark; the next pass starts
at the bottom again. The row shows the last whole pass's mark, `?`
before the first pass ends (at most 9 frames on the RP2040, about 70
on the RP2350). Nothing of this runs on core 0 after the boot, and no
step takes a lock. A frame that skips words (a buffer it never wrote)
leaves paint above the mark: the scan from the bottom still finds the
lowest word. A word that a core wrote with the paint's own value
reads as free: that can make the mark a few words too high, not more.

Core 1's stack has a guard: on the RP2040 an MPU region of core 1 with
no access over its lowest 32 bytes (embassy-rp's `spawn_core1`), on
the RP2350 the MSPLIM register. A read of the RP2040's guard from core
1 faults, so the scan of core 1's stack starts 32 bytes above its
bottom on both chips, and `Stack 1` shows a size of 32 736 bytes.
Core 0's stack has no guard (`main` does not install one, and the
build has no flip-link). The build's own estimates are the deepest
chains of `tools/ram-text.py` (core 0) and `tools/stack-frames.py`
(core 1): the marks on the pad should come out near them.

![The Stats page in each theme (2026-11-13): the top, Device, Memory, Now, the end](screen-images/overview-menu-stats.png)

![The Credits page in each theme (2026-11-10): the top with the fonts, Code, the end with the thanks](screen-images/overview-menu-credits.png)

**Status marks** (owner, 2026-10-26). *Unsaved*: a floppy disk after
the profile name in the bar (in the bar's colour, so it inverts with
the bar; 8 × 8, 8 × 7 or 6 × 5, centred on the capitals since round
13); it replaces the `*` of M1. *Pending mode* (the active
profile's mode differs from the running one): Cozette's hourglass
(U+F254), 5 × 5 after the mode in the text sidebar, 8 × 8 in place of
the gamepad in the icon sidebar. The menu of part G has Cozette's
display (U+F108) for the theme, the gamepad for the default mode, the
sun for the LEDs and Cozette's chip (U+F2DB) for BOOTSEL; the layers
have their icons (8 × 8 in the menu's list, `BarIcon` in a bar).

![Unsaved and pending: normal bar, inverted bar, icon sidebar](screen-images/overview-status.png)

**Turbo marks and the zen screen** (round 12, configuration §7.4 "As
built (round 12)"). A key with turbo on (Fn + the key) has the inner
ring of the key states above, pressed or not, in every theme and
sidebar (`View::turbo`, from the running turbo keys; a padii-screen test
checks that each key's ring shows and stays inside its shape). A held
turbo key is one history entry, not a run of presses. Fn + a key shows
the banner "Turbo / B1: on".

*The turbo count* (round 13, owner: option 1): the entry of a held
turbo key shows its pulses, `A×12`, counting up live while it is held
and frozen at the release; after 99 the count starts again from 0 (owner, round 14; it was `99+`). A normal press has no
count. The count is in the theme's small font; the fonts have no ×, so
it is drawn, centred on the capitals, 5 × 5 where they are at least 7
rows tall, else 3 × 3, a pixel each side. The pulses are faster than
the screen's frames (30 a second), so core 0 counts them: per button
and direction, a wrapping count of the times the output went on again
while the input stayed held (`padii_screen::Presses`, in the snapshot);
the history adds what each held entry's inputs gained since the last
frame (`History::update_counted`). The band keeps room for the digits.
Tests: the counting (core 0's side and the history's), and in every
theme and held mark `B`, `A×12`, `↓+RB×50` fit in the band with the ×
drawn.

The zen screen (a Fn tap; `padii_screen::draw_zen`): only the profile
name, in the bar font (the small font when too wide; `P3` with no
name), and under it the mode's icon and name (the hourglass while the
mode is pending), centred, nothing else lit; no pixel shift. A second
tap turns the panel off (and the LEDs) with its own display-off
command (0xAE on both controllers; round 13, before that a blank
frame), and sends no frames; a third goes back to the main screen
(the frame first, then display-on, 0xAF, so the old frame never
flashes). A layer, the menu or a banner from off turns it on for as
long as it shows: a banner (a key's, or a change from the PC,
2026-10-27) lights the panel for its 1.5 s over a blank frame, then the
panel goes off again; the LEDs stay off and the zen state stays. In zen
the banner shows over the zen screen. A layer or the menu opened from either shows as usual. Tests:
the longest names and modes fit and stay centred in every theme.
Round 15: the menu's Zen page and the quick settings' ZEN key (R3; it
closes the layer, the banner `Zen` / `on`, `off`, `normal`) set the
state too, and the Zen page's Tap row can turn the tap's cycle off.

![Turbo on B1, B2, Left and Up (B1 and Left held), the history with B, A×12 and ↓+RB×50 held (150 wraps), with each bar and the icon sidebar; the zen screen with a short name, a long one with the mode pending, no name](screen-images/overview-turbo-zen.png)

### The boot splash (2026-11-02)

For a second at boot the screen shows the pad's effective name (§7.1)
centred, and under it the display found (`SSD1306 0x3C`). The config
is read before core 1 starts, so the splash has the saved name; a
rename shows at the next plug-in. The name's font comes from the
longest name that the model can show (24 bytes on the S16, a set name;
up to 35 bytes for a default name of a model with a long name), never
from the name itself (`padii_screen::splash`): the theme's bar font,
else its small font, else Tiny8, the first in which half that length
of the font's widest glyph fits 128 px. A name that does not fit one
line breaks in two, at a space where both halves fit, else where the
first line is full. On the S16 every theme draws the name in its bar
font, but Mac (its small font). A test checks every theme with names
of the widest glyph. A character outside ASCII draws as `?`.

### 6.8.4 Open

- Burn-in: dim or off after a time with no input (the zen mode is the
  manual way since round 12; the owner sees no burn-in risk on this
  panel).

### 6.8.5 Milestones

M0: smoke test (the I2C pins, SSD1306 or SH1106, the pressed keys). M1:
this main screen, simple. M2: the layers' screens and the small menu. M3: the polished
main screen. M4: the full menu, splash, saver ([roadmap](../roadmap.md)).

### 6.8.6 How the frame buffer is drawn (2026-11-02)

The frame buffer has the panel's layout: 8 pages of 128 bytes, each
byte one column of 8 rows. padii-screen draws on a **canvas** (the trait
`Canvas`): an embedded-graphics draw target with two blits.

- `blit` draws rows of up to 16 bits: the icons, the marks.
- `blit_columns` draws columns of up to 16 bits: the glyphs and the
  key shapes. The frame buffer shifts each column into its page and
  writes one byte for each page, or two bytes when the bitmap crosses a
  page edge.
- `fill_solid` writes a whole page byte for each column: the bar, the
  rules (`hline`), the frames, the clear.

The bits come from tables made at compile time:

- A **column table** for each shipped font: the columns of each glyph,
  bit 0 on the glyph's top row (`fonts::columns`). A font that is not
  shipped (a BDF font of the preview) uses the rows of its glyphs.
- The columns of each key shape and state (`Shape::drawn`). A pill's
  columns come from its bitmap (one run of rows for each column, made
  with the layout): the outline and the ring are bit operations on
  three columns. A pill taller than 16 rows takes two blits.

The default `blit` and `blit_columns` draw pixel by pixel through
`draw_iter`. The preview's image uses them, so the preview checks the
same bits through the slow path. The history line measures each entry
once (width, cut, ink) and draws its text in pieces, with no copy and
no `core::fmt`.

**Tests.** A golden test (`golden.rs`) draws 13 752 frames: each
theme, the S16, the S13 and the C16-S (pills, 2026-11-03), each name
set, the four bar and sidebar styles, the histories (empty, short,
turbo, long, all buttons, all 32 keys) and the other pages (zen,
banner, text page, which-key). It compares a
hash of each group of frames with `golden-frames.txt`. The per-pixel
code before this change made that file. Other tests compare each blit,
each glyph and each key shape with the per-pixel drawing.

**Cost.** The main screen (its draw and the `USB` text), mean of the
8 themes:

| Measure | Before | After |
|---|---|---|
| Host, release (x86-64) | 7.68 µs | 1.19 µs |
| Cortex-M0 instructions (QEMU) | 186 700 | 30 800 |
| Of it, the history line | – | 13 900 |
| On the pad (M6 round 5) | 11.8 ms | to measure (round 6) |

Before, the pad took about 63 ns for each instruction (about 8
cycles: XIP cache misses and the shared flash). At that rate the new
draw takes about 2 ms; with a smaller part of misses it takes less.
Thus the firmware lets core 1's other tasks run in the draw
(`yield_now`): after the history update, and between the body
(`MainScreen::draw_body`: the bar, the keys, the sidebar) and the
history line. Each part is about 15 000 instructions, at most about
1 ms on the pad. The `probe` build's draw time includes the time of
the other tasks in these yields.

The tables cost about 17 KB of flash in the RP2040 build.

**A cut transfer** (2026-11-09; the relay round, finding 2: garbage
characters on the OLED, mostly on the title, in the relay boot with
the Fn menu). The firmware sends each changed page as one I2C write:
the page and column commands, the data control byte `0x40`, then the
columns. After `0x40` the panel takes every byte to the STOP as data.

- **The cause** (from the code and a host model; not measured on the
  S16). A write that takes longer than its timeout is dropped.
  embassy-rp then sends no STOP: the controller holds the bus with its
  FIFO empty. The next write's setup disables the controller and
  enables it again at once, without the wait for IC_ENABLE_STATUS
  that the RP2040 datasheet asks. So the next write can go on in the
  same transaction: its commands and columns land as data at the old
  column. The flush then marks those pages as known, so the garbage
  stays until the columns change. The top pages (the title) go first
  in each flush, so they get it first. A menu page changes all 8
  pages (about 25 ms of I2C), and the FIFO refills wait for core 1's
  executor, which the host port's transfers keep busy (up to about
  1 ms each). That makes a timeout more likely in a host-port boot.
- **The fix** (`pad-rp/src/oled_flush.rs`, pure). After a failed
  frame, the screen task aborts the transfer (IC_ENABLE.ABORT: a STOP,
  and the FIFO flushed), clears the abort's flags, and forgets every
  page. The next flush sends each page in full, each in a new
  transaction. The timeout of one write is now 50 ms (was 20 ms).
- **The frame's pace.** The screen task waits for its next frame with
  a new timer, not a `Ticker` (as core 0's input loop, `pace.rs`). A
  frame longer than 20 ms (a menu page) ran the next frames back to
  back; now it waits once and drops the ticks that it missed, so the
  host port's task and the lights get core 1.
- **Not the cause:** a title index (no code indexes `TITLES` by
  number; the titles are static strings), a race on the product string
  (the snapshot is a copy under a lock), or a glyph out of range (a
  glyph that a font does not have draws as `?`).
- **The test** (`pad-rp/host-tests/tests/oled_flush.rs`): a model of
  the SSD1306's I2C parser. A transfer cut with no STOP, then the next
  flush in the same transaction, leaves garbage on page 0 (the fault,
  reproduced). After the abort and a full flush the panel has the
  frame, for a cut at any page and any byte.

### 6.8.7 The crash page (2026-11-04)

After a crash the pad resets, and the next boot finds the crash record
(`padii_core::crash`). A host reads it with the crash record request, or
`picotool` reads it in BOOTSEL. At a console there is no host, and a
power loss clears the record. So at boot the screen shows the record
for 8 s in place of the boot splash: the **crash page**.

- **The rows.** `Crash 2: panic` (the crashes since the last read, and
  the kind), `Uptime 1843.207 s` (from boot to the crash), for a hard
  fault `PC 10004D2C LR 10004C91`, then the message. The message wraps
  at the last character that fits a row, so all of its 108 bytes show.
  A byte that is not printable ASCII shows as `?`.
- **The font** comes from the largest record, never from the record
  (`padii_screen::crash`): the theme's small font, else Tiny8, the first
  in which a hard fault's head and 108 of the font's widest characters
  fit. Unix, Modern A and Modern B keep their small font; the others
  use Tiny8 (capitals only: a lowercase letter shows as its capital).
  A test checks that every byte of a message of the largest length is
  on the page, in each theme.
- **The record stays.** The firmware reads the record at boot with no
  clear (`crash::peek`), before the USB starts. `mise run pad:crash`
  and the channel read it later, as before.
- **In a suspend too.** The page shows over the dark state of a bus
  suspend (`suspend.rs`): the console that made the crash can sleep
  again before the owner reads the page. After the 8 s the panel goes
  dark if the bus is still suspended.
- After `crash::BOOTSEL_AFTER` crashes (3) with no read, the pad goes
  to BOOTSEL and no page shows. The page shows after the first and the
  second crash.

![The crash page in each theme: a stall of core 1, and a hard fault](screen-images/overview-crash.png)


### 6.8.8 The game screen (2026-11-06)

**Built (step 4, 2026-11-06). Passed on the S16 2026-11-06 (step 5).** padii-screen
has it (step 1), the image region (step 2) and the wire sections (step
3) are built, and the firmware shows it (step 4, "The firmware" below).
The hardware rounds are step 5 ([M7 plan](../m7-plan.md#the-game-screen)).
This is the design of gamepadii W1 and D16. The owner approved it on
2026-11-06, in the joint session with gamepadii (W1.8, W1.9 and W1.12;
[decisions](../decisions.md)). The points marked *W1.8*
came from the joint session. `mise run screen-preview:game` draws the
images below with padii-screen (`tools/screen-preview/src/bin/game.rs`).
padii-screen's tests check each theme: no box touches another box, the
bar or the history band.

![The game screen of four games in Modern B, idle and pressed](screen-images/game-screen-games.png)

A **game profile** is a profile with action labels or an icon. It gets
its own main screen, the **game screen**. The screen shows the game's
**action labels**, for example `JUMP` or `DASH`, each one in a **label
box**. The labels do not follow the model's key positions: the owner
chose free boxes over the key map. A pressed action shows its box
inverted.

```
 128 × 64
┌──────────────────────────────────┐
│ ▣ Silksong                  Xbox │  the bar: icon, name, mode
├──────────────────────────────────┤
│   ████ ███ DASH BIND             │  the label area: the boxes,
│   TOOL HARP NDLN                 │  in flow order or at their positions
├──────────────────────────────────┤
│ ↓ A                              │  the history band
└──────────────────────────────────┘
```

**The layout.**

- **The bar** follows the theme: its bar font, normal or inverted. The
  game icon is at the left, in place of `P1`. With no icon of the
  theme's size, the name starts at the left margin. The mode is at the
  right, in the theme's small font, on the bar's baseline.
- **The name** stops 6 px before the mode. A long name scrolls: it
  holds the start for 1.5 s, moves 1 px each 20 ms (one frame at
  50 Hz) until its end shows, holds the end for 1.5 s, then jumps back.
  The scroll is a function of the time since the name showed
  (`name_scroll`). The mode does not move.
- **No sidebar.** The game screen has no LED, D-pad or SOCD lines.
- **The history band** is the main screen's band (§6.8.1), with room
  for the ink of every printable ASCII character: the history shows
  the long labels. In Mac and Modern B this band is 1 px taller than
  the main screen's band.
- **The history's text** (step 4): an input that gives an action shows
  the action's long label, else its short label, in place of the
  input's name; a history-only action's too (`Map`). The other inputs
  keep their names. A direction with an action shows its label in
  place of the arrow; a diagonal shows the labels of its two
  directions when both have one, else the arrow.
- **The label area** is the room for the boxes: 128 × 34 px. It is
  the smallest free room of all eight themes (Mac and Modern B), from
  the row under the bar's rule to the row above the history's rule,
  less one dark row at each rule. Each theme centres the label area in
  its own free room. So a box has the same place in the label area in
  every theme.

**The icon** (W1.8). A profile has two square 1-bit images: 10 × 10 and
8 × 8, in the SSD1306 page layout (20 and 8 bytes: a byte for each
column of a page, bit 0 on top, page 0 first). The pad uses the one
that fits the theme's bar, with no scaling: 8 px in Modern A,
Commodore and Arcade, 10 px in the other themes. A profile with one
size only shows no icon in the themes of the other size. gamepadii
ships no game art: the user brings the images. The examples use
original glyphs: a mask, a needle, a fist and a strawberry.

**The label fonts.** Three fixed fonts, from small to large. They are
the same in every theme, so a label has a known width. A profile uses
one font for all its labels.

| Font | Capitals | Advance | Width of *n* characters | Box (w × h) | Flow grid (columns × rows) |
|---|---|---|---|---|---|
| Tiny8 | 5 px | 4 px | 4*n* − 1 px | 18 × 8 px | 7 × 4 |
| Spleen 5x8 | 6 px | 5 px | at most 5*n* px | 23 × 10 px | 5 × 3 |
| Cozette | 8 px | 6 px | at most 6*n* px | 27 × 12 px | 4 × 2 |

- **A box** holds the ink of 4 characters, 1 px of the pressed box on
  each side, and a 1 px gap at the right and at the bottom.
- **The flow grid** of a font is as many boxes as fit in the label
  area. The last box of a row or a column needs no gap.
- **Cozette has 2 rows, not 3** (2026-11-06, step 1). The first
  drawing measured the room with the Xbox names only. With the
  PlayStation or Switch names, and with the long labels, the history
  band of Mac and Modern B is 1 px taller. Then 3 rows of Cozette do
  not fit.
- **At most 28 actions on the screen** (the Tiny8 grid, 7 × 4), and at
  most 32 actions in all, with the history-only ones.

![Silksong in each theme, JUMP and ATK pressed](screen-images/game-screen-themes.png)

**The positions** (W1.12, approved 2026-11-06). An action on the
screen has a position: the top-left pixel of its box in the label
area, not on the screen. The bar's height differs in each theme (10 to
14 rows), so a screen position would hit the bar in a theme with a
tall bar. The user places the boxes in gamepadii, in the profile's
font.

- Either all the actions on the screen have a position, or none has
  one. A mix is an error (`NoPosition`).
- A box must be fully inside the label area (`OutOfArea`).
- Two boxes must not share a pixel (`Overlap`). The gap in each box
  keeps a dark pixel between two pressed boxes.

**The flow rule.** With no positions, the pad uses the **flow**:

1. The pad uses the largest label font whose flow grid has a box for
   each action on the screen. If the profile names a font, the pad
   uses that font.
2. The actions fill the boxes in the order of the profile's list, row
   by row, from left to right. A history-only action takes no box.
3. The rows and the columns in use are centred in the label area.

**History-only actions.** An action can show in the input history only,
not on the screen: for example Map or Pause on Select and Start. Its
short label can be empty. Its long label is necessary: it is the only
text that the pad shows for it.

**Pressed.** The box of a pressed action is inverted: the box less its
gap is lit, with the corners cut, and the text is dark.

- An input has at most one action, on the screen or not (a check
  error, `SameInput`).
- One action on two keys (Jump in Celeste) inverts the same box.
- An action with no input is allowed. Its box never inverts.

**The labels.**

- **The short label** is 1 to 4 characters, in capitals in the data
  (W1.8). The pad refuses a small letter (`NotCapital`). Digits, the
  space and the signs `#*+-.:<=>@_~` are allowed. The other signs
  (brackets, slashes, quotes, `$`, `%`, `^`) are taller than the
  capitals in Spleen 5x8 or Cozette, and do not fit a box (`TooTall`).
  A test checks this set against the three fonts.
- **The long label** is at most 16 printable ASCII characters, and it
  can have small letters. gamepadii, the which-key page and the
  history show it.

**The zen screen and the splash.**

- **The zen logo** is 64 × 32 px in the page layout (256 bytes). With a
  logo, the zen screen shows it centred on rows 0 to 31, and the name
  and the mode under it, centred on rows 32 to 63 (`draw_zen_logo`).
  A test checks every theme.
- **The splash** is 128 × 64 px, raw: the 1024 bytes of the frame
  buffer, in the page layout (`FrameBuffer::from_raw`). The pad shows
  it only at a profile switch, or when `splash[n]` changes.
- A put of the game slot does not blank the screen and does not flash
  the splash.
- **No banner for images** (round 1, 2026-11-06). An `Apply` whose
  sections are all image sections shows no "PC / applied" banner, for
  a stored slot and for the game slot. A live preview puts 2 to 4 times
  a second, and a banner each time covers the screen. An `Apply` that
  also holds a config section shows the banner, and so does `game put`
  (the game slot's profile).
- **A new game slot profile clears the old images** (2026-11-06, with
  gamepadii). An `Apply` with the game slot's profile clears the game
  slot's three parts, except the parts in the same `Apply`. So a new
  game does not show the old game's images. An `Apply` of images only
  keeps the other parts.

**The data** (W1.8, W1.12). Each slot has three sections, all in the
slot's 4 KB sector of the image region (a 64 KB region below the
settings, 0x101E0000 on the RP2040). The section codes are in
0x40–0x6F, on the wire only: they are not keys of the settings map.
The game slot keeps its three sections in RAM (about 2.4 KB), and a
mode restart loses them. The wire part is built (step 3, 2026-11-06):
padii-config's `images` module has the schema, and
[FIELDS.md](../../crates/padii-config/FIELDS.md) and
[the control channel §8.10](control-channel.md) have the codes.

| Section | Contents | Size |
|---|---|---|
| `labels[n]` | the font, and the actions | at most 1024 bytes |
| `screen[n]` | the two icons (20 + 8 bytes) and the zen logo (64 × 32, 256 bytes) | at most 320 bytes |
| `splash[n]` | the splash, raw | 1024 bytes |

The section codes: `[0x40, n]` labels, `[0x50, n]` screen, `[0x60, n]`
splash; the game slot's are `[0x41]`, `[0x51]` and `[0x61]`.

- `labels`: a CBOR map `{0: schema, 1: font, 2: [actions]}`. The font:
  1 Tiny8, 2 Spleen 5x8, 3 Cozette; no field 1 for the pad's choice. With
  positions, the font is necessary (`NoFont`).
- An action: a CBOR array `[input, x, y, short, long]`, with `null` for
  an item that is not set. `input` is the code of a key map output: a
  `Button` code (0 to 31), or 32 + a `Direction` code (32 to 35).
  `x` and `y` are the box's place in the label area; both `null` for
  the flow; `x` = 255 and `y` `null` for history-only. `short` is 0 to
  4 bytes, `long` at most 16. 32 actions take at most 916 bytes.
- `screen`: a CBOR map `{0: schema, 1: icon_10, 2: icon_8,
  3: zen_logo}`, each image a byte string of its exact length.
- `Apply` checks each section (`check_labels` for the labels) and
  writes a stored slot's to the flash at once: no `Save`, no `Revert`,
  and no unsaved mark. The slot must hold a profile. The `Save` of a
  cleared slot clears its images; a profile write keeps them.

**The API** (built in padii-screen, step 1, 2026-11-06). padii-screen is
`no_std`, and it builds for `wasm32-unknown-unknown`: gamepadii's page
calls the same checks as the pad, and draws its simulator with the
same code as the pad.

```rust
// padii_screen::game (the main names are at the crate root too)
pub enum LabelFont { Tiny8, Spleen5x8, Cozette }   // .cell(), .font(), .max_width(n)
pub struct Grid { pub cols: u8, pub rows: u8, pub cell_w: u8, pub cell_h: u8 }
pub const fn label_area() -> (u8, u8);              // (128, 34)
pub const fn game_grid(font: LabelFont) -> Grid;    // the flow grid
pub fn short_label_fits(font: LabelFont, short: &str) -> bool;
pub struct Pos { pub x: u8, pub y: u8 }             // in the label area
pub enum Place { Flow, At(Pos), HistoryOnly }
pub struct Action<'a> { pub input: Option<u8>, pub place: Place, pub short: &'a str, pub long: &'a str }
pub enum LabelError {
    TooMany, TooManyOnScreen, NoRoom, NoFont,
    NotAscii(u8), NotCapital(u8), TooTall(u8), TooWide(u8), NoShort(u8), LongTooLong(u8), NoLong(u8),
    NoPosition(u8), OutOfArea(u8), Overlap(u8, u8), SameInput(u8, u8),
}
/// The checks and the box of each action: the one place that decides.
pub fn place(font: Option<LabelFont>, actions: &[Action]) -> Result<Placement, LabelError>;
pub fn check_labels(font: Option<LabelFont>, actions: &[Action]) -> Result<(), LabelError>;
pub fn flow_font(n: usize) -> Option<(LabelFont, Grid)>;
pub fn flow_pos(grid: Grid, n: usize, k: usize) -> Pos;
pub fn name_scroll(elapsed_ms: u32, overflow: i32) -> i32;
pub fn icon_side(theme: &Theme) -> u8;              // 10 or 8

pub struct GameData<'a> { pub name: &'a str, pub icon: GameIcon<'a>, pub font: Option<LabelFont>, pub actions: &'a [Action<'a>] }
pub struct GameFrame<'a> { pub mode: &'a str, pub pressed: &'a InputSet, pub history: &'a History, pub name_ms: u32 }
impl GameScreen {
    pub fn new(board: &'static Board, model: &'static Model, theme: Theme, names: Names) -> Self;
    pub fn draw<D: Canvas>(&self, target: &mut D, data: &GameData, placement: &Placement, frame: &GameFrame) -> Result<(), D::Error>;
    // Its parts, in this order: draw_bar, draw_labels, then the history with the labels (step 4).
    pub fn draw_history<D: Canvas>(&self, target: &mut D, history: &History, actions: &[Action]) -> Result<(), D::Error>;
}
pub const INPUT_DPAD: u8;                            // 32: a direction's input is 32 + its D-pad bit
/// One frame: place, then GameScreen::draw. gamepadii's simulator.
pub fn render_game(board, model, theme, names, data: &GameData, frame: &GameFrame) -> Result<FrameBuffer, LabelError>;
pub fn draw_zen_logo<D: Canvas>(target: &mut D, theme: &Theme, view: &View, logo: &[u8; 256]) -> Result<bool, D::Error>;
impl FrameBuffer { pub fn from_raw(raw: &[u8; 1024]) -> Self; }
```

The pad calls `place` once for each change of the data, and draws
the screen each frame. The drawing needs the three label fonts
(the `modern-b` feature, and `tiny8` or `arcade`); the checks need no
font. `InputSet` is a set of the input numbers 0 to 255.

**The firmware** (step 4, built 2026-11-06, passed on the S16 2026-11-06;
`pad-rp/src/screen/game.rs`, `pad-rp/src/game_view.rs`).

- **The choice.** The active profile is the game slot when it is set,
  else the active stored slot. A stored slot's sections are slices of
  the image region (configuration §7.2.1), read again in each part of a
  frame and never kept across an await; after each part the screen
  checks that no sector changed, and draws again if one did. The game
  slot's sections are in the config service's RAM: the service copies
  them for the screen when they change (both tasks are on core 1). A
  profile with labels or an icon, in a mode that is not learn mode,
  gets the game screen. Data that does not decode or place (`Apply`
  checked it, so this is a bug) shows the main screen; the screen logs
  and counts it once for each change of the data.
- **Pressed.** The inputs that are active now: the buttons after the
  map (input *n* is button bit *n*) and the directions after SOCD and
  the D-pad mode (32 + the D-pad bit), with what was pressed during the
  frame, the same values as the history. One action on two keys is one
  input. In a D-pad mode that sends a stick, no direction is active.
- **The name scroll** has the frame's time base: the frame is 20 ms, so
  a long name moves 1 px each frame. While it scrolls, only the bar's
  pages go to the panel.
- **The splash** shows full screen for 1.5 s, at a switch to a profile
  that has one (the game slot's start and end are switches too), and
  when the active stored slot's splash changes to a new one. A key
  pressed while it shows ends it; a key held from the switch does not.
  A put of the game slot never shows it, even with a new splash: the
  screen draws the new data in the next frame, with no blank frame. A
  layer page and the zen screen go over it. No banner goes over the
  splash (round 1): a banner that comes while the splash shows waits,
  and shows for its 1.5 s after the splash ends (`BannerHold`). The
  wake sign does not wait.
- **The zen screen** of a profile with a zen logo is `draw_zen_logo`.
- **The game slot's name** is `Game`: the game slot has no name
  (§8.10).
- **The cost.** On the host (`bench_game_screen` in padii-screen) the
  game screen takes 3.2 µs with 28 labels and 2.0 µs with 9, the main
  screen 1.2 µs. The firmware draws it in three parts (the bar, the
  labels, the history) with core 1's other tasks between them, as the
  main screen's two (§6.8.6). The name is cut with a clip that keeps
  the page-byte blits: the per-pixel clip took 7 µs alone.

**The examples.** Each one uses the flow, with the icon in the bar.
All four get Cozette (4 × 2).

| Game | Actions, in list order |
|---|---|
| Hollow Knight | JUMP, ATK, DASH, FOCS (Focus / Cast), CAST (Quick Cast), SDSH (Super Dash), DRM (Dream Nail) |
| Silksong | JUMP, ATK, DASH (Dash / Sprint), BIND, TOOL (Tool/Silk Skill), HARP (Harpoon), NDLN (Needolin) |
| Street Fighter 6, classic controls | LP, MP, HP, DI (Drive Impact, HP + HK), LK, MK, HK, PARR (Drive Parry, MP + MK) |
| Celeste | JUMP, DASH, GRAB, TALK |

- Menu actions (Map, Inventory, Pause) are not labelled on the screen:
  a player does not need to see them. A profile can give them as
  history-only actions.
- In the Street Fighter 6 list, DI comes after the punches and PARR
  after the kicks, so the flow gives two rows of four.

![Silksong, JUMP and ATK pressed (Modern B)](screen-images/game-screen-silksong-x4.png)
![Street Fighter 6, LP and LK pressed (Modern B)](screen-images/game-screen-sf6-x4.png)


### 6.8.9 The added controller (built 2026-11-08, not tested on the S16)

M6 part 3 step 2b (owner, 2026-11-08): the user sees the controller on
the host port. Every build has the code. The default build has no host
port: its view stays empty, so no mark, no banner and no relay screen
show, and its menu has no Controller entry. The firmware's part is
`pad-rp/src/host_view.rs` (pure, with host tests) and
`pad-rp/src/screen/controller.rs`; the drawing is padii-screen's `host`
module and `menu::controller`.

**The host mark.** It takes the sidebar's last row: the LED row when
four rows fit, else the last of three. The LED brightness is the value
that a player reads least, and the LEDs show it themselves. No row
moves, so the other rows never go off the screen. In the icon sidebar
the row shows the gamepad-with-a-link icon and the word.

| State | Mark |
|---|---|
| No device | none (the row keeps its own value) |
| A device that is not a controller | `USB` |
| A controller that links | the word of the setting, blinking (500 ms lit, 500 ms dark) |
| Streaming, `added` off | `Pad` and the battery |
| Streaming, merge | `Pad+` and the battery |
| Streaming, the relay runs | `RLY` and the battery |
| The handshake stopped | `Pad!` |

- The battery is four cells: full 4, medium 3, low 2, critical 1,
  empty 0. A charging controller shows its level.
- The word always shows. The battery shows when it fits after the
  word: in the text sidebar and the full icon sidebar. The narrow icon
  sidebars (Bars, Short) drop it. A test checks every theme, both bars
  and both sidebar styles.
- `RLY` needs the relay to run: `added` at relay and a Switch Pro
  boot. Before the restart the word is `Pad`.

![The host mark in each theme: Pad+, RLY, Pad!, USB and Pad with icons; a long product's banner](screen-images/overview-host-mark.png)

**The banners** use the existing banner and its time (1.5 s):

- "<product> linked" when a controller starts to stream. A long
  product string is cut to the banner's width in its narrowest font
  (`padii_screen::banner_title`). With no product string: "Controller
  linked".
- "Controller lost" when it stops.
- "Relay on" and "Relay off" when the relay starts or stops. A relay
  change comes first: both can change in one step.
- A relay boot shows "Relay on" after the splash. "Relay off" does not
  show after the restart: the pad comes back in its own mode.
- A layer's message comes before a host banner. No banner shows over
  the game screen's splash: one that comes during it shows after it
  (`BannerHold`).

**The relay screen** (owner, 2026-11-09: "we dont need the s16 button
map, just use the main part to show the relayed pad with some of the
status on the right"). While the relay runs and zen is normal, it takes
the place of the main screen and the game screen. Fn still opens the
menu.

- The bar: the gamepad-with-a-link icon and `RELAY`, as the main
  screen's bar (both bar styles).
- No key map: the S16's keys are not in the report.
- The main part, left of the status column: the live view (below),
  as large as it fits. Under it, the product (cut to fit; "Controller"
  before it is read).
- **The note** (2026-11-12, finding T8 of the stage 2 capture round:
  the relay screen hid the capture's mark). A line in the product's
  place: the capture's mark while a capture runs (`REC 123`, `REC saved
  123`, as on the main screen's bar), else `Wait for link` (a device
  that takes no command yet: the 8BitDo USB Adapter 2 waits for its
  controller's link) or `Press a button` (a device that does not answer
  its enumeration: a sleeping Pro Controller). Its font is the theme's
  small font when `REC saved 99999`, `Wait for link` and `Press a
  button` fit the main part, else a narrower one (DOS, Commodore: Tiny8).
  The menu's Device page shows the same two states, and the host mark
  blinks for them as for a controller that links.
- The status column on the right, 27 px wide after a rule, three rows:
  the link (`Live` while a fresh report comes, else `Wait`), the
  battery (four cells, `-` when not known), and the report rate. Its
  font is the theme's small font when `Live`, `Wait` and `999/s` fit,
  else Tiny8 (DOS, Commodore and Mac; Tiny8 and Arcade have it as
  their small font). The font depends on the
  theme only, so it does not change with the values.

A test checks every theme, both bars, both sidebar styles and three
models: each part fits, and every lit pixel under the bar is in the
live view's area, the product line or the column. A second test checks the note (2026-11-12) in every theme.

**The live view** (owner, 2026-11-09: "the button marks should follow
the pad's real layout"). The relay screen and the Test page draw it
(padii-screen's `host::live`). It draws the controller in its layout:

- **Four places** of one size (odd, 11 to 25 px; at least 15 px on
  the relay screen and the Test page in every theme): two at the top,
  at the outer sides, and two lower (by half a place) near the middle.
- **The shape** (`PadShape`) puts the parts in the places:

  | Shape | Top left | Top right | Lower left | Lower right |
  |---|---|---|---|---|
  | `Symmetric` (the 8BitDo Pro 3, a PlayStation layout) | D-pad | face buttons | left stick | right stick |
  | `Offset` (the Nintendo Pro Controller) | left stick | face buttons | D-pad | right stick |

- **The D-pad and the face buttons** are diamonds of four square
  buttons (2 to 5 px). The face buttons are Nintendo's: X at the top,
  A at the right, B at the bottom, Y at the left.
- **The sticks**: a circle with a dot (a plus of 5 px) at the stick's
  position, kept inside the ring. A pressed stick has a ring of 2 px.
- **The shoulders**: bars of 3 px over the top places, ZL over L at the
  left, R over ZR at the right.
- **The middle**: the gyro bar at the top, between the shoulders; under
  it, after one free row, −, + and Capture, Home as small squares
  (5 px), in two rows when they fit above the lower places, else in one
  row. A press fills the 3 × 3 pixels in the frame (owner, 2026-11-09:
  the squares were 3 px, and a press changed one pixel). Two rows fit on
  the relay screen and on the Test page in every theme.
- A pressed button is filled; a released one is its frame (or one
  pixel when it is under 3 px).
- **The firmware draws every controller as `Symmetric`.** The pad
  cannot tell the controllers apart: in Switch mode the Pro 3, the
  Ultimate (an `Offset` layout) and a Pro Controller are all
  `057e:2009`, type 3, with the same strings; the Pro 3 and the Ultimate
  share the receiver and 8BitDo's MAC prefix. The owner's controller is
  the Pro 3 (decisions 2026-11-09).

**The gyro bar** (owner, 2026-11-09: "the gyro bar moves only a little,
even at a hard shake"). It shows the size of the angular rate: the
length of the gyro vector of each IMU sample, not the sum of the axes.

- **The scale: full at 360 dps** (one turn a second), linear under it.
  A calm turn of the hand is about 50 to 150 dps, so it fills a quarter
  to a half; a hard shake fills it. The raw scale is hid-nintendo's
  14.247 LSB/dps (the IMU at ±2000 dps), so full is 5128 LSB. The Pro
  3's factory calibration (sensitivity `0x3be7`, origin −12, 0, −1)
  changes the scale by under 0.1 %, and the noise at rest (a few LSB)
  shows as 0.
- **A peak hold.** Each view (50 ms) shows the largest rate of the
  reports since the last view (three IMU samples in each report), or
  the last level less a tenth, whichever is larger. A full bar falls to
  empty in 0.5 s, so a short peak stays visible.
- The old bar was the sum of the axes / 128, full at about 2300 dps for
  a turn on one axis; a hard shake filled a fifth of it.

The scale is the firmware's (`pad-rp/src/host_view.rs`); padii-screen
draws the level (0 to 255) that it gets.

![The relay screen in each theme (2026-11-09): live in the Pro 3's shape; the other bar with the Pro Controller's shape and a long product; before the first report](screen-images/overview-relay.png)

**The Controller entry** is after Rumble, with the same icon. It is a
submenu in the Maintenance style, with eight lines (five of them for
the merge, 2026-11-13). It scrolls: the cursor stays on the lines shown.

- **Mode**: Off, Merge, Relay (the global `added`), the current one
  checked. Confirm makes one global edit, and the unsaved mark shows
  it. Relay on restarts the pad as a Switch Pro for this boot; off
  goes back to the mode before. The bottom line says "Relay on or off
  restarts". Off is "Stop the relay". Merge has no tag (2026-11-13: it
  works).
- **Device**: the product, the state, the battery, the firmware and
  the report rate, read-only. With no device: the state "None" and
  `-`.
- **Test**: the live view on a page. A (or Start) buzzes the
  controller for 300 ms through the Switch host's rumble.

The Device and Test pages stay open with no key: the user holds the
controller, not the pad. L1/R1 do nothing in the submenu, and the
list's groups skip the entry.

- **The merge's lines** (2026-11-13): Buttons (On, Off), Sticks (Off,
  On, Swap), Dead zone (0 to 50 %, steps of 5), Gyro and Rumble (On,
  Off): the active profile's `added_*` fields. They have no page.
  Left/Right change the value in the line (confirm goes forward), with
  one profile edit; the unsaved mark shows it. Where a long Device state
  would hide every value of the list (`list_layout`), the Device line
  shows no value, so the merge's values show (padii-screen's test).

![The Controller entry in each theme: the list, the submenu, Mode, Device, Test, and the Relay on banner](screen-images/overview-controller.png)

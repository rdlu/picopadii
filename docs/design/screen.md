---
title: "The screen"
weight: 6
---

## 6.8 The screen (pad-screen)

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
  - pad-screen makes the bitmap when the layout is made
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
    keys. The names are pad-screen's (`names.rs`), by logical button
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

**The mockups.** Drawn by `pad-screen` itself, the code the firmware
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
`pad_screen::Font` has `licence` (an SPDX ID, or a `LicenseRef-` ID when
none fits), `credit` (the header's "Font:" line without its period),
`source` (the URL only) and `licence_file` (a file in
`crates/pad-screen/fonts-licences/`). `tools/screen-fonts` writes them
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
layer (the quick settings and its input mode picker, the user layer,
the profiles) and of the menu (the list and every entry's page) is in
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
user layer, the profiles) the whole screen is the pad under a bar with
the layer's icon and name (and the unsaved icon): each key with a function shows its label (at most six
letters: `P1`, `Bri+`, `SOCD`, `XInput`) at the key's place, scaled from
the model's positions to 128 × 64. The main screen's key circles are too
small for text, and the keys are too close for labels at their exact
places, so the labels move apart where they would touch: labels whose
rows overlap form a band, and in a band they keep their left-to-right
order and are pushed apart by a pixel (`pad-screen`'s `system.rs`). The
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
(user layer), a list (profiles); Cozette U+F0E4, U+F007, U+F03A. The
user layer also shows "to be defined" in its largest free band.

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
9)", for the order): all 16 on the S16, P1–P15 on the S13. A dash, not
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

![A banner, the dim warning in the brightness banner (2026-10-29), the unsaved-changes prompt, the user layer](screen-images/overview-system-pages.png)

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
  the information sign (About, 2026-11-03: a solid circle with an "i"
  cut out, 7 × 7 and 5 × 5; `INFO`, `INFO_BAR`), the wrench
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
  room for both with five lines of the 8-row icons); the list (round 9: Profiles, Input mode, SOCD, D-pad,
  Turbo (round 13), LEDs, Rumble (2026-10-29), Zen (round 15), Theme,
  Default mode, Save, About (2026-11-03), Maintenance (2026-11-05);
  fifteen entries with
  the quick settings and user layer first on a model with no Fn key)
  scrolls, with a dotted track and a 2 px thumb at the right edge. The
  icons: the list, the gamepad (both modes), the SOCD arrows, the
  D-pad cross, the bolt (Cozette U+F0E7), the sun, the rumble sign
  (drawn by hand, 8 × 7: a pad's body with a zigzag on each side, the
  usual sign of a device that vibrates; value the style's kind, `Blink
  off`), a crescent moon
  (after Cozette U+F186; Zen, value the state now), the display, a
  floppy disk (Save), the information sign (About), the wrench
  (Maintenance).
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
- *Maintenance* (owner, 2026-11-05; pad-screen's
  `draw_titled_menu_list`): the list's lines under the wrench and the
  title "Maintenance": BOOTSEL (the chip) and Factory reset (the
  warning sign). Two lines, no scroll; the font as the list's, from
  its labels. A test draws it in every theme, both bars, each cursor.
- *BOOTSEL*: the title, "Hold Start 2 s" in the bar font where it fits,
  a 100 × 6 bar that fills while Start is held, and "Back to leave".
- *Factory reset* (owner, 2026-11-05; pad-screen's
  `draw_warning_hold_page`): the title with the warning sign, three
  lines that say what the reset erases (`menu::RESET_LINES`: "Erases
  every profile, / the settings, presets, / game slot, XSM3 keys"), the
  same bar as BOOTSEL, and "Hold Start 5 s · Back". The lines are in
  the small font where they fit, else in Tiny8 (DOS, Commodore and the
  other 8 px fonts), in one font for the three.
- *About* (owner, 2026-11-03: "a new info page on the main menu will be
  useful. it's like the About on several apps, with version and other
  minimal information about the firmware and the device"; pad-screen's
  `menu/about.rs`, pad-rp's `about.rs`): after Save, before
  Maintenance (2026-11-05), on both lists. A read-only page of short rows that scrolls, in groups,
  each under a heading with a rule after it:
  - *Firmware*: `picopadii` and the version (`CARGO_PKG_VERSION`), the
    build ID (`PAD_BUILD_ID`, `+` for a tree with changes).
  - *Device*: the name (the effective name: Hello's `name`, the
    splash's), the model, the chip (RP2040 or RP2350, from the build's
    feature), `UID` (the board's unique ID, 16 lower-case hex digits, as
    `padctl hello` prints `uid`).
  - *Now*: the mode, `Host` `USB` or `no USB` (as the main screen), the
    channel's version (`2.0`, pad-proto's `MAJOR.MINOR`), the uptime
    (`h:mm:ss`, to `9999:59:59`). The page is drawn each frame, so the
    uptime moves.
  - *Fonts*: each font of the build (`fonts::shipped`), its credit, then
    its licence (an SPDX ID), indented. CC-BY and CC-BY-SA ask for
    credit; the pad gives it here.
  - *Code*: the main libraries (pad-rp's `about::CODE`, 14 crates: the
    embassy crates, with embassy-rp a `patched copy`, embedded-graphics,
    heapless, minicbor, cortex-m, cortex-m-rt, defmt, portable-atomic,
    smart-leds): the name and version, then the licence. A host test
    checks each against `pad-rp/Cargo.lock`, and `tools/credits.py
    --check` each licence against `cargo metadata`.
  - *Thanks*: `GP2040-CE, the inspiration` (owner, 2026-11-03).

  A row is `label … value`, the value at the right, where both fit;
  else the value wraps on the rows under its label, indented. Free text
  wraps at a space, else after `-`, `/` or `,`, else at the last
  character that fits: no text is cut. One list of rows, not sub-pages:
  the groups differ much in length (Now has 4 rows, Fonts many more),
  and one list keeps the keys of the other list pages. A page with no
  cursor: the frame would only cover a row of text.

  The font (N15): the theme's small font, else Tiny8, the first in which
  every heading and each value that changes while the page shows fits on
  its row at its widest: every mode name, `no USB`, the longest uptime.
  The build ID, the name, the UID and the credits do not change while
  the page shows; they wrap where they do not fit, so they never decide
  the font. DOS and Commodore use Tiny8 (`Mode` with `Switch 2 Pro` and
  `Uptime` with `9999:59:59` do not fit their 8 px fonts); the other
  themes keep their small font. The rows are the font's ink apart, with
  one blank row (two in Tiny8): 4 to 7 rows show. The text ends before
  the scroll mark, which always shows.

  Keys: Up/Down a row (with the auto-repeat), L2/R2 five rows; both stop
  at the ends. Back goes back to the list on About, Home exits; L1/R1 go
  to the next page as on the other pages. Start, A, Left, Right and
  Capture do nothing. No key changes a setting or writes the flash. Only
  the screen knows the font, so only it can count the rows: each time
  it draws the page it stores the last first row
  (`config_service::ABOUT_LAST`, a byte), and the menu stops there
  (`Ctx::about_last`). The idle close (10 s with no key) does not close
  About (owner, 2026-11-03: "keep About open until Back"): the credits
  take longer to read. Back to the list, the idle close counts again.

The other pages keep their rows (Theme 3, LEDs 3, Rumble 3, Turbo 2, Zen 2, the
lists of 3 or 4 with a note) and centre them in the extra rows the
small bar leaves; nothing is stretched. In the 3 × 5 font a list page
could show six lines, but every list scrolls by the same five (pad-rp's
`menu::VISIBLE` equals pad-screen's; a host test checks it).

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

Tests of the About page: pad-screen's `menu/about_tests.rs` (every
theme, both bars: every row fits, no ink at the right edge in every
window, the font and the row count the same for every mode, USB state
and uptime, the font the same for every name and build ID, DOS and
Commodore in Tiny8, every word of every credit on a row in order, the
last window ends at the last row, at most 255 windows) and
`pad-rp/host-tests/tests/menu_about.rs` (About the last entry on both
models, the scroll and its ends, no config change and no unsaved mark,
a window past the end comes back, the repeat stops at the end, the
uptime and UID texts, the libraries against `Cargo.lock`).

Tests: `pad-rp/host-tests/tests/menu_rumble.rs` (the Rumble page: the
rows, keep and drop, one profile edit, the effect and colour lists, an
exact colour and an unknown code kept, the preview, the
speed steps and repeat, a mode with no rumble; the dim warning),
pad-screen's `menu/rumble_tests.rs` (the Rumble page, the two lists,
the warning on the LEDs page and in the banner, every theme),
`pad-rp/host-tests/tests/menu_lists.rs` (the keys, the preview,
the ends, the groups on both list kinds, the repeat in a list),
`pad-rp/host-tests/tests/menu_pick.rs` (a pick keeps, for each list:
one edit, the unsaved part, a later back key, B in the list, a pick of
the value now, only the picked row) and
pad-screen's `the_value_lists_fit_in_every_theme` (every list, every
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

![The About page in each theme (2026-11-03): the top, Now, Fonts, Code, the end with the thanks](screen-images/overview-menu-about.png)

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
sidebar (`View::turbo`, from the running turbo keys; a pad-screen test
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
while the input stayed held (`pad_screen::Presses`, in the snapshot);
the history adds what each held entry's inputs gained since the last
frame (`History::update_counted`). The band keeps room for the digits.
Tests: the counting (core 0's side and the history's), and in every
theme and held mark `B`, `A×12`, `↓+RB×50` fit in the band with the ×
drawn.

The zen screen (a Fn tap; `pad_screen::draw_zen`): only the profile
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
from the name itself (`pad_screen::splash`): the theme's bar font,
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
byte one column of 8 rows. pad-screen draws on a **canvas** (the trait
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

### 6.8.7 The crash page (2026-11-04)

After a crash the pad resets, and the next boot finds the crash record
(`pad_core::crash`). A host reads it with the crash record request, or
`picotool` reads it in BOOTSEL. At a console there is no host, and a
power loss clears the record. So at boot the screen shows the record
for 8 s in place of the boot splash: the **crash page**.

- **The rows.** `Crash 2: panic` (the crashes since the last read, and
  the kind), `Uptime 1843.207 s` (from boot to the crash), for a hard
  fault `PC 10004D2C LR 10004C91`, then the message. The message wraps
  at the last character that fits a row, so all of its 108 bytes show.
  A byte that is not printable ASCII shows as `?`.
- **The font** comes from the largest record, never from the record
  (`pad_screen::crash`): the theme's small font, else Tiny8, the first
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


### 6.8.8 The game screen (approved 2026-11-06, not built)

**Approved, not built.** This is the design of gamepadii W1 and D16.
The owner approved it on 2026-11-06, in the joint session with
gamepadii (W1.8 and W1.9; [decisions](../decisions.md)). The build
order: pad-screen (the grid, the checks, the drawing), the image
region, the wire sections, the firmware's game screen, then a hardware
round. The points marked *W1.8* came from the joint session. `mise run screen-preview:game` draws the images below
(`tools/screen-preview/src/bin/game.rs`). The tool also checks each
frame: no cell touches another cell, the bar or the history band.

![The game screen of four games in Modern B, idle and pressed](screen-images/game-screen-games.png)

A **game profile** is a profile with action labels or an icon. It gets
its own main screen, the **game screen**. The screen shows the game's
**action labels**, for example `JUMP` or `DASH`, in a **label grid**.
The labels do not follow the model's key positions: the owner chose
free cells over the key map. A pressed action shows its cell inverted.

```
 128 × 64
┌──────────────────────────────────┐
│ ▣ Silksong                  Xbox │  the bar: icon, name, mode
├──────────────────────────────────┤
│   ████ ███ DASH BIND             │  the label grid: the full width,
│   TOOL HARP NDLN                 │  the cells in flow order
├──────────────────────────────────┤
│ ↓ A                              │  the history band, as on the main screen
└──────────────────────────────────┘
```

**The layout.**

- **The bar** follows the theme: its bar font, normal or inverted. The
  game icon is at the left, in place of `P1`. The mode is at the right,
  in the theme's small font, on the bar's baseline.
- **The name** stops 6 px before the mode. A long name scrolls. The
  proposal: hold the start for 1.5 s, move the name 1 px for each
  frame until its end shows, hold the end for 1.5 s, then jump back.
  The mode does not move.
- **No sidebar.** The game screen has no LED, D-pad or SOCD lines.
- **The label grid** takes the full 128 px width, from the row under
  the bar's rule to the row above the history band's rule. One dark row
  stays at each rule.
- **The history band** stays as on the main screen (§6.8.1).

**The icon** (W1.8). A profile has two square 1-bit images: 10 × 10 and
8 × 8, in the SSD1306 page layout (20 and 8 bytes). The pad uses the
one that fits the theme's bar, with no scaling: 8 px in Modern A,
Commodore and Arcade, 10 px in the other themes. A profile with one
size only shows no icon in the themes of the other size. gamepadii
ships no game art: the user brings the images. The examples use
original glyphs: a mask, a needle, a fist and a strawberry.

**The label fonts.** Three fixed fonts, from small to large. They are
the same in every theme, so a label has a known width.

| Font | Capitals | Advance | Width of *n* characters | Cell (w × h) | Grid (columns × rows) |
|---|---|---|---|---|---|
| Tiny8 | 5 px | 4 px | 4*n* − 1 px | 18 × 8 px | 7 × 4 |
| Spleen 5x8 | 6 px | 5 px | at most 5*n* px | 23 × 10 px | 5 × 3 |
| Cozette | 8 px | 6 px | at most 6*n* px | 27 × 12 px | 4 × 3 |

- **A cell** holds the ink of 4 characters, 1 px of the pressed box
  on each side, and a 1 px gap after it.
- **The grid** of a font is the same in every theme: the smallest that
  fits the label room of all eight themes. Commodore and Arcade have
  room for one more row of Tiny8 and Spleen 5x8; they use the same
  grid, centred. There is one grid for each font: the icon is in the
  bar, so it takes no room from the grid.
- **At most 28 actions** (the Tiny8 grid, 7 × 4).

![Silksong in each theme, JUMP and ATK pressed](screen-images/game-screen-themes.png)

**The flow rule.** With no cells in the profile, the pad uses the
**flow**:

1. The pad uses the largest label font whose grid has a cell for each
   action.
2. The actions fill the cells in the order of the profile's list, row
   by row, from left to right.
3. The rows in use are centred in the label room.

The profile can also give each action a cell (column and row) of the
grid of a font that it names. The user places the actions in
gamepadii. Then the pad uses that font and those cells.

**Pressed.** The cell of a pressed action is inverted: the cell less its
gap is lit, with the corners cut, and the text is dark.

- An input has at most one action (a check error, `SameInput`).
- One action on two keys (Jump in Celeste) inverts the same cell.
- An action with no input is allowed. Its cell never inverts.

**The labels.**

- **The short label** is 1 to 4 printable ASCII characters, in capitals
  in the data (W1.8). The pad refuses a small letter (a check error,
  `NotCapital`). Digits and signs are allowed.
- **The long label** is at most 16 printable ASCII characters, and it
  can have small letters. gamepadii and the which-key page show it.

**The data** (W1.8). Each slot has three sections, all in the slot's
4 KB sector of the image region (a 64 KB region below the settings,
0x101E0000 on the RP2040). The section codes are in 0x40–0x6F, on the
wire only: they are not keys of the settings map. The game slot keeps
its three sections in RAM (about 2.4 KB), and a mode restart loses
them. The CBOR layout of an action below is a proposal.

| Section | Contents | Size |
|---|---|---|
| `labels[n]` | `grid_font`, and the actions | at most 1024 bytes |
| `screen[n]` | the two icons (20 + 8 bytes) and the zen logo (64 × 32, 256 bytes) | about 300 bytes |
| `splash[n]` | the splash, raw | 1024 bytes |

- `grid_font`: 0 for the flow, else the font of the cells (1 Tiny8,
  2 Spleen 5x8, 3 Cozette).
- An action (CBOR): `input` (u8, the key or button that gives it, or
  none), `cell` (u8: column × 16 + row, or none for the flow),
  `short` (text, 1 to 4 bytes) and `long` (text, at most 16 bytes).
  That is about 30 bytes, so 28 actions fit in 1024 bytes.

**The API** (proposal; the build starts here). pad-screen is `no_std`, and it builds for
`wasm32-unknown-unknown`: gamepadii's page can call the same check as
the pad, and draw the same preview.

```rust
pub enum LabelFont { Tiny8, Spleen5x8, Cozette }
pub struct Grid { pub cols: u8, pub rows: u8, pub cell_w: u8, pub cell_h: u8 }
/// The grid of a font: the same in every theme.
pub fn label_grid(font: LabelFont) -> Grid;
/// The ink width of a short label, in px.
pub fn label_width(font: LabelFont, short: &str) -> i32;
pub enum LabelError { TooMany, NotAscii(u8), NotCapital(u8), TooWide(u8), OutOfGrid(u8), SameCell(u8, u8), SameInput(u8, u8) }
/// The check of a profile's labels: the font, and the cell of each action.
pub fn fit_labels(grid_font: u8, actions: &[Action]) -> Result<Placed, LabelError>;
```

`fit_labels` gives the font and the cell of each action: the flow, or
the profile's cells. It is the one place that decides. The pad draws
from it, and gamepadii checks a profile with it before it sends one.

**The examples.** Each one uses the flow, with the icon in the bar.
All four get Cozette (4 × 3).

| Game | Actions, in list order |
|---|---|
| Hollow Knight | JUMP, ATK, DASH, FOCS (Focus / Cast), CAST (Quick Cast), SDSH (Super Dash), DRM (Dream Nail) |
| Silksong | JUMP, ATK, DASH (Dash / Sprint), BIND, TOOL (Tool / Silk Skill), HARP (Harpoon), NDLN (Needolin) |
| Street Fighter 6, classic controls | LP, MP, HP, DI (Drive Impact, HP + HK), LK, MK, HK, PARR (Drive Parry, MP + MK) |
| Celeste | JUMP, DASH, GRAB, TALK |

- Menu actions (Map, Inventory, Pause) are not labelled: a player does
  not need to see them.
- In the Street Fighter 6 list, DI comes after the punches and PARR
  after the kicks, so the flow gives two rows of four.

![Silksong, JUMP and ATK pressed (Modern B)](screen-images/game-screen-silksong-x4.png)
![Street Fighter 6, LP and LK pressed (Modern B)](screen-images/game-screen-sf6-x4.png)

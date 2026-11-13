# pad-layout

pad-layout draws the key layout of a pad as SVG, for the player guide.
It reads the model files (`crates/padii-boards/boards/`) and the
firmware's own tables (`pad-rp/src`, through `pad-rp-host-tests`). It
does not talk to a pad.

## Use

```sh
mise run docs:layouts            # write the guide's drawings into docs/guide/images/layout/
cargo run -p pad-layout -- models   # list the models
cargo run -p pad-layout -- draw s16 \
  --title "S16: the face keys" \
  --mark b1,b2,b3,b4=held:Face \
  --note "The four face keys." \
  --out /tmp/face.svg
```

`draw MODEL` draws one model. MODEL is a model ID (`haute42-s16`) or
its short name (`s16`). The options:

- `--mark KEYS=TINT[:TEXT]`: tint the keys and write TEXT under their
  names. KEYS are input names with commas (`b1,l3b`). TINT is `plain`,
  `held` (yellow), `combo` (blue) or `accent` (the site's accent colour).
  Give the option again for more sets.
- `--title TEXT`: the title above the plate.
- `--note TEXT`: a line under the plate. The first `--note` removes the
  default notes.
- `--out FILE`: the SVG file. Without it, the SVG goes to stdout.

## The guide's drawings

| File | What it shows | Source |
|---|---|---|
| `<model>-layout.svg` | Each key with its name, for each model | the model file |
| `s16-boot-keys.svg` | The keys held at plug-in and their modes, and the BOOTSEL keys | the factory global settings (`boot_keys`), the board's `bootsel.at_boot` |
| `s16-menu-keys.svg` | The Fn key and the keys of the OLED menu | `menu::confirms`, `goes_back`, `group_key`, `page_key`, `layer::EXIT`, the factory profile's D-pad keys |
| `s16-fn-layer.svg` | What each key does with Fn held | `config::fn_setup`, `Profile::fn_toggles_turbo` |
| `s16-quick-layer.svg` | The quick settings layer (Fn + S2) | `Layer::labels`: the labels that the OLED shows |

The tests (`cargo test -p pad-layout`) check these:

- Each drawing has each key of its model, once.
- The boot keys are the firmware's table (`profile::BOOT_KEYS`).
- The committed files are the output of the tool now. After a change to
  a model file or to these tables, run `mise run docs:layouts`.

A model with a field that is `unverified` in its model file has a note
under the plate that names the field.

## Key names

The drawings use the names that the OLED shows for the keys: the
board's input name in capitals (`B1`, `S1`, `L3B`, `UP2`, `TURBO`). The
OLED shows these names in learn mode and in the turbo banner. A plain
layout also shows the Xbox button of the model file (`A`, `Back`) as a
second line. The model files say that these labels are not read from
the plate.

## The look

The look is the one of the keymap drawings on the owner's sofleii site
(keymap-drawer with `draw_key_sides`): a key is a side shape with a
lighter top face, a thin grey stroke and bold monospace text. A marked
key is pale yellow (held) or pale blue (combo). The Fn key has the
site's accent colour.

The font list starts with `0xProto`; the site serves that font. The SVG
does not embed a font. Without 0xProto the browser uses a monospace
font.

Light and dark pages:

- The drawing has its own light pane. So it reads on a light page and
  on a dark page, also as an `<img>`. The sofleii site shows its keymap
  drawings on a light pane in both themes too.
- Inlined in the page (the SVG text in the HTML), the style block
  changes to dark colours when an ancestor has the class `dark`
  (Hextra's dark theme sets it on `<html>`). An `<img>` cannot see the
  page's classes, so it stays light.
- The SVG does not use `prefers-color-scheme`: an `<img>` would follow
  the system theme, not the site's toggle, and could disagree with the
  page.

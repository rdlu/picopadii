# picopadii

A clean Rust firmware for arcade pads on the RP2040 and the RP2350. The
first pads are the Haute42 COSMOX models (S16 first). The configuration
tool is [gamepadii](https://github.com/rdlu/gamepadii); there is no web
UI in the firmware.

![The Haute42 S16 with picopadii, connected to a PC](docs/guide/images/photos/s16-on-desk.jpg)

- **Download:** the UF2 file for the S16 is in the
  [GitHub releases](https://github.com/rdlu/picopadii/releases). The
  notes of each release are in [docs/releases.md](docs/releases.md).
- **Documentation:** <https://picopadii.dlu.one/>. The
  [guide](docs/guide/) tells how to install and use the firmware.
- **Developers:** the [design](docs/design/), the
  [decisions](docs/decisions.md), the [roadmap](docs/roadmap.md) and the
  [glossary](docs/design/glossary.md). Commands are mise tasks: `mise
  tasks`. `mise run docs` serves the site on your computer.

## The screen and the lights

The pad's OLED (128 × 64 pixels) shows the profile, the keys, the mode
and the last inputs. The [OLED guide](docs/guide/oled.md) tells more.

![The main screen on the pad: P2 SilkSong, XIn++, SOCD:L, DPAD and LED 20%](docs/guide/images/photos/s16-oled-main-screen.jpg)

The same screens, from `tools/screen-preview`:

| The main screen | The menu | The quick settings |
|---|---|---|
| ![The main screen](docs/guide/images/oled/normal.png) | ![The menu list](docs/guide/images/oled/menu-list.png) | ![The quick settings layer](docs/guide/images/oled/layer-keys.png) |
| **The zen screen** | **The LEDs page** | **The Profiles page** |
| ![The zen screen](docs/guide/images/oled/zen.png) | ![The LEDs page of the menu](docs/guide/images/oled/menu-leds.png) | ![The Profiles page of the menu](docs/guide/images/oled/menu-profiles.png) |

Eight themes, each with its own bitmap fonts:

![The 8 themes: Mac, DOS, Unix, Modern A, Modern B, Commodore, Tiny8, Arcade](docs/guide/images/oled/themes.png)

The LEDs under the keys show the effect, the key colours and the rumble
of the game ([the LEDs guide](docs/guide/leds.md)):

![The LEDs under the keys, and the main screen at the left](docs/guide/images/photos/s16-oled-and-leds.jpg)

A game profile has its own screen: the actions in boxes, a splash and a
zen logo. The [Silksong page](docs/guide/silksong.md) is the owner's
example, for the Sea of Sorrow expansion:

![The Silksong game screen: Jump and Attack pressed](docs/guide/images/silksong/game-screen.png)

## Rules for implementers

- **Write it cleanly.** Do not port GP2040-CE function by function. Take
  the goal of each feature, write it from the design, and test it on the
  computer.
- **GP2040-CE is a reference for quirks, not a source of truth.** Use it
  to learn what a console expects on the wire (descriptors, report
  bytes, timing rules, canned feature reports) and to capture expected
  bytes for tests. Do not copy its logic; it can have problems that
  nobody has found yet. If the C++ and the design disagree, the design
  wins until a console test shows otherwise.
- **The consoles are the oracle.** A test on a real PC, Switch,
  PlayStation or Xbox decides. A capture from a GP2040-CE pad is the next
  best thing.
- **Nothing blocks the 1 ms input path.** No sleep, no flash write, no
  blocking USB host call on core 0.
- All text uses Simplified Technical English, as in gamepadii.

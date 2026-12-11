# picopadii

A clean Rust firmware for arcade pads on the RP2040 and the RP2350. The
first pads are the Haute42 COSMOX models (S16 first). The configuration
tool is [gamepadii](https://github.com/rdlu/gamepadii); there is no web
UI in the firmware.

- **Download:** the UF2 file for the S16 is in the
  [GitHub releases](https://github.com/rdlu/picopadii/releases). The
  notes of each release are in [docs/releases.md](docs/releases.md).
- **Documentation:** <https://picopadii.dlu.one/>. The
  [guide](docs/guide/) tells how to install and use the firmware.
- **Developers:** the [design](docs/design/), the
  [decisions](docs/decisions.md), the [roadmap](docs/roadmap.md) and the
  [glossary](docs/design/glossary.md). Commands are mise tasks: `mise
  tasks`. `mise run docs` serves the site on your computer.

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

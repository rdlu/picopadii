# picopadii

A clean Rust firmware for arcade pads on the RP2040 and the RP2350. The
first pads are the Haute42 COSMOX models (S16 first). The configuration
tool is [gamepadii](https://github.com/rdlu/gamepadii); there is no web
UI in the firmware.

**Status: M0 done (embassy: go), M1 nearly done.** The S16 runs this
firmware: XInput, HID gamepad, keyboard and Switch (HORI) modes, SOCD,
the main screen on the OLED. See the [M0 spike](docs/spike-m0.md) and
the [M1 rounds](docs/m1-rounds.md), the [M2 plan](docs/m2-plan.md) and the [M2 rounds](docs/m2-rounds.md). Commands are mise tasks: `mise tasks`.
A pad that runs this firmware can be flashed from the PC with no key
press: `mise run pad:flash` puts it into BOOTSEL through the control
channel first ([tools/padctl](tools/padctl/README.md)).
The documentation is in
[docs/](docs/): the [design](docs/design/), the
[decisions](docs/decisions.md), the [roadmap](docs/roadmap.md) and the
[fork assessment](docs/fork-assessment.md). The words that are new are in
the [glossary](docs/design/glossary.md).

To read it as a site: `hugo server --source site`, then open
<http://localhost:1313/>.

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

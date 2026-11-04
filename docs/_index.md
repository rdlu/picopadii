---
title: "picopadii"
---

A clean Rust firmware for arcade pads on the RP2040 and the RP2350. The
first pads are the Haute42 COSMOX models (S16 first). The configuration
tool is [gamepadii](https://github.com/rdlu/gamepadii); there is no web
UI in the firmware.

**Status (2026-11-03): M0 to M3 are done. M4's exit test passes, and
backup/restore and the other boards are open. M5 (the documentation)
and M6 (console authentication) are next.**

## How to read this

| Page | What it gives |
|---|---|
| [Decisions](decisions.md) | Every decision with its date, and the proposals that wait for a decision. Start here for a review. |
| [Design](design/_index.md) | The architecture, section by section (§1 to §12). |
| [Roadmap](roadmap.md) | The milestones M0 to M10, the parked work, their exit tests, the epics. |
| [M0 spike](spike-m0.md) | The first build: what it has, results, how to test it. |
| [M1 rounds](m1-rounds.md) | The M1 firmware on the S16: the input modes and their boot keys, the hardware rounds step by step. |
| [M2 rounds](m2-rounds.md) | The M2 hardware rounds on the S16 (round 8 on): the Fn layers, the menu, turbo, the zen mode. |
| [M2 plan](m2-plan.md) | The plan for M2 (configurable): the parts, the order, the decisions for the owner. Draft. |
| [M4 plan](m4-plan.md) | The plan for M4 (Switch Pro, Switch 2 Pro, the config identity): the parts, the order, the decisions for the owner. Draft. |
| [M4 rounds](m4-rounds.md) | The M4 hardware rounds on the S16: the Switch Pro identity first. |
| [M6 rounds](m6-rounds.md) | The M6 hardware rounds: the XSM3 responder on the Xbox 360 first (the owner's console round). |
| [Rounds between milestones](maintenance-rounds.md) | The hardware rounds that belong to no milestone: fixes, small features, measurements (was "M6 rounds"). |
| [How we work](process.md) | Roles, tests, and how the hardware is shared. |
| [Fork assessment](fork-assessment.md) | The GP2040-CE fork while this firmware is not ready. |
| [Credits](credits.md) | The fonts, the libraries and every crate in the firmware, with their licences; the thanks to GP2040-CE. |

Section numbers (for example §6.7) are the same on every page. The
[design](design/_index.md) page lists which page has which numbers.

## Rules for implementers

- **Write it cleanly.** Do not port GP2040-CE function by function. Take
  the goal of each feature, write it from the design, and test it on the
  computer.
- **GP2040-CE is a reference for quirks, not a source of truth.** Use it
  to learn what a console expects on the wire and to capture expected
  bytes for tests. Do not copy its logic or trust its data.
- **The consoles are the oracle.** A test on a real PC, Switch,
  PlayStation or Xbox decides.
- **Nothing blocks the 1 ms input path.** No sleep, no flash write, no
  blocking USB host call on core 0.
- All text uses Simplified Technical English, as in gamepadii.

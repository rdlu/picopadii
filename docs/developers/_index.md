---
title: "Developers"
weight: 3
# The docs layout (the sidebar) for every page of this section.
cascade:
  type: docs
description: "For developers and hackers: build and flash, the virtual pad, a new board, the hardware rounds, the references, the design and the project pages."
---

This section is for developers and hackers. It tells you how to build
the firmware, test it with no pad, and add a board. It also has the
design of the firmware and the pages of the project.

Start with [build and flash](build-and-flash.md). Then test a change
on the [virtual pad](virtual-pad.md) before a
[hardware round](hardware-rounds.md). To support another pad, read
[a new board or model](new-board.md).

## How to

{{< cards >}}
  {{< card link="/developers/build-and-flash/" title="Build and flash" subtitle="The firmware for the RP2040 and the RP2350." icon="download" >}}
  {{< card link="/developers/virtual-pad/" title="The virtual pad" subtitle="vpad: the identities with no pad." icon="beaker" >}}
  {{< card link="/developers/new-board/" title="A new board or model" subtitle="Board files, model files and the learn mode." icon="view-grid" >}}
  {{< card link="/developers/hardware-rounds/" title="The hardware rounds" subtitle="Tests on the real pad." icon="clipboard-check" >}}
{{< /cards >}}

## Rules for implementers

- **Write it cleanly.** Do not port GP2040-CE function by function. Take
  the goal of each feature, write it from the design, and test it on the
  computer.
- **GP2040-CE is a reference for quirks, not a source of truth.** Use it
  to learn what a console expects on the wire. Do not copy its logic or
  trust its data.
- **The consoles are the oracle.** A test on a real PC, Switch,
  PlayStation or Xbox decides.
- **Nothing blocks the 1 ms input path.** No sleep, no flash write, no
  blocking USB call on core 0.
- All text uses Simplified Technical English.

The full rules, the Rust style and the gotchas are in
[`CLAUDE.md`](../../CLAUDE.md) at the root of the repository.

## Reference

{{< cards >}}
  {{< card link="/developers/reference/" title="Protocol and fields" subtitle="The control channel and the config fields." icon="document-text" >}}
  {{< card link="/developers/design/" title="Design" subtitle="The architecture, §1 to §12." icon="template" >}}
  {{< card link="/developers/project/" title="Project" subtitle="Decisions, roadmap, process, plans and rounds." icon="map" >}}
{{< /cards >}}

---
title: "M5 plan"
weight: 3
---

The plan for M5, **Documentation** ([roadmap](roadmap.md)). Done
2026-11-05 (owner: "the m5 is fine for a initial version"). The goal: the site has three sections, Guide, Advanced and
Developers. The guides describe the pad on its own: the keys, the menu
and padctl. They mention gamepadii only as an option. The exit test: the
three sections cover every feature of M1 to M4, and the owner reads them.

## Owner decisions (2026-11-05)

- **The top menu**: Guide, Advanced, Developers, Search.
- **Developers** has the design pages (§1 to §12) and a **Project**
  part: the decisions, the roadmap, the process, the credits, the plans,
  the rounds pages, the M0 spike and the fork assessment.
- **Pictures**: drawn layouts of the pad, and the owner's photo on the
  set-up page (later). A separate tool draws the layouts: SVGs of the
  S16 from its model file, into `docs/guide/images/layout/`. Another
  builder makes that tool.
- **The look** is the look of the owner's other doc sites (sofleii,
  NMS-Items): the same Hextra skin, the fonts, the `whoami` footer, and
  a home page with a hero, buttons and feature cards.

The [decisions](decisions.md) page has them too.

## The parts

| Part | What it covers | Status |
|---|---|---|
| A | The structure: the three sections, their index pages, a stub for each planned page, the placement of the existing pages, the look, the link check (`mise run docs:check`), the home page, this plan. | Done 2026-11-05 |
| B | **Guide** (players): set-up (the first plug-in, the parts of the pad), the boot keys and the modes, the modes for each console and PC (Switch 1, Switch 2, Switch (HORI), Xbox and Windows (XInput), XInput++, HID, keyboard), the menu (Fn held), profiles and the Fn layer, turbo and the zen mode, the LEDs, the OLED screens, common problems. | Written 2026-11-05 |
| C | **Advanced** (power users): padctl, profile files and backup and restore, the game slot, key colours and custom LED presets, the console details (what each mode reports). | Written 2026-11-05 |
| D | **Developers**: build and flash, the virtual pad, a new board or model, the hardware rounds. The protocol and field references, the design pages and the project pages are on the site already (part A). | Written 2026-11-05 |
| E | **The owner's read**: the exit test. The owner reads the three sections and marks what is wrong or missing. The builders fix it. | Done 2026-11-05. The owner's one gap, the install with BOOTSEL (from GP2040-CE, or on a pad with no firmware), is the page [Install picopadii](guide/install.md). |

## The order

1. Part A.
2. The layout tool (another builder): the SVGs of the S16 in
   `docs/guide/images/layout/`. Part B uses them.
3. Parts B, C and D in parallel, after A and the layout tool. Each part
   writes only the pages of its section.
4. Part E, when B, C and D are done.

## The rules

- **STE.** All text uses ASD-STE100 Simplified Technical English
  (`CLAUDE.md`, "Writing"). A new technical word goes into the
  [glossary](design/glossary.md) in the same change.
- **The pad on its own.** The guide describes the keys, the menu and
  padctl. A reader needs no gamepadii. A page can name gamepadii as an
  option, never as a step.
- **Checked, never guessed.** Every claim comes from the code or from a
  hardware round. A page that cites a round names it (for example
  [M4 rounds](m4-rounds.md)). When the code and a design page disagree,
  the code is correct: tell the manager.
- **A "More" line.** Each page ends with a "More" line that cites its
  design section, for example "More: [design §6.8.3](design/screen.md)".
- **Links.** Write a link relative to the file in the repository (for
  example `../../design/screen.md` from `docs/guide/modes/`). The site
  resolves it (`site/layouts/_markup/render-link.html`). `mise run
  docs:check` must pass: the build fails on a link to a missing page,
  and the check finds a missing file or anchor.
- **No link in a callout.** A link inside the hextra `callout` shortcode
  breaks the build: the callout renders without the page context, so
  the link cannot resolve. Put the link after the callout (2026-11-05).
- **No hardware.** A builder reads the code and the rounds pages. A
  builder does not use the pad.

## Where the pages are

The files stay where the code, the tools and `CLAUDE.md` name them. The
site places them with mounts (`site/hugo.toml`):

| Files | On the site |
|---|---|
| `docs/_index.md`, `docs/guide/`, `docs/advanced/`, `docs/developers/` | as they are |
| `docs/design/` | Developers → Design |
| `docs/decisions.md`, `roadmap.md`, `process.md`, `credits.md`, the plans, the rounds pages, `spike-m0.md`, `fork-assessment.md` | Developers → Project |
| `crates/pad-proto/PROTOCOL.md`, `crates/pad-config/FIELDS.md` | Developers → Protocol and fields (`docs/developers/reference/_content.gotmpl`) |

A new project page (for example the M6 plan) goes into the list of the
project mount in `site/hugo.toml`, and into the
[Project](developers/project/_index.md) page.

## Commands

```sh
mise run docs        # serve the site at http://localhost:1313/
mise run docs:check  # build the site and check every internal link and anchor
```

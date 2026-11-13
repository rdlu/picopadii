---
title: "Protocol and fields"
weight: 20
description: "The references for a host author: the control channel and the config fields."
---

The references for a host author. The files are in their crates, and
the tests of each crate check their tables against the code. Where a
page and the code disagree, the code is correct.

{{< cards >}}
  {{< card link="/developers/reference/protocol/" title="The control channel" subtitle="Version 2: the constants, the messages and the codes (crates/padii-proto/PROTOCOL.md)." icon="switch-horizontal" >}}
  {{< card link="/developers/reference/fields/" title="The config fields" subtitle="The sections, the field indexes and the defaults (crates/padii-config/FIELDS.md)." icon="table" >}}
{{< /cards >}}

The design behind them is in [design §7](../../design/configuration.md)
and [design §8](../../design/control-channel.md).

## Other references

Each of these is the source for its subject. Link to it. Do not copy it.

| Subject | Where |
|---|---|
| The board and model files, and their checks | [design §6.7](../../design/boards-and-models.md), `crates/padii-boards/boards/` |
| The binary info of a UF2 file, and the target entry | [design §10.11](../../design/rust-stack.md) |
| The crash record: its place in RAM, its layout, the two ways to read it | [M0 spike](../../spike-m0.md), `tools/crash.py` |
| The platforms and their priorities | [design §5](../../design/platforms.md) |
| The OLED pages and the themes | [design §6.8](../../design/screen.md) |
| padctl: each command | [`tools/padctl/README.md`](../../../tools/padctl/README.md) |
| vpad: the identities, the names, the differences from a real pad | [`tools/vpad/README.md`](../../../tools/vpad/README.md) |
| hwtest: the steps and the access | [`tools/hwtest/README.md`](../../../tools/hwtest/README.md) |
| pad-layout: the guide's drawings | [`tools/pad-layout/README.md`](../../../tools/pad-layout/README.md) |
| The words of this project | [glossary](../../design/glossary.md) |

The how-to pages of this section use these references:
[build and flash](../build-and-flash.md),
[the virtual pad](../virtual-pad.md),
[a new board or model](../new-board.md) and
[the hardware rounds](../hardware-rounds.md).

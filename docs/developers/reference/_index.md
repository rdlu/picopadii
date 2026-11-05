---
title: "Protocol and fields"
weight: 20
description: "The references for a host author: the control channel and the config fields."
---

The references for a host author. The files are in their crates, and
the tests of each crate check their tables against the code. Where a
page and the code disagree, the code is correct.

{{< cards >}}
  {{< card link="/developers/reference/protocol/" title="The control channel" subtitle="Version 2: the constants, the messages and the codes (crates/pad-proto/PROTOCOL.md)." icon="switch-horizontal" >}}
  {{< card link="/developers/reference/fields/" title="The config fields" subtitle="The sections, the field indexes and the defaults (crates/pad-config/FIELDS.md)." icon="table" >}}
{{< /cards >}}

The design behind them is in [design §7](../../design/configuration.md)
and [design §8](../../design/control-channel.md).

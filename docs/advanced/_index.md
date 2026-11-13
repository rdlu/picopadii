---
title: "Advanced"
weight: 2
# The docs layout (the sidebar) for every page of this section.
cascade:
  type: docs
description: "For power users: padctl, profile files, backup and restore, the game slot, key colours, the host port and the console details."
---

This section is for power users. It tells you how to change the pad from
the computer with `padctl`, the pad's command-line tool. It also tells
you what each mode reports to a console or a PC.

padctl runs on Linux. Each page gives the commands with examples.
gamepadii, the configuration program, is an option: these pages do not
need it.

Do you know GP2040-CE? Its web page works only in its web-config mode,
when the pad is not a controller. padctl and gamepadii change the
settings while you play: see
[what picopadii adds](../guide/what-picopadii-adds.md#settings-from-a-program-while-you-play).

{{< cards >}}
  {{< card link="/advanced/padctl/" title="padctl" subtitle="Read and change the settings of the pad over USB." icon="terminal" >}}
  {{< card link="/advanced/profile-files/" title="Profile files, backup and restore" subtitle="Profiles as files, and a copy of the settings or of the whole flash." icon="archive" >}}
  {{< card link="/advanced/game-slot/" title="The game slot" subtitle="A profile in RAM for one game." icon="puzzle" >}}
  {{< card link="/advanced/key-colours/" title="Key colours and custom LED presets" subtitle="A colour for each key, and your own presets." icon="color-swatch" >}}
  {{< card link="/advanced/web-page/" title="Settings from a web page" subtitle="WebUSB in Chrome: the systems and the modes that work." icon="globe-alt" >}}
  {{< card link="/advanced/host-port/" title="The host port" subtitle="padctl host, the relay delay and a capture through the proxy. The host-port build." icon="switch-horizontal" >}}
  {{< card link="/advanced/console-details/" title="The console details" subtitle="What each mode reports to the host." icon="chip" >}}
{{< /cards >}}

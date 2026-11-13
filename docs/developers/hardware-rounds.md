---
title: "The hardware rounds"
description: "How a test on the real pad is done and recorded: the roles, the owner's OK, the rounds pages, the pad tasks that read and that write, and the guided round of tools/hwtest."
keywords: [hardware round, round, owner, manager, builder, OK, rounds page, hwtest, usbmon, host:usbmon, descriptors, pad:hello, pad:get, pad:backup, pad:crash]
weight: 4
---

A **hardware round** is a test of a build on the real pad. The host
tests and the [virtual pad](virtual-pad.md) come first. A round checks
what only the pad and the consoles can show: the keys, the LEDs, the
OLED, the timing, and what a PC, a Switch, a PlayStation or an Xbox
does with the pad. The consoles decide.

## 1. The roles

The work has four roles ([How we work](../process.md)):

| Role | What it does in a round |
|---|---|
| Owner | gives the OK for the round; does the steps on the pad and the consoles; tells the results |
| Manager | the main session; builds from `main`, flashes, gives the steps, records the results |
| Builders | subagents; write code and host tests; never touch the pad |
| gamepadii | the session of the configuration tool; must not be in a live test on the pad during a flash or a write |

The rules:

- **The owner OKs each round.** The OK covers the flashes of that round.
- **Builders never touch hardware.** A hardware result comes from a
  round, never from a builder's report.
- **Before a flash or a write**, make sure that the gamepadii session is
  not in a live test on the pad.

### On your own pad

The roles above are this project's way of work. On your own pad, you
are the owner and the manager: you flash your pad and you OK your own
rounds. Do these things:

1. Install the [udev rule](../advanced/padctl.md#the-udev-rule) once.
2. Take a config backup before the first flash:
   `mise run pad:config-backup` (or `padctl backup FILE`). A flash keeps
   the settings. The backup brings them back after a factory reset or a
   change that you want to undo.
3. For a full copy, take a flash backup in BOOTSEL too:
   `mise run pad:backup`.
4. Flash with `mise run pad:flash` ([build and flash](build-and-flash.md)).

The tasks that only read are safe at any time: `pad:hello`,
`pad:status`, `pad:get`, `pad:info`, `pad:backup` and
`pad:config-backup`. `pad:crash` reads the crash record and clears it.
To go back, use `mise run pad:config-restore` with your backup, or put
the pad into BOOTSEL and flash the old UF2.

## 2. The pad tasks

Some pad tasks only read. Others write the flash.

| Task | It does | OK |
|---|---|---|
| `pad:hello`, `pad:status` | the model, the build, the mode; every Status field | no OK |
| `pad:get`, `pad:get-profile`, `pad:presets`, `pad:preset-get` | the settings | no OK |
| `pad:info`, `pad:backup` | the chip and a full flash backup, in BOOTSEL | no OK |
| `pad:config-backup` | a backup of the config over the channel | no OK |
| `pad:crash` | reads the crash record (and clears it when the pad runs) | no OK |
| `pad:flash`, `pad:bootsel` | flashes a UF2; restarts into BOOTSEL | the round's OK |
| `pad:set`, `pad:set-profile`, `pad:preset-put`, `pad:preset-clear` | change the settings and save them to flash | the owner's OK each time |
| `pad:config-restore` | writes the whole config | the owner's OK each time |
| `pad:restore` | overwrites the whole flash | the owner's OK each time |

`padctl factory-reset` also needs the owner's OK each time. The
backups go to `~/.local/share/picopadii/backups/`.

## 3. A round, step by step

1. **Build.** On `main`, run `mise run check:changed`, then `mise run
   uf2:default`. A round that needs a test build runs `mise run uf2`
   ([build and flash](build-and-flash.md)).
2. **Before the flash.** Record the settings with `mise run pad:get`.
3. **Flash.** `mise run pad:flash`, with the path of a test build when
   the round needs one. The task waits for the pad's `Hello`.
4. **After the flash.** Run `mise run pad:get` again. The settings must
   be the same as in step 2. A difference is a bug.
5. **The steps.** The owner does the round's steps from the rounds page,
   one at a time, and tells each result.
6. **Put back** each setting that a step changed.
7. **Record.** Add the results to the rounds page: a table of each step
   and its result (pass, or fail with what the owner saw). The commit
   subject is `Docs: round N, <what passed>`.

When a step fails, do not guess. Ask for the one detail that tells the
causes apart (what the screen shows, which Device Manager entry), then
fix the code.

## 4. The rounds pages

Each round has a section in a rounds page: the build, the changes, the
owner's steps with what to expect, and the results.

| Page | The rounds |
|---|---|
| [M0 spike](../spike-m0.md) | the first firmware on the S16, the crash record, the measurements |
| [M1 rounds](../m1-rounds.md) | the input pipeline, the input modes, the learn mode |
| [M2 rounds](../m2-rounds.md) | the Fn key, the menu, the settings storage, the control channel |
| [M3 rounds](../m3-rounds.md) | the LEDs, the OLED main screen, rumble as light |
| [M4 rounds](../m4-rounds.md) | XInput++, Switch Pro, Switch 2 Pro, the config backup |
| [Rounds between milestones](../maintenance-rounds.md) | fixes, small features and measurements |

A page that cites a round names it, for example "M4 rounds, the Switch
Pro round".

## 5. hwtest: the guided round

`tools/hwtest` guides a round with the pad on a Linux PC, and writes a
Markdown report. It finds the pad by its USB ID and does four steps:

1. **Descriptors.** It reads the descriptors from sysfs. With a fixture,
   it compares them byte for byte and shows a hex diff.
2. **Key walk.** It asks for each S16 key in turn and reads evdev. In
   XInput mode it checks the xpad events. In the other modes it records
   them.
3. **usbmon.** It captures the pad's reports for some seconds while you
   push keys. It gives the reports per second and the intervals between
   them.
4. **Measure stats.** Only with `--measure`, on a `measure` or `inject`
   build: it reads the firmware's own timing.

```sh
mise run host:usbmon                       # once for each boot: usbmon and access to the pad's bus
mise run hwtest picopadii-m1-xinput        # the label names the firmware on the pad
mise run hwtest picopadii-m1-inject --measure
mise run hwtest gp2040 --skip keys,usbmon  # the descriptors only
```

The task gives hwtest the XInput fixture of the S16
(`crates/padii-identity/tests/fixtures/xinput-s16-gp2040.bin`) and writes
the report to `~/.local/share/picopadii/hwtest/`. The other options:

| Option | What it does |
|---|---|
| `--skip` | skip steps: `descriptors`, `keys`, `usbmon`, `measure` |
| `--duration` | the usbmon capture time in seconds (default 10) |
| `--device` | the sysfs name (`3-1`) when there is more than one pad |
| `--key-timeout` | the time to wait for each key in seconds (default 8) |

hwtest changes no access rights. When it has no access, it prints the
`setfacl` command and skips the step. It writes nothing to the pad,
except the measure reset with `--measure`.

`mise run descriptors` writes the descriptors of each input mode, as
sysfs shows them, to `target/descriptors/`. Give one of them to
`hwtest.py --fixture` to check a mode that is not XInput.

The unit tests of hwtest need no pad:

```sh
cd tools/hwtest && python3 -I -m unittest
```

More: [How we work](../process.md) (the roles and the test layers),
[`tools/hwtest/README.md`](../../tools/hwtest/README.md),
[design §9.6](../design/hard-parts.md) (the input latency).

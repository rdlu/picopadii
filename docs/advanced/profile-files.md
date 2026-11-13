---
title: "Profile files, backup and restore"
weight: 2
description: "Keep the pad's settings in a file: the config backup and restore with padctl, the factory reset, and the full flash backup with picotool."
keywords: [backup, restore, config backup, PADP config, CBOR, config hash, factory reset, flash backup, picotool, BOOTSEL, pad:backup, pad:config-backup]
---

The pad keeps its settings in its flash: the global settings, up to 16
profiles, and up to 16 custom LED presets. On the computer you keep them
in a file. There are two kinds of file:

| | Config backup | Flash backup |
|---|---|---|
| What it holds | the settings: the global settings, each profile, each custom LED preset | the whole flash: the firmware, the settings, the XSM3 key material |
| The pad | runs (any mode with the channel) | in BOOTSEL |
| The tool | `padctl backup`, `padctl restore` | `picotool` (`mise run pad:backup`, `pad:restore`) |
| The restore checks | the format, the model, the config hash, every value | nothing |
| Another firmware | yes: the restore goes through the pad's checks | no: it writes the old firmware back too |
| Holds the XSM3 key material | no | yes, if the pad has it |

Use the config backup for your settings. Use the flash backup as a way
back before a risky change.

## Take a config backup

```sh
padctl backup ~/s16-config.cbor
```

padctl reads every config section and writes them into a new file. It
never writes over a file that exists. The backup only reads: it changes
nothing on the pad.

With mise, the file goes into the backups folder with the date and
time in its name:

```sh
mise run pad:config-backup
# ~/.local/share/picopadii/backups/s16-config-YYYYMMDD-HHMMSS.cbor
```

The backup has the settings as the pad runs them, from RAM. If the pad
has unsaved changes, they go into the file too, and padctl writes a note.

**In the owner's backup round** ([M4 rounds](../m4-rounds.md#the-config-backup-round-backup-factory-reset-restore-pass)),
a config with the global settings, 6 profiles and 2 presets was 15
sections and 1118 bytes. The backup took 0.6 s.

### What is in the file

| In the file | Not in the file |
|---|---|
| the global settings | the [game slot](game-slot.md) (RAM only) |
| each profile slot that holds a profile: its name, its cycle flag, its content | the model data: it is part of the firmware |
| each profile slot's game screen: its labels, its icons and zen logo, its splash (2026-11-06) | the game slot's game screen (RAM only) |
| each profile slot's macros (format 3, 2026-11-10) | the game slot's macros (RAM only) |
| every variant of the pad (format 4, 2026-11-11) | the active variant (RAM only) |
| each custom LED preset | the model ID: the file records it in its header |
| | the runtime state: the active slot, the mode of this boot, a one-boot mode, the unsaved marks |
| | the XSM3 key material, the crash record, the firmware |

The active slot at the next boot comes from the global
`default_profile`, which is in the file.

## Restore a config backup

> [!IMPORTANT]
> A restore writes the pad's flash. It replaces every profile and
> preset on the pad with the ones in the file.

```sh
padctl restore ~/s16-config.cbor
```

Or with mise (it asks for a confirmation):

```sh
mise run pad:config-restore ~/.local/share/picopadii/backups/s16-config-YYYYMMDD-HHMMSS.cbor
```

What the restore does:

{{% steps %}}

### It checks the file

The format, the magic, and the config hash. A damaged file is refused
before anything goes to the pad.

### It checks the pad

The board and the model must be the pad's. The pad must have no unsaved
changes: run `padctl save` or `padctl revert` first.

### It writes the sections

All the sections go in one transaction. The pad checks each value and
changes nothing if it refuses one.

The macros go in the same transaction, after the profile of their
slot. A slot that the file holds with no macros loses the pad's macros.
A slot whose macros are already the file's is not written.

### It clears what the backup does not have

The profile slots and the presets that are not in the file are cleared.
A cleared slot loses its macros too. If the active slot is one of them,
the restore switches to slot 0 first.

### It reads the config back, then saves

The whole config is read back. Its config hash must be the file's. Then
the restore saves to the flash. If a step fails before the save,
padctl sends `revert`: the flash keeps the old config.

### It writes the variants

After the save, the restore writes each variant of the file that is
not the same on the pad, and deletes each variant of the pad that the
file does not have. The pad saves a variant at once. A profile can
name a variant that is not on the pad: that is no error, so the order
does not matter. Then the restore reads the pad's variant list: it must
be the file's. If this step fails, the settings are saved and only some
variants are written: restore again.

### It writes the game screens

After the variants, each profile slot gets its game screen from the file:
the labels, the screen part and the splash. The pad writes them to its
flash at once. A slot whose game screen is already the file's is not
written. A part that the file does not have is cleared. Each slot is
read back. If this step fails, the settings are saved and only some
slots have their game screen: restore again.

{{% /steps %}}

### An older file and an older firmware

- **A file of format 1 or 2** (before 2026-11-10) has no macros. The
  restore writes the rest and leaves the pad's macros as they are.
  padctl prints a note.
- **A file of format 3** (before 2026-11-11) has no variants. The
  restore writes the rest and leaves the pad's variants as they are.
  padctl prints a note.
- **A firmware with no variants** gives a file of format 3 or lower. A
  restore of a file with variants to such a pad is refused, and nothing
  is written.
- **A firmware with no macros** gives a file with no macros (format 1
  or 2). A restore of a file with macros to such a pad is refused, and
  nothing is written: without the macros, a key set to `macro-N` would
  do nothing. Update the firmware, then restore again.

In the owner's round, the restore took 1.3 s, in one batch. After a
plug-out and a plug-in, a new backup had the same config hash.

### The options

| Option | What it does |
|---|---|
| `--other-model` | allows a backup of another board or model. The pad still refuses a section that does not fit its model |
| `--batches` | allows a config that is too large for one transaction. The restore then saves after each part. It is **not all or nothing**: a failure leaves the earlier parts in the flash, and padctl says how many |
| `--force` | saves over a record from a newer firmware (code `302`) |

**One batch or more.** The pad holds at most 16 unsaved sections of
other slots in RAM. A usual config (the global settings, a few profiles
and presets) is one batch. A config with more than about 8 profile slots,
or many presets, needs `--batches`.

**A restore that stops** (the cable comes out, the computer stops):
the pad has not saved. A `padctl revert`, a restart or a plug-out brings
the old config back.

## The factory reset

```sh
padctl factory-reset --yes
```

On the pad, the menu's **Maintenance** → **Factory reset** entry does the same: hold
<kbd>S2</kbd> for 5 seconds on its page
([the menu](../guide/menu.md#factory-reset)).

The pad erases its config storage and the game screens of the profile
slots, and restarts with the factory config. In the owner's round, the pad then had profile 1 only, the
factory settings (brightness 67 %, the Xbox mode), and no presets.

> [!CAUTION]
> The factory reset also erases the XSM3 key material. Take a config
> backup first. A firmware flash does not erase the settings or the key
> material: only a factory reset (or a full flash restore) does.

## The file format

The config backup is a CBOR file. Its first field is the text
`PADP config`. The spec is `crates/padii-client/config-backup.cddl`.

| Key | Value |
|---|---|
| `0` | `"PADP config"`: what the file is |
| `1` | the format: `4` if the file holds the variants (a pad with variants), else `3` if it holds the macros (a pad with macros), else `2` if it has game screens, else `1` |
| `2` | the board's ID |
| `3` | the model's ID |
| `4` | the CRC-32 of the model data (information only) |
| `5` | the firmware build that wrote it (information only) |
| `6` | the config hash |
| `7` | the sections: each one a section reference and the record's bytes, as the pad gives them |

**The config hash** is the CRC-32 of the sections (field 7). The
sections are in the preferred CBOR encoding and in the canonical order:
by the section code, then by the slot (a variant: by its ID). The
variants are in the hash, but not in the read-back check of the
config: the restore checks them with the variant list. The restore encodes the sections again and
compares. A host that encodes the file in another way gets the same
hash.

## Profile files

A profile is a section of the config backup. padctl has no command that
writes one profile to a file of its own. A file with one profile record
(CBOR) is the input of `padctl game put FILE` ([the game slot](game-slot.md)).
gamepadii, the configuration program, has profile files of its own: it
is an option.

## The flash backup

The flash backup is a copy of the whole flash, made with `picotool` in
BOOTSEL. Use it as a way back before a firmware test.

> [!WARNING]
> **Never share a flash backup** of a pad that has XSM3 key material.
> The flash backup holds the whole flash, the key material too.

### Take a flash backup

First put the pad into BOOTSEL. Any of these works:

- `padctl bootsel`
- the menu (hold Fn for 3 s): Maintenance, then BOOTSEL
- hold S1 + S2 (Back + Start) at plug-in

Then:

```sh
mise run pad:backup
```

The task prints `picotool info`, saves the flash into
`~/.local/share/picopadii/backups/s16-full-YYYYMMDD-HHMM.bin`, and
prints the file's SHA-256. It only reads.

### Restore a flash backup

> [!CAUTION]
> A flash restore writes the whole flash with no check. It replaces the
> firmware, the settings and the key material with the ones in the file.

With the pad in BOOTSEL:

```sh
mise run pad:restore ~/.local/share/picopadii/backups/s16-full-YYYYMMDD-HHMM.bin
```

The task asks for a confirmation, then runs
`picotool load -v -x FILE -t bin -o 0x10000000`: it writes, checks the
write, and starts the pad.

More: [design §8.12](../design/control-channel.md#812-config-backup-and-restore-m4-part-d-2026-11-03),
[the field reference](../../crates/padii-config/FIELDS.md).

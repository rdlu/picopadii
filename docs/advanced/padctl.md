---
title: "padctl"
weight: 1
description: "padctl, the command-line tool of the pad: install it, give it access with a udev rule, and read and change the settings over USB while you play."
keywords: [padctl, command line, udev, uaccess, usbfs, EP0, control channel, settings, save, revert, mode, restart, BOOTSEL]
---

`padctl` is the command-line tool of the pad. It reads and changes the
settings of the pad over USB, while the pad runs and while you play. It
sends its requests on the USB control endpoint (EP0), so the kernel
driver of the pad (xpad, usbhid) stays bound. You need no other program.
GP2040-CE has no tool of this kind: see
[what picopadii adds](../guide/what-picopadii-adds.md#settings-from-a-program-while-you-play).

padctl runs on **Linux**. It uses usbfs, the USB device files of Linux
(`/dev/bus/usb/BBB/DDD`). On Windows, the configuration program
gamepadii is an option.

## Install

padctl is a tool in the repository of the firmware. You build it with
Rust. The repository sets the Rust version (`rust-toolchain.toml`).

{{% steps %}}

### Get the repository

Clone the repository, and go into it.

### Build and install padctl

```sh
cargo install --path tools/padctl
```

This puts `padctl` in `~/.cargo/bin`. Or run it from the repository
with no install:

```sh
cargo run -q -p padctl -- hello
```

### Give your user access to the pad

Install the udev rule (next section). Then plug in the pad again.

### Check

```sh
padctl hello
```

padctl shows the pad's name, model, firmware build and mode.

{{% /steps %}}

The repository also has `mise` tasks for the common commands, for
example `mise run pad:hello` for `padctl hello`. `mise tasks` lists them
all. The examples on these pages use `padctl`.

## The udev rule

padctl must open the device file of the pad for writing. On most Linux
desktops, only root can do that. A udev rule with `TAG+="uaccess"` gives
the user at the seat access to the device.

The rule is in the repository: `tools/udev/70-picopadii.rules`. It
has one line for each USB identity of the pad
([console details](console-details.md)), one for each boot ROM
(BOOTSEL: `2e8a:0003` on the RP2040, `2e8a:000f` on the RP2350), and one
for the hidraw node of the learn mode. Install it from the repository:

```sh
mise run host:udev
```

The task prints the command, then runs it with `pkexec` (a password
prompt). It copies the rule to `/etc/udev/rules.d/` and loads the rules
again. Then plug in the pad again. Without mise, do the same as root:

```sh
install -m 644 tools/udev/70-picopadii.rules /etc/udev/rules.d/
udevadm control --reload-rules
udevadm trigger --subsystem-match=usb --subsystem-match=hidraw --action=change
```

If gamepadii's `70-gamepadii.rules` is installed, it gives access to the
same USB IDs. One of the two rules is enough.

The number 70 puts the rule before `73-seat-late.rules`, which applies
`uaccess`.

> [!WARNING]
> Four of these IDs are borrowed from real products: the Xbox 360 pad,
> the HORI Pokkén pad, and the Switch and Switch 2 Pro Controllers. The
> rule also gives you access to those real controllers. padctl sends
> them no request unless they show the pad's passive mark (below).

**For one plug-in only**, with no rule: padctl prints the command when
it has no access. It looks like this, with your user and the device
file of the pad:

```sh
pkexec setfacl -m u:$USER:rw /dev/bus/usb/BBB/DDD
```

## How padctl finds the pad

padctl looks in sysfs (`/sys/bus/usb/devices`) for each USB identity of
the pad. Some of these IDs belong to real products too, so padctl first
looks for a passive mark. It sends no request to a device without the
mark:

| The pad's mode | The passive mark |
|---|---|
| HID, keyboard, XInput++ | a vendor interface: class `ff`, subclass `70`, the string `pad-proto control channel` |
| Xbox (XInput), Switch Pro, Switch 2 Pro | the USB serial number starts with `PADP` |
| Switch (HORI) | none: padctl sends `Hello` |
| Learn | none: learn mode has no channel. padctl leaves it alone |

Then padctl sends `Hello`. Only a pad that answers with the magic
`PADP` and the channel version 2 is the pad. padctl works with one pad
at a time: with two pads on the bus, it stops and asks you to unplug
all but one.

## RAM, the flash, save and revert

A change goes into the pad's RAM first. It works at once. A **save**
writes it to the flash, so that it stays after a plug-out. Until then,
the change is **unsaved**: the OLED shows the unsaved mark (a floppy
disk), and `padctl status` lists the unsaved sections.

- `set global`, `set profile`, `preset put` and `preset clear` save by
  default. Add `--no-save` to keep the change in RAM only.
- `padctl save` saves all the unsaved changes.
- `padctl revert` drops **every** unsaved change: the changes from the
  pad's own keys too, and the [game slot](game-slot.md).
- The pad's own save key also saves the changes from padctl.

## The commands

`padctl --help` prints the full list. Each option can go anywhere on the
line.

### Read the pad

These commands only read. They change nothing on the pad.

| Command | What it does |
|---|---|
| `hello` | The pad's name, model, firmware build, mode, unique ID, the modes it has, the uptime, the active profile, the unsaved sections and the next mode. |
| `status` | Every field of the pad's status: the flags, the unsaved sections (`global`, `model`, the profile and preset slots, 0-based), the next restart's mode and where it comes from, the default mode, and the counters (`config_gen` and the others). |
| `events [--seconds N]` | Reads the input events for N seconds (10 by default) and prints each one. Then it gives the count, the median, the 95th percentile and the maximum of `queued_us` for the down and the up edges. |
| `get global` | Every global setting, with `set` or `default`. |
| `profiles` | The slots that hold a profile: the name, the cycle flag, the content hash, and the hashes of the game screen's images and of the macros (`-`: none). |
| `get profile SLOT` | The name and every field of a profile slot, with `set` or `default`, and the entries of its key map and shift layer. |
| `choices KIND` | The choices the pad has, with their codes and keys. KIND is `rumble-effects` or `rumble-colours`. |
| `preset list` | The custom LED presets: slot, name, hash. |
| `preset get SLOT` | A preset's fields and the colour of each key. |
| `game get` | The game slot's fields, or `not set`. |
| `backup FILE` | A config backup into a new FILE ([backup and restore](profile-files.md)). |
| `xsm3 status [FILE]` | The XSM3 key material: stored or not, its CRC-32 ([console details](console-details.md#the-xbox-360-key-file)). |

"Set" means that the value differs from the model's factory default. A
save keeps only the set values in the flash.

```sh
padctl hello
padctl status
padctl get global
padctl get profile 0
padctl events --seconds 5
```

> [!NOTE]
> **The slots are 0-based.** Slot 0 is the profile that the screen
> calls P1. padctl prints both numbers.

### Change the global settings

`set global FIELD=VALUE ...` changes one or more global settings in one
step, saves, and reads them back. The changed lines are marked.

| Field | Values |
|---|---|
| `fn_hold_ms` | 500 to 10000 ms (default 3000): how long you hold Fn for the menu |
| `turbo_rate` | 2 to 30 presses each second (default 10) |
| `led_brightness` | 0 to 100 % of the perceived brightness (default 67) |
| `default_mode` | `xinput-plus`, `switch-pro`, `switch2-pro`, `xinput`, `hid`, `keyboard`, `switch`, `ps3`. Not `learn`. It applies at the next plug-in |
| `default_profile` | a slot, 0 to 15 |
| `theme` | an OLED theme ID, for example `modern-b`. An ID that this build does not have gives the default theme |
| `inverted_bar`, `keep_layer_open` | `true` or `false` (also `on`/`off`, `yes`/`no`, `1`/`0`) |
| `zen_tap` | `true` or `false` (default `true`): a Fn tap alone cycles the zen mode |
| `sidebar` | `text` or `icons` |
| `added` | `off`, `merge`, `relay` (default `off`): a controller on the host port. `relay`: the pad restarts as a Switch Pro Controller for that boot and sends a copy of the controller's reports; `off` goes back to the boot mode. `merge`: the controller's input joins the pad's keys in the pad's own mode (the profile's `added_*` fields) |
| `led_effect` | `from-profile` (each profile's own effect), or an effect with its speed for every profile ([key colours](key-colours.md)) |
| `led_colours` | `from-profile` (each profile's own colours), or colours for every profile |
| `effect_fallback` | the effect of a profile that names none (default `pressed:50`) |
| `colours_fallback` | the colours of a profile that names none (default `default-colours`) |
| `name` | the pad's name: text, at most 24 bytes of UTF-8 |

The value `default` clears a field: the firmware's default applies, and
a save does not store the field. `quick` and `boot_keys` are shown, but
padctl cannot change them.

```sh
padctl set global led_brightness=40
padctl set global fn_hold_ms=2000 turbo_rate=15
padctl set global "name=Pad do Rodrigo"
padctl set global name=default
padctl set global default_mode=switch-pro --no-save
```

**The pad's name** shows in `padctl hello`, on the boot splash, and as
the USB product string in HID, XInput++ and keyboard mode. `hello` has
the new name at once. The splash and the product string have it after
the next plug-in. With no name, the pad uses the model's name and a
short serial, for example `Haute42 S16 9AB9`.

**What padctl checks.** padctl parses every value before it looks for
the pad, so a typo sends nothing. Then it checks the new settings
against the pad's model. A value out of range is refused, and nothing
goes to the pad. The pad checks every value again.

### Change a profile

`set profile SLOT FIELD=VALUE ...` changes the settings of a profile,
saves, and reads them back. `FIELD=default` clears a field: the factory
value applies again. A bad value is refused, and nothing goes to the
pad.

| Field | Values (the factory value is first or named) |
|---|---|
| `name` | the profile's name: at most 24 characters. Quote it in the shell: `"name=Street Fighter 6"`. `name=` or `name=default`: no name |
| `socd` | `last-wins`, `neutral`, `up-priority`, `first-wins`, `off` |
| `dpad_mode` | `digital`, `left-stick`, `right-stick`: the D-pad keys as the D-pad or as a stick |
| `four_way` | `false`, `true`: no diagonals; the newest direction wins |
| `invert_x` | `false`, `true`: swap left and right |
| `invert_y` | `false`, `true`: swap up and down |
| `fn_tap` | the Fn key's tap, an action key (below). Factory: `turbo`, the zen cycle |
| `mode` | the input mode at plug-in: `xinput-plus`, `switch-pro`, `switch2-pro`, `xinput`, `hid`, `keyboard`, `switch`, `ps3`. Factory: not set, the global `default_mode` |
| `turbo` | the keys with turbo on, with spaces or commas between them (`b1,b2`), or `none`. Factory: `none` |

The LED and rumble fields are `led_effect`, `led_colours`,
`rumble_effect`, `rumble_colour`, `rumble_blink_by`, `rumble_speed` and
`key_colours`. The [key colours](key-colours.md) page gives their
values.

The merge's fields are `added_buttons` (`true`, `false`),
`added_sticks` (`on`, `off`, `swap`), `added_dead_zone` (0–50 %),
`added_gyro` and `added_rumble` (`true`, `false`). They act only with
the global `added` at `merge`. The
[added controller](../guide/added-controller.md) page tells what each
one does.

Two more fields change one key: `key=KEY:ACTION` in the key map, and
`shift=KEY:ACTION` in the shift layer (Fn + the key). KEY is a key name
(`b1`, `r3`, `l3b`, …). ACTION is an action key: `south`, `dpad-up`,
`none`, `turbo`, `socd-cycle`, `macro-0` to `macro-15`, …
`shift=KEY:default` removes the key's entry: Fn + the key then toggles
its turbo again. A key with `macro-N` plays macro N of the profile
(`padctl macros put`). `variants=ID,...` names the profile's
[variants](#the-variants) (at most 128; the first is the default), and
`favourites=ID,...` the menu's favourites (at most 6). `none` clears a
list.

An empty slot is refused. Add `--new` to put the model's factory profile
with your changes into an empty slot. From then on, the slot holds a
profile: the menu and the profile cycle show it.

A name that is too long is refused, and nothing goes to the pad. An
older firmware takes 16 bytes only: padctl uses the limit that the pad
gives. The name and the other fields of one command change together.

```sh
padctl set profile 6 "name=Street Fighter 6" socd=neutral
padctl set profile 0 led_effect=rainbow
padctl set profile 2 dpad_mode=left-stick
padctl set profile 1 led_colours=four-colours --new
padctl set profile 3 key=r3:macro-0 shift=b1:macro-1
```

`get profile SLOT` shows each field, the key map and the shift layer.

### The custom LED presets

| Command | What it does |
|---|---|
| `preset list` | the slots that hold a preset |
| `preset get SLOT` | a preset's fields and each key's colour |
| `preset put SLOT FIELD=VALUE ...` | writes a preset, saves, reads it back |
| `preset clear SLOT` | empties a preset slot, then saves |

The [key colours](key-colours.md#custom-led-presets) page has the fields.

### The input mode and a restart

| Command | What it does |
|---|---|
| `mode MODE` | MODE becomes the default mode in RAM. `padctl save` keeps it. It does not restart the pad |
| `mode MODE --one-boot` | the next boot only uses MODE |
| `restart` | restarts the pad in its boot mode |
| `bootsel [--wait SECONDS]` | restarts the pad into BOOTSEL, and waits (5 s by default) for the boot ROM (`2e8a:0003`) |

MODE is `xinput-plus`, `switch-pro`, `switch2-pro`, `xinput`, `hid`,
`keyboard`, `switch`, `ps3` or `learn`. The pad refuses `learn` as the default
mode: learn mode is for one boot only.

```sh
padctl mode hid --one-boot
padctl restart
```

`padctl revert` also drops a mode that you set and did not use.

### Save, revert, backup, restore

| Command | What it does |
|---|---|
| `save [--force]` | saves the RAM config to the flash |
| `revert` | drops every unsaved change |
| `backup FILE` | a config backup into a new FILE |
| `restore FILE` | writes a config backup back, checks it, and saves |
| `factory-reset --yes` | erases the config storage and the XSM3 key material. The pad restarts with the factory config |

The [backup and restore](profile-files.md) page tells how they work.

> [!CAUTION]
> `factory-reset` erases every profile, preset and global setting.
> Make a config backup first.

### The game slot

| Command | What it does |
|---|---|
| `game put profile SLOT` | the profile in SLOT becomes the game slot |
| `game put FILE` | a file with a profile record (CBOR) becomes the game slot |
| `game get` | the game slot's fields, or `not set` |
| `game clear` | clears the game slot: the active profile runs again |

The [game slot](game-slot.md) page tells how it works.

### The variants

| Command | What it does |
|---|---|
| `variant list` | the variants on the pad (ID, length, CRC-32), the area's use and the active variant |
| `variant get ID [FILE]` | a variant as text (ID 0 to 255), and its CBOR into a new FILE |
| `variant put ID FILE` | writes FILE (a variant record, CBOR) as the variant. The pad checks it |
| `variant delete ID` | removes the variant |
| `variant select ID` | the running profile's variant, in RAM. ID must be in the profile's list; `none`: no variant |
| `variant make FILE NAME [short=S] [macros=MFILE] [key=KEY:ACTION]... [shift=KEY:ACTION]...` | a new FILE with a variant, with no pad: NAME (at most 20 characters), the layer's short name S (at most 6 bytes), the macros of MFILE (`macros get`), and a key map overlay (below). Then `variant put` |

A variant (2026-11-11) is a named list of up to 16 macros, for
example the moves of one fighting game character. The pad keeps up to
256 variants in their own flash area. `variant put` and `variant
delete` write that area at once: `save` is not necessary, and `revert`
does not undo them. A config backup holds every variant (format 4),
and a restore writes them back ([backup and restore](profile-files.md)).

A profile names its variants with `set profile SLOT variants=7,9`. The
first ID is the profile's default variant. With a list, the active
variant's macros replace the slot's macros. `favourites=9` names up to
6 variants for the menu.

A variant can also hold a **key map overlay** (2026-11-24): `key=` and
`shift=` entries, as `set profile` takes them (`key=b1:north`,
`shift=b2:macro-0`). While the variant is active, each entry replaces
the profile's action for that key. The other keys, SOCD, the D-pad
mode and the Fn tap stay the profile's. The Fn key cannot be in an
overlay. The pad checks the keys against its model at `variant put`.
`variant get` shows the overlay as `overlay map:` and `overlay shift:`
lines. `get profile` shows the profile's own map, not the merged one.

### The capture log

The pad can log what a USB host (a console or a PC) does to it, for
developers (2026-11-11), in every mode but learn mode. Hold
<kbd>L3</kbd> (the key above X, B3) at plug-in, with a boot key for
that key's mode or alone for the mode at plug-in
([the boot keys](../guide/boot-keys.md#a-capture-of-the-usb-host)).
For a mode with no boot key (Switch 2 Pro, PS3), arm the next plug-in
with `capture arm` or the menu's Maintenance → Capture. The screen
shows `REC` with a count. About 30 s after the host connects, the pad
saves the log (`REC saved`). Then connect the pad to the PC.

| Command | What it does |
|---|---|
| `capture get` | prints the log: one line for each entry, `t_us dir ep len hex`; says when a capture is armed for the next plug-in |
| `capture get --out FILE` | writes the text to FILE and the raw log to FILE.bin (new files only) |
| `capture clear` | erases the log and the arm marker |
| `capture arm` | the next plug-in makes a capture, in the mode of that boot (the screen shows `REC next`) |

A new capture erases the last one. The log keeps the first 4 input
reports after each bus reset in full and counts the rest (`skipped`);
an OUT packet that is the same as the last one on its endpoint is
counted too (`repeated`). A log of the Xbox 360 (`xsm3`) build can hold
the console's challenges: padctl prints `made with the xsm3 build: keep
it private`.

### The XSM3 key material

`xsm3 load FILE`, `xsm3 status [FILE]` and `xsm3 erase` are for the Xbox
360 build only ([console details](console-details.md#the-xbox-360-key-file)).

### The options

| Option | For | What it does |
|---|---|---|
| `--no-save` | `set`, `preset put`, `preset clear` | the change stays in RAM only |
| `--force` | `set`, `preset`, `save`, `restore` | saves over a record from a newer firmware |
| `--new` | `set profile` | an empty slot gets the factory profile with the changes |
| `--one-boot` | `mode` | the mode is for the next boot only |
| `--wait SECONDS` | `bootsel` | how long padctl waits for BOOTSEL |
| `--seconds N` | `events` | how long padctl reads the events |
| `--other-model`, `--batches` | `restore` | see [backup and restore](profile-files.md#restore-a-config-backup) |
| `--yes` | `factory-reset` | confirms the reset |
| `--out FILE` | `capture get` | writes the log to new files |
| `--sys DIR` | all | looks for the pad in DIR, not in `/sys/bus/usb/devices` (for tests) |

## When the pad refuses

padctl prints the pad's code and what it means. The codes that you can
see in normal use:

| Code | What it means | What to do |
|---|---|---|
| `300` Busy | another request is in work | padctl waits about 2 s by itself |
| `301` | the pad's config changed after padctl read it | run the command again |
| `302` | the flash has a record from a newer firmware | padctl stops. The change is live in RAM and unsaved. `padctl save --force` saves over the record |
| `216` | a profile or a global setting names an empty preset slot, or a preset in use | write the preset first, or change the setting that names it |

The [protocol reference](../../crates/padii-proto/PROTOCOL.md) has every
code.

More: [design §8.10 and §8.11](../design/control-channel.md),
[the protocol reference](../../crates/padii-proto/PROTOCOL.md),
[the field reference](../../crates/padii-config/FIELDS.md).

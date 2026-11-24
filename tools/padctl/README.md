# padctl: the pad from the PC

A small CLI for the control channel on EP0 (design §8.10, §8.11),
through Linux usbfs, with no library. All the encoding is `padii-proto`'s.

```sh
mise run pad:hello     # padctl hello: model, firmware build, mode, unsaved sections, next mode
mise run pad:status    # padctl status: every Status field
cargo run -q -p padctl -- mode hid [--one-boot]   # SetMode: RAM only, no restart, no save
mise run pad:bootsel   # padctl bootsel --wait 5: restart into BOOTSEL
mise run pad:flash     # BOOTSEL first if needed, then picotool load -v -x
cargo run -q -p padctl -- restart   # restart the pad in its boot mode
mise run pad:get       # padctl get global: the global settings, set or default
mise run pad:set fn_hold_ms=default   # padctl set global ...: change, save, read back
mise run pad:get-profile 0                 # padctl get profile 0: slot 0's fields
mise run pad:set-profile 0 led_effect=rainbow   # padctl set profile 0 ...: change, save, read back
mise run pad:presets                       # padctl preset list
cargo run -q -p padctl -- choices rumble-effects   # the rumble effects the pad has (ListChoices)
mise run pad:preset-get 0                  # padctl preset get 0
mise run pad:preset-put 0 name=Test colours=all:#202020   # padctl preset put 0 ...
mise run pad:preset-clear 0                # padctl preset clear 0
cargo run -q -p padctl -- save [--force]   # save the RAM config to the flash
cargo run -q -p padctl -- revert           # drop every unsaved change
mise run pad:config-backup                 # padctl backup FILE: the config backup (only reads)
mise run pad:config-restore FILE           # padctl restore FILE: write, check, save (the owner's OK)
cargo run -q -p padctl -- factory-reset --yes   # erase the config storage and the XSM3 keys (the owner's OK)
mise run pad:xsm3-status [FILE]            # padctl xsm3 status: the XSM3 key material's state (only reads)
mise run pad:xsm3-load FILE                # padctl xsm3 load FILE: the XSM3 key material (the owner's OK)
mise run pad:xsm3-erase                    # padctl xsm3 erase (the owner's OK)
mise run pad:host                          # padctl host: what the host port saw (host-port build; only reads)
mise run pad:host-watch [SECONDS]          # padctl host --watch: the record's changes each 200 ms (only reads)
mise run pad:host-send BYTES               # padctl host send BYTES: one OUT report to the device on the host port
mise run pad:host-control T R V I L [DATA] # padctl host control: one control transfer to the device on the host port
mise run pad:host-rumble LEFT RIGHT        # padctl host rumble: the rumble of a Switch Pro controller on the host port
```

## Status and the mode

`padctl status` prints every `Status` field (design §8.10, "Status for
syncing"): the flags by name, the unsaved sections (`global`, `model`,
the profile and preset slots, 0-based), the next restart's mode and
where it comes from, the default mode, and the gens. `channel_gen`
below `config_gen` means the pad itself changed the config after the
last channel change. A pad built before 2026-10-28 sends none of the
new fields: those lines say "not sent".

`padctl mode MODE` sends `SetMode`: MODE becomes the default mode in
RAM (`padctl save` keeps it); with `--one-boot`, only the next boot
uses it. It does not restart: `padctl restart` does. `padctl revert`
drops both. The pad refuses `learn` as the default (`error 200 at
global.default_mode: learn mode is for one boot only`); `learn
--one-boot` is taken. `set global default_mode=learn` is refused by
padctl before it sends anything.

## The input events

`padctl events [--seconds N]` reads the pad's events every 10 ms for N
seconds (10 by default) and prints each one. Then it sums up
`queued_us` (design §8.10) for the down edges and the up edges apart:
the count, the median, the 95th percentile, the maximum, and how many
are over 1000 µs. It only reads. A pad built before 2026-11-02 sends no
`queued_us`.

With the `inject-key` test build (`tools/build-uf2.sh`), B1 goes down
and up by itself, so this needs no hands. Do not use that build as a
controller: it sends the presses to the host too.

## The global settings

`get global` reads the Global section (`GetSection(Global)`, in parts)
and prints each field with its value. A field is **set** when it
differs from the model's factory default, which is what a save keeps in
the flash (the sparse record, round 9); otherwise it says `default`.
The pad sends the full record, so "set" is computed on the PC with
padii-config, not read from the pad.

`set global FIELD=VALUE ...` changes these fields:

| Field | Values |
|---|---|
| `fn_hold_ms` | 500–10000 (default 3000) |
| `turbo_rate` | 2–30 presses per second (default 10) |
| `led_brightness` | 0–100 percent of the perceived brightness (default 67) |
| `default_mode` | `xinput-plus`, `switch-pro`, `switch2-pro`, `xinput`, `hid`, `keyboard`, `switch`, `ps3` (not `learn`: it has no channel). Takes effect at the next plug-in |
| `default_profile` | slot 0–15 (0-based) |
| `theme` | a theme ID (`modern-b`); an ID this build does not have means the default theme |
| `inverted_bar`, `keep_layer_open` | `true`/`false` (`on`/`off`, `yes`/`no`, `1`/`0`) |
| `zen_tap` | `true`/`false` (default `true`): a Fn tap alone cycles the zen mode (with the profile's tap `turbo`) |
| `sidebar` | `text`, `icons` |
| `added` | `off`, `merge`, `relay` (default `off`): a controller on the host port (the host-port build). `relay`: the pad restarts as a Switch Pro Controller for that boot and sends a copy of the controller's reports; `off` goes back to the boot mode. `merge`: the controller's input joins the pad's keys in the pad's own mode (the profile's `added_*` fields) |
| `led_effect` | `from-profile` (each profile's own effect; also `default`), or an effect with its speed: one effect for every profile |
| `led_colours` | `from-profile` (each profile's own colours; also `default`), or colours: the same colours for every profile |
| `effect_fallback` | an effect with its speed: the effect of a profile that names none (default `pressed:50`) |
| `colours_fallback` | colours: the colours of a profile that names none (default `default-colours`) |
| `name` | the pad's name: text, at most 24 bytes of UTF-8 (quote it in the shell: `"name=Pad do Rodrigo"`). `name=` or `name=default` clears it: the pad then shows its default name, the model's name and the short serial (`Haute42 S16 9AB9`) |

The pad shows its name in `Hello` (`padctl hello` prints it), on the
boot splash and as the USB product string of its own modes (HID,
XInput++, keyboard). `Hello` has the new name at once; the splash and
the product string have it after the next plug-in.

Round 18 made the effect and the colours two settings. A pad that saved
the old `leds` or `led_fallback` keeps its look: the firmware reads the
old fields as an effect and colours (`get global` shows them so).

`VALUE` `default` clears a field: the record goes out with it unset, the
pad lays it over the factory defaults, so the firmware's default runs and
a save no longer stores the field. The other global fields (`quick`,
`boot_keys`) are shown and written back as read.

The steps (`src/global.rs`, and padii-client's `Client`):

1. The edits parse before padctl looks for the pad: a typo sends nothing.
2. `GetSection(Global)` and its `config_gen`.
3. The edits on that record, then padii-config's `GlobalRecord::resolve`
   against the model from `Hello`: an out-of-range value is refused
   here, with nothing sent.
4. One transaction: `Begin { expect_config_gen }` (`301` when the pad's
   config changed since the read: run it again), a `Put` per 448-byte
   chunk, `Apply { len, crc }`. The pad validates again and changes
   nothing if it refuses. When the settings would not change, nothing is
   written.
5. `Save`, unless `--no-save`. Over a record from a newer firmware the
   pad refuses with `302` and a confirm token: padctl says what that means
   and stops (the change is live in RAM, unsaved). With `--force` it sends
   `Save { force: token }`. `padctl save [--force]` saves later;
   `padctl revert` drops it.
6. `GetSection(Global)` again, and the table with the changed lines
   marked.

A `300 Busy` stall and Pending collects are waited out (about 2 s of
Busy, about 10 s of Pending: a save waits for the flash).

`revert` is the protocol's `Revert`: the pad reloads the globals and the
active profile from the flash. It drops **every** unsaved change, the
ones made on the pad's own keys too, and the game slot.

It works on a pad that runs this firmware in XInput (`045e:028e`), HID
(`1209:0001`), keyboard (`1209:0002`) or Switch (`0f0d:0092`) mode, and
the config identity (`1209:0004`, M4). Learn mode (`1209:0003`) has no
channel: hold the boot button instead.

**What it leaves alone.** VID:PID does not prove the pad: XInput and
Switch borrow real products' IDs, and the GP2040-CE fork uses some of
ours. In the PC identities padctl first looks in sysfs for a passive
signature: in HID and keyboard the vendor interface (class `ff`,
subclass `70`, the string "pad-proto control channel"); in XInput, which
has no vendor interface (Windows refused it), the serial number
(`serial`) starting with `PADP` (padii-proto's `SERIAL_MARK`; a real 360
pad has its own serial). A device without it gets no request at all.
The rule is padii-client's `verdict`; padctl reads its inputs in sysfs.
Then `Hello`
must answer with the magic `PADP` and major 2; a device that stalls the
request or answers otherwise is reported and left alone.

**The kernel driver stays bound.** padctl only sends vendor requests to
the device on EP0. usbfs passes those without claiming any interface
(`check_ctrlrecip()` in `drivers/usb/core/devio.c`), so xpad or usbhid
keeps interface 0, and no driver is detached.

**Access.** The usbfs node (`/dev/bus/usb/BBB/DDD`) must be writable.
`tools/udev/70-picopadii.rules` gives `uaccess` to every identity of
`padii_proto::usb::IDENTITIES` and to the boot ROMs (`2e8a:0003`,
`2e8a:000f`); `mise run host:udev` installs it, and
`tools/udev/check-rule.py` (a gate) checks the list. gamepadii's
`70-gamepadii.rules` covers the same IDs: one of the two is enough.
Without a rule, padctl prints the `pkexec setfacl` line for the node.

**The restart flow** (padii-client's `Client::restart`): `Hello` for a session token, a
Submit of `Restart { into }` with that token and a random seq, then
Collect until the reply. `Restart` needs no confirm token. The pad
restarts once the reply is collected, so a failed Collect after the
Submit only means "look for the new device"; `bootsel` waits for
`2e8a:0003`.

## A profile's fields

`get profile SLOT` reads `Profile(SLOT)` and prints every field, set or
default, as `get global` does. "Set" is a difference from the model's
factory profile. An empty slot says so.

`set profile SLOT FIELD=VALUE ...` changes every profile field that is
not read only (the table below). It uses the same steps as `set global`
(one `Apply`, then `Save`, then the read back; `--no-save` and `--force`
as there). `FIELD=default` clears a field: the factory value applies
again. An empty slot is
refused before anything is written, unless `--new`: then the model's
factory profile with the changes goes into the slot, and the slot holds
a profile from then on (the menu's list and the profile switch show
it).

**The slot is 0-based**, as on the wire and in `default_profile`: the
screen's "profile 1" is slot 0. padctl prints both.

**The name** (2026-11-11) is in the slot's meta record (`[1, n]`, with
the cycle flag), not in `Profile(SLOT)`. `get profile` reads both
sections and shows the name first. `set profile SLOT "name=Street
Fighter 6"` reads the meta record and puts it again with the new name
and the same cycle flag. When the command has other fields too, both
records go in the same transaction (one `Apply`). `--new` with a name
puts the factory profile and the meta record into the empty slot. `name=`
or `name=default` clears the name. The limit is `Hello` field 21 (24
characters and 96 bytes of UTF-8), or field 15 `name_len` (16 bytes) on
an older pad. padctl counts the characters as the pad does and refuses a
longer name before it sends anything.

The values of `socd`, `dpad_mode`, `fn_tap` and `mode` are the stable
keys of padii-config (`crates/padii-config/FIELDS.md`), the same text that
`get profile` shows. A bad value is refused with the list of the good
ones, and nothing goes to the pad.

| Field | Values |
|---|---|
| `name` | the profile's name: text, at most 24 characters (quote it in the shell). `name=` or `name=default`: no name |
| `socd` | `neutral`, `last-wins`, `up-priority`, `first-wins`, `off`, or `default` (`last-wins`) |
| `dpad_mode` | `digital`, `left-stick`, `right-stick`, or `default` (`digital`) |
| `four_way` | no diagonals (the newest direction wins): `true` or `false` (also `on`/`off`, `yes`/`no`, `1`/`0`), or `default` (`false`) |
| `invert_x` | swap left and right: `true`, `false`, or `default` (`false`) |
| `invert_y` | swap up and down: `true`, `false`, or `default` (`false`) |
| `fn_tap` | the Fn key's tap: an action key (`turbo`, `south`, `dpad-up`, `profile-next`, …), or `default` (`turbo`: the zen cycle) |
| `mode` | the input mode at plug-in: `xinput-plus`, `switch-pro`, `switch2-pro`, `xinput`, `hid`, `keyboard`, `switch`, `ps3`, or `default` (not set: the global `default_mode`). Not `learn` |
| `turbo` | the keys with turbo on: key names with spaces or commas (`b1,b2`), `none`, or `default` (no keys) |
| `key` | one key of the map: `KEY:ACTION` (`b1:macro-0`) |
| `shift` | one key of the shift layer (Fn + KEY): `KEY:ACTION`, or `KEY:default` to remove the entry |
| `led_effect` | an effect with its speed, or `default` (not set: the global `effect_fallback`) |
| `led_colours` | colours, or `default` (not set: the global `colours_fallback`) |
| `rumble_effect` | what the lights do while the host rumbles (below), or `default` (`blink`) |
| `rumble_colour` | the rumble's colour (below), or `default` (`own`) |
| `rumble_blink_by` | `both`, `rate`, `depth`, or `default` (`both`) |
| `rumble_speed` | 0–100: how fast the rumble effects go, or `default` (50) |
| `key_colours` | the profile's own key colours (below), or `default` (not set) |
| `added_buttons` | the merge: `true` (the controller's buttons join the keys), `false`, or `default` (`true`) |
| `added_sticks` | the merge: `on`, `off`, `swap` (the controller's left stick on the right), or `default` (`on`) |
| `added_dead_zone` | the merge: the sticks' dead zone, 0–50 %, or `default` (10) |
| `added_gyro` | the merge: `true` (the controller's motion to the host), `false`, or `default` (`true`) |
| `added_rumble` | the merge: `true` (the host's rumble to the controller), `false`, or `default` (`true`) |

**An effect** is its name or its code, with case, spaces, `-` and `_`
ignored, and a speed (0–100 percent, 50 if not given) after a colon:
`rainbow`, `chase:80`, `Ripple:20`, `4`. The effects: `pressed` (0),
`static` (1), `rainbow` (2), `chase` (3), `ripple` (4).

**Colours** are `default-colours` (the idle blue and a white press), a
colour set by name or code (`four-colours` (16), `symbols`, `lavender`,
`grape`, `clear-purple`, `glacier`, `clear-pink`, `dot-matrix`, `brick`,
`primary`, `big-green`, `indigo`, `jewels` (28), `arcade-four` (29),
`red-trio` (30), `violet-six` (32), `pastels` (33); 31, `black-six`,
is retired), or `custom:<slot>`: the
colours of a custom preset (0–15). Any effect runs with any colours.

**The rumble** (profile field 16, 2026-10-29) has three parts, each a
field of its own for padctl. An edit of one part keeps the others.
padctl writes field 16 only; the old field 12 (`rumble_leds`, from an
older firmware) goes at the first rumble edit, mapped as FIELDS.md
says.

- **`rumble_effect`**: the effect's key (case ignored) or its code.
  `off` (0), `dim` (1: darker by the strength), `colour` (2: toward the
  colour by the strength), `blink` (3: the colour or dark in the other
  half), `blink-dim` (4), `fast-rainbow` (5), `fast-chase` (6),
  `earthquake` (7: a fast ripple and a shake across the rows),
  `lightning` (8: dark keys, random short flashes in the colour),
  `fire` (9: a flame from the lowest keys up), `glacier-melt` (10: ice
  blue keys, white drips that run down). A code that padctl does not
  know goes to the pad as it is; the pad refuses a code that it does
  not know (`207`). Not set: `blink`.
- **`rumble_colour`**: a solid colour's key or code (`teal` (0),
  `white`, `red`, `orange`, `yellow`, `green`, `cyan`, `blue`, `indigo`,
  `purple`, `pink` (10)), an exact `#RRGGBB`, or `own`: the effect's own
  colour (none for the blink: it goes dark; teal for `colour`; white for
  `lightning`). Fire, Glacier melt, Dim and the fast effects ignore it.
  Not set: `own`.
- **`rumble_blink_by`**: what the strength changes in a blink: `both`
  (not set), `rate` or `depth`.

A stronger rumble blinks faster and deeper, strikes more often, burns
higher, and melts faster. `padctl choices rumble-effects` and `padctl
choices rumble-colours` list what the pad has, with each code, key and
name (`ListChoices`).

**`rumble_speed`** (0–100, not set: 50) sets how fast the effects go:

| `rumble_speed` | blink, `both` or `rate` (weak to full rumble) | blink, `depth` | the other effects (effect speed) |
|---|---|---|---|
| 0 | 4–12 a second | 8 a second | 100 |
| 50 (default) | 7–21 a second | 14 a second | 175 |
| 100 | 10–30 a second | 20 a second | 250 |

Flashes of 3 to 30 a second can trouble photosensitive eyes.

**`key_colours`** (profile field 17, 2026-10-29) gives a colour and a
brightness step for each key, at rest and pressed, over the colours of
`led_colours`. A game profile carries its colours in it. The text form:

```text
key_colours=default:#203040/0,#FFFFFF/-1;b1:#FF2020,-/-2;b2:off
```

- Entries are split by `;`. An entry is `NAME:REST` or
  `NAME:REST,PRESSED`.
- `NAME` is `default` (every key that is not listed) or a key name of
  the board (`left down right up b1 b2 r2 l2 b3 b4 r1 l1 s1 s2 l3 r3
  a1 a2 l3b up2 turbo`).
- A part is a colour, then an optional step after `/`. The colour is
  `#RRGGBB`, `off` (the key is dark), or `-` (not set: it falls back).
  The step is -3 to 3, in steps of the brightness ladder (0, 1, 7, 10,
  15, 20, 30 … 100 %) from the global brightness.
- A part that is not set comes from the key's entry, then the default
  entry, then `led_colours` with no step. So in the example, B1 is red
  and its press is white (the default entry) two steps darker.
- `get profile` prints the field in the same form, `off` for
  `#000000`.

A profile that names an empty preset slot is refused by the pad (`216`,
at `profile[N].led_colours`): write the preset first.

```sh
padctl get profile 0
padctl set profile 0 led_effect=rainbow
padctl set profile 2 dpad_mode=left-stick socd=neutral   # P3: the D-pad as the left stick
padctl set profile 2 four_way=true "turbo=b1 b2" fn_tap=default
padctl set profile 1 led_effect=chase:80 led_colours=custom:0 rumble_effect=blink rumble_colour=teal
padctl set profile 1 rumble_effect=lightning rumble_colour=red
padctl set profile 1 rumble_effect=fire rumble_speed=80
padctl set profile 0 rumble_blink_by=rate rumble_speed=80 --no-save
padctl set profile 0 "key_colours=default:#203040,#FFFFFF/-1;b1:#FF2020;b2:off" --no-save
padctl set profile 1 led_effect=default led_colours=default rumble_effect=default rumble_colour=default
padctl set profile 1 led_colours=four-colours --new   # slot 1 empty: the factory profile with four-colours
padctl choices rumble-effects
```


## The config backup and restore

A **config backup** is a file with every config section that the
channel gives: the global settings, each profile slot (its name and
cycle flag, its content, its game screen, its macros), each custom
LED preset, and each variant. It is **not** the
flash backup of `mise run pad:backup` (picotool, the whole 2 MB flash,
in BOOTSEL). padii-client does the work (`Client::backup`,
`Client::restore`; design §8.12); padctl keeps the file and the text.

| Command | What it does |
|---|---|
| `backup FILE` | reads the config as the pad runs it (RAM: unsaved changes too, with a note) into a new FILE. padctl never overwrites a file. Only reads |
| `restore FILE` | checks FILE (the format, the config hash), then writes it in one transaction, reads the whole config back, compares the config hash, and saves. A failure before the save sends `Revert`: the flash keeps the old config |
| `restore FILE --other-model` | allows a backup of another board or model; the pad's checks still refuse a section that does not fit |
| `restore FILE --batches` | allows a config too large for one transaction (more than about 8 profile slots, or many presets): in parts, with a save after each. Not all or nothing |
| `restore FILE --force` | saves over a record from a newer firmware (a `302`) |
| `factory-reset --yes` | `FactoryReset` with the pad's confirm token: the config storage is erased, and the pad restarts with the factory config. The XSM3 key material is erased too |

The macros are in a file of format 3 (2026-11-10). A restore of it
writes each slot's macros, and removes the macros of a slot that the
file holds with none. A restore of a format 1 or 2 file leaves the
pad's macros and prints a note. A pad with no macros refuses a file
with macros: nothing is written.

The variants are in a file of format 4 (2026-11-11), as `[0x72, id]`
after the macros. A restore of it writes each variant that is not the
file's after the last save, deletes each variant of the pad that the
file does not hold, and reads the variant list back. A restore of a
format 1 to 3 file leaves the pad's variants and prints a note. A pad
with no variants refuses a file with variants: nothing is written.

Not in the file: the game slot (RAM only), the model data and the
model ID (part of the firmware build; the file records the model ID),
and the runtime state (the active slot, the mode, the unsaved marks).
The restore refuses a pad with unsaved changes: `padctl save` or
`padctl revert` first. It clears the profile slots and the presets that
the backup does not have. If the active slot is one of them, it
switches to slot 0 first.

```sh
padctl backup ~/s16-config.cbor
padctl factory-reset --yes
padctl restore ~/s16-config.cbor
```

The file is CBOR; its spec is padii-client's `config-backup.cddl`.

## The XSM3 key material

The xsm3 build of the firmware (`mise run uf2:xsm3`) answers the Xbox
360's controller check in XInput (console authentication §4.4.1). It
needs the key material: four key vault keys, an S-box and a table,
448 bytes. This repository does not have them. The user gives them in
a **key file**: one line for each part, the part's name, then its
bytes in hex. A line that starts with
`#` is a comment. The parts are `k_1d`, `k_1e`, `k_root_23`,
`k_root_24` (16 bytes each), `sbox` (256) and `table` (128), in any
order, each one time.

| Command | What it does |
|---|---|
| `xsm3 load FILE` | checks FILE (each part, its length), writes it to the pad's flash (`PutSecret`), and reads back its CRC-32. The responder uses it from the next plug-in in XInput |
| `xsm3 status` | stored or not, the CRC-32, whether the responder runs, the answers, the refusals, the last refusal, the longest step (`SecretStatus`). Only reads |
| `xsm3 status FILE` | the same, and whether the pad has FILE's key material (the CRC-32) |
| `xsm3 erase` | erases it from the pad's flash (`EraseSecret`). The responder stops at the next plug-in |

padctl never prints a byte of the key material, and the pad never sends
it back: a status has the CRC-32 only. An error in the file names the
line or the part, never a value.

**Warnings.**

- **Never share the key file**, and never put it in a repository, an
  issue or a log.
- **Never share a flash backup** (`mise run pad:backup`) of a pad with
  the key material: the backup has the whole flash, the key material
  too. A config backup (`padctl backup`) does not have it.
- **Do not share the xsm3 UF2**: it is a build of the xsm3 crate, which
  is not published. It does not have the keys.
- **A factory reset erases the key material.** Load it again after one.
  A firmware flash keeps it.
- A wrong key file loads without an error: the pad cannot check the
  keys. The console's check then fails, and `xsm3 status` shows a `mac`
  refusal. Compare with `xsm3 status FILE`.

The host tests: padii-client's `tests/key_file.rs` parses made-up key
files (the parser is `padii_client::secret`: errors, no value in a
message, the CRC-32); padctl's `tests/secret.rs` checks the status
text. padii-client's
`secrets_use_the_golden_messages` sends the three requests against
padii-proto's fixtures 22 to 24.

## The host port

The host-port build of the firmware (`mise run uf2:host-port`, M6)
has a USB host on the pad's host port. `padctl host` (`mise run
pad:host`) shows what it saw since the boot (`HostPort`; only reads):

| Line | What |
|---|---|
| `attached` | a device is on the port now |
| `attaches` | the attaches, the enumeration tries that enumerated and failed, the retries (each after a bus reset), and the detaches |
| `last error` | why the last enumeration try or poll failed: `timeout`, `stall`, `bad-packet`, `disconnected`, `bad-descriptor`, `too-large`, `no-pipe`, `other` |
| `longest gap` | the longest time between two keep-alives in a row of the host port (a device attached); over 3 ms, a full-speed device can suspend |
| `core 1 wait` | the longest delay of core 1's tasks, and their place markers then (`places`: the OLED, the lights, the config service, the input events; `pad-rp/src/stall.rs` has the codes) |
| `the device` | the last device: speed, `VID:PID`, class, USB version, EP0 size, the configuration's length, and each interface's class |
| `input` | the interface and endpoint whose input reports the pad reads |
| `reports` | the input reports since the attach, and the last one in hex |
| `IN dropped` | the IN packets that the pad dropped since the boot: with a bad CRC (the device sends them again), and of the wrong data toggle (a repeat). Only when not 0 (2026-11-07) |
| `output` | the OUT endpoint where `padctl host send` sends (2026-11-07) |
| `sends` | the sends that went on the bus since the boot |
| `log` | the last 8 events with the pad's time (s since the boot): `attach`, `enumerated` (with the ID), `detach`, `first-report`, `send` (with its result), `control` (with its result and `wValue`) |

The last device stays after a detach, until the next attach. A
firmware without the host port answers "no host port".

`padctl host send BYTES` (`HostSend`, 2026-11-07) sends the bytes (hex,
at most 64: `80 02`, `8002` or `80,02`) to the device as one interrupt
OUT transaction. The pad sends them on the OUT endpoint of the
interface whose reports it reads. After a NAK it tries again at the
endpoint's interval, for about 100 ms. padctl prints the result and the
pad's time: `sent`, `no-device`, `no-out-endpoint`, `busy`,
`nak-timeout`, `no-answer`, `bad-handshake`, `stall`, `too-large` or
`failed`. After the result, it prints the tries that the device did not
take, by their answer: NAKs, no answers, bad handshakes, and the PID of
the last bad handshake (2026-11-07). The last answer picks the result
when the tries end. A result that is not `sent` gives the exit code 1.

`padctl host control TYPE REQUEST VALUE INDEX LENGTH [DATA]`
(`HostControl`, 2026-11-07) sends one control transfer to the device on
its EP0. TYPE (`bmRequestType`), REQUEST, VALUE and INDEX are hex;
LENGTH is decimal, or hex with `0x`. An IN (TYPE bit 7 set) reads at
most 255 bytes and has no DATA. An OUT sends DATA (hex, at most 64
bytes), and LENGTH is the count of DATA bytes. The pad runs the
transfer between two polls; a stage ends in 500 ms (50 ms with no data
stage). padctl prints the result, the pad's time and the IN data in hex:
`done`, `no-device`, `busy`, `stall`, `timeout`, `bad-request` or
`failed`. A result that is not `done` gives the exit code 1. Examples:

| Command | What it reads or sends |
|---|---|
| `host control 80 06 0300 0000 255` | string 0, the language IDs |
| `host control 80 06 0301 0409 255` | string 1 in US English |
| `host control 21 0A 0000 0000 0` | HID `SET_IDLE` to interface 0 |
| `host control 81 06 2200 0000 203` | the HID report descriptor of interface 0 |

`padctl host --watch [SECONDS]` reads the record each 200 ms, until
Ctrl-C or for SECONDS. The first read prints the log and the last
report. Then it prints only the changes: the new events, a new failure,
and a report whose bytes changed (all its bytes, its number, and the
reports since the last read). Reports that come faster than 200 ms show
as the count only, with the rate in reports per second. A line `IN
dropped` shows new dropped IN packets.

### The Switch host

After a Switch Pro device (`057e:2009`, the 8BitDo receivers in Switch
mode too) enumerates, the pad runs the Switch handshake by itself and
decodes the controller's full reports (`HostSwitch`, 2026-11-07, M6
part 3). `padctl host` then shows a `switch host:` part:

| Line | Meaning |
|---|---|
| `handshake` | the state (`strings`, `status`, `usb`, `subcommands`, `wait-stream`, `streaming`, `stopped`, `waiting`, `off`, `idle`); for `stopped` the reason (`no-reply`, `no-stream`, `detached`) and the step; `waiting`: the device does not answer the first commands yet, and the host tries the step again each 1 s |
| `attempts` | the handshakes since the attach (3 at most), the steps sent again, the OUT reports not taken |
| `product`, `MAC`, `firmware` | string 2, the MAC of the `81 01` reply, the device info |
| `IMU cal` | the IMU calibration as read (SPI `0x6020`); the pad does not apply it |
| `sticks` | the controller's stick calibration, or the default |
| `reports` | the full reports, the rate, the gaps over 50 ms, the reports too short |
| `input` | the last report: the buttons (bytes 3 to 5), the calibrated sticks, the latest gyro and accel sample (raw) |
| `rumble` | the rumble that the PC set, and the reports `10` sent |

`padctl host rumble LEFT RIGHT` sets the rumble: amplitude steps 0 to
100 for the left and the right actuator. `padctl host rumble off` stops
it; `padctl host rumble raw BYTES` gives the 8 bytes of a report `10`.
While the controller streams, the pad sends a rumble that is not
neutral each 50 ms, and a neutral one once. `padctl host handshake
off` turns the automatic handshake off (for `host send` and `host
control` by hand); `on` turns it on again. It is on at the boot.

`padctl host --watch` also prints the Switch host's state when it
changes, and a line when the controller's input moves (the buttons, the
sticks, the gyro; the IMU's noise alone prints nothing).

`padctl host delay` (2026-11-12; `padctl host` prints it too) shows the
relay's added delay: for each copy of the controller's report, the time
from its arrival on the host port to the pad's IN endpoint (`to
endpoint`), and to the host's read (`to host`). Each line has the
copies, the mean, p50 and p99 (the upper edge of the bucket), the
longest delay, then the count in each bucket in µs. `padctl host delay
reset` starts the counts again after the read. `mise run
pad:host-delay` runs it.

## The variants

| Command | What it does |
|---|---|
| `variant list` | the variants on the pad (ID, length, CRC-32), the area's use and the active variant |
| `variant get ID [FILE]` | a variant as text (ID 0 to 255), and its CBOR into a new FILE |
| `variant put ID FILE` | writes FILE (a variant record, CBOR) as the variant. The pad checks it |
| `variant delete ID` | removes the variant |
| `variant select ID` | the running profile's variant, in RAM. ID must be in the profile's list; `none`: no variant |
| `variant make FILE NAME [short=S] [macros=MFILE] [key=KEY:ACTION]... [shift=KEY:ACTION]...` | a new FILE with a variant, with no pad; `key=` and `shift=` are its key map overlay |

A variant (2026-11-11) is a named list of up to 16 macros, for
example the moves of one fighting game character. The pad keeps up to
256 variants in their own flash area. `variant put` and `variant
delete` write that area at once: `save` is not necessary, and `revert`
does not undo them. A config backup does not hold the variants yet.

A profile names its variants with `set profile SLOT variants=7,9`. The
first ID is the profile's default variant. With a list, the active
variant's macros replace the slot's macros. `favourites=9` names up to
6 variants for the menu.

A variant's key map overlay (2026-11-24): each `key=KEY:ACTION` or
`shift=KEY:ACTION` of `variant make` replaces the profile's action for
that key while the variant is active. The Fn key cannot be in it.

## The capture log

`padctl capture get [--out FILE]` reads the pad's capture log
(`GetCapture`, request 29) in parts, checks its CRC and prints it:
the header as `#` lines, then one line for each entry, `t_us dir ep
len hex` (padii-proto's `capture::Entry`). An event is `t event - -
name [args]`; an EP0 IN data stage has its length and `-`. With
`--out FILE`, the text goes to FILE and the raw log to FILE.bin; both
must be new files. `padctl capture clear` erases the log
(`ClearCapture`, request 30), and the arm marker with it. `padctl
capture arm` writes the arm marker (`ArmCapture`, request 31): the next
plug-in makes a capture in its mode. `capture get` says when the marker
waits (`CaptureData.armed`), and when a capture of this boot records
and is not saved yet (`CaptureData.recording`: its entries; the pad
saves it about 30 s after the connection). It warns when the log is of
the `xsm3` build (header byte 6). Hold L3 (the key above X) with a boot key, or
alone, at plug-in to arm a capture
(docs/m6-plan.md, "Stage 1, as built"). The test fixture
`tests/fixtures/capture.bin` is made by hand from the format, and
`capture.txt` is its text.

## The custom LED presets

A preset is a section of its own per slot (0–15): a name, a colour per
key, and the colour under a pressed key. Since round 18 a preset is
colours only: a profile or the global setting picks the effect. A preset
saved before keeps its old effect and speed (`preset get` shows them as
`old effect`): they run where an old setting names the preset.

| Command | What it does |
|---|---|
| `preset list` | the slots that hold a preset: slot, name, hash (`ListLedPresets`, a direct read) |
| `preset get SLOT` | the preset's fields, and each key of the model with its colour (or `dark`) |
| `preset put SLOT FIELD=VALUE ...` | changes the given fields, then `Apply`, `Save`, the read back (`--no-save`, `--force`). The other fields stay as they are; an empty slot starts with no name and every key dark |
| `preset clear SLOT` | `ClearLedPreset`, then `Save`. An empty slot: nothing is sent |

| Field | Values |
|---|---|
| `name` | up to 16 bytes |
| `pressed` | `#RRGGBB`, or `default` (a tint of each key's colour) |
| `effect` | only `default`: drops the old effect and speed |
| `colours` | `KEY:#RRGGBB,...`; `all:#RRGGBB` gives every key that colour; a later entry wins (`all:#202020,b1:#FF0000`); `none`: every key dark. It replaces the whole map. A key that is not named is dark |

**A key** is the board's input name, case ignored: on the S16 `left`,
`down`, `right`, `up`, `b1`–`b4`, `r1`, `r2`, `l1`, `l2`, `s1` (Select),
`s2` (Start), `l3`, `l3b`, `r3`, `up2`, `a1` (Home), `a2` (Capture) and
`turbo` (`preset get` lists the keys of the model). padii-config's errors
name keys the same way.

The key names are checked against the model from `Hello`, so a typo in
`preset put` sends only `Hello`, no config request.

**A slot in use.** The pad refuses `preset clear` while a profile or
a global LED setting names the slot: `216 NoPreset` with the field's
path (`profile[1].led_colours`). padctl shows the path and what to do:
`padctl set profile 1 led_colours=...` (or `set global led_colours=...`)
first.

```sh
padctl preset list
padctl preset put 0 name=Test colours=all:#202020,b1:#FF0000,b2:#00FF00
padctl preset put 0 pressed=#FFFFFF
padctl preset get 0
padctl preset clear 0
```

The config backup and restore are tested in padii-client (the file, the
plan) and in vpad (`tests/config_backup.rs`: the firmware's channel
code, a backup, a factory reset, a restore, the same hash; the images
and the macros).

The host tests (`cargo test -p padctl`, part of `mise run check`) run
the client on a scripted EP0 against padii-proto's golden fixtures, and
the sysfs search on a tree in a temporary directory. `tests/global.rs`
runs the config commands on a scripted pad that keeps a Global record
in RAM and flash as the firmware does: `fn_hold_ms` back to the
default, several fields, `--no-save`, values refused before sending,
a refused `Apply`, Busy and Pending, `302` with and without `--force`,
`301`, chunked reads and writes, `Revert`. `tests/leds.rs` parses the
LED values, and runs `set profile` and `preset` on a scripted pad with
profile and preset sections: the bytes sent are padii-config's golden
records (`profile-rumble-split-s16`; an older firmware's
`profile-rumble-blink-s16` is read and mapped),
`profile-colours-custom-s16`, `profile-leds-split-s16`,
`led-preset-s16`) and padii-proto's (`19-clear-led-preset`). A profile
from before round 18 is `profile-leds-s16`. The list and the "in use"
refusal are padii-proto's fixtures.

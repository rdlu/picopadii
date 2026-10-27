# padctl: the pad from the PC

A small CLI for the control channel on EP0 (design §8.10, §8.11),
through Linux usbfs, with no library. All the encoding is `pad-proto`'s.

```sh
mise run pad:hello     # padctl hello: model, firmware build, mode
mise run pad:bootsel   # padctl bootsel --wait 5: restart into BOOTSEL
mise run pad:flash     # BOOTSEL first if needed, then picotool load -v -x
cargo run -q -p padctl -- restart   # restart the pad in its boot mode
mise run pad:get       # padctl get global: the global settings, set or default
mise run pad:set fn_hold_ms=default   # padctl set global ...: change, save, read back
cargo run -q -p padctl -- save [--force]   # save the RAM config to the flash
cargo run -q -p padctl -- revert           # drop every unsaved change
```

## The global settings

`get global` reads the Global section (`GetSection(Global)`, in parts)
and prints each field with its value. A field is **set** when it
differs from the model's factory default, which is what a save keeps in
the flash (the sparse record, round 9); otherwise it says `default`.
The pad sends the full record, so "set" is computed on the PC with
pad-config, not read from the pad.

`set global FIELD=VALUE ...` changes these fields:

| Field | Values |
|---|---|
| `fn_hold_ms` | 500–10000 (default 3000) |
| `turbo_rate` | 2–30 presses per second (default 10) |
| `led_brightness` | 0–100 percent (default 37) |
| `default_mode` | `xinput`, `hid`, `keyboard`, `switch` (not `learn`: it has no channel). Takes effect at the next plug-in |
| `default_profile` | slot 0–15 (0-based) |
| `theme` | a theme ID (`modern-b`); an ID this build does not have means the default theme |
| `inverted_bar`, `keep_layer_open` | `true`/`false` (`on`/`off`, `yes`/`no`, `1`/`0`) |
| `zen_tap` | `true`/`false` (default `true`): a Fn tap alone cycles the zen mode (with the profile's tap `turbo`) |
| `sidebar` | `text`, `icons` |

`VALUE` `default` clears a field: the record goes out with it unset, the
pad lays it over the factory defaults, so the firmware's default runs and
a save no longer stores the field. The other global fields (`quick`,
`boot_keys`, `leds`, `led_fallback`) are shown and written back as read.

The steps (`src/global.rs`, `src/client.rs`):

1. The edits parse before padctl looks for the pad: a typo sends nothing.
2. `GetSection(Global)` and its `config_gen`.
3. The edits on that record, then pad-config's `GlobalRecord::resolve`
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
(`serial`) starting with `PADP` (pad-proto's `SERIAL_MARK`; a real 360
pad has its own serial). A device without it gets no request at all.
Then `Hello`
must answer with the magic `PADP` and major 2; a device that stalls the
request or answers otherwise is reported and left alone.

**The kernel driver stays bound.** padctl only sends vendor requests to
the device on EP0. usbfs passes those without claiming any interface
(`check_ctrlrecip()` in `drivers/usb/core/devio.c`), so xpad or usbhid
keeps interface 0, and no driver is detached.

**Access.** The usbfs node (`/dev/bus/usb/BBB/DDD`) must be writable.
The owner's `70-gamepadii.rules` covers `045e:028e` and `2e8a:0003` with
`uaccess`. `1209:0001`, `1209:0002`, `0f0d:0092` and `1209:0004` are not
covered: padctl prints the `pkexec setfacl` line for the node.

**The restart flow** (`src/client.rs`): `Hello` for a session token, a
Submit of `Restart { into }` with that token and a random seq, then
Collect until the reply. `Restart` needs no confirm token. The pad
restarts once the reply is collected, so a failed Collect after the
Submit only means "look for the new device"; `bootsel` waits for
`2e8a:0003`.

The host tests (`cargo test -p padctl`, part of `mise run check`) run
the client on a scripted EP0 against pad-proto's golden fixtures, and
the sysfs search on a tree in a temporary directory. `tests/global.rs`
runs the config commands on a scripted pad that keeps a Global record
in RAM and flash as the firmware does: `fn_hold_ms` back to the
default, several fields, `--no-save`, values refused before sending,
a refused `Apply`, Busy and Pending, `302` with and without `--force`,
`301`, chunked reads and writes, `Revert`.

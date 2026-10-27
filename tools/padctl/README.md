# padctl: the pad from the PC

A small CLI for the control channel on EP0 (design §8.10, §8.11),
through Linux usbfs, with no library. All the encoding is `pad-proto`'s.

```sh
mise run pad:hello     # padctl hello: model, firmware build, mode
mise run pad:bootsel   # padctl bootsel --wait 5: restart into BOOTSEL
mise run pad:flash     # BOOTSEL first if needed, then picotool load -v -x
cargo run -q -p padctl -- restart   # restart the pad in its boot mode
```

It works on a pad that runs this firmware in XInput (`045e:028e`), HID
(`1209:0001`), keyboard (`1209:0002`) or Switch (`0f0d:0092`) mode, and
the config identity (`1209:0004`, M4). Learn mode (`1209:0003`) has no
channel: hold the boot button instead.

**What it leaves alone.** VID:PID does not prove the pad: XInput and
Switch borrow real products' IDs, and the GP2040-CE fork uses some of
ours. In the PC identities padctl first looks in sysfs for the vendor
interface (class `ff`, subclass `70`, the string "pad-proto control
channel"); a device without it gets no request at all. Then `Hello`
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
the sysfs search on a tree in a temporary directory.

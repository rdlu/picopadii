# vpad: the virtual pad

`vpad` presents a `padii-identity` identity to this PC as a real USB
device. It uses two Linux modules: `dummy_hcd` (a USB host and device
controller in software, connected to each other) and `raw_gadget` (a
USB device written in user space, through `/dev/raw-gadget`). The real
host driver binds to the device (xpad for XInput), so a test can read
the result through evdev with no board. This is layer 2 of the tests in
[docs/process.md](../../docs/process.md).

The identities: `xinput` (045e:028e, through xpad), `hid` (the HID
gamepad, 1209:0001), `keyboard` (1209:0002, the default keymap), `hori`
(the Switch pad, 0f0d:0092) and `learn` (button *n* is GPIO *n*,
1209:0003), these four through hid-generic; and `switch-pro` (the
Switch Pro Controller, 057e:2009) through hid-nintendo, which does the
USB handshake of a real Pro Controller first. `switch-pro` has its
state machine on both endpoints, as the firmware has
(`padii_identity::switch_pro`). `ps3` (a DualShock 3, 054c:0268) goes
through hid-sony, which reads the feature reports 0xF2 and 0xF5 before
it takes the pad; EP0 answers them from `padii_identity::ps3::Features`. `xinput-plus` (XInput++, 1209:0005) is
the gamepad interface of `xinput` and the vendor interface; xpad binds
its interface 0 (xpad matches vendor 1209 with class ff/5d/01).

`hid`, `keyboard` and `xinput-plus` have the control channel's vendor
interface (M2 part C, M4), as the firmware builds them, and `vpad` runs the firmware's own
channel code behind it (`src/channel/`, through `pad-rp-host-tests`),
on a RAM store that starts empty each run. EP0 answers the channel's
requests in every identity but `learn`, the BOS, and (`hid`, `keyboard`,
`xinput-plus`) the MS OS 2.0 set. `xinput` has the four interfaces of a wired 360 pad
only (Windows refused a fifth: Code 10, 2026-10-27): its channel is EP0
only, and its serial number is the passive mark `PADP`
(`padii_proto::usb::SERIAL_MARK`). The `channel_xinput` test checks that
(four interfaces, xpad on interface 0, the serial, `Hello`, `Status` and
`ListProfiles` on EP0); `channel_hid` checks the vendor interface;
`channel_xinput_plus` checks XInput++: xpad on interface 0 only, no
driver on interface 1, the channel, then a press through xpad.
`config_backup` needs no kernel module: it runs padii-client's config
backup and restore against the same channel code in the process
(`Channel` behind an `Ep0`): a backup, a factory reset, a restore, the
same config hash; another model, unsaved changes, two batches, and a
restore cut off halfway.

## Set up (each boot)

Load the modules. This needs root:

```sh
pkexec modprobe dummy_hcd
pkexec modprobe raw_gadget
```

The pad must run at full speed (12 Mb/s), as the RP2040 does. `vpad`
asks `raw_gadget` for full speed, and `dummy_hcd` connects the gadget at
that speed even when its root hub is high speed. The test checks the
`speed` file in sysfs. To make the whole bus USB 1.1, load
`dummy_hcd is_high_speed=0` instead.

Give your user access to `/dev/raw-gadget`. For this boot only:

```sh
pkexec setfacl -m u:$USER:rw /dev/raw-gadget
```

Or for all boots, a udev rule
(`/etc/udev/rules.d/70-raw-gadget.rules`):

```
KERNEL=="raw-gadget", SUBSYSTEM=="misc", TAG+="uaccess"
```

then `pkexec udevadm control --reload` and load the module again.
`uaccess` gives access to the user at the local seat.

The evdev node of the virtual pad is a joystick, so systemd's
`uaccess` rules usually give the seat user read access already. If the
test cannot open `/dev/input/eventN`, add a rule for the dummy bus:

```
SUBSYSTEM=="input", KERNEL=="event*", DEVPATH=="*dummy_hcd*", TAG+="uaccess"
```

The channel tests talk to the pad through usbfs (`/dev/bus/usb/...`, as
libusb does). A rule for the devices on the dummy bus
(`/etc/udev/rules.d/71-vpad-input.rules` holds the evdev one; this line
can go next to it):

```
SUBSYSTEM=="usb", ENV{DEVTYPE}=="usb_device", DEVPATH=="*dummy_hcd*", TAG+="uaccess"
```

Without it the channel tests check the interfaces in sysfs, say `SKIP
the channel part` and pass.

`vpad` touches only the dummy UDC (`dummy_udc.0`). It does not touch
real USB devices.

## Run

```sh
cargo run -p vpad -- xinput                 # states from stdin
cargo run -p vpad -- xinput --script 'south@100ms,none@50ms,dpad-up+east@200ms'
cargo run -p vpad -- xinput --script 'start@1s' --once -v
cargo run -p vpad -- hid --script 'dpad-up+south@2s' --once
```

The keyboard identity types into the desktop like a real keyboard:
`vpad keyboard` with `start` sends Enter to the focused window.

A state is a `+` list of names. `none` releases all. Three kinds of
names:

- **USB buttons**: `south east west north tl tr tl2 tr2 select start
  thumbl thumbr mode misc1 dpad-up dpad-down dpad-left dpad-right`, or
  the aliases `a b x y lb rb lt rt back l3 r3 guide` (Xbox X is West,
  Xbox Y is North). They go into the report as they are.
- **The pad's own keys**: `key-` and the S16's key name: `key-left
  key-down key-right key-up key-up2 key-b1 key-b2 key-b3 key-b4 key-l1
  key-r1 key-l2 key-r2 key-s1 key-s2 key-a1 key-a2 key-l3 key-r3
  key-l3b key-turbo`, and `key-fn` for the Fn key (the S16's `turbo`).
  vpad holds the key's pin and runs the firmware's input pass on it, as
  the pad does: the debounce, the Fn key and its layers, the pin map,
  SOCD, turbo. `l3` is the USB button; `key-l3` is the pad's L3 key,
  which the pin map makes a button.
- **Pins**: `gpio0` to `gpio47`. The `learn` identity sends the pins,
  not buttons. On the other identities a pin is the key on that GPIO
  (`gpio6` is `key-b1`).

On stdin, each line holds its state until the next line; `quit` or end
of input stops the pad. A script step `state@time` holds the state for
the time (`100ms`, `2s`). The script starts after the host configures
the pad and `--delay` (1 s by default), and releases all at the end.

A test script can drive stdin from a bash `coproc`. Bash closes a
coproc's descriptors in subshells, so a pipe that writes key lines to
vpad must use a copy of the descriptor (from the gamepadii tests):

```sh
coproc VP { cargo run -q -p vpad -- xinput-plus; }
exec {FD}>&"${VP[1]}"          # a copy that subshells keep
printf '%s\n' key-fn+key-s2 none | while read -r l; do echo "$l" >&"$FD"; sleep 0.1; done
```

### The Fn key's layers and the quick functions

The pad's keys run the firmware's own layer code (`src/pad.rs`): the
Fn key's layers, the menu, the quick functions and the shift layer
change vpad's RAM config, and the channel pushes the same events as the
pad. The input events of the keys come first, then the config events
(`SystemLayer`, `ConfigChanged`, `ProfileChanged`, ...). With a new pad's
settings, Left in the quick settings layer cycles SOCD:

```sh
# Fn + Start opens the quick settings; Left cycles SOCD; Home closes.
cargo run -p vpad -- xinput-plus --script \
  'key-fn+key-s2@100ms,none@100ms,key-left@100ms,none@100ms,key-a1@100ms,none@1s'
```

A host on the channel gets `SystemLayer(true)`, `ConfigChanged(gen)`
(the new `config_gen`), then `SystemLayer(false)`, with the key edges
before each. The change is in RAM only, as on the pad: `Status` shows
it unsaved, and A2 (`key-a2`) in the layer saves it. Other examples:

- `key-fn@50ms,key-fn+key-b1@100ms,none@100ms`: Fn + B1 toggles B1's
  turbo (the shift layer), `ConfigChanged` with no `SystemLayer`.
- `key-fn@3500ms,none@100ms`: Fn held for the hold time
  (`fn_hold_ms`, 3 s by default) opens the menu.
- `key-fn@100ms,none@100ms`: a Fn tap cycles the zen state (no OLED
  here, so nothing shows).

The times are the firmware's: hold a key for at least the debounce
window (a few ms) and release it between two presses. A press in a
layer counts only after the key that opened it was released.

Two vpads at the same time are two pads only with different board IDs.
Load `dummy_hcd` with `num=2`, then give each vpad its own UDC and
`--board-uid` (16 hex digits, as `padctl hello` shows the `uid`):

```sh
cargo run -p vpad -- xinput-plus --udc-device dummy_udc.0 --board-uid 7670616400000001
cargo run -p vpad -- xinput-plus --udc-device dummy_udc.1 --board-uid 7670616400000002
```

The option sets the board ID in `Hello` and the Switch Pro's Bluetooth
address. Without it, `Hello` has `7670616400000001` (`vpad` and 1) and
the address comes from `vpad-uid`, as before.

Look at the result with `evtest` (the device is "Microsoft X-Box 360
pad" on the dummy bus). `vpad` logs the output reports from the host:
xpad sends the player LED when it binds, and rumble when a game asks
for it.

## Test

```sh
mise run vpad-test        # all of them, or one:
cargo test -p vpad --test xpad -- --nocapture
```

Each identity has its own test file (`xpad`, `hid_gamepad`, `keyboard`,
`hori`, `switch_pro`, `ps3`, `learn`, and `channel_xinput`, `channel_hid`,
`channel_xinput_plus` for the control channel): cargo runs test binaries one at a time, so only one virtual pad
is on the dummy UDC at once.

The channel tests (M2 part C) start `vpad xinput` and `vpad hid` and
check that the kernel driver (xpad, usbhid) binds only its own
interfaces. `channel_hid` checks that no driver takes the vendor
interface (class `ff/70/02`); with usbfs access it then reads the BOS
and the MS OS 2.0 set, sends `Hello` and `Status` on EP0, claims the
vendor interface, and on its interrupt endpoints sends `Hello`, reads
`GetSection(Model)` in parts, and writes a profile to slot 2 with
`Begin`, `Put`, `Apply` and `Save`; `ListProfiles` on EP0 then shows
it. `channel_xinput` checks the four interfaces and the serial mark in
sysfs; with usbfs access, that the MS OS 2.0 request stalls and that
`Hello` (without the vendor interface capability), `Status` and
`ListProfiles` answer on EP0.

The keyboard test presses keys only when it can open the evdev node and
grab it (`EVIOCGRAB`), so nothing reaches the desktop. Keyboard nodes are
not given to the seat user by default: without the dummy_hcd rule above,
the test checks hid-generic and the declared keys in sysfs, says `SKIP`
for the presses and passes.

The learn test checks all 48 pins through evdev, then reads the
masks through hidraw with the learn wizard's own reader
(`padii_learn::hidraw`). hidraw nodes are root-only unless a rule opens
them: without access it says `SKIP the hidraw part` with the `setfacl`
line, and passes. For good, a udev rule
(`KERNEL=="hidraw*", ATTRS{idVendor}=="1209", ATTRS{idProduct}=="0003", TAG+="uaccess"`).

The xpad test starts `vpad xinput`, waits for the new 045e:028e evdev node on
`dummy_hcd`, checks full speed, presses each input in turn and checks
the evdev events. Without `/dev/raw-gadget` it prints `SKIP` and passes,
so `cargo test` stays green on machines without the modules.

The expectations are those of xpad for 045e:028e with the default module
parameters. Xbox X reads as `BTN_X` (0x133) and Xbox Y as `BTN_Y`
(0x134); the kernel header also calls these codes `BTN_NORTH` and
`BTN_WEST`. If xpad has `dpad_to_buttons` or `triggers_to_buttons` set,
the D-pad and trigger cases fail. A program that grabs the device (for
example Steam) can also hide the events.

## Differences from a real pad

- The endpoints keep their addresses on `dummy_hcd` (its `ep-a`...
  `ep-m` endpoints take any number). On another UDC an endpoint can move;
  `vpad` then logs it and patches the configuration descriptor, but not
  the addresses inside the XInput class descriptor.
- xpad's vendor request (`0xC1 0x01 0x0100`) gets the XInput input
  capabilities, as from the firmware (`padii_identity::xinput::capabilities`).
  A first-party wired pad stalls it.
- `vpad` sends a report each time the host polls, not only on change.
- The channel: a refused `Submit` on EP0 is logged, not stalled
  (`raw_gadget` acks the status stage with the data). A request that
  restarts the pad (`SetMode`, `Restart`) is answered and logged; the
  virtual pad does not restart. After a `FactoryReset` the config boots
  again from the empty store, but the device stays on the bus: the
  session stays (the pad's re-enumeration drops it).
- The pad's keys: one thread does the work of both cores, a pass each
  millisecond (the pad scans each 50 µs). The input events of a pass go
  into the ring in that pass, so their `queued_us` is 0. The USB buttons
  by name are not keys: they make no input events and pass no layer.
  `InputState` shows the keys held and the buttons that the host gets.
- No OLED and no LEDs: a banner (`SOCD / last wins`) is a log line. A
  restart in another mode (the mode picker, the menu), BOOTSEL and the
  BOOTSEL hotkey (S1 + S2 + A1 held 2 s) are logged, not done. Keys held
  at the start are not held back as after a restart on the pad.
- For the HID identities, EP0 answers the HID and report descriptors and
  acks SET_IDLE, SET_PROTOCOL and SET_REPORT (the keyboard LEDs, logged);
  GET_REPORT stalls.

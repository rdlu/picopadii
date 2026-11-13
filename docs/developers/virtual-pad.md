---
title: "The virtual pad"
description: "vpad: the USB identities and the control channel on the Linux PC with no pad, through dummy_hcd and raw_gadget and the kernel's own drivers."
keywords: [vpad, virtual pad, dummy_hcd, raw_gadget, host:vpad, vpad-test, xpad, hid-nintendo, hid-generic, hidraw, usbfs, udev]
weight: 2
---

The virtual pad (`vpad`) is a USB pad made of software. It shows a USB
identity of the firmware to the Linux PC as a real USB device. The
kernel's own drivers (xpad, hid-generic, hid-nintendo) bind to it, and a
test reads the result through evdev, hidraw or usbfs. You need no pad
and no flash.

It is the second layer of the tests in [How we work](../process.md):
after the host tests, before a hardware round.

## What it covers

| Identity | USB ID | Driver | Test |
|---|---|---|---|
| `xinput` | `045e:028e` | xpad | `xpad`, `channel_xinput` |
| `xinput-plus` (XInput++) | `1209:0005` | xpad on interface 0 | `channel_xinput_plus` |
| `hid` | `1209:0001` | hid-generic | `hid_gamepad`, `channel_hid` |
| `keyboard` | `1209:0002` | hid-generic | `keyboard` |
| `hori` | `0f0d:0092` | hid-generic | `hori` |
| `switch-pro` | `057e:2009` | hid-nintendo | `switch_pro` |
| `learn` | `1209:0003` | hid-generic, hidraw | `learn` |

vpad runs the firmware's own code, not a copy:

- the identities of `padii-identity`, with the same descriptors;
- the control channel (`pad-rp/src/channel/`, through
  `pad-rp-host-tests`), on a RAM store that is empty at each start;
- the input pass on the pad's keys (`key-b1`, `key-fn`): the debounce,
  the Fn key and its layers, the menu, the pin map, SOCD and turbo.

What it does not cover: the OLED, the LEDs, the flash, a restart, the
timing of the real pad, and the consoles. The list of differences is in
[`tools/vpad/README.md`](../../tools/vpad/README.md), "Differences from
a real pad". A console test is a hardware round.

## 1. The kernel modules (at each boot)

vpad uses two Linux modules:

- `dummy_hcd`: a USB host controller and a device controller in
  software, connected to each other;
- `raw_gadget`: a USB device in user space, through `/dev/raw-gadget`.

```sh
mise run host:vpad
```

The task loads `dummy_hcd`, `raw_gadget`, `hid_nintendo` and `xpad`
with `pkexec`, and gives your user read and write access to
`/dev/raw-gadget`. A reboot removes the modules and the access. Do the
step again after each boot.

The task loads `hid_nintendo` and `xpad` too. After a reboot, udev loads
a driver only when its first device appears, and hid-generic takes that
device first.

> [!WARNING]
> A `blacklist hid_nintendo` line in `/etc/modprobe.d/` stops the
> module. Then hid-nintendo never binds, and the `switch_pro` test
> fails: "no 057e:2009 pad node on dummy_hcd within 20 s". Remove the
> blacklist, or rename its file, before you run `vpad-test`.

The RP2040 is a full-speed device (12 Mb/s). vpad asks for full speed,
and `dummy_hcd` connects the gadget at that speed. The `xpad` test
checks it.

## 2. The udev rules (once)

The evdev node of a gamepad is usually open to the user at the seat.
The other nodes are not. Without access, a test says `SKIP` for that
part and passes. For the full tests, add these rules:

```text
# /etc/udev/rules.d/70-raw-gadget.rules: /dev/raw-gadget at each boot
KERNEL=="raw-gadget", SUBSYSTEM=="misc", TAG+="uaccess"

# /etc/udev/rules.d/71-vpad-input.rules: the evdev nodes and usbfs on the dummy bus
SUBSYSTEM=="input", KERNEL=="event*", DEVPATH=="*dummy_hcd*", TAG+="uaccess"
SUBSYSTEM=="usb", ENV{DEVTYPE}=="usb_device", DEVPATH=="*dummy_hcd*", TAG+="uaccess"

# the learn identity's hidraw node
KERNEL=="hidraw*", ATTRS{idVendor}=="1209", ATTRS{idProduct}=="0003", TAG+="uaccess"
```

Then reload the rules (`pkexec udevadm control --reload`) and load the
modules again.

| Without | The test |
|---|---|
| `/dev/raw-gadget` | every test says `SKIP` and passes |
| usbfs on the dummy bus | the channel tests check sysfs only (`SKIP the channel part`) |
| the evdev rule | the keyboard test checks sysfs only, with no key presses |
| hidraw for `1209:0003` | the learn test checks evdev only (`SKIP the hidraw part`) |

vpad touches only the dummy device controller (`dummy_udc.0`). It does
not touch a real USB device.

## 3. Run the tests

```sh
mise run vpad-test
```

The task runs each test file of `tools/vpad/tests/` in turn: `xpad`,
`hid_gamepad`, `keyboard`, `hori`, `switch_pro`, `learn`,
`channel_xinput`, `channel_hid` and `channel_xinput_plus`. Only one
virtual pad is on the dummy bus at a time. One test:

```sh
cargo test -p vpad --test xpad -- --nocapture
```

The `config_backup` test needs no kernel module. It runs padii-client's
config backup and restore against the channel code in the process. The
host tests run it (`cargo test --workspace`).

> [!NOTE]
> The `xpad` test expects xpad's default module parameters. With
> `dpad_to_buttons` or `triggers_to_buttons` set, the D-pad and trigger
> cases fail. A program that grabs the device, for example Steam, can
> also hide the events.

## 4. Run vpad by hand

```sh
cargo run -p vpad -- xinput                     # one state on each line of stdin
cargo run -p vpad -- xinput --script 'south@100ms,none@50ms,dpad-up+east@200ms'
cargo run -p vpad -- xinput-plus --script 'key-fn+key-s2@100ms,none@100ms,key-left@100ms,none@100ms,key-a1@100ms,none@1s'
```

A state is a `+` list of names. `none` releases all. There are three
kinds of names:

- **USB buttons:** `south`, `east`, `start`, `dpad-up` and the other
  buttons, or their Xbox names (`a`, `b`, `lb`, `guide`). They go into
  the report as they are.
- **The pad's keys:** `key-` and the key name (`key-b1`, `key-s2`,
  `key-fn`). vpad presses the key's pin and runs the firmware's input
  pass on it.
- **Pins:** `gpio0` to `gpio47`.

A script step `state@time` holds the state for that time. Look at the
result with `evtest`. The keyboard identity types into the desktop, as a
real keyboard does.

A test script can drive vpad's stdin from a bash `coproc`; the gamepadii
tests do this. Two virtual pads at the same time need `dummy_hcd
num=2`, and `--udc-device` and `--board-uid` on each vpad.

All the options and names are in
[`tools/vpad/README.md`](../../tools/vpad/README.md).

More: [How we work](../process.md) (the test layers),
[design §10.8](../design/rust-stack.md) (tooling and tests),
[design §8](../design/control-channel.md) (the control channel).

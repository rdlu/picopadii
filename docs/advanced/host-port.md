---
title: "The host port"
weight: 7
description: "The S16's host port with padctl: the host-port build, padctl host and its lines, the relay delay (to endpoint, to host, replaced), and a capture through the proxy, which holds private pairing data."
keywords: [host port, host-port build, padctl host, padctl host delay, relay delay, to endpoint, to host, replaced, capture proxy, proxy boot, L3, capture get, added, relay, merge]
---

This page is for power users. It tells you how to read the host port
with `padctl`, how to measure the relay's delay, and how to log a
console and a controller through the pad. For the added controller and
the relay themselves, read the guide first:
[an added controller](../guide/added-controller.md).

## The host-port build

The host port works only in the **host-port build** of the firmware. The
normal build has no host port: `padctl host` says `no host port`, and the
menu has no Controller entry.

```sh
mise run uf2:host-port
```

This makes `pad-rp/target/uf2/pad-rp-rp2040-m1-host-port.uf2` (RP2040
only). Copy it in BOOTSEL, or use `mise run pad:flash
pad-rp/target/uf2/pad-rp-rp2040-m1-host-port.uf2`. The settings stay.
`mise run uf2` also builds it, with the other test builds.

What is different in this build:

- The chip runs at 132 MHz (the normal build: 125 MHz).
- One task on core 1 owns the host port (GPIO 23 and 24, on PIO0).
- The global `added` starts and stops the port. With `off` the port is
  off and costs nothing on core 1. `merge` or `relay` starts it with no
  restart. A change back to `off` restarts the pad in the same mode
  (from a relay boot: in the mode before the relay).
- About 63 KB more flash and 5 KB more RAM.

The host port goes into the normal build when its last gate, the soak,
passes. Gates 1 to 4 (core 0's latency, core 1's time, no cost with an
empty port, the way off) passed on 2026-11-12
([M6 rounds](../m6-rounds.md#the-host-port-gates-round-to-do)).

## The setting `added`

| Value | What the pad does |
|---|---|
| `off` (default) | The host port is off. No device is read. |
| `merge` | The port runs. The controller's buttons, sticks, gyro and rumble join the pad's own keys, in the pad's own mode. The profile's `added_*` fields set what joins. |
| `relay` | The pad restarts as a Switch Pro Controller for that boot and sends a copy of each report of the controller. `off` again goes back to the mode before. |

```sh
padctl set global added=relay            # saved: each plug-in starts the relay
padctl set global --no-save added=relay  # RAM only: until the next plug-out
padctl get global                        # shows added
```

The restart comes when the channel is quiet: 300 ms with no request, at
most 2 s after the change. A build with no host port keeps the field and
ignores it. Field details: [FIELDS.md](../../crates/padii-config/FIELDS.md).

### The merge's profile fields

Each profile has five fields for the merge (2026-11-13). They count
only while `added` is `merge`.

| Field | Values | Not set |
|---|---|---|
| `added_buttons` | `true`, `false`: the controller's buttons and D-pad join the keys | `true` |
| `added_sticks` | `off`, `on`, `swap` (the left stick goes to the right and back) | `on` |
| `added_dead_zone` | 0 to 50 (%): a stick inside it leaves the pad's own stick | `10` |
| `added_gyro` | `true`, `false`: the motion in the Switch Pro mode | `true` |
| `added_rumble` | `true`, `false`: the game's rumble goes to the controller | `true` |

```sh
padctl set profile 1 added_sticks=swap added_dead_zone=15
padctl get profile 1                     # shows the five fields
```

The buttons go by position: the controller's B is the pad's south
button, A east, Y west, X north. A press on either counts, and the SOCD
runs after. No macro plays while `added` is `merge`. A boot that
captures does not merge.

## padctl host

`padctl host` (or `mise run pad:host`) reads what the pad saw on its host
port since the boot. It only reads.

| Part | What it shows |
|---|---|
| `attached`, `attaches` | A device on the port now; the attaches, the enumerations, the failures, the retries and the detaches. |
| `last error` | Why the last enumeration or poll failed (`timeout`, `stall`, `bad-packet`, …). |
| `longest gap`, `core 1 wait` | The timing of the host port and of core 1. A gap over 3 ms with a device can let it suspend. |
| `the device`, `input`, `reports` | The last device (its `VID:PID`, class, speed), the endpoint that the pad polls, the reports and the last one in hex. |
| `log` | The last 8 events with the pad's time. |
| `switch host:` | For a Switch Pro device (`057e:2009`): the handshake's state, the product, the firmware, the stick calibration, the report rate, the last input and the rumble. |
| `added`, `relay` | The setting; whether the relay runs; `fresh: copies` or `not fresh: neutral reports`; the age of the last report; the copies, the neutral reports and the rumble from the host. |
| `relay delay` | The delay of each copy (below). |

The states of the handshake that you see most:

| State | What it means |
|---|---|
| `streaming` | The controller sends its full reports. |
| `waiting` | The device does not answer the first commands yet. The pad tries again each 1 s. The screen says `Wait for link` (an Adapter 2 with no link) or `Press a button` (a sleeping controller). |
| `stopped` | The handshake stopped, with the reason and the step. The screen shows `Pad!`. Connect the device again. |

`padctl host --watch [SECONDS]` reads the record each 200 ms and prints
only the changes. The full list of lines and the commands for
developers (`host send`, `host control`, `host rumble`, `host
handshake`) are in
[padctl's README](../../tools/padctl/README.md#the-host-port).

## The relay delay

`padctl host delay` (or `mise run pad:host-delay`) shows how long each
copy of the controller's report waits in the pad. `padctl host delay
reset` starts the counts again.

The output has this form (the bucket counts left out):

```text
relay delay (the last 60.0 s):
  to endpoint  N copies, mean N µs, p50 <= N µs, p99 <= N µs, max N µs
               µs 0-250:N 250-500:N 500-1000:N … 16000+:N
  to host      N copies, mean N µs, p50 <= N µs, p99 <= N µs, max N µs
               µs 0-250:N 250-500:N 500-1000:N … 16000+:N
  replaced     N copies (a newer copy took their place before the host read)
```

| Line | What it measures |
|---|---|
| `to endpoint` | From the report's arrival on the host port to the pad's IN endpoint. It is short when the IN buffer is free. |
| `to host` | From the arrival to the read of the console or the PC. It adds the wait for the host's next read: the pad's Switch Pro endpoint is read each 8 ms, so 0 to 8 ms, about 4 ms in the mean. |
| `replaced` | The copies that a newer copy replaced in the IN buffer before the host read them ("latest wins"). The host always reads the newest report. |

Each line has the copies, the mean, p50 and p99 (the upper edge of the
bucket), the longest, and the count in each bucket. The bucket edges
are 250, 500, 1000, 2000, 4000, 8000 and 16000 µs.

What to expect, from the gates round on a Linux PC (2026-11-12):

| Controller | Copies a second | To endpoint, mean | To host, mean and max | Replaced |
|---|---|---|---|---|
| The 8BitDo Pro 3 receiver | 83 | 0.25 ms | 4.1 to 4.5 ms, 8.4 ms | 0: it sends slower than the host reads |
| The 8BitDo USB Adapter 2, a Pro over Bluetooth | 195 | 0.18 ms | 2.5 ms, 8.3 ms | many: it sends faster than the host reads |

The controller's own delay (its radio link, its report period) comes on
top. The pad does not see it.

## A capture through the proxy

The pad can sit between a Switch and a Switch Pro device on its host
port, pass each report between the two, and log both sides on one
clock. This is the **proxy boot**. It is for developers who study what a
real Switch sends to a controller.

{{< callout type="warning" >}}
**A proxy log is private.** It holds the controller's Bluetooth address
and the console's address (the Switch sends it in its pairing data).
Keep the files out of a repository and out of a public report. `padctl
capture get` prints `keep it private` for a proxy log.
{{< /callout >}}

### Arm it

All three are necessary:

1. The host-port build.
2. `added` at `relay`, **saved** (`padctl set global added=relay`). Then
   the plug-in is a Switch Pro.
3. A capture armed at that plug-in: hold <kbd>L3</kbd> (the key above
   X, B3, not <kbd>L3b</kbd>) while you connect the pad. Or arm the next
   plug-in with `padctl capture arm` or the menu's **Maintenance** →
   **Capture**.

A relay boot with no capture is the normal relay. A capture with `added`
at `off` logs the S16 alone
([a capture of the USB host](../guide/boot-keys.md#a-capture-of-the-usb-host)).

### Make the log

{{% steps %}}

### Connect the device and the pad

Connect the device to the pad's host port. Hold <kbd>L3</kbd> and
connect the pad to the Switch. The relay screen shows `REC` and a count
under the live view.

### Wait for the device

The pad comes on the Switch's bus only when its host port has a
configured device, at most 10 s after the boot. A detach on the host
port (for example the Adapter 2 at a sync) takes the pad off the bus
too. The pad comes back with the device, and the Switch runs a new
handshake.

### Play

The log stops 30 s after the Switch's last configuration of the pad, or
when it is full (32 KB). The screen shows `REC saved` and the count.
Rumble reports fill the log fast: the start of the log is the useful
part.

### Read it on the PC

Connect the pad to the PC with no key, then:

```sh
padctl capture get --out proxy.txt
```

{{% /steps %}}

`--out FILE` writes the text to FILE and the raw log to `FILE.bin`; both
must be new files. Each line is `t_us dir ep len hex`. The lines of the
host port start with `h-`: `h-setup`, `h-out`, `h-in`, `h-event`. The
other lines are the Switch's side. A new capture erases the last one;
`padctl capture clear` erases it now.

What the proxy does itself, as the RP2040 is not a hub: it enumerates
the device first in a Switch 1's order, it gives the Switch the S16's
own Pro Controller descriptors, and it reads the device's strings
itself. It does not pass EP0 requests on.

What was tested (2026-11-12, a Switch 1 in its dock): the 8BitDo USB
Adapter 2 with a Pro over Bluetooth, two syncs in one capture. The
proxy with a Switch Pro Controller on a cable was not done: on the
dock, the S16 went off when that controller came on. The format of the
log is in
[configuration §7.2.3](../design/configuration.md#723-the-capture-log-2026-11-11).

More: [rust stack §10.3.3, the relay](../design/rust-stack.md#1033-the-relay-m6-part-3-step-2a-2026-11-08),
[§10.3.5, the code in RAM](../design/rust-stack.md#1035-the-xip-cache-and-the-code-in-ram-2026-11-12),
[the M6 plan, part 3](../m6-plan.md#part-3-an-added-controller-step-1-built-2026-11-07).

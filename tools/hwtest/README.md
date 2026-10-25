# hwtest

Guides one hardware round with the pad plugged into a Linux PC, and
writes a Markdown report for the manager. See [how we work](../../docs/process.md).

```sh
tools/hwtest/hwtest.py --label picopadii-m0 \
    --fixture crates/pad-identity/tests/fixtures/xinput-s16-gp2040.bin
```

Steps:

1. **Find the pad** in `/sys/bus/usb/devices` by its USB ID (XInput
   `045e:028e`, picopadii `1209:0001`..`0004`, GP2040-CE `10c4:82c0`,
   `0f0d:0092`, `cafe:*`). Use `--device 3-1` if more than one is found.
2. **Descriptors** from sysfs, parsed; with `--fixture`, compared byte
   for byte, with a hex diff of the first mismatches.
3. **Key walk**: asks for the 20 S16 keys in turn (`pad-rp/src/board.rs`)
   and reads evdev. In XInput mode it checks the xpad events; in other
   modes it records them. Enter skips a key; `--key-timeout` (8 s).
   After a result that is not ok, it shows what xpad should give and asks:
   Enter keeps the result, `r` redoes the key, `b` goes back one key.
4. **Report rate and jitter**: usbmon on the pad's bus for `--duration`
   seconds (10) while you tap keys. The event nodes stay open during the
   capture: xpad polls the pad only while a program has them open. Per interrupt IN endpoint:
   reports/s, interval mean, p50, p99, max, gaps over 1.5 ms.
5. **Measure stats**: the vendor request `0xC0 0x4D` ('M'), 64 bytes.
   Skipped when the pad stalls it (GP2040-CE). The reply is a hex dump
   until its layout is documented (`hwlib.decode_measure`).

The report goes to `--out` (the current directory) as
`hwtest-<date>-<time>-<label>.md`. `--skip keys,usbmon` skips steps
(`descriptors`, `keys`, `usbmon`, `measure`).

## Access

The script only reads, and changes no permissions. When it has no
access, it prints the command and skips the step:

```sh
pkexec modprobe usbmon
pkexec setfacl -m u:$USER:r /dev/usbmon3          # the pad's bus
pkexec setfacl -m u:$USER:r /dev/input/eventN     # the key walk
pkexec setfacl -m u:$USER:rw /dev/bus/usb/003/013 # the measure request
```

A replug gives new device nodes, so the ACLs on `eventN` and
`/dev/bus/usb` go away.

python-evdev is optional. It only gives names to the key codes of the
keyboard modes.

## Tests

The parsers and the statistics are in `hwlib.py`, with no device access:

```sh
cd tools/hwtest && python3 -m unittest
```

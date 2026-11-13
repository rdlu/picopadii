# hwtest

Guides one hardware round with the pad plugged into a Linux PC, and
writes a Markdown report for the manager. See [how we work](../../docs/process.md).

```sh
tools/hwtest/hwtest.py --label picopadii-m0 \
    --fixture crates/padii-identity/tests/fixtures/xinput-s16-gp2040.bin
```

Steps:

1. **Find the pad** in `/sys/bus/usb/devices` by its USB ID (XInput
   `045e:028e`, picopadii `1209:0001`..`0005`, GP2040-CE `10c4:82c0`,
   `0f0d:0092`, the Switch Pro `057e:2009`, the Switch 2 Pro `057e:2069`, the PS3 (DualShock 3) `054c:0268`, `cafe:*`). Use `--device 3-1`
   if more than one is found.
2. **Descriptors** from sysfs, parsed; with `--fixture`, compared byte
   for byte, with a hex diff of the first mismatches.
3. **Key walk**: asks for the 20 S16 keys in turn (`pad-rp/src/profile.rs`)
   and reads evdev. In XInput mode it checks the xpad events; in other
   modes it records them. Enter skips a key; `--key-timeout` (8 s).
   After a result that is not ok, it shows what xpad should give and asks:
   Enter keeps the result, `r` redoes the key, `b` goes back one key.
4. **Report rate and jitter**: usbmon on the pad's bus for `--duration`
   seconds (10) while you tap keys. The event nodes stay open during the
   capture: xpad polls the pad only while a program has them open. Per
   interrupt IN endpoint: reports/s, interval mean, p50, p99, min, max,
   gaps over 1.5 ms, and the share of intervals that are a whole number
   of ms (within 0.1 ms). The pad sends only on a change, so reports/s
   and the gaps follow your tapping; the minimum and the whole-ms share
   show whether the reports follow the host's 1 ms poll.

   The reader enlarges the usbmon ring to 1200 KiB (`MON_IOCT_RING_SIZE`),
   maps it, and takes the events in batches with `MON_IOCX_MFETCH`, so it
   keeps up with a report each 1 ms. Events queued before the capture
   starts are flushed. The report gives the events usbmon dropped: with
   any, the numbers are not valid.
5. **Measure stats** (`--measure` only): right before the usbmon capture,
   the reset request `0x40 0x4D`, `wValue` 1, so the stats cover only the
   capture window (a STALL, from an older build, is noted and ignored);
   after it, the vendor request `0xC0 0x4D` ('M'), 64 bytes per page.
   Skipped when the pad stalls it (GP2040-CE). Layout version 1 is
   decoded; another version gives a hex dump of the pages
   (`hwlib.decode_measure`).

The report goes to `--out` (the current directory) as
`hwtest-<date>-<time>-<label>.md`. `--skip keys,usbmon` skips steps
(`descriptors`, `keys`, `usbmon`, `measure`).

## Access

The script changes no permissions. It writes nothing to the pad,
except the measure reset with `--measure`. When it has no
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
cd tools/hwtest && python3 -I -m unittest
```

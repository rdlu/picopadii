#!/usr/bin/env python3
"""Plays a rumble of a known strength on an evdev device (a hardware round's tool).

    rumble.py /dev/input/eventN STRONG [WEAK] [--ms 3000]

STRONG and WEAK are percent (0-100) of the heavy and the light motor.
fftest's effects 4 and 5 use fixed values (heavy 50 %, light 75 %) and
a master gain, so the "weak" one is the stronger level for the lights.
The pad's lights use the stronger of the two motors.
Linux x86_64 only: the struct sizes are for that ABI.
"""

import argparse
import fcntl
import os
import struct
import sys
import time

EV_FF = 0x15
FF_RUMBLE = 0x50
# struct ff_effect is 48 bytes on x86_64: EVIOCSFF = _IOW('E', 0x80, 48 bytes).
EVIOCSFF = 0x40304580


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("device")
    ap.add_argument("strong", type=int, help="the heavy motor, percent")
    ap.add_argument("weak", type=int, nargs="?", default=0, help="the light motor, percent")
    ap.add_argument("--ms", type=int, default=3000, help="how long, in ms")
    args = ap.parse_args()
    for v in (args.strong, args.weak):
        if not 0 <= v <= 100:
            sys.exit("rumble.py: a strength is 0 to 100")

    def mag(pct: int) -> int:
        return pct * 0xFFFF // 100

    # type, id (-1: new), direction, trigger (button, interval), replay (length, delay),
    # padding to the union at offset 16, then ff_rumble_effect (strong, weak), padded to 48.
    effect = struct.pack("<HhHHHHH2x", FF_RUMBLE, -1, 0, 0, 0, args.ms, 0)
    effect += struct.pack("<HH", mag(args.strong), mag(args.weak)).ljust(32, b"\0")
    buf = bytearray(effect)
    fd = os.open(args.device, os.O_RDWR)
    try:
        fcntl.ioctl(fd, EVIOCSFF, buf)
        effect_id = struct.unpack_from("<h", buf, 2)[0]
        # struct input_event: timeval (16 bytes), type, code, value.
        os.write(fd, struct.pack("<qqHHi", 0, 0, EV_FF, effect_id, 1))
        print(f"rumble: heavy {args.strong} %, light {args.weak} %, {args.ms} ms")
        time.sleep(args.ms / 1000 + 0.2)
    finally:
        os.close(fd)
    return 0


if __name__ == "__main__":
    sys.exit(main())

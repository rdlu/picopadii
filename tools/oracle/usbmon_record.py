#!/usr/bin/env python3
"""Record one USB bus from /dev/usbmonN into a classic pcap file.

This reads the kernel's binary usbmon interface directly, so it needs only
read access to /dev/usbmonN (for example a setfacl), not the wireshark group
that dumpcap needs. tshark can read the output file (link type 220,
USB_LINUX_MMAPPED: the 64-byte usbmon header, then the captured data).

Usage: usbmon_record.py BUS OUT.pcap [--duration SECONDS]
Stop it with SIGINT or SIGTERM, or let --duration expire.
"""

import argparse
import ctypes
import fcntl
import select
import signal
import struct
import sys
import time

HDR_LEN = 64
DATA_ALLOC = 4096
LINKTYPE_USB_LINUX_MMAPPED = 220


def _iow(magic, nr, size):
    return (1 << 30) | (size << 16) | (magic << 8) | nr


class MonGetArg(ctypes.Structure):
    _fields_ = [("hdr", ctypes.c_void_p), ("data", ctypes.c_void_p), ("alloc", ctypes.c_size_t)]


MON_IOCX_GETX = _iow(0x92, 10, ctypes.sizeof(MonGetArg))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("bus", type=int)
    ap.add_argument("out")
    ap.add_argument("--duration", type=float, default=0.0)
    args = ap.parse_args()

    stop = False

    def on_signal(*_):
        nonlocal stop
        stop = True

    signal.signal(signal.SIGINT, on_signal)
    signal.signal(signal.SIGTERM, on_signal)

    hdr = ctypes.create_string_buffer(HDR_LEN)
    data = ctypes.create_string_buffer(DATA_ALLOC)
    arg = MonGetArg(ctypes.addressof(hdr), ctypes.addressof(data), DATA_ALLOC)

    deadline = time.monotonic() + args.duration if args.duration > 0 else None
    count = 0
    with open(f"/dev/usbmon{args.bus}", "rb", buffering=0) as mon, open(args.out, "wb") as out:
        # pcap global header: magic, v2.4, tz 0, sigfigs 0, snaplen, link type.
        out.write(struct.pack("<IHHiIII", 0xA1B2C3D4, 2, 4, 0, 0, 65535, LINKTYPE_USB_LINUX_MMAPPED))
        out.flush()
        print("recording", file=sys.stderr, flush=True)
        poller = select.poll()
        poller.register(mon, select.POLLIN)
        while not stop and (deadline is None or time.monotonic() < deadline):
            if not poller.poll(100):
                continue
            try:
                fcntl.ioctl(mon, MON_IOCX_GETX, arg)
            except InterruptedError:
                continue
            raw = hdr.raw
            ts_sec, ts_usec = struct.unpack_from("<qi", raw, 16)
            len_cap = struct.unpack_from("<I", raw, 36)[0]
            n = min(len_cap, DATA_ALLOC)
            rec = raw + data.raw[:n]
            out.write(struct.pack("<IIII", ts_sec, ts_usec, len(rec), len(rec)))
            out.write(rec)
            count += 1
        out.flush()
    print(f"{count} events", file=sys.stderr)


if __name__ == "__main__":
    main()

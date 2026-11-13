#!/usr/bin/env python3
"""Read and print the crash record of the pad (docs/spike-m0.md, "Crash record").

The pad running, in any USB identity of this firmware (`IDENTITIES` in
crates/padii-proto/src/usb.rs, read at each run, so a new identity cannot be
missed): the crash record request, which also clears the record. The pad in
BOOTSEL (2e8a:0003): `picotool save -r` of the record's RAM, which leaves it
in place.

Usage: crash.py [--file record.bin]   (--file decodes a saved record)
       crash.py --ids                 (prints the identities; a gate runs it)
"""

import argparse
import ctypes
import errno
import fcntl
import getpass
import os
import re
import struct
import subprocess
import sys
import tempfile
from pathlib import Path

SYS_USB = Path("/sys/bus/usb/devices")

# pad-rp/memory-rp2040.x and padii_core::crash
RECORD_ADDR = 0x20040000
RECORD_LEN = 128
MAGIC = b"PCRA"
VERSION = 1
KINDS = {1: "panic", 2: "HardFault"}

# The USB identities of the firmware: padii_proto::usb::IDENTITIES.
USB_RS = Path(__file__).resolve().parent.parent / "crates/padii-proto/src/usb.rs"


def running_ids(source=None):
    """The (vid, pid) of each identity in `IDENTITIES`, in lowercase hex.

    Fails when the parse does not find as many entries as the array's
    length says, so a change of the Rust list's form cannot drop one.
    """
    text = USB_RS.read_text() if source is None else source
    m = re.search(r"pub const IDENTITIES: \[\(u16, u16, &str, bool\); (\d+)\] = \[(.*?)\];", text, re.S)
    if not m:
        sys.exit(f"{USB_RS}: no IDENTITIES array")
    ids = [(v.lower(), p.lower()) for v, p in re.findall(r"\(0x([0-9A-Fa-f]{4}), 0x([0-9A-Fa-f]{4}), \"", m.group(2))]
    if len(ids) != int(m.group(1)):
        sys.exit(f"{USB_RS}: IDENTITIES has {m.group(1)} entries, {len(ids)} read")
    return ids


# bmRequestType, bRequest, wValue, wIndex, wLength
CRASH_REQUEST = (0xC0, 0x4D, 0, 0x43, RECORD_LEN)


def decode(b):
    """The lines that describe a record; all zero is no record."""
    if len(b) < RECORD_LEN:
        return [f"short record: {len(b)} bytes"]
    if b[:4] != MAGIC:
        return ["no crash record"] if not any(b) else [f"no crash record (magic {b[:4].hex()})"]
    version, kind, count, length = b[4:8]
    if version != VERSION:
        return [f"crash record version {version}; this tool reads version {VERSION}"]
    pc, lr, uptime_ms = struct.unpack_from("<III", b, 8)
    message = b[20:20 + min(length, RECORD_LEN - 20)].decode("utf-8", errors="replace")
    lines = [
        f"kind:     {KINDS.get(kind, f'unknown ({kind})')}",
        f"crashes:  {count} since the record was last read (the fields are of the last one)",
        f"uptime:   {uptime_ms / 1000:.3f} s after boot",
        f"message:  {message}",
    ]
    if kind == 2:
        lines += [f"pc:       {pc:#010x}", f"lr:       {lr:#010x}",
                  "          addr2line: llvm-addr2line -e <the ELF of that build> -f -C <pc>"]
    return lines


def _ioc(direction, magic, nr, size):
    return (direction << 30) | (size << 16) | (ord(magic) << 8) | nr


class CtrlTransfer(ctypes.Structure):
    _fields_ = [("bRequestType", ctypes.c_uint8), ("bRequest", ctypes.c_uint8),
                ("wValue", ctypes.c_uint16), ("wIndex", ctypes.c_uint16),
                ("wLength", ctypes.c_uint16), ("timeout", ctypes.c_uint32),
                ("data", ctypes.c_void_p)]


USBDEVFS_CONTROL = _ioc(3, "U", 0, ctypes.sizeof(CtrlTransfer))


def find(vid, pid):
    for vid_file in sorted(SYS_USB.glob("*/idVendor")):
        dev = vid_file.parent
        try:
            if (dev / "idVendor").read_text().strip() == vid and (dev / "idProduct").read_text().strip() == pid:
                return dev
        except OSError:
            continue
    return None


def read_running(dev):
    bus, addr = int((dev / "busnum").read_text()), int((dev / "devnum").read_text())
    path = f"/dev/bus/usb/{bus:03d}/{addr:03d}"
    try:
        fd = os.open(path, os.O_RDWR)
    except PermissionError:
        sys.exit(f"no access to {path}; run:\n  pkexec setfacl -m u:{getpass.getuser()}:rw {path}")
    try:
        req_type, req, value, index, length = CRASH_REQUEST
        buf = ctypes.create_string_buffer(length)
        ctl = CtrlTransfer(req_type, req, value, index, length, 1000, ctypes.addressof(buf))
        try:
            n = fcntl.ioctl(fd, USBDEVFS_CONTROL, ctl)
        except OSError as e:
            if e.errno == errno.EPIPE:
                sys.exit("the pad stalls the crash record request: not this firmware, or an older build")
            raise
        return buf.raw[:n]
    finally:
        os.close(fd)


def read_bootsel():
    with tempfile.TemporaryDirectory() as tmp:
        out = Path(tmp) / "crash.bin"
        subprocess.run(["picotool", "save", "-r", f"{RECORD_ADDR:x}", f"{RECORD_ADDR + RECORD_LEN:x}",
                        str(out), "-t", "bin"], check=True, stdout=subprocess.DEVNULL)
        return out.read_bytes()[:RECORD_LEN]


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--file", help="decode a saved record instead of asking the pad")
    ap.add_argument("--ids", action="store_true", help="print the USB identities that the tool looks for")
    args = ap.parse_args()
    ids = running_ids()
    if args.ids:
        print(" ".join(f"{v}:{p}" for v, p in ids))
        return
    if args.file:
        record = Path(args.file).read_bytes()
    elif dev := next(filter(None, (find(vid, pid) for vid, pid in ids)), None):
        print(f"the pad is running ({dev.name}): the crash record request (it clears the record)")
        record = read_running(dev)
    elif find("2e8a", "0003"):
        print(f"the pad is in BOOTSEL: picotool save -r {RECORD_ADDR:#x} (the record stays)")
        record = read_bootsel()
    else:
        shown = ", ".join(f"{v}:{p}" for v, p in ids)
        sys.exit(f"no pad found: plug it in, running ({shown}) or in BOOTSEL (2e8a:0003)")
    for line in decode(record):
        print(line)


if __name__ == "__main__":
    main()

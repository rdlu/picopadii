#!/usr/bin/env python3
"""Check that 70-picopadii.rules lists each USB identity of the firmware.

    check-rule.py [RULE]

The identities come from padii_proto::usb::IDENTITIES, with the parse of
tools/crash.py (`running_ids`). The rule must give `uaccess` to the USB
device node of each identity and of the two boot ROMs (BOOTSEL), and to
no other ID. The check fails on a missing ID and on an extra one.
"""

import importlib.util
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
RULE = HERE / "70-picopadii.rules"
# The boot ROMs: the RP2040 (2e8a:0003) and the RP2350 (2e8a:000f).
BOOTSEL = {("2e8a", "0003"), ("2e8a", "000f")}

USB_LINE = re.compile(
    r'^SUBSYSTEM=="usb", ENV\{DEVTYPE\}=="usb_device", '
    r'ATTR\{idVendor\}=="([0-9a-f]{4})", ATTR\{idProduct\}=="([0-9a-f]{4})", TAG\+="uaccess"$'
)


def crash_module():
    """tools/crash.py as a module (python3 -I does not put tools/ on the path)."""
    spec = importlib.util.spec_from_file_location("crash", HERE.parent / "crash.py")
    if spec is None or spec.loader is None:
        sys.exit("cannot load tools/crash.py")
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def rule_ids(text):
    """The (vid, pid) of each usb_device line, and the lines that do not parse."""
    ids, bad = set(), []
    for n, line in enumerate(text.splitlines(), 1):
        line = line.strip()
        if not line.startswith('SUBSYSTEM=="usb"'):
            continue
        m = USB_LINE.match(line)
        if m:
            ids.add((m.group(1), m.group(2)))
        else:
            bad.append(f"line {n}: not one exact VID and PID: {line}")
    return ids, bad


def main():
    rule = Path(sys.argv[1]) if len(sys.argv) > 1 else RULE
    want = set(crash_module().running_ids()) | BOOTSEL
    have, bad = rule_ids(rule.read_text())
    errors = bad[:]
    errors += [f"missing: {v}:{p}" for v, p in sorted(want - have)]
    errors += [f"not an identity or a boot ROM: {v}:{p}" for v, p in sorted(have - want)]
    if errors:
        sys.exit(f"{rule}:\n  " + "\n  ".join(errors))
    print(f"{rule.name}: {len(have)} IDs, each identity and both boot ROMs")


if __name__ == "__main__":
    main()

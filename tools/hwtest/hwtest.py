#!/usr/bin/env python3
"""Guide one hardware round with the pad on this Linux PC, and write a report.

Steps (each one can be skipped with --skip):
  ids          find the pad in sysfs: IDs, strings, bus, speed (always runs)
  descriptors  the sysfs `descriptors` file, parsed; compared to --fixture
  keys         ask for each S16 key in turn, and read evdev
  usbmon       the interrupt IN reports for --duration seconds: rate, jitter
  measure      the vendor request 'M' (0xC0 0x4D); only with --measure

The script only reads. The one request that goes to the pad is the
measure control IN request. It does not load modules or change
permissions: when it needs access, it prints the command to run.

Usage: hwtest.py [--label L] [--fixture F] [--duration S] [--out DIR]
                 [--skip keys,usbmon,...] [--device 3-1] [--key-timeout S]
python-evdev is optional: it only adds code names for keyboard modes.
"""

import argparse
import ctypes
import datetime
import errno
import fcntl
import getpass
import os
import select
import struct
import sys
import termios
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import hwlib  # noqa: E402

try:
    import evdev.ecodes as _ecodes
except ImportError:
    _ecodes = None

SYS_USB = Path("/sys/bus/usb/devices")
STEPS = ("descriptors", "keys", "usbmon", "measure")
USER = getpass.getuser()


def say(msg=""):
    print(msg, flush=True)


def _ioc(direction, magic, nr, size):
    return (direction << 30) | (size << 16) | (ord(magic) << 8 if isinstance(magic, str) else magic << 8) | nr


def _ior(magic, nr, size):
    return _ioc(2, magic, nr, size)


class Report:
    """The Markdown report: one section per step."""

    def __init__(self):
        self.sections = []

    def add(self, title, lines, code=False):
        self.sections.append((title, list(lines), code))

    def render(self, head):
        out = list(head)
        for title, lines, code in self.sections:
            out += ["", f"## {title}", ""]
            out += (["```"] + lines + ["```"]) if code else lines
        return "\n".join(out) + "\n"


# --- 1. find the pad --------------------------------------------------------------

def read_attr(dev, name, default=""):
    try:
        return (dev / name).read_text(errors="replace").strip()
    except OSError:
        return default


def find_pads():
    """Returns the sysfs device dirs of the known pad IDs."""
    pads = []
    for vid_file in sorted(SYS_USB.glob("*/idVendor")):
        dev = vid_file.parent
        try:
            vid, pid = int(read_attr(dev, "idVendor"), 16), int(read_attr(dev, "idProduct"), 16)
        except ValueError:
            continue
        if hwlib.identify(vid, pid):
            pads.append(dev)
    return pads


def step_ids(dev, report):
    vid, pid = int(read_attr(dev, "idVendor"), 16), int(read_attr(dev, "idProduct"), 16)
    info = {
        "sysfs": dev.name, "id": f"{vid:04x}:{pid:04x}", "kind": hwlib.identify(vid, pid),
        "manufacturer": read_attr(dev, "manufacturer"), "product": read_attr(dev, "product"),
        "serial": read_attr(dev, "serial"), "bcdDevice": read_attr(dev, "bcdDevice"),
        "bus": int(read_attr(dev, "busnum")), "address": int(read_attr(dev, "devnum")),
        "speed": read_attr(dev, "speed") + " Mb/s",
    }
    lines = [f"- {k}: `{v}`" for k, v in info.items()]
    for line in lines:
        say("  " + line[2:].replace("`", ""))
    report.add("Device", lines)
    return info


# --- 2. descriptors -------------------------------------------------------------

def step_descriptors(dev, fixture, report):
    blob = (dev / "descriptors").read_bytes()
    lines = [f"{len(blob)} bytes from sysfs"]
    try:
        lines += hwlib.describe(hwlib.parse_descriptors(blob))
    except ValueError as e:
        lines.append(f"parse error: {e}")
    if fixture:
        expected = Path(fixture).read_bytes()
        diff = hwlib.hex_diff(expected, blob)
        lines.append("")
        if diff:
            lines.append(f"fixture {fixture}: DIFFERENT")
            lines += diff
        else:
            lines.append(f"fixture {fixture}: equal, byte for byte")
    lines += ["", "raw:"] + hwlib.hexdump(blob)
    for line in lines:
        if line == "raw:":
            break
        say("  " + line)
    report.add("Descriptors", lines, code=True)


# --- 3. key walk (evdev) ---------------------------------------------------------

EVENT_FMT = "llHHi"  # struct input_event: timeval, type, code, value
EVENT_SIZE = struct.calcsize(EVENT_FMT)
EVIOCGRAB = _ioc(1, "E", 0x90, ctypes.sizeof(ctypes.c_int))


def EVIOCGNAME(n):
    return _ior("E", 0x06, n)


def EVIOCGBIT(ev, n):
    return _ior("E", 0x20 + ev, n)


def EVIOCGABS(axis):
    return _ior("E", 0x40 + axis, 24)  # struct input_absinfo: 6 x s32


def code_names():
    """The key and axis names: python-evdev's when installed, else hwlib's."""
    keys, axes = dict(hwlib.KEY_NAMES), dict(hwlib.ABS_NAMES)
    if _ecodes is not None:
        for table, src in ((keys, {**_ecodes.KEY, **_ecodes.BTN}), (axes, _ecodes.ABS)):
            for code, name in src.items():
                if code not in table:
                    table[code] = name[0] if isinstance(name, (list, tuple)) else name
    return keys, axes


class EventNode:
    """One /dev/input/eventN, read raw. Tracks held keys and axis positions."""

    def __init__(self, path):
        self.path = path
        self.fd = os.open(path, os.O_RDONLY | os.O_NONBLOCK)
        buf = bytearray(256)
        fcntl.ioctl(self.fd, EVIOCGNAME(len(buf)), buf)
        self.name = bytes(buf).split(b"\0")[0].decode(errors="replace")
        # The rest value and span of each axis, from EVIOCGABS.
        bits = bytearray(8)
        fcntl.ioctl(self.fd, EVIOCGBIT(hwlib.EV_ABS, len(bits)), bits)
        self.axes = {}
        for axis in range(64):
            if bits[axis // 8] >> (axis % 8) & 1:
                info = bytearray(24)
                fcntl.ioctl(self.fd, EVIOCGABS(axis), info)
                value, lo, hi = struct.unpack_from("<iii", info)
                rest = value if lo < 0 else lo  # a centred axis, or a trigger at 0
                self.axes[axis] = (rest, hi - lo)
        self.pos = {a: r for a, (r, _) in self.axes.items()}
        self.held = set()
        try:
            # Keep the events from other programs (and from the terminal, in
            # keyboard mode) during the walk. A host-side ioctl only.
            fcntl.ioctl(self.fd, EVIOCGRAB, 1)
        except OSError:
            pass

    def read(self, names):
        """Reads the waiting events. Returns the press tokens."""
        tokens = []
        while True:
            try:
                data = os.read(self.fd, EVENT_SIZE * 64)
            except BlockingIOError:
                return tokens
            if not data:
                return tokens
            for off in range(0, len(data) - EVENT_SIZE + 1, EVENT_SIZE):
                _s, _u, etype, code, value = struct.unpack_from(EVENT_FMT, data, off)
                if etype == hwlib.EV_KEY:
                    (self.held.add if value else self.held.discard)(code)
                elif etype == hwlib.EV_ABS:
                    self.pos[code] = value
                rest, span = self.axes.get(code, (0, 2))
                tok = hwlib.event_token(etype, code, value, rest, span, *names)
                if tok:
                    tokens.append(tok)

    def at_rest(self):
        if self.held:
            return False
        return all(hwlib.event_token(hwlib.EV_ABS, a, self.pos[a], r, s) is None
                   for a, (r, s) in self.axes.items())

    def close(self):
        os.close(self.fd)


def event_paths(dev):
    """The /dev/input/event* nodes of the device's interfaces."""
    return sorted("/dev/input/" + p.name for p in dev.glob(f"{dev.name}:*/input/input*/event*"))


def stdin_line_ready(timeout):
    r, _, _ = select.select([sys.stdin], [], [], timeout)
    if r:
        sys.stdin.readline()
        return True
    return False


def step_keys(dev, info, key_timeout, report):
    paths = event_paths(dev)
    if not paths:
        say("  no evdev node for this device (no driver bound?); skipped")
        report.add("Key walk (evdev)", ["skipped: no /dev/input/event* node for the device"])
        return
    nodes = []
    for p in paths:
        try:
            nodes.append(EventNode(p))
        except PermissionError:
            cmd = f"pkexec setfacl -m u:{USER}:r {p}"
            say(f"  no read access to {p}. Run, then start again:\n    {cmd}")
            report.add("Key walk (evdev)", [f"skipped: no read access to `{p}`", "", f"Fix: `{cmd}`"])
            for n in nodes:
                n.close()
            return
    if not sys.stdin.isatty():
        say("  stdin is not a terminal; the key walk needs the owner; skipped")
        report.add("Key walk (evdev)", ["skipped: stdin is not a terminal"])
        return

    names = code_names()
    xinput = info["id"] == "045e:028e"
    say("  nodes: " + ", ".join(f"{n.path} ({n.name})" for n in nodes))
    say(f"  For each key: press it and hold it until 'ok'. Enter skips. "
        f"{key_timeout:g} s timeout.")
    if not xinput:
        say("  Not XInput: the events are recorded, not checked.")
    fd = sys.stdin.fileno()
    old = termios.tcgetattr(fd)
    new = termios.tcgetattr(fd)
    new[3] &= ~termios.ECHO  # keep line mode for Enter; no echo of stray keys
    rows = []
    try:
        termios.tcsetattr(fd, termios.TCSADRAIN, new)
        i = 0
        while i < len(hwlib.S16_KEYS):
            key = hwlib.S16_KEYS[i]
            i += 1
            for n in nodes:
                n.read(names)  # drain
            termios.tcflush(fd, termios.TCIFLUSH)
            say(f"  [{i:2}/{len(hwlib.S16_KEYS)}] {key.label} (GPIO {key.gpio}) ...")
            seen, skipped = [], False
            deadline = time.monotonic() + key_timeout
            settle = None
            while time.monotonic() < (settle or deadline):
                rlist = [n.fd for n in nodes] + [fd]
                r, _, _ = select.select(rlist, [], [], 0.05)
                if fd in r:
                    sys.stdin.readline()
                    skipped = True
                    break
                for n in nodes:
                    for tok in n.read(names):
                        if tok not in seen:
                            seen.append(tok)
                if seen and settle is None:
                    settle = time.monotonic() + 0.4  # collect the rest of a combo
            observed = set(seen)
            expected = key.xinput if xinput else None
            status = "skipped" if skipped and not seen else hwlib.judge_key(observed, expected)
            say(f"         {status}: {' '.join(seen) or '-'}"
                + (f"  (xpad should give: {' '.join(sorted(expected)) or 'nothing'})"
                   if expected is not None and status != "ok" else ""))
            if seen:
                say("         release it")
                end = time.monotonic() + 5
                while time.monotonic() < end:
                    for n in nodes:
                        n.read(names)
                    if all(n.at_rest() for n in nodes):
                        break
                    time.sleep(0.02)
            if status != "ok":
                # A wrong key or a late press must not shift the rest of the walk.
                say("         Enter: keep this result, r: redo this key, b: back one key")
                termios.tcflush(fd, termios.TCIFLUSH)
                answer = sys.stdin.readline().strip().lower()
                if answer == "r":
                    i -= 1
                    continue
                if answer == "b":
                    i = max(i - 2, 0)
                    if rows:
                        rows.pop()
                    continue
            rows.append((key, seen, expected, status))
    finally:
        termios.tcsetattr(fd, termios.TCSADRAIN, old)
        for n in nodes:
            n.close()

    lines = [f"Nodes: {', '.join(f'`{n.path}` ({n.name})' for n in nodes)}", "",
             "| # | Key | GPIO | Action | Events | Expected (xpad) | Result |",
             "|---|---|---|---|---|---|---|"]
    for i, (key, seen, expected, status) in enumerate(rows, 1):
        exp = "n/a" if expected is None else (" ".join(sorted(expected)) or "none")
        lines.append(f"| {i} | {key.label} | {key.gpio} | {key.action} | "
                     f"{' '.join(seen) or '-'} | {exp} | {status} |")
    bad = [r for r in rows if r[3] in ("no event", "unexpected")]
    lines += ["", f"{len(rows) - len(bad)} of {len(rows)} keys without a flag."
              + (" Flagged: " + ", ".join(r[0].label for r in bad) if bad else "")]
    report.add("Key walk (evdev)", lines)


# --- 4. report rate and jitter (usbmon) -------------------------------------------

class MonGetArg(ctypes.Structure):
    _fields_ = [("hdr", ctypes.c_void_p), ("data", ctypes.c_void_p), ("alloc", ctypes.c_size_t)]


class MonStats(ctypes.Structure):
    _fields_ = [("queued", ctypes.c_uint32), ("dropped", ctypes.c_uint32)]


MON_IOCX_GETX = _ioc(1, 0x92, 10, ctypes.sizeof(MonGetArg))
MON_IOCG_STATS = _ior(0x92, 3, ctypes.sizeof(MonStats))


def step_usbmon(dev, info, duration, report):
    mon_path = f"/dev/usbmon{info['bus']}"
    fix = [f"pkexec modprobe usbmon", f"pkexec setfacl -m u:{USER}:r {mon_path}"]
    if not os.path.exists(mon_path):
        say(f"  {mon_path} is missing. Run, then start again:\n    " + "\n    ".join(fix))
        report.add("Report rate and jitter (usbmon)",
                   [f"skipped: `{mon_path}` is missing", "", "Fix:", ""] + [f"    {c}" for c in fix])
        return
    try:
        mon = open(mon_path, "rb", buffering=0)
    except PermissionError:
        say(f"  no read access to {mon_path}. Run, then start again:\n    {fix[1]}")
        report.add("Report rate and jitter (usbmon)",
                   [f"skipped: no read access to `{mon_path}`", "", f"Fix: `{fix[1]}`"])
        return

    # xpad (and usbhid) poll the pad only while a program has its event
    # node open, so keep the nodes open during the capture.
    held = []
    for p in event_paths(dev):
        try:
            held.append(os.open(p, os.O_RDONLY | os.O_NONBLOCK))
        except OSError:
            pass
    if not held:
        say("  warning: no event node open; the host may not poll the pad")
    if sys.stdin.isatty():
        say("  Tap keys during the whole capture (a firmware that sends only on a change\n"
            "  sends nothing while a key is held). Press Enter to start.")
        sys.stdin.readline()
    say(f"  capturing {duration:g} s on bus {info['bus']}, address {info['address']} ...")
    hdr = ctypes.create_string_buffer(hwlib.MON_HDR_LEN)
    data = ctypes.create_string_buffer(64)
    arg = MonGetArg(ctypes.addressof(hdr), ctypes.addressof(data), 64)
    per_ep = {}  # epnum -> [(ts_us, payload)]
    poller = select.poll()
    poller.register(mon, select.POLLIN)
    t0 = time.monotonic()
    with mon:
        while time.monotonic() - t0 < duration:
            if not poller.poll(100):
                continue
            try:
                fcntl.ioctl(mon, MON_IOCX_GETX, arg)
            except InterruptedError:
                continue
            ev = hwlib.parse_mon_hdr(hdr.raw)
            if hwlib.is_report(ev, info["address"]):
                per_ep.setdefault(ev.epnum, []).append((ev.ts_us, data.raw[:min(ev.len_cap, 64)]))
        stats = MonStats()
        try:
            fcntl.ioctl(mon, MON_IOCG_STATS, stats)
            dropped = stats.dropped
        except OSError:
            dropped = None
    for fd in held:
        os.close(fd)

    lines = [f"Bus {info['bus']}, address {info['address']}, {duration:g} s capture, "
             f"interrupt IN completions with data. Gap: an interval over 1.5 ms.",
             f"usbmon dropped events: {dropped if dropped is not None else 'unknown'}"
             + (" (the numbers below are not valid)" if dropped else ""), ""]
    if not per_ep:
        lines.append("No interrupt IN reports. Were keys tapped? Is a driver bound (xpad)?")
    else:
        lines += ["| Endpoint | Reports | Distinct payloads | Reports/s | Mean ms | p50 ms "
                  "| p99 ms | Max ms | Gaps > 1.5 ms |", "|---|---|---|---|---|---|---|---|---|"]
        for ep, recs in sorted(per_ep.items()):
            s = hwlib.interval_stats([t for t, _ in recs])
            distinct = len({p for _, p in recs})
            if s is None:
                lines.append(f"| 0x{ep:02x} | {len(recs)} | {distinct} | - | - | - | - | - | - |")
                continue
            lines.append(f"| 0x{ep:02x} | {s['reports']} | {distinct} | {s['rate_hz']:.1f} | "
                         f"{s['mean_ms']:.3f} | {s['p50_ms']:.3f} | {s['p99_ms']:.3f} | "
                         f"{s['max_ms']:.3f} | {s['gaps']} |")
        lines += ["", "A pad that sends only on a change gives few reports while a key is held."]
    for line in lines:
        say("  " + line)
    report.add("Report rate and jitter (usbmon)", lines)


# --- 5. measure stats (vendor control IN) --------------------------------------------

class CtrlTransfer(ctypes.Structure):
    _fields_ = [("bRequestType", ctypes.c_uint8), ("bRequest", ctypes.c_uint8),
                ("wValue", ctypes.c_uint16), ("wIndex", ctypes.c_uint16),
                ("wLength", ctypes.c_uint16), ("timeout", ctypes.c_uint32),
                ("data", ctypes.c_void_p)]


USBDEVFS_CONTROL = _ioc(3, "U", 0, ctypes.sizeof(CtrlTransfer))


def step_measure(info, report):
    path = f"/dev/bus/usb/{info['bus']:03d}/{info['address']:03d}"
    req_type, req, value, index, length = hwlib.MEASURE_REQUEST
    fd = None
    for flags in (os.O_RDWR, os.O_RDONLY):
        try:
            fd = os.open(path, flags)
            break
        except PermissionError:
            continue
    if fd is None:
        cmd = f"pkexec setfacl -m u:{USER}:rw {path}"
        say(f"  no access to {path}; measure stats skipped. To enable:\n    {cmd}")
        report.add("Measure stats", [f"skipped: no access to `{path}`", "", f"Fix: `{cmd}`"])
        return
    pages = []
    try:
        for page in range(hwlib.MEASURE_PAGES):
            buf = ctypes.create_string_buffer(length)
            ctl = CtrlTransfer(req_type, req, value, page, length, 1000, ctypes.addressof(buf))
            try:
                n = fcntl.ioctl(fd, USBDEVFS_CONTROL, ctl)
            except OSError as e:
                if e.errno == errno.EPIPE and page == 0:
                    say("  the firmware has no measure request (STALL); skipped")
                    report.add("Measure stats", ["skipped: the request stalls (not a measure build)"])
                    return
                say(f"  measure request page {page} failed: {os.strerror(e.errno)}")
                break
            pages.append(buf.raw[:n])
    finally:
        os.close(fd)
    lines = hwlib.decode_measure(pages)
    for line in lines:
        say("  " + line)
    report.add("Measure stats", lines, code=True)


# --- main ---------------------------------------------------------------------------

def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--label", default="unknown", help="firmware label, e.g. gp2040 or picopadii-m0")
    ap.add_argument("--fixture", help="descriptor file to compare with, byte for byte")
    ap.add_argument("--duration", type=float, default=10.0, help="usbmon capture seconds")
    ap.add_argument("--out", default=".", help="directory for the report")
    ap.add_argument("--skip", default="", help="comma list of: " + ",".join(STEPS))
    ap.add_argument("--measure", action="store_true",
                    help="send the measure request (picopadii measure/inject builds only)")
    ap.add_argument("--device", help="sysfs name (e.g. 3-1) when more than one pad is found")
    ap.add_argument("--key-timeout", type=float, default=8.0, help="seconds to wait for each key")
    args = ap.parse_args()
    skip = {s for s in args.skip.split(",") if s}
    if not args.measure:
        skip.add("measure")
    if skip - set(STEPS):
        ap.error(f"unknown step(s) in --skip: {','.join(sorted(skip - set(STEPS)))}")

    report = Report()
    say("== 1. find the pad")
    pads = [SYS_USB / args.device] if args.device else find_pads()
    if not pads or not (pads[0] / "idVendor").exists():
        say("  no known pad found. Is it plugged in, and not in BOOTSEL?")
        return 1
    if len(pads) > 1:
        say(f"  more than one pad: {', '.join(p.name for p in pads)}; use --device")
        return 1
    dev = pads[0]
    info = step_ids(dev, report)

    steps = [
        ("descriptors", "2. descriptors", lambda: step_descriptors(dev, args.fixture, report)),
        ("keys", "3. key walk (evdev)", lambda: step_keys(dev, info, args.key_timeout, report)),
        ("usbmon", "4. report rate and jitter (usbmon)", lambda: step_usbmon(dev, info, args.duration, report)),
        ("measure", "5. measure stats", lambda: step_measure(info, report)),
    ]
    for name, title, run in steps:
        say(f"== {title}")
        if name in skip:
            say("  skipped (--skip)")
            report.add(title.split(". ", 1)[1].capitalize(), ["skipped (--skip)"])
            continue
        run()

    now = datetime.datetime.now()
    out = Path(args.out) / f"hwtest-{now:%Y-%m-%d-%H%M}-{args.label}.md"
    head = [f"# hwtest {args.label}, {now:%Y-%m-%d %H:%M}", "",
            f"Pad `{info['id']}` ({info['kind']}) at `{info['sysfs']}`. Host: `{os.uname().nodename}`, "
            f"kernel `{os.uname().release}`. python-evdev: {'yes' if _ecodes else 'no'}."]
    out.write_text(report.render(head))
    say(f"== report: {out.resolve()}")
    return 0


if __name__ == "__main__":
    sys.exit(main())

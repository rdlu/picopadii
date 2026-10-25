#!/usr/bin/env python3
"""Guide one hardware round with the pad on this Linux PC, and write a report.

Steps (each one can be skipped with --skip):
  ids          find the pad in sysfs: IDs, strings, bus, speed (always runs)
  descriptors  the sysfs `descriptors` file, parsed; compared to --fixture
  keys         ask for each S16 key in turn, and read evdev
  usbmon       the interrupt IN reports for --duration seconds: rate, jitter
  measure      the vendor request 'M' (0xC0 0x4D); only with --measure

The script only reads, with two requests to the pad, both only with
--measure: the measure reset (control OUT 0x40 0x4D, right before the
usbmon capture) and the measure control IN request. It does not load
modules or change permissions: when it needs access, it prints the
command to run.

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
import mmap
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


def _io(magic, nr):
    return _ioc(0, magic, nr, 0)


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
                # Where the axis is now, with no key pressed (the walk starts
                # at rest): 0 for xpad's sticks, 128 for a HID stick
                # (0..255), the minimum for a trigger.
                rest = value
                self.axes[axis] = (rest, hi - lo)
        self.pos = {a: r for a, (r, _) in self.axes.items()}
        self.held = set()
        try:
            # Keep the events from other programs (and from the terminal, in
            # keyboard mode) during the walk. A host-side ioctl only.
            fcntl.ioctl(self.fd, EVIOCGRAB, 1)
        except OSError:
            pass

    def settle(self, seconds=0.3):
        """Takes the rest of each axis after the first reports: a HID pad
        is polled only once a program opens its node, so the values at
        open are the kernel's zeros, not the pad's (HID sticks rest at
        128)."""
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            self.read(code_names())
            time.sleep(0.02)
        self.axes = {a: (self.pos[a], span) for a, (_, span) in self.axes.items()}
        self.held.clear()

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
    """The /dev/input/event* nodes of the device's interfaces: under the
    interface (xpad), or one level down under the HID device (usbhid)."""
    nodes = set()
    for pattern in (f"{dev.name}:*/input/input*/event*", f"{dev.name}:*/*/input/input*/event*"):
        nodes.update("/dev/input/" + p.name for p in dev.glob(pattern))
    return sorted(nodes)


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
    for n in nodes:
        n.settle()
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

# The binary usbmon API (Documentation/usb/usbmon.rst, drivers/usb/mon/mon_bin.c).
class MonMfetchArg(ctypes.Structure):
    _fields_ = [("offvec", ctypes.c_void_p), ("nfetch", ctypes.c_uint32), ("nflush", ctypes.c_uint32)]


class MonStats(ctypes.Structure):
    _fields_ = [("queued", ctypes.c_uint32), ("dropped", ctypes.c_uint32)]


MON_IOC_MAGIC = 0x92
MON_IOCG_STATS = _ior(MON_IOC_MAGIC, 3, ctypes.sizeof(MonStats))
MON_IOCT_RING_SIZE = _io(MON_IOC_MAGIC, 4)
MON_IOCQ_RING_SIZE = _io(MON_IOC_MAGIC, 5)
MON_IOCX_MFETCH = _ioc(3, MON_IOC_MAGIC, 7, ctypes.sizeof(MonMfetchArg))
MON_IOCH_MFLUSH = _io(MON_IOC_MAGIC, 8)
MON_RING_BYTES = 1200 * 1024  # BUFF_MAX in mon_bin.c: about 4 s of a 1 kHz pad
MON_BATCH = 4096              # offsets fetched per MFETCH
MON_BATCH_WAIT = 0.02         # seconds between batches


class MonRing:
    """The mmap'd usbmon ring, read in batches with MON_IOCX_MFETCH.

    One ioctl hands back the offsets of up to MON_BATCH events and frees
    the events of the previous batch; the headers and data are read from
    the mapping, with no ioctl per event.
    """

    def __init__(self, f):
        self.f = f
        try:
            fcntl.ioctl(f, MON_IOCT_RING_SIZE, MON_RING_BYTES)
        except OSError as e:
            say(f"  could not enlarge the usbmon ring: {os.strerror(e.errno)}")
        self.size = fcntl.ioctl(f, MON_IOCQ_RING_SIZE, 0)
        self.map = mmap.mmap(f.fileno(), self.size, mmap.MAP_SHARED, mmap.PROT_READ)
        self.offvec = (ctypes.c_uint32 * MON_BATCH)()

    def flush_all(self):
        """Frees every queued event, and clears the dropped count."""
        while fcntl.ioctl(self.f, MON_IOCH_MFLUSH, MON_BATCH) > 0:
            pass
        self.stats()

    def fetch(self):
        """Returns the (MonEvent, data) pairs of the next batch, and frees
        them in the ring. Call it only when poll() says the ring has events:
        the kernel blocks in MFETCH on an empty ring. The batch is freed
        here, not in the next MFETCH, so that poll() sees only unread events."""
        arg = MonMfetchArg(ctypes.addressof(self.offvec), MON_BATCH, 0)
        fcntl.ioctl(self.f, MON_IOCX_MFETCH, arg)
        events = hwlib.mon_events(self.map, self.offvec[:arg.nfetch])  # copies out
        fcntl.ioctl(self.f, MON_IOCH_MFLUSH, arg.nfetch)
        return events

    def stats(self):
        """(queued, dropped); the kernel clears dropped on each call."""
        st = MonStats()
        fcntl.ioctl(self.f, MON_IOCG_STATS, st)
        return st.queued, st.dropped

    def close(self):
        self.map.close()


def step_usbmon(dev, info, duration, report, before=None):
    """`before`, when given, runs right before the capture (the measure reset)."""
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
    per_ep = {}  # epnum -> [(ts_us, payload)]
    dropped = None
    try:
        with mon:
            try:
                ring = MonRing(mon)
            except OSError as e:
                say(f"  usbmon ring setup failed: {os.strerror(e.errno)}; skipped")
                report.add("Report rate and jitter (usbmon)",
                           [f"skipped: usbmon ring setup (mmap) failed: {os.strerror(e.errno)}"])
                return
            try:
                if sys.stdin.isatty():
                    say("  Tap keys during the whole capture (a firmware that sends only on a change\n"
                        "  sends nothing while a key is held). Press Enter to start.")
                    sys.stdin.readline()
                if before:
                    before()
                ring.flush_all()  # only the capture window counts
                say(f"  capturing {duration:g} s on bus {info['bus']}, address {info['address']}, "
                    f"ring {ring.size // 1024} KiB ...")
                poller = select.poll()
                poller.register(mon, select.POLLIN)
                t0 = time.monotonic()
                while time.monotonic() - t0 < duration:
                    if not poller.poll(100):
                        continue
                    try:
                        events = ring.fetch()
                    except InterruptedError:
                        continue
                    for ev, payload in events:
                        if hwlib.is_report(ev, info["address"]):
                            per_ep.setdefault(ev.epnum, []).append((ev.ts_us, payload))
                    time.sleep(MON_BATCH_WAIT)  # let a batch build up
                try:
                    dropped = ring.stats()[1]
                except OSError:
                    pass
            finally:
                ring.close()
    finally:
        for fd in held:
            os.close(fd)

    lines = [f"Bus {info['bus']}, address {info['address']}, {duration:g} s capture, "
             f"interrupt IN completions with data, by their usbmon time.",
             f"usbmon dropped events: {dropped if dropped is not None else 'unknown'}"
             + (" (the numbers below are not valid)" if dropped else ""), ""]
    if not per_ep:
        lines.append("No interrupt IN reports. Were keys tapped? Is a driver bound (xpad)?")
    else:
        lines += ["| Endpoint | Reports | Distinct payloads | Reports/s | Mean ms | p50 ms "
                  "| p99 ms | Min ms | Max ms | Gaps > 1.5 ms | Whole ms |",
                  "|---|---|---|---|---|---|---|---|---|---|---|"]
        for ep, recs in sorted(per_ep.items()):
            s = hwlib.interval_stats([t for t, _ in recs])
            distinct = len({p for _, p in recs})
            if s is None:
                lines.append(f"| 0x{ep:02x} | {len(recs)} | {distinct} | - | - | - | - | - | - | - | - |")
                continue
            lines.append(f"| 0x{ep:02x} | {s['reports']} | {distinct} | {s['rate_hz']:.1f} | "
                         f"{s['mean_ms']:.3f} | {s['p50_ms']:.3f} | {s['p99_ms']:.3f} | "
                         f"{s['min_ms']:.3f} | {s['max_ms']:.3f} | {s['gaps']} | "
                         f"{s['whole_ms'] * 100:.1f} % |")
        lines += ["",
                  "How to read this: a pad that sends only on a change (this firmware and",
                  "GP2040-CE) sends a report when a key changes, not at each poll. Reports/s,",
                  "the mean, p50, p99, max and the gaps over 1.5 ms then follow how fast",
                  "the keys were tapped, not the firmware: few reports and many gaps are",
                  "normal. The two columns that show the firmware's timing:",
                  "",
                  "- Min ms: the shortest interval. With a 1 ms poll (bInterval 1), no two",
                  "  reports come much closer than 1 ms; less means the host polled faster,",
                  "  or its timestamps are off.",
                  "- Whole ms: the share of the intervals that are a whole number of ms",
                  "  (within 0.1 ms). Near 100 % means each report went out at one of the",
                  "  host's 1 ms polls; the rest is host timestamp jitter.",
                  "",
                  "For a pad that sends at each poll, Reports/s near 1000 and no gaps are",
                  "the target. The times are when the host saw each completion (usbmon),",
                  "not when the pad made the report."]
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


def usbdev_path(info):
    return f"/dev/bus/usb/{info['bus']:03d}/{info['address']:03d}"


def open_usbdev(info):
    """Opens the pad's usbdevfs node, or returns None with no access."""
    for flags in (os.O_RDWR, os.O_RDONLY):
        try:
            return os.open(usbdev_path(info), flags)
        except PermissionError:
            continue
    return None


def control(fd, request, index=None):
    """One control transfer; `index` overrides wIndex. Returns the data read
    (b"" for OUT). Raises OSError (EPIPE for a STALL)."""
    req_type, req, value, idx, length = request
    idx = idx if index is None else index
    buf = ctypes.create_string_buffer(max(length, 1))
    ctl = CtrlTransfer(req_type, req, value, idx, length, 1000,
                       ctypes.addressof(buf) if length else None)
    n = fcntl.ioctl(fd, USBDEVFS_CONTROL, ctl)
    return buf.raw[:n] if req_type & 0x80 else b""


def measure_reset(info, state):
    """Sends the measure reset; records the outcome in state["reset"]."""
    fd = open_usbdev(info)
    if fd is None:
        state["reset"] = "not reset (no access to the device node): they count from boot"
    else:
        try:
            control(fd, hwlib.MEASURE_RESET)
            state["reset"] = "reset right before the usbmon capture: they cover its window"
        except OSError as e:
            state["reset"] = ("not reset (the reset request stalls, an older build): "
                              "they count from boot" if e.errno == errno.EPIPE
                              else f"not reset ({os.strerror(e.errno)}): they count from boot")
        finally:
            os.close(fd)
    say(f"  measure stats {state['reset']}")


def step_measure(info, report, state):
    path = usbdev_path(info)
    fd = open_usbdev(info)
    if fd is None:
        cmd = f"pkexec setfacl -m u:{USER}:rw {path}"
        say(f"  no access to {path}; measure stats skipped. To enable:\n    {cmd}")
        report.add("Measure stats", [f"skipped: no access to `{path}`", "", f"Fix: `{cmd}`"])
        return
    pages = []
    try:
        for page in range(hwlib.MEASURE_PAGES):
            try:
                pages.append(control(fd, hwlib.MEASURE_REQUEST, index=page))
            except OSError as e:
                if e.errno == errno.EPIPE and page == 0:
                    say("  the firmware has no measure request (STALL); skipped")
                    report.add("Measure stats", ["skipped: the request stalls (not a measure build)"])
                    return
                say(f"  measure request page {page} failed: {os.strerror(e.errno)}")
                break
    finally:
        os.close(fd)
    lines = [f"Stats {state.get('reset', 'not reset (no usbmon capture): they count from boot')}.",
             ""] + hwlib.decode_measure(pages)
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
                    help="reset the measure stats before the usbmon capture, and read them "
                         "after (measure/inject builds only)")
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

    measure_state = {}
    reset = (lambda: measure_reset(info, measure_state)) if "measure" not in skip else None
    steps = [
        ("descriptors", "2. descriptors", lambda: step_descriptors(dev, args.fixture, report)),
        ("keys", "3. key walk (evdev)", lambda: step_keys(dev, info, args.key_timeout, report)),
        ("usbmon", "4. report rate and jitter (usbmon)", lambda: step_usbmon(dev, info, args.duration, report, reset)),
        ("measure", "5. measure stats", lambda: step_measure(info, report, measure_state)),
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

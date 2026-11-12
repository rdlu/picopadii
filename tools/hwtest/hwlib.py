"""Pure functions for hwtest: no device access, so the unit tests run anywhere.

- the known USB IDs of the pad, per firmware and mode;
- the S16 key list and the evdev events that xpad gives for each key;
- the USB descriptor parser and the byte diff against a fixture;
- the usbmon binary header parser (struct mon_bin_hdr, 64 bytes) and the
  walk over the mmap'd usbmon ring;
- the interval statistics for the report rate and jitter;
- the decoder for the vendor "measure" request (docs/spike-m0.md).
"""

import struct
from collections import namedtuple

# --- USB IDs -----------------------------------------------------------------

# (vid, pid or None for any pid) -> what it is.
KNOWN_IDS = {
    (0x045E, 0x028E): "XInput (GP2040-CE or picopadii)",
    (0x1209, 0x0001): "picopadii HID",
    (0x1209, 0x0002): "picopadii keyboard",
    (0x1209, 0x0003): "picopadii learn",
    (0x1209, 0x0004): "picopadii config",
    (0x1209, 0x0005): "picopadii XInput++",
    (0x10C4, 0x82C0): "GP2040-CE HID",
    (0x0F0D, 0x0092): "Switch, HORI (GP2040-CE or picopadii)",
    (0x057E, 0x2009): "Switch Pro Controller (picopadii, or a real one)",
    (0x057E, 0x2069): "Switch 2 Pro Controller (picopadii, or a real one)",
    (0x054C, 0x0268): "DualShock 3 (picopadii PS3 mode, or a real one)",
    (0xCAFE, None): "GP2040-CE (other mode)",
}


def identify(vid, pid):
    """Returns the name of a known pad ID, or None."""
    return KNOWN_IDS.get((vid, pid)) or KNOWN_IDS.get((vid, None))


# --- evdev codes ---------------------------------------------------------------

EV_SYN, EV_KEY, EV_ABS = 0x00, 0x01, 0x03

# The names of the codes that xpad uses. hwtest.py adds the python-evdev
# names when that module is installed (for keyboard modes).
KEY_NAMES = {
    0x130: "BTN_A", 0x131: "BTN_B", 0x133: "BTN_X", 0x134: "BTN_Y",
    0x136: "BTN_TL", 0x137: "BTN_TR", 0x138: "BTN_TL2", 0x139: "BTN_TR2",
    0x13A: "BTN_SELECT", 0x13B: "BTN_START", 0x13C: "BTN_MODE",
    0x13D: "BTN_THUMBL", 0x13E: "BTN_THUMBR",
    0x220: "BTN_DPAD_UP", 0x221: "BTN_DPAD_DOWN", 0x222: "BTN_DPAD_LEFT", 0x223: "BTN_DPAD_RIGHT",
}
ABS_NAMES = {
    0x00: "ABS_X", 0x01: "ABS_Y", 0x02: "ABS_Z", 0x03: "ABS_RX", 0x04: "ABS_RY", 0x05: "ABS_RZ",
    0x10: "ABS_HAT0X", 0x11: "ABS_HAT0Y",
}


def event_token(etype, code, value, rest=0, span=2, key_names=KEY_NAMES, abs_names=ABS_NAMES):
    """Converts one evdev event to a press token, or None.

    A key press gives its name ("BTN_A"). An axis gives its name and the
    direction away from rest ("ABS_HAT0Y-", "ABS_Z+") when it moves more
    than a quarter of its span. Releases, repeats and EV_SYN give None.
    """
    if etype == EV_KEY:
        if value != 1:
            return None
        return key_names.get(code, f"KEY_0x{code:03x}")
    if etype == EV_ABS:
        threshold = max(1, span // 4)
        name = abs_names.get(code, f"ABS_0x{code:02x}")
        if value >= rest + threshold:
            return name + "+"
        if value <= rest - threshold:
            return name + "-"
    return None


# --- the S16 keys --------------------------------------------------------------

Key = namedtuple("Key", "label gpio action xinput")

# The 20 inputs of the COSMOX board and the pin map of pad-rp/src/profile.rs
# (GP2040-CE Haute42COSMOX data, verified on the S16 in the M0 round).
# `xinput` is the token set that xpad gives for the
# key in XInput mode: the dpad is a hat, L2/R2 are the Z/RZ axes, and xpad
# calls XInput X (bit 0x40) BTN_X and XInput Y (bit 0x80) BTN_Y. A2 has
# no XInput bit, so it gives nothing. GPIO 26 and 27 repeat L3 and Up.
S16_KEYS = [
    Key("Up", 2, "Dpad UP", {"ABS_HAT0Y-"}),
    Key("Down", 3, "Dpad DOWN", {"ABS_HAT0Y+"}),
    Key("Right", 4, "Dpad RIGHT", {"ABS_HAT0X+"}),
    Key("Left", 5, "Dpad LEFT", {"ABS_HAT0X-"}),
    Key("B1 (A / Cross)", 6, "SOUTH", {"BTN_A"}),
    Key("B2 (B / Circle)", 7, "EAST", {"BTN_B"}),
    Key("R2 (RT)", 8, "TR2", {"ABS_RZ+"}),
    Key("L2 (LT)", 9, "TL2", {"ABS_Z+"}),
    Key("B3 (X / Square)", 10, "WEST", {"BTN_X"}),
    Key("B4 (Y / Triangle)", 11, "NORTH", {"BTN_Y"}),
    Key("R1 (RB)", 12, "TR", {"BTN_TR"}),
    Key("L1 (LB)", 13, "TL", {"BTN_TL"}),
    Key("S1 (Back / Select)", 16, "SELECT", {"BTN_SELECT"}),
    Key("S2 (Start)", 17, "START", {"BTN_START"}),
    Key("L3 (LS)", 18, "THUMBL", {"BTN_THUMBL"}),
    Key("R3 (RS)", 19, "THUMBR", {"BTN_THUMBR"}),
    Key("A1 (Guide / Home)", 20, "MODE", {"BTN_MODE"}),
    Key("A2 (Capture)", 21, "MISC1", set()),
    Key("L3, second key", 26, "THUMBL", {"BTN_THUMBL"}),
    Key("Up, second key", 27, "Dpad UP", {"ABS_HAT0Y-"}),
]


def judge_key(observed, expected):
    """Returns the status of one key: 'ok', 'no event', 'unexpected' or 'recorded'.

    `expected` None means no expectation (not XInput): any event is
    'recorded'. An empty expected set means the key gives nothing.
    """
    if expected is None:
        return "recorded" if observed else "no event"
    if observed == expected:
        return "ok"
    if not observed:
        return "no event"
    return "unexpected"


# --- USB descriptors ---------------------------------------------------------------

DT_DEVICE, DT_CONFIG, DT_INTERFACE, DT_ENDPOINT = 1, 2, 4, 5
EP_TYPES = ("control", "isochronous", "bulk", "interrupt")


def parse_descriptors(blob):
    """Parses the sysfs `descriptors` file: the device descriptor, then each
    configuration with its interfaces and endpoints.

    Returns a dict. Other descriptors (class or vendor) are kept as
    (type, length) in the `extra` list of their interface. Raises
    ValueError on a bad length.
    """
    if len(blob) < 18 or blob[0] != 18 or blob[1] != DT_DEVICE:
        raise ValueError("no device descriptor at offset 0")
    (bcd_usb, dclass, dsub, dproto, mps0, vid, pid, bcd_dev,
     _imf, _ipr, _isn, nconf) = struct.unpack_from("<HBBBBHHHBBBB", blob, 2)
    dev = {
        "bcdUSB": bcd_usb, "class": dclass, "subclass": dsub, "protocol": dproto,
        "bMaxPacketSize0": mps0, "idVendor": vid, "idProduct": pid,
        "bcdDevice": bcd_dev, "bNumConfigurations": nconf, "configs": [],
    }
    config = iface = None
    off = 18
    while off < len(blob):
        if off + 2 > len(blob):
            raise ValueError(f"truncated descriptor at offset {off}")
        length, dtype = blob[off], blob[off + 1]
        if length < 2 or off + length > len(blob):
            raise ValueError(f"bad descriptor length {length} at offset {off}")
        d = blob[off:off + length]
        if dtype == DT_CONFIG and length >= 9:
            total, nif, value, _ic, attrs, maxpower = struct.unpack_from("<HBBBBB", d, 2)
            config = {"wTotalLength": total, "bNumInterfaces": nif, "bConfigurationValue": value,
                      "bmAttributes": attrs, "bMaxPower": maxpower, "interfaces": []}
            dev["configs"].append(config)
            iface = None
        elif dtype == DT_INTERFACE and length >= 9 and config is not None:
            num, alt, neps, icls, isub, iproto = struct.unpack_from("<BBBBBB", d, 2)
            iface = {"bInterfaceNumber": num, "bAlternateSetting": alt, "bNumEndpoints": neps,
                     "class": icls, "subclass": isub, "protocol": iproto,
                     "endpoints": [], "extra": []}
            config["interfaces"].append(iface)
        elif dtype == DT_ENDPOINT and length >= 7 and iface is not None:
            addr, attrs, mps, interval = struct.unpack_from("<BBHB", d, 2)
            iface["endpoints"].append({
                "address": addr, "dir": "IN" if addr & 0x80 else "OUT",
                "type": EP_TYPES[attrs & 3], "wMaxPacketSize": mps, "bInterval": interval})
        elif iface is not None:
            iface["extra"].append((dtype, length))
        off += length
    return dev


def describe(dev):
    """Formats a parsed descriptor dict as text lines."""
    lines = [
        f"device: USB {dev['bcdUSB'] >> 8}.{dev['bcdUSB'] & 0xFF:02x}, "
        f"class {dev['class']:02x}/{dev['subclass']:02x}/{dev['protocol']:02x}, "
        f"ep0 {dev['bMaxPacketSize0']} bytes, {dev['idVendor']:04x}:{dev['idProduct']:04x}, "
        f"bcdDevice {dev['bcdDevice']:04x}, {dev['bNumConfigurations']} config(s)"]
    for c in dev["configs"]:
        lines.append(f"config {c['bConfigurationValue']}: {c['bNumInterfaces']} interface(s), "
                     f"wTotalLength {c['wTotalLength']}, attributes {c['bmAttributes']:02x}, "
                     f"{c['bMaxPower'] * 2} mA")
        for i in c["interfaces"]:
            extra = ", ".join(f"type {t:02x} ({n} B)" for t, n in i["extra"])
            lines.append(f"  interface {i['bInterfaceNumber']} alt {i['bAlternateSetting']}: "
                         f"class {i['class']:02x}/{i['subclass']:02x}/{i['protocol']:02x}, "
                         f"{i['bNumEndpoints']} endpoint(s)" + (f"; extra: {extra}" if extra else ""))
            for e in i["endpoints"]:
                lines.append(f"    ep 0x{e['address']:02x} {e['dir']} {e['type']}, "
                             f"{e['wMaxPacketSize']} bytes, bInterval {e['bInterval']}")
    return lines


def hex_diff(expected, actual, limit=8, context=4):
    """Compares two byte strings. Returns [] when equal, else text lines:
    the lengths, then up to `limit` mismatches, each with a few bytes of
    context on each side."""
    if expected == actual:
        return []
    lines = []
    if len(expected) != len(actual):
        lines.append(f"length: expected {len(expected)}, actual {len(actual)}")
    n = min(len(expected), len(actual))
    bad = [i for i in range(n) if expected[i] != actual[i]]
    for i in bad[:limit]:
        lo, hi = max(0, i - context), i + context + 1
        lines.append(f"offset 0x{i:03x}: expected {expected[i]:02x}, actual {actual[i]:02x}"
                     f"   (expected {expected[lo:hi].hex(' ')} | actual {actual[lo:hi].hex(' ')})")
    if len(bad) > limit:
        lines.append(f"... and {len(bad) - limit} more mismatched bytes")
    return lines


# --- usbmon ------------------------------------------------------------------------

MON_HDR_LEN = 64
XFER_ISO, XFER_INT, XFER_CTRL, XFER_BULK = 0, 1, 2, 3

MonEvent = namedtuple("MonEvent", "id type xfer_type epnum devnum busnum ts_us status len_urb len_cap")


def parse_mon_hdr(raw):
    """Parses the 64-byte struct mon_bin_hdr of the binary usbmon interface
    (Documentation/usb/usbmon.rst). `type` is 'S', 'C' or 'E'; `epnum`
    has bit 7 set for IN; `ts_us` is the time in microseconds."""
    if len(raw) < MON_HDR_LEN:
        raise ValueError("short usbmon header")
    (eid, etype, xfer, epnum, devnum, busnum, _fs, _fd, ts_sec, ts_usec,
     status, len_urb, len_cap) = struct.unpack_from("<QcBBBHbbqiiII", raw, 0)
    return MonEvent(eid, etype.decode("latin-1"), xfer, epnum, devnum, busnum,
                    ts_sec * 1_000_000 + ts_usec, status, len_urb, len_cap)


# The ring of the binary usbmon interface (drivers/usb/mon/mon_bin.c). Each
# event is a 64-byte header, then its iso descriptors (16 bytes each), then
# len_cap bytes of data, padded to 64 bytes. The kernel never splits an
# event at the end of the ring: it fills the rest with a filler event of
# type '@' (len_cap = the rest - 64) and starts again at offset 0.
MON_PKT_ALIGN = 64
MON_ISODESC_LEN = 16
MON_FILLER = "@"


def mon_event_size(raw, off=0):
    """The ring size of the event whose header is at `off`: the header, the
    iso descriptors and the data, rounded up to 64 (mon_bin_flush)."""
    len_cap, = struct.unpack_from("<I", raw, off + 36)
    ndesc, = struct.unpack_from("<I", raw, off + 60)
    size = MON_HDR_LEN + len_cap + ndesc * MON_ISODESC_LEN
    return (size + MON_PKT_ALIGN - 1) & ~(MON_PKT_ALIGN - 1)


def mon_walk(ring, start, count):
    """The offsets of `count` events from `start`, as MON_IOCX_MFETCH gives
    them: each next offset is the previous plus its size, modulo the ring
    size. For tests and checks; the reader uses the kernel's offsets."""
    offs, off = [], start
    for _ in range(count):
        if off + MON_HDR_LEN > len(ring):
            raise ValueError(f"usbmon offset {off} past the ring ({len(ring)} bytes)")
        offs.append(off)
        off = (off + mon_event_size(ring, off)) % len(ring)
    return offs


def mon_events(ring, offsets, max_data=64):
    """Reads the events at `offsets` in the ring (an mmap or bytes).

    Returns (MonEvent, data) pairs; skips the '@' fillers. `data` is the
    first `max_data` captured bytes (after the iso descriptors). Raises
    ValueError on an offset or a length past the end of the ring.
    """
    out = []
    size = len(ring)
    for off in offsets:
        if off < 0 or off + MON_HDR_LEN > size:
            raise ValueError(f"usbmon offset {off} past the ring ({size} bytes)")
        ev = parse_mon_hdr(ring[off:off + MON_HDR_LEN])
        if ev.type == MON_FILLER:
            continue
        if off + mon_event_size(ring, off) > size:  # the kernel never splits one
            raise ValueError(f"usbmon event at {off} runs past the ring")
        ndesc, = struct.unpack_from("<I", ring, off + 60)
        start = off + MON_HDR_LEN + ndesc * MON_ISODESC_LEN
        n = min(ev.len_cap, max_data)
        out.append((ev, bytes(ring[start:start + n])))
    return out


def is_report(ev, devnum, epnum=None):
    """True for a successful interrupt IN completion with data from the device."""
    return (ev.type == "C" and ev.xfer_type == XFER_INT and ev.epnum & 0x80
            and ev.devnum == devnum and ev.status == 0 and ev.len_urb > 0
            and (epnum is None or ev.epnum == epnum))


def percentile(sorted_values, p):
    """The nearest-rank percentile of a sorted list (p in 0..100)."""
    if not sorted_values:
        raise ValueError("no values")
    rank = max(1, -(-len(sorted_values) * p // 100))  # ceil
    return sorted_values[min(len(sorted_values), int(rank)) - 1]


def on_whole_ms(interval_us, tol_us=100):
    """True when an interval is a whole number (>= 1) of ms, within `tol_us`."""
    k = round(interval_us / 1000)
    return k >= 1 and abs(interval_us - k * 1000) <= tol_us


def interval_stats(ts_us, gap_us=1500, tol_us=100):
    """Statistics of a list of report times in microseconds.

    Returns None for fewer than two reports. Otherwise: the count, the
    rate (reports per second over the span), and the inter-report
    interval mean, p50, p99, min and max in ms, the number of gaps
    longer than `gap_us`, and `whole_ms`: the share (0..1) of the
    intervals that are a whole number of ms within `tol_us`.

    With a firmware that sends only on a change, the rate and the gaps
    follow the owner's tapping. `whole_ms` and `min_ms` do not: reports
    taken at the host's 1 ms poll are whole ms apart, and none closer
    than 1 ms.
    """
    if len(ts_us) < 2:
        return None
    ts = sorted(ts_us)
    iv = sorted(b - a for a, b in zip(ts, ts[1:]))
    span = ts[-1] - ts[0]
    return {
        "reports": len(ts),
        "span_s": span / 1e6,
        "rate_hz": (len(ts) - 1) / (span / 1e6) if span else float("inf"),
        "mean_ms": sum(iv) / len(iv) / 1000,
        "p50_ms": percentile(iv, 50) / 1000,
        "p99_ms": percentile(iv, 99) / 1000,
        "min_ms": iv[0] / 1000,
        "max_ms": iv[-1] / 1000,
        "gaps": sum(1 for v in iv if v > gap_us),
        "whole_ms": sum(1 for v in iv if on_whole_ms(v, tol_us)) / len(iv),
    }


# --- measure stats (vendor request 'M') -----------------------------------------

MEASURE_REQUEST = (0xC0, 0x4D, 0, 0, 64)  # bmRequestType, bRequest, wValue, wIndex, wLength
# Control OUT, no data: resets the measure stats (measure builds; others STALL).
MEASURE_RESET = (0x40, 0x4D, 1, 0, 0)


def hexdump(data, width=16):
    """Formats bytes as hex dump lines with offsets."""
    return [f"{i:04x}: {data[i:i + width].hex(' ')}" for i in range(0, len(data), width)] or ["(no data)"]


MEASURE_PAGES = 5  # 0 the summary, 1-4 the histograms (docs/spike-m0.md)
_EDGE_V1 = struct.Struct("<I7H")  # 18 bytes
_EDGE_V2 = struct.Struct("<I8H")  # 20 bytes: `skipped` at offset 4
_SUMMARY_V1 = struct.Struct("<4B2H3IH3H")  # up to offset 28
_SUMMARY_V2 = struct.Struct("<4B2H3I2H")  # up to offset 24


def decode_edges(block, version=2):
    """Decodes one edge block of the summary page (18 bytes in v1, 20 in v2)."""
    if version == 1:
        count, mean, mn, mx, p50, p99, armed_mean, armed_max = _EDGE_V1.unpack(block)
        skipped = None
    else:
        count, skipped, mean, mn, mx, p50, p99, armed_mean, armed_max = _EDGE_V2.unpack(block)
    return {"count": count, "skipped": skipped, "taken_mean": mean, "taken_min": mn, "taken_max": mx,
            "taken_p50": p50, "taken_p99": p99, "armed_mean": armed_mean, "armed_max": armed_max}


MEASURE_VERSIONS = (1, 2, 3)
# Version 2's pass mean saturates at this many ns (a u16).
PASS_MEAN_CAP_V2 = 65535


def decode_summary(page):
    """Decodes page 0 of the measure request (layout versions 1, 2 and 3,
    docs/spike-m0.md "Measure stats request"). Version 3 has the pass
    mean's shift in byte 3; `pass_mean_capped` is true for a version 2
    mean at its cap (the true mean may be longer).

    Returns None for a short page or a version it does not know; the
    caller then shows a hex dump.
    """
    if len(page) < 64 or page[0] not in MEASURE_VERSIONS:
        return None
    if page[0] == 1:
        (version, flags, interfaces, _, debounce_us, bucket_us, uptime_ms, reports,
         pass_count, pass_mean_ns, pass_min_us, pass_max_us, _) = _SUMMARY_V1.unpack_from(page)
        keys, injected = decode_edges(page[28:46], 1), decode_edges(page[46:64], 1)
    else:
        (version, flags, interfaces, shift, debounce_us, bucket_us, uptime_ms, reports,
         pass_count, pass_mean, pass_max_us) = _SUMMARY_V2.unpack_from(page)
        # Version 2 has 0 in byte 3.
        pass_mean_ns = pass_mean << shift if version >= 3 else pass_mean
        pass_min_us = None
        keys, injected = decode_edges(page[24:44]), decode_edges(page[44:64])
    return {"version": version, "inject": bool(flags & 1), "interfaces": interfaces,
            "debounce_us": debounce_us, "bucket_us": bucket_us, "uptime_ms": uptime_ms,
            "reports": reports, "pass_count": pass_count, "pass_mean_ns": pass_mean_ns,
            "pass_mean_capped": version == 2 and pass_mean_ns == PASS_MEAN_CAP_V2,
            "pass_min_us": pass_min_us, "pass_max_us": pass_max_us,
            "keys": keys, "injected": injected}


def decode_histogram(lo, hi):
    """Joins two histogram pages (32 u16 buckets each) into 64 counts."""
    return list(struct.unpack("<32H", lo[:64])) + list(struct.unpack("<32H", hi[:64]))


def decode_measure(pages):
    """Text lines for the measure pages: the summary, then the histograms."""
    summary = decode_summary(pages[0]) if pages else None
    if summary is None:
        if not pages or not pages[0]:
            return ["unknown layout; no data"]
        lines = [f"unknown layout (version {pages[0][0]}, {len(pages[0])} bytes); "
                 f"known: {', '.join(map(str, MEASURE_VERSIONS))}. Raw pages:"]
        for i, page in enumerate(pages):
            lines += [f"page {i}:"] + hexdump(page)
        return lines
    s = summary
    lines = [f"layout v{s['version']}, {s['interfaces']} interface(s), "
             f"{'inject build' if s['inject'] else 'measure build'}, debounce {s['debounce_us']} us",
             f"uptime {s['uptime_ms'] / 1000:.1f} s, reports {s['reports']}",
             f"input pass: {s['pass_count']} timed, mean "
             + (">= " if s["pass_mean_capped"] else "")
             + f"{s['pass_mean_ns'] / 1000:.2f} us"
             + (" (the v2 cap)" if s["pass_mean_capped"] else "") + ", "
             + (f"min {s['pass_min_us']} us, " if s["pass_min_us"] is not None else "")
             + f"max {s['pass_max_us']} us"]
    for name, page_lo in (("keys", 1), ("injected", 3)):
        e = s[name]
        skipped = f" ({e['skipped']} skipped: waited over 20 ms for the host)" if e["skipped"] else ""
        lines.append(f"{name}: {e['count']} edges{skipped}; edge->taken mean {e['taken_mean']} us, "
                     f"min {e['taken_min']}, p50 <= {e['taken_p50']}, p99 <= {e['taken_p99']}, "
                     f"max {e['taken_max']}; edge->armed mean {e['armed_mean']}, max {e['armed_max']}")
        if e["count"] and len(pages) > page_lo + 1:
            hist = decode_histogram(pages[page_lo], pages[page_lo + 1])
            width = s["bucket_us"] or 64
            for i, n in enumerate(hist):
                if n:
                    top = "+" if i == len(hist) - 1 else f"-{width * (i + 1)}"
                    lines.append(f"  {width * i:>5}{top:<6} us  {n}")
    return lines

"""Unit tests for hwlib. Run from tools/hwtest: python3 -m unittest"""

import struct
import unittest
from pathlib import Path

import hwlib

FIXTURE = (Path(__file__).resolve().parents[2]
           / "crates/padii-identity/tests/fixtures/xinput-s16-gp2040.bin")


def mon_hdr(etype="C", xfer=hwlib.XFER_INT, epnum=0x81, devnum=13, busnum=3,
            ts_sec=100, ts_usec=250, status=0, len_urb=20, len_cap=20):
    """Builds a synthetic 64-byte usbmon header."""
    head = struct.pack("<QcBBBHbbqiiII", 0xDEAD, etype.encode(), xfer, epnum, devnum, busnum,
                       0, 0, ts_sec, ts_usec, status, len_urb, len_cap)
    return head + bytes(64 - len(head))


class Descriptors(unittest.TestCase):
    def test_real_fixture(self):
        dev = hwlib.parse_descriptors(FIXTURE.read_bytes())
        self.assertEqual((dev["idVendor"], dev["idProduct"]), (0x045E, 0x028E))
        self.assertEqual(dev["bcdDevice"], 0x0114)
        self.assertEqual(dev["bMaxPacketSize0"], 64)
        (cfg,) = dev["configs"]
        self.assertEqual(cfg["bNumInterfaces"], 4)
        self.assertEqual(cfg["wTotalLength"], 153)
        self.assertEqual([i["bInterfaceNumber"] for i in cfg["interfaces"]], [0, 1, 2, 3])
        eps = cfg["interfaces"][0]["endpoints"]
        self.assertEqual([(e["address"], e["type"], e["bInterval"]) for e in eps],
                         [(0x81, "interrupt", 1), (0x02, "interrupt", 8)])
        self.assertEqual(cfg["interfaces"][0]["extra"], [(0x21, 17)])
        self.assertEqual(cfg["interfaces"][3]["endpoints"], [])
        self.assertTrue(any("bInterval 1" in line for line in hwlib.describe(dev)))

    def test_synthetic(self):
        devd = bytes([18, 1, 0, 2, 0, 0, 0, 64, 0x09, 0x12, 0x01, 0x00, 0, 1, 1, 2, 3, 1])
        cfg = bytes([9, 2, 25, 0, 1, 1, 0, 0x80, 50])
        ifd = bytes([9, 4, 0, 0, 1, 3, 0, 0, 0])
        epd = bytes([7, 5, 0x81, 3, 8, 0, 4])
        dev = hwlib.parse_descriptors(devd + cfg + ifd + epd)
        self.assertEqual(dev["idVendor"], 0x1209)
        ep = dev["configs"][0]["interfaces"][0]["endpoints"][0]
        self.assertEqual((ep["dir"], ep["wMaxPacketSize"], ep["bInterval"]), ("IN", 8, 4))

    def test_bad_length(self):
        blob = FIXTURE.read_bytes()
        with self.assertRaises(ValueError):
            hwlib.parse_descriptors(blob[:20])  # a config cut in half
        with self.assertRaises(ValueError):
            hwlib.parse_descriptors(b"\x00" * 18)


class HexDiff(unittest.TestCase):
    def test_equal(self):
        self.assertEqual(hwlib.hex_diff(b"abc", b"abc"), [])

    def test_mismatch_and_length(self):
        blob = FIXTURE.read_bytes()
        other = bytearray(blob)
        other[0x0C] = 0x15  # bcdDevice low byte
        lines = hwlib.hex_diff(blob, bytes(other) + b"\x00")
        self.assertIn("length: expected 171, actual 172", lines[0])
        self.assertIn("offset 0x00c: expected 14, actual 15", lines[1])

    def test_limit(self):
        lines = hwlib.hex_diff(bytes(20), bytes([1]) * 20, limit=3)
        self.assertEqual(len(lines), 4)
        self.assertIn("17 more", lines[-1])


class Usbmon(unittest.TestCase):
    def test_parse(self):
        ev = hwlib.parse_mon_hdr(mon_hdr(ts_sec=2, ts_usec=5))
        self.assertEqual((ev.type, ev.xfer_type, ev.epnum, ev.devnum, ev.busnum),
                         ("C", hwlib.XFER_INT, 0x81, 13, 3))
        self.assertEqual(ev.ts_us, 2_000_005)
        self.assertEqual((ev.len_urb, ev.len_cap), (20, 20))

    def test_filter(self):
        ok = hwlib.parse_mon_hdr(mon_hdr())
        self.assertTrue(hwlib.is_report(ok, 13))
        self.assertTrue(hwlib.is_report(ok, 13, 0x81))
        self.assertFalse(hwlib.is_report(ok, 13, 0x83))
        for bad in (mon_hdr(etype="S"), mon_hdr(devnum=12), mon_hdr(epnum=0x02),
                    mon_hdr(xfer=hwlib.XFER_BULK), mon_hdr(status=-104), mon_hdr(len_urb=0)):
            self.assertFalse(hwlib.is_report(hwlib.parse_mon_hdr(bad), 13))

    def test_short(self):
        with self.assertRaises(ValueError):
            hwlib.parse_mon_hdr(bytes(10))


def ring_event(ts_usec, data=b"", **kw):
    """One ring event: a header, then the data padded to 64 bytes."""
    hdr = mon_hdr(ts_sec=0, ts_usec=ts_usec, len_cap=len(data), **kw)
    body = hdr + data
    return body + bytes(-len(body) % 64)


def filler(size):
    """The kernel's filler at the end of the ring (mon_buff_area_fill)."""
    return mon_hdr(etype="@", xfer=0, epnum=0, devnum=0, busnum=0, ts_sec=0, ts_usec=0,
                   len_urb=0, len_cap=size - 64) + bytes(size - 64)


class UsbmonRing(unittest.TestCase):
    def test_sizes(self):
        self.assertEqual(hwlib.mon_event_size(mon_hdr(len_cap=0)), 64)
        self.assertEqual(hwlib.mon_event_size(mon_hdr(len_cap=20)), 128)
        self.assertEqual(hwlib.mon_event_size(mon_hdr(len_cap=64)), 128)
        self.assertEqual(hwlib.mon_event_size(mon_hdr(len_cap=65)), 192)
        iso = bytearray(mon_hdr(len_cap=8))
        struct.pack_into("<I", iso, 60, 2)  # two iso descriptors
        self.assertEqual(hwlib.mon_event_size(bytes(iso)), 128)  # 64 + 32 + 8

    def test_offsets_in_ring(self):
        ring = bytearray(1024)
        a = ring_event(1000, bytes(range(20)))
        b = ring_event(2000, bytes([7] * 20), etype="S")
        ring[256:256 + len(a)] = a
        ring[384:384 + len(b)] = b
        evs = hwlib.mon_events(ring, [256, 384])
        self.assertEqual([(e.type, e.ts_us) for e, _ in evs], [("C", 1000), ("S", 2000)])
        self.assertEqual(evs[0][1], bytes(range(20)))
        self.assertEqual(evs[1][1], bytes([7] * 20))
        self.assertEqual(hwlib.mon_events(ring, [256], max_data=4)[0][1], bytes(range(4)))

    def test_wrap_around(self):
        # Three events of 128 bytes in a 512-byte ring, from offset 320:
        # the second does not fit in the last 64 bytes, so the kernel puts
        # a filler there and the event at offset 0.
        ring = bytearray(512)
        ring[320:448] = ring_event(1000, b"\x01" * 20)
        ring[448:512] = filler(64)
        ring[0:128] = ring_event(2000, b"\x02" * 20)
        ring[128:256] = ring_event(3000, b"\x03" * 20)
        offs = hwlib.mon_walk(ring, 320, 4)
        self.assertEqual(offs, [320, 448, 0, 128])
        evs = hwlib.mon_events(ring, offs)
        self.assertEqual([e.ts_us for e, _ in evs], [1000, 2000, 3000])
        self.assertEqual([d[0] for _, d in evs], [1, 2, 3])
        self.assertTrue(all(hwlib.is_report(e, 13) for e, _ in evs))

    def test_bad_offsets(self):
        ring = bytearray(256)
        with self.assertRaises(ValueError):
            hwlib.mon_events(ring, [224])  # header past the end
        ring[128:256] = ring_event(1, b"x" * 20)
        struct.pack_into("<I", ring, 128 + 36, 200)  # len_cap past the end
        with self.assertRaises(ValueError):
            hwlib.mon_events(ring, [128])
        with self.assertRaises(ValueError):
            hwlib.mon_walk(ring, 256, 1)


class Stats(unittest.TestCase):
    def test_steady_1khz(self):
        s = hwlib.interval_stats([i * 1000 for i in range(1001)])
        self.assertAlmostEqual(s["rate_hz"], 1000.0)
        self.assertEqual((s["p50_ms"], s["p99_ms"], s["max_ms"], s["gaps"]), (1.0, 1.0, 1.0, 0))
        self.assertEqual((s["min_ms"], s["whole_ms"]), (1.0, 1.0))

    def test_send_on_change(self):
        # Taps: reports at whole ms with host jitter, then one off the grid.
        ts = [0, 1_050, 9_020, 10_500, 149_910]
        s = hwlib.interval_stats(ts)
        # intervals 1050 and 7970 are whole ms (within 0.1); 1480 and 139410 are not
        self.assertAlmostEqual(s["whole_ms"], 2 / 4)
        self.assertEqual(s["min_ms"], 1.05)

    def test_whole_ms(self):
        self.assertTrue(hwlib.on_whole_ms(1000))
        self.assertTrue(hwlib.on_whole_ms(2900))
        self.assertTrue(hwlib.on_whole_ms(3100))
        self.assertFalse(hwlib.on_whole_ms(3101))
        self.assertFalse(hwlib.on_whole_ms(1500))
        self.assertFalse(hwlib.on_whole_ms(50))  # 0 ms is not a poll interval

    def test_gaps(self):
        ts = [i * 1000 for i in range(100)] + [101_000, 104_000]  # gaps of 2 ms and 3 ms
        s = hwlib.interval_stats(ts)
        self.assertEqual(s["gaps"], 2)
        self.assertEqual(s["max_ms"], 3.0)
        self.assertEqual(s["p50_ms"], 1.0)
        self.assertEqual(s["p99_ms"], 2.0)

    def test_too_few(self):
        self.assertIsNone(hwlib.interval_stats([5]))

    def test_percentile(self):
        v = list(range(1, 101))
        self.assertEqual(hwlib.percentile(v, 50), 50)
        self.assertEqual(hwlib.percentile(v, 99), 99)
        self.assertEqual(hwlib.percentile(v, 100), 100)
        self.assertEqual(hwlib.percentile([7], 99), 7)


class Keys(unittest.TestCase):
    def test_tokens(self):
        self.assertEqual(hwlib.event_token(hwlib.EV_KEY, 0x130, 1), "BTN_A")
        self.assertIsNone(hwlib.event_token(hwlib.EV_KEY, 0x130, 0))
        self.assertEqual(hwlib.event_token(hwlib.EV_ABS, 0x11, -1, 0, 2), "ABS_HAT0Y-")
        self.assertEqual(hwlib.event_token(hwlib.EV_ABS, 0x02, 255, 0, 255), "ABS_Z+")
        self.assertIsNone(hwlib.event_token(hwlib.EV_ABS, 0x02, 20, 0, 255))
        self.assertIsNone(hwlib.event_token(hwlib.EV_SYN, 0, 0))

    def test_key_table(self):
        self.assertEqual(len(hwlib.S16_KEYS), 20)
        self.assertEqual(len({k.gpio for k in hwlib.S16_KEYS}), 20)

    def test_judge(self):
        self.assertEqual(hwlib.judge_key({"BTN_A"}, {"BTN_A"}), "ok")
        self.assertEqual(hwlib.judge_key(set(), {"BTN_A"}), "no event")
        self.assertEqual(hwlib.judge_key({"BTN_B"}, {"BTN_A"}), "unexpected")
        self.assertEqual(hwlib.judge_key(set(), set()), "ok")
        self.assertEqual(hwlib.judge_key({"KEY_A"}, None), "recorded")


class Measure(unittest.TestCase):
    def pages(self):
        keys = struct.pack("<I7H", 10, 1900, 1100, 2700, 1984, 2688, 950, 1200)
        summary = struct.pack("<4B2H3IH3H", 1, 1, 4, 0, 5000, 64, 12345, 999, 1000, 4200, 3, 9, 0)
        page0 = summary + keys + bytes(18)
        self.assertEqual(len(page0), 64)
        hist = [0] * 64
        hist[29] = 7
        hist[63] = 3
        return [page0, struct.pack("<32H", *hist[:32]), struct.pack("<32H", *hist[32:]),
                bytes(64), bytes(64)]

    def test_summary(self):
        s = hwlib.decode_summary(self.pages()[0])
        self.assertTrue(s["inject"])
        self.assertEqual(s["interfaces"], 4)
        self.assertEqual(s["pass_mean_ns"], 4200)
        self.assertEqual(s["keys"]["taken_p99"], 2688)
        self.assertEqual(s["injected"]["count"], 0)

    def test_lines(self):
        lines = hwlib.decode_measure(self.pages())
        text = "\n".join(lines)
        self.assertIn("keys: 10 edges", text)
        self.assertIn(" 1856-1920  us  7", text)
        self.assertIn(" 4032+      us  3", text)

    def test_unknown_layout(self):
        self.assertIn("unknown layout", hwlib.decode_measure([bytes(64)])[0])

    def test_hexdump(self):
        lines = hwlib.decode_measure([bytes(range(20))])
        self.assertEqual(lines[1], "page 0:")
        self.assertEqual(lines[2], "0000: " + bytes(range(16)).hex(" "))
        self.assertEqual(lines[3], "0010: 10 11 12 13")

    def test_version_2(self):
        keys = struct.pack("<I8H", 10, 3, 700, 64, 2200, 768, 2240, 30, 60)
        summary = struct.pack("<4B2H3I2H", 2, 1, 4, 0, 5000, 64, 12345, 999, 1000, 6100, 203)
        page0 = summary + keys + bytes(20)
        self.assertEqual(len(page0), 64)
        s = hwlib.decode_summary(page0)
        self.assertIsNone(s["pass_min_us"])
        self.assertEqual(s["pass_max_us"], 203)
        self.assertEqual(s["keys"]["skipped"], 3)
        self.assertEqual(s["keys"]["taken_p99"], 2240)
        text = "\n".join(hwlib.decode_measure([page0] + [bytes(64)] * 4))
        self.assertIn("keys: 10 edges (3 skipped", text)
        self.assertIn("mean 6.10 us, max 203 us", text)

    def test_version_2_at_its_cap(self):
        # Version 2's pass mean stops at 65535 ns: shown as a lower bound.
        summary = struct.pack("<4B2H3I2H", 2, 1, 4, 0, 5000, 64, 12345, 999, 1000, 65535, 872)
        page0 = summary + bytes(40)
        s = hwlib.decode_summary(page0)
        self.assertTrue(s["pass_mean_capped"])
        text = "\n".join(hwlib.decode_measure([page0] + [bytes(64)] * 4))
        self.assertIn("mean >= 65.53 us (the v2 cap), max 872 us", text)

    def test_version_3_shift(self):
        # docs/spike-m0.md, version 3: byte 3 is the shift; the spec's
        # example is 150 us as 37 500 (7C 92) with shift 2.
        page0 = bytes([3, 1, 4, 2]) + struct.pack("<2H3I", 5000, 64, 12345, 999, 1000)
        page0 += bytes([0x7C, 0x92]) + struct.pack("<H", 977) + bytes(40)
        self.assertEqual(len(page0), 64)
        s = hwlib.decode_summary(page0)
        self.assertEqual(s["version"], 3)
        self.assertEqual(s["pass_mean_ns"], 150_000)
        self.assertFalse(s["pass_mean_capped"])
        text = "\n".join(hwlib.decode_measure([page0] + [bytes(64)] * 4))
        self.assertIn("mean 150.00 us, max 977 us", text)

    def test_unknown_version(self):
        # An unknown version: a hex dump of every page, no guess.
        pages = self.pages()
        pages[0] = bytes([9]) + pages[0][1:]
        self.assertIsNone(hwlib.decode_summary(pages[0]))
        lines = hwlib.decode_measure(pages)
        self.assertIn("unknown layout (version 9, 64 bytes)", lines[0])
        self.assertEqual(sum(1 for line in lines if line.startswith("page ")), 5)
        self.assertNotIn("edges", "\n".join(lines))

    def test_no_data(self):
        self.assertEqual(hwlib.decode_measure([]), ["unknown layout; no data"])
        self.assertEqual(hwlib.decode_measure([b""]), ["unknown layout; no data"])

    def test_reset_request(self):
        self.assertEqual(hwlib.MEASURE_RESET, (0x40, 0x4D, 1, 0, 0))


if __name__ == "__main__":
    unittest.main()


//! `padctl capture`: the capture log on the pad (2026-11-11) as text.
//!
//! Lines that start with `#` are the log's header; each other line is one
//! entry, `t_us dir ep len hex` (padii-proto's `capture::Entry`): `t_us` in
//! µs since the pad's boot, `dir` `setup`, `out`, `in` or `event`, `ep`
//! the endpoint address in hex, `len` the packet's length, the bytes in
//! hex with no spaces (`-`: the length only). An event has `-` for `ep`
//! and `len`, and its name for the hex. A `dir` with `h-` is an entry of
//! the host port (the capture proxy, stage 2).

use padii_proto::capture::Capture;
use std::fmt::Write as _;

/// The warning line of a log from the `xsm3` build: it can hold the
/// console's XSM3 challenges.
pub const XSM3_WARNING: &str = "made with the xsm3 build: keep it private";

/// The note of a log of the capture proxy (2026-11-11, stage 2).
pub const PROXY_NOTE: &str =
    "the capture proxy: `h-` lines are the host port (the pad sent `h-setup` and `h-out`); keep it private";

/// The log as text: the header lines, then one line for each entry.
pub fn text(bytes: &[u8]) -> Result<String, String> {
    let c = Capture::parse(bytes).map_err(|e| e.to_string())?;
    let stop = c.stop.map_or("unknown", padii_proto::capture::Stop::name);
    let mut s = String::new();
    let _ =
        writeln!(s, "# capture: {} bytes, {} entries, {} dropped when the log was full", c.len(), c.entries, c.dropped);
    if c.is_xsm3() {
        let _ = writeln!(s, "# warning: {XSM3_WARNING}");
    }
    if c.is_proxy() {
        let _ = writeln!(s, "# {PROXY_NOTE}");
    }
    let _ = writeln!(s, "# stream reports not in full: {}", c.skipped);
    let _ = writeln!(s, "# repeated OUT packets not in full: {}", c.repeated());
    let _ = writeln!(s, "# stopped: {stop}, at {} us", c.stop_us);
    let _ = writeln!(s, "# t_us dir ep len hex (t_us: since the pad's boot)");
    for e in c.iter() {
        match e {
            Ok(e) => {
                let _ = writeln!(s, "{e}");
            }
            Err(e) => {
                let _ = writeln!(s, "# a broken entry: {e}; the rest is not read");
                break;
            }
        }
    }
    Ok(s)
}

/// The log came from the `xsm3` build (header byte 6). False for a log
/// that does not read.
pub fn is_xsm3(bytes: &[u8]) -> bool {
    Capture::parse(bytes).is_ok_and(|c| c.is_xsm3())
}

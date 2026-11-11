//! `padctl capture`: the capture log on the pad (2026-11-11) as text.
//!
//! Lines that start with `#` are the log's header; each other line is one
//! entry, `t_us dir ep len hex` (pad-proto's `capture::Entry`): `t_us` in
//! µs since the pad's boot, `dir` `setup`, `out`, `in` or `event`, `ep`
//! the endpoint address in hex, `len` the packet's length, the bytes in
//! hex with no spaces (`-`: the length only). An event has `-` for `ep`
//! and `len`, and its name for the hex.

use pad_proto::capture::Capture;
use std::fmt::Write as _;

/// The log as text: the header lines, then one line for each entry.
pub fn text(bytes: &[u8]) -> Result<String, String> {
    let c = Capture::parse(bytes).map_err(|e| e.to_string())?;
    let stop = c.stop.map_or("unknown", pad_proto::capture::Stop::name);
    let mut s = String::new();
    let _ =
        writeln!(s, "# capture: {} bytes, {} entries, {} dropped when the log was full", c.len(), c.entries, c.dropped);
    let _ = writeln!(s, "# stream reports (0x30) not in full: {}", c.skipped);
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

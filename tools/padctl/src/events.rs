//! `padctl events`: reads the input events for some seconds, prints each
//! one, and sums up `queued_us` (design §8.10) for the down and the up
//! edges apart.

use padii_proto::msg::{EventKind, InputEdge};

/// The `queued_us` of the edges of one direction.
#[derive(Default)]
pub struct Queued {
    pub values: Vec<u16>,
    /// Edges with no `queued_us` (a firmware before 2026-11-02).
    pub missing: usize,
}

impl Queued {
    pub fn add(&mut self, e: &InputEdge) {
        match e.queued_us {
            Some(q) => self.values.push(q),
            None => self.missing += 1,
        }
    }

    /// `n, median, p95, max` in µs, or "none".
    pub fn summary(&self) -> String {
        if self.values.is_empty() {
            return format!("none ({} with no queued_us)", self.missing);
        }
        let mut v = self.values.clone();
        v.sort_unstable();
        let at = |p: usize| v[(v.len() - 1) * p / 100];
        let over = v.iter().filter(|q| **q > 1000).count();
        format!("n {}, median {} µs, p95 {} µs, max {} µs, {} over 1000 µs", v.len(), at(50), at(95), at(100), over)
    }
}

/// One event as a line.
pub fn line(seq: u16, time_us: u32, kind: Option<&EventKind>) -> String {
    match kind {
        Some(EventKind::Input(e)) => format!(
            "{seq:5} {time_us:10} key {:2} {:4} queued_us {}",
            e.key,
            if e.down { "down" } else { "up" },
            e.queued_us.map_or_else(|| "-".to_string(), |q| q.to_string())
        ),
        Some(k) => format!("{seq:5} {time_us:10} {k:?}"),
        None => format!("{seq:5} {time_us:10} (a kind from a newer pad)"),
    }
}

//! The SVG of a model's top face: each key at its position, in its shape
//! (round or pill), with its name, and optional marks (a tint and a text
//! on a set of keys).
//!
//! The look is the one of the docs site's keymap drawings (keymap-drawer
//! with `draw_key_sides`): a key is a side shape with a lighter top face
//! above it, a thin grey stroke, bold monospace text; a held key is pale
//! yellow, a combo key pale blue. The drawing sits on its own light pane,
//! so it reads on a light and on a dark page, also as an `<img>`. Inlined
//! in a page whose `<html>` has the class `dark` (the site's dark theme),
//! the style block switches to dark colours.

use padii_boards::{Face, KEY_NAMES, Key, KeyId, Model, Shape, Status};
use std::fmt::Write as _;

/// The width of the drawing, in px. The plate fills it, less [`PAD`] on
/// each side, so the text stays readable when a page shows it 600 px wide.
pub const WIDTH: f64 = 640.0;
const PAD: f64 = 20.0;
/// The room for the title above the plate.
const TITLE_H: f64 = 30.0;
/// The size of a note line under the plate.
const NOTE_SIZE: f64 = 11.0;
/// The width of a character of the monospace fonts, in font sizes
/// (0xProto and DejaVu Sans Mono are about 0.6).
const CHAR_W: f64 = 0.62;
/// The top face of a key: its diameter, and how far it sits above the
/// centre of the side shape, in diameters (keymap-drawer's key: a 40 px
/// top on a 52 px side, 4 px up; a little larger here for the text).
const TOP: f64 = 0.84;
const TOP_UP: f64 = 0.06;
/// A key narrower than this (px) has its text beside it, so all the
/// small keys of a row look the same.
const SMALL_D: f64 = 40.0;

/// The font list: the site serves 0xProto; the rest are fallbacks.
pub const FONTS: &str = "\"0xProto\", ui-monospace, \"DejaVu Sans Mono\", \"Noto Sans Mono\", monospace";

/// The colour of a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tint {
    Plain,
    /// keymap-drawer's held key (sofleii's `#ffc`).
    Held,
    /// keymap-drawer's combo colour (`#cdf`): keys held together.
    Combo,
    /// The site's accent colour: the Fn key.
    Accent,
}

impl Tint {
    pub const fn class(self) -> &'static str {
        match self {
            Tint::Plain => "plain",
            Tint::Held => "held",
            Tint::Combo => "combo",
            Tint::Accent => "accent",
        }
    }

    pub fn from_class(s: &str) -> Option<Tint> {
        [Tint::Plain, Tint::Held, Tint::Combo, Tint::Accent].into_iter().find(|t| t.class() == s)
    }
}

/// A mark on a key: its tint and the text under its name (empty: the
/// name only).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mark {
    pub tint: Tint,
    pub text: String,
}

/// One drawing.
#[derive(Clone, Debug)]
pub struct Figure {
    pub model: &'static Model,
    pub title: String,
    /// The lines under the plate.
    pub notes: Vec<String>,
    /// The marked keys. A key not here is drawn plain.
    pub marks: Vec<(KeyId, Mark)>,
    /// Plain keys show their second name (the Xbox print of the model
    /// file, or "Fn" on the Fn key).
    pub prints: bool,
}

impl Figure {
    pub fn mark(&self, id: KeyId) -> Option<&Mark> {
        self.marks.iter().find(|(k, _)| *k == id).map(|(_, m)| m)
    }
}

/// The name of a key as the OLED shows it (the learn-mode history, the
/// turbo banner): the board's input name in capitals.
pub fn key_name(id: KeyId) -> String {
    KEY_NAMES.get(usize::from(id.0)).map_or_else(|| "?".to_string(), |n| n.to_ascii_uppercase())
}

/// The key ID of an input name (`b1`, `l3b`).
pub fn key_id(name: &str) -> Option<KeyId> {
    let i = KEY_NAMES.iter().position(|n| n.eq_ignore_ascii_case(name))?;
    u8::try_from(i).ok().map(KeyId)
}

/// The fields of the model file that no real pad checked yet, for a note.
pub fn unverified_fields(model: &Model) -> Vec<&'static str> {
    let s = model.status;
    [("keys", s.keys), ("LEDs", s.leds), ("positions", s.positions), ("labels", s.labels)]
        .into_iter()
        .filter(|(_, st)| *st == Status::Unverified)
        .map(|(n, _)| n)
        .collect()
}

/// A line of text in a key or beside it.
#[derive(Clone, Debug)]
struct Line {
    text: String,
    size: f64,
    /// `name`, `sub` or `cap`.
    class: &'static str,
}

/// A key in px: the centre of its side shape, its diameter, and its
/// length along `angle` (the diameter for a round key).
#[derive(Clone, Copy, Debug)]
struct Geo {
    x: f64,
    y: f64,
    d: f64,
    len: f64,
    angle: u16,
}

impl Geo {
    /// The half extent on the y axis.
    fn half_h(&self) -> f64 {
        let a = f64::from(self.angle).to_radians();
        let straight = (self.len - self.d).max(0.0);
        (straight * a.sin().abs() + self.d) / 2.0
    }

    fn half_w(&self) -> f64 {
        let a = f64::from(self.angle).to_radians();
        let straight = (self.len - self.d).max(0.0);
        (straight * a.cos().abs() + self.d) / 2.0
    }
}

fn num(v: f64) -> String {
    let s = format!("{v:.1}");
    s.strip_suffix(".0").map_or(s.clone(), str::to_string)
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// `text` in lines of at most `max` characters, split at spaces. `None`
/// when one word is longer.
fn wrap(text: &str, max: usize) -> Option<Vec<String>> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        if word.chars().count() > max {
            return None;
        }
        match lines.last_mut() {
            Some(l) if l.chars().count() + 1 + word.chars().count() <= max => {
                l.push(' ');
                l.push_str(word);
            }
            _ => lines.push(word.to_string()),
        }
    }
    Some(lines)
}

fn width(line: &Line) -> f64 {
    line.text.chars().count() as f64 * line.size * CHAR_W
}

fn height(lines: &[Line]) -> f64 {
    lines.iter().map(|l| l.size * 1.2).sum()
}

/// The text of a key, at a scale: its name, then the mark's text or the
/// print. `max_w` wraps the text.
fn key_lines(name: &str, second: Option<&str>, marked: bool, scale: f64, max_w: f64) -> Option<Vec<Line>> {
    let (name_size, second_size, second_class) =
        if marked { (9.0 * scale, 11.0 * scale, "cap") } else { (12.0 * scale, 10.0 * scale, "sub") };
    let mut lines = vec![Line { text: name.to_string(), size: name_size, class: if marked { "sub" } else { "name" } }];
    if let Some(s) = second.filter(|s| !s.is_empty()) {
        let max = (max_w / (second_size * CHAR_W)).floor() as usize;
        for t in wrap(s, max.max(1))? {
            lines.push(Line { text: t, size: second_size, class: second_class });
        }
    }
    Some(lines)
}

/// The lines inside a key of diameter `d`, at the largest scale that fits.
fn fit_inside(name: &str, second: Option<&str>, marked: bool, d: f64) -> Option<Vec<Line>> {
    let (max_w, max_h) = (0.86 * d, 0.74 * d);
    [1.0, 0.9, 0.8].into_iter().find_map(|scale| {
        let lines = key_lines(name, second, marked, scale, max_w)?;
        let fits = lines.iter().all(|l| width(l) <= max_w) && height(&lines) <= max_h;
        fits.then_some(lines)
    })
}

/// The room above and below key `i`, in px: to the nearest key in the
/// same column of the same face, or to the plate's edge.
fn room(geos: &[Geo], i: usize, plate_top: f64, plate_bottom: f64) -> (f64, f64) {
    let g = geos[i];
    let (top, bottom) = (g.y - g.half_h(), g.y + g.half_h());
    let (mut above, mut below) = (top - plate_top, plate_bottom - bottom);
    for (j, o) in geos.iter().enumerate() {
        if j == i || (o.x - g.x).abs() >= o.half_w() + g.half_w() {
            continue;
        }
        if o.y < g.y {
            above = above.min(top - (o.y + o.half_h()));
        } else {
            below = below.min((o.y - o.half_h()) - bottom);
        }
    }
    (above, below)
}

const STYLE: &str = r#"
svg.pad-layout { font-family: FONTS; font-weight: bold; font-variant-ligatures: none; }
.pad-layout .pane { fill: #f9f9f9; stroke: #c6c6c6; stroke-width: 1; }
.pad-layout .plate { fill: #f2f2f2; stroke: #c9cccf; stroke-width: 1; }
.pad-layout .side, .pad-layout .top { stroke: #c9cccf; stroke-width: 1; }
.pad-layout .plain .side { fill: #dddfe1; }
.pad-layout .plain .top { fill: #f6f8fa; }
.pad-layout .held .side { fill: #e6e6b8; }
.pad-layout .held .top { fill: #ffffcc; }
.pad-layout .combo .side { fill: #b8c7e6; }
.pad-layout .combo .top { fill: #ccddff; }
.pad-layout .accent .side { fill: #155a2b; stroke: #155a2b; }
.pad-layout .accent .top { fill: #1b6d35; stroke: #1b6d35; }
.pad-layout text { fill: #24292e; text-anchor: middle; }
.pad-layout text.sub { fill: #5e5e5e; }
.pad-layout .accent text.in { fill: #ffffff; }
.pad-layout text.title { text-anchor: start; }
.pad-layout text.note { text-anchor: start; font-weight: normal; fill: #474747; }
.dark .pad-layout .pane { fill: #131313; stroke: #474747; }
.dark .pad-layout .plate { fill: #000000; stroke: #474747; }
.dark .pad-layout .side, .dark .pad-layout .top { stroke: #5e5e5e; }
.dark .pad-layout .plain .side { fill: #1b1b1b; }
.dark .pad-layout .plain .top { fill: #2a2a2a; }
.dark .pad-layout .held .side { fill: #4a4618; }
.dark .pad-layout .held .top { fill: #5f5a22; }
.dark .pad-layout .combo .side { fill: #23304a; }
.dark .pad-layout .combo .top { fill: #2f4066; }
.dark .pad-layout .accent .side { fill: #6fbf80; stroke: #6fbf80; }
.dark .pad-layout .accent .top { fill: #8ad89a; stroke: #8ad89a; }
.dark .pad-layout text { fill: #e2e2e2; }
.dark .pad-layout text.sub { fill: #c6c6c6; }
.dark .pad-layout .accent text.in { fill: #00391a; }
.dark .pad-layout text.note { fill: #c6c6c6; }
"#;

/// The side shape or the top face of a key, scaled by `k` and moved up
/// by `up`.
fn shape(out: &mut String, g: &Geo, class: &str, k: f64, up: f64) {
    let (d, len, cy) = (g.d * k, g.len - g.d * (1.0 - k), g.y - up);
    if g.len <= g.d {
        let _ = writeln!(out, r#"<circle class="{class}" cx="{}" cy="{}" r="{}"/>"#, num(g.x), num(cy), num(d / 2.0));
    } else {
        let _ = writeln!(
            out,
            r#"<rect class="{class}" x="{}" y="{}" width="{}" height="{}" rx="{}" transform="rotate({} {} {})"/>"#,
            num(g.x - len / 2.0),
            num(cy - d / 2.0),
            num(len),
            num(d),
            num(d / 2.0),
            g.angle,
            num(g.x),
            num(cy),
        );
    }
}

/// Lines centred on `cx`, the block's top at `top`.
fn text_block(out: &mut String, lines: &[Line], cx: f64, top: f64, extra: &str) {
    let mut y = top;
    for l in lines {
        y += l.size * 1.2;
        // The baseline: a little above the bottom of the line's box.
        let base = y - l.size * 0.3;
        let class = if extra.is_empty() { l.class.to_string() } else { format!("{} {extra}", l.class) };
        let _ = writeln!(
            out,
            r#"<text class="{class}" x="{}" y="{}" font-size="{}">{}</text>"#,
            num(cx),
            num(base),
            num(l.size),
            esc(&l.text)
        );
    }
}

/// The second line of a plain key: the Fn mark, else the Xbox print.
fn print(model: &Model, key: &Key) -> Option<String> {
    if model.fn_key == Some(key.id) {
        return Some("Fn".to_string());
    }
    key.labels.xbox.map(str::to_string)
}

/// The SVG of `fig`.
pub fn render(fig: &Figure) -> String {
    let model = fig.model;
    let s = (WIDTH - 2.0 * PAD) / (f64::from(model.plate_width) / 10.0);
    let (ox, oy) = (PAD, PAD + TITLE_H);
    let plate_h = f64::from(model.plate_height) / 10.0 * s;
    let mm = |v: u16| f64::from(v) / 10.0 * s;

    // The keys of another face go in a row under the plate.
    let others: Vec<usize> = (0..model.keys.len()).filter(|&i| model.keys[i].face != Face::Top).collect();
    let row_y = oy + plate_h + 20.0 + mm(model.large) / 2.0;
    let geos: Vec<Geo> = model
        .keys
        .iter()
        .enumerate()
        .map(|(i, k)| {
            let d = mm(model.diameter(k.size));
            let (len, angle) = match k.shape {
                Shape::Round => (d, 0),
                Shape::Pill { length, angle } => (mm(length), angle),
            };
            let (x, y) = match others.iter().position(|&o| o == i) {
                None => (ox + mm(k.x), oy + mm(k.y)),
                Some(n) => (ox + mm(model.large) * (1.2 * n as f64 + 0.7), row_y),
            };
            Geo { x, y, d, len, angle }
        })
        .collect();

    let mut body = String::new();
    let _ = writeln!(
        body,
        r#"<rect class="plate" x="{}" y="{}" width="{}" height="{}" rx="12"/>"#,
        num(ox),
        num(oy),
        num(WIDTH - 2.0 * PAD),
        num(plate_h)
    );
    let mut bottom = oy + plate_h;
    if !others.is_empty() {
        bottom = row_y + mm(model.large) / 2.0 + 30.0;
    }

    for (i, key) in model.keys.iter().enumerate() {
        let g = geos[i];
        let mark = fig.mark(key.id);
        let tint = mark.map_or(Tint::Plain, |m| m.tint);
        let name = key_name(key.id);
        let second = match mark {
            Some(m) => Some(m.text.clone()),
            None if fig.prints => print(model, key),
            None => None,
        };
        let marked = mark.is_some_and(|m| !m.text.is_empty());
        let data = match mark {
            Some(m) => format!(r#" data-tint="{}" data-text="{}""#, tint.class(), esc(&m.text)),
            None => String::new(),
        };
        let _ = writeln!(
            body,
            r#"<g class="key {}" data-key="{}"{data}>"#,
            tint.class(),
            esc(KEY_NAMES.get(usize::from(key.id.0)).copied().unwrap_or("?"))
        );
        shape(&mut body, &g, "side", 1.0, 0.0);
        shape(&mut body, &g, "top", TOP, TOP_UP * g.d);
        let cy = g.y - TOP_UP * g.d;
        let inside = (g.d >= SMALL_D).then(|| fit_inside(&name, second.as_deref(), marked, g.d.min(g.len))).flatten();
        match inside {
            Some(lines) => text_block(&mut body, &lines, g.x, cy - height(&lines) / 2.0, "in"),
            None => {
                // Beside the key: the side with more room.
                let max_w = (g.half_w() * 2.0).max(52.0);
                let name_only = || vec![Line { text: name.clone(), size: 11.0, class: "name" }];
                let mut lines = key_lines(&name, second.as_deref(), marked, 0.95, max_w).unwrap_or_else(name_only);
                let (above, below) = room(&geos, i, oy, oy + plate_h);
                // No room for the print of a plain key: its name only.
                if !marked && height(&lines) + 3.0 > above.max(below) {
                    lines = name_only();
                }
                let h = height(&lines);
                let top = if h + 3.0 <= above || above >= below {
                    g.y - g.half_h() - 3.0 - h
                } else {
                    g.y + g.half_h() + 1.0
                };
                text_block(&mut body, &lines, g.x, top, "");
            }
        }
        body.push_str("</g>\n");
    }

    // The notes, wrapped to the width.
    let max = ((WIDTH - 2.0 * PAD) / (NOTE_SIZE * CHAR_W)).floor() as usize;
    let mut y = bottom + 8.0;
    for note in &fig.notes {
        for line in wrap(note, max).unwrap_or_else(|| vec![note.clone()]) {
            y += NOTE_SIZE * 1.4;
            let _ = writeln!(
                body,
                r#"<text class="note" x="{}" y="{}" font-size="{}">{}</text>"#,
                num(PAD),
                num(y),
                num(NOTE_SIZE),
                esc(&line)
            );
        }
    }
    let height = y + PAD;

    let mut out = String::new();
    let _ = writeln!(
        out,
        r#"<svg xmlns="http://www.w3.org/2000/svg" class="pad-layout" width="{w}" height="{h}" viewBox="0 0 {w} {h}" role="img" aria-label="{t}">"#,
        w = num(WIDTH),
        h = num(height),
        t = esc(&fig.title)
    );
    let _ = writeln!(out, "<title>{}</title>", esc(&fig.title));
    let _ = writeln!(out, "<style>{}</style>", STYLE.replace("FONTS", FONTS));
    let _ = writeln!(
        out,
        r#"<rect class="pane" x="0.5" y="0.5" width="{}" height="{}"/>"#,
        num(WIDTH - 1.0),
        num(height - 1.0)
    );
    let _ = writeln!(
        out,
        r#"<text class="title" x="{}" y="{}" font-size="14">{}</text>"#,
        num(PAD),
        num(PAD + 12.0),
        esc(&fig.title)
    );
    out.push_str(&body);
    out.push_str("</svg>\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrap_splits_at_spaces() {
        assert_eq!(wrap("Switch Pro", 6), Some(vec!["Switch".to_string(), "Pro".to_string()]));
        assert_eq!(wrap("Switch Pro", 10), Some(vec!["Switch Pro".to_string()]));
        assert_eq!(wrap("Keyboard", 4), None);
    }

    #[test]
    fn key_names_round_trip() {
        let id = key_id("l3b").unwrap();
        assert_eq!(key_name(id), "L3B");
        assert_eq!(key_id("B1"), key_id("b1"));
        assert_eq!(key_id("nope"), None);
    }
}

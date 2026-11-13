//! From learned keys to a model file in the `padii-boards` format
//! (`crates/padii-boards/boards/<board>/models/<model>.toml`), checked with
//! the same code as `padii-boards`' `build.rs` ([`padii_boards::spec`]).
//!
//! A model key names a board input, so the wizard reads the board file
//! (the [`Context`]): the default name of a key is the board's name for
//! its GPIO, and the board inputs never pressed are reported. With no
//! board file (a pad whose board is not in the tree), the names are the
//! user's, the model is checked against a board made of the learned
//! keys, and [`Draft::board_inputs_toml`] gives the `[[input]]` entries
//! for a new board file.
//!
//! Positions come from a coarse grid ([`Grid`]): the user puts each key
//! in a cell; the cell centre, in mm, is the position. A base model
//! (`--base`) gives each key its old cell, size, LEDs and labels: the
//! wizard cannot see LEDs or read the plate.

use crate::learner;
use padii_boards::spec::{self, BoardFile, KeyFile, ModelFile, Size, Status};
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

/// The placement grid: `cols` × `rows` cells of `pitch` mm. Cell
/// `(c, r)` has its centre at `((c + 1) × pitch, (r + 1) × pitch)`, so
/// a key of diameter `2 × pitch` in any cell is inside the plate of
/// `(cols + 1) × pitch` by `(rows + 1) × pitch`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    pub cols: u16,
    pub rows: u16,
    /// mm, at most one decimal.
    pub pitch: f64,
}

impl Default for Grid {
    /// 20 × 13 cells of 12 mm: a 252 × 168 mm plate, about the S16's,
    /// and half a large key per cell.
    fn default() -> Self {
        Self { cols: 20, rows: 13, pitch: 12.0 }
    }
}

/// A grid cell: column, row.
pub type Cell = (u16, u16);

impl Grid {
    /// The centre of a cell, in mm.
    pub fn centre(&self, (c, r): Cell) -> (f64, f64) {
        (round1((f64::from(c) + 1.0) * self.pitch), round1((f64::from(r) + 1.0) * self.pitch))
    }

    /// The cell nearest to a position in mm.
    pub fn cell_of(&self, x: f64, y: f64) -> Cell {
        let snap = |v: f64, n: u16| ((v / self.pitch).round() - 1.0).clamp(0.0, f64::from(n - 1)) as u16;
        (snap(x, self.cols), snap(y, self.rows))
    }

    /// The plate, in mm.
    pub fn plate(&self) -> (f64, f64) {
        (round1((f64::from(self.cols) + 1.0) * self.pitch), round1((f64::from(self.rows) + 1.0) * self.pitch))
    }
}

/// To one decimal, as the files take mm.
fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

/// What the wizard knows before the pad: the board file and a base
/// model, both optional.
#[derive(Debug, Default)]
pub struct Context {
    pub board: Option<BoardFile>,
    /// The file name of the board (for the messages).
    pub board_path: Option<String>,
    pub base: Option<ModelFile>,
    pub base_path: Option<String>,
}

impl Context {
    /// Reads and checks the board file, and the base model against it.
    pub fn load(board: Option<&Path>, base: Option<&Path>) -> Result<Self, Vec<String>> {
        let read = |p: &Path| fs::read_to_string(p).map_err(|e| vec![format!("{}: {e}", p.display())]);
        let mut ctx = Context::default();
        if let Some(p) = board {
            let path = p.display().to_string();
            let b = spec::parse_board(&path, &read(p)?)?;
            let errors = spec::check_board(&path, &b);
            if !errors.is_empty() {
                return Err(errors);
            }
            ctx.board = Some(b);
            ctx.board_path = Some(path);
        }
        if let Some(p) = base {
            let path = p.display().to_string();
            let m = spec::parse_model(&path, &read(p)?)?;
            if let Some(b) = &ctx.board {
                let errors = spec::check_model(&path, b, &m);
                if !errors.is_empty() {
                    return Err(errors);
                }
            }
            ctx.base = Some(m);
            ctx.base_path = Some(path);
        }
        Ok(ctx)
    }

    /// The board's input on `gpio`.
    pub fn board_name(&self, gpio: u8) -> Option<&str> {
        self.board.as_ref()?.input.iter().find(|i| i.gpio == gpio).map(|i| i.name.as_str())
    }

    /// The GPIO of a board input.
    pub fn board_gpio(&self, name: &str) -> Option<u8> {
        self.board.as_ref()?.input.iter().find(|i| i.name == name).map(|i| i.gpio)
    }

    /// The name a key on `gpio` gets unless the user changes it.
    pub fn default_name(&self, gpio: u8) -> String {
        self.board_name(gpio).map_or_else(|| format!("gpio{gpio}"), str::to_owned)
    }

    /// The base model's key of this name.
    pub fn base_key(&self, name: &str) -> Option<&KeyFile> {
        self.base.as_ref()?.key.iter().find(|k| k.name == name)
    }

    /// What a key name is wrong for, if anything: the file format's name
    /// rule, and with a board file, the board's inputs.
    pub fn name_problem(&self, name: &str, gpio: u8) -> Option<String> {
        if !valid_name(name) {
            return Some(format!("`{name}`: use lowercase letters, digits, `-` and `_`, starting with a letter"));
        }
        let board = self.board.as_ref()?;
        match (self.board_gpio(name), self.board_name(gpio)) {
            (Some(g), _) if g == gpio => None,
            (Some(g), _) => Some(format!("the board's `{name}` is GPIO {g}, not GPIO {gpio}")),
            (None, Some(b)) => {
                Some(format!("the board calls GPIO {gpio} `{b}`; a model key must use the board's name"))
            }
            (None, None) => Some(format!("GPIO {gpio} is not an input of the board `{}`", board.id)),
        }
    }
}

/// The name rule of `padii-boards` (`build/spec.rs`).
pub fn valid_name(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_lowercase())
        && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
}

/// One key found on the pad.
#[derive(Clone, Debug, PartialEq)]
pub struct LearnedKey {
    pub gpio: u8,
    pub name: String,
    pub cell: Cell,
    pub size: Size,
    /// Bounces seen while learning it (a switch that chatters).
    pub bounces: u32,
}

/// The model being made.
#[derive(Clone, Debug)]
pub struct Draft {
    /// The model id (`haute42-s16`) and display name.
    pub id: String,
    pub name: String,
    pub grid: Grid,
    /// In the order learned; the file keeps it.
    pub keys: Vec<LearnedKey>,
}

impl Draft {
    /// A new draft. With a base model, its id and name are the defaults.
    pub fn new(ctx: &Context, id: Option<&str>, name: Option<&str>, grid: Grid) -> Self {
        let base = ctx.base.as_ref();
        let id = id.map(str::to_owned).or_else(|| base.map(|b| b.id.clone())).unwrap_or_else(|| "new-model".into());
        let name =
            name.map(str::to_owned).or_else(|| base.map(|b| b.name.clone())).unwrap_or_else(|| "New model".into());
        Self { id, name, grid, keys: Vec::new() }
    }

    /// The key in a cell, if any (`except`: a key index to skip).
    pub fn in_cell(&self, cell: Cell, except: Option<usize>) -> Option<&LearnedKey> {
        self.keys.iter().enumerate().find(|(i, k)| k.cell == cell && Some(*i) != except).map(|(_, k)| k)
    }

    /// Where a new key named `name` goes unless the user moves it: the
    /// base model's cell if that is free, else the first free cell after
    /// the last key, row by row.
    pub fn suggest_cell(&self, ctx: &Context, name: &str) -> Cell {
        if let Some(k) = ctx.base_key(name) {
            let cell = self.grid.cell_of(k.x, k.y);
            if self.in_cell(cell, None).is_none() {
                return cell;
            }
        }
        let cells = u32::from(self.grid.cols) * u32::from(self.grid.rows);
        let start =
            self.keys.last().map_or(0, |k| u32::from(k.cell.1) * u32::from(self.grid.cols) + u32::from(k.cell.0) + 1);
        (0..cells)
            .map(|i| (start + i) % cells)
            .map(|i| ((i % u32::from(self.grid.cols)) as u16, (i / u32::from(self.grid.cols)) as u16))
            .find(|&c| self.in_cell(c, None).is_none())
            .unwrap_or((0, 0))
    }

    /// The base model's size for a key, else large.
    pub fn suggest_size(ctx: &Context, name: &str) -> Size {
        ctx.base_key(name).map_or(Size::Large, |k| k.size)
    }

    /// Board inputs that no learned key is on: pins never pressed. Empty
    /// with no board file (nothing to compare with).
    pub fn missing(&self, ctx: &Context) -> Vec<(u8, String)> {
        let Some(b) = &ctx.board else { return Vec::new() };
        let mut out: Vec<(u8, String)> = b
            .input
            .iter()
            .filter(|i| !self.keys.iter().any(|k| k.gpio == i.gpio))
            .map(|i| (i.gpio, i.name.clone()))
            .collect();
        out.sort();
        out
    }

    /// The model file.
    pub fn to_toml(&self, ctx: &Context) -> String {
        let (width, height) = self.grid.plate();
        let base = ctx.base.as_ref();
        let (large, small) = base.map_or((2.0 * self.grid.pitch, self.grid.pitch), |b| (b.sizes.large, b.sizes.small));
        // Written only when a key is jumbo: the base's, else 1.25 x large
        // (the S16's 30 mm next to 24 mm).
        let jumbo = self
            .keys
            .iter()
            .any(|k| k.size == Size::Jumbo)
            .then(|| base.and_then(|b| b.sizes.jumbo).unwrap_or((large * 12.5).round() / 10.0));
        let carried = |f: fn(&KeyFile) -> bool| self.keys.iter().filter_map(|k| ctx.base_key(&k.name)).any(f);
        let leds_from_base = carried(|k| !k.leds.is_empty());
        let labels_from_base =
            carried(|k| k.labels.xbox.is_some() || k.labels.ps.is_some() || k.labels.switch.is_some());
        let status_from_base = |carried: bool, f: fn(&ModelFile) -> Status| match base {
            Some(b) if carried => f(b),
            _ => Status::Unverified,
        };
        let leds_status = status_from_base(leds_from_base, |b| b.status.leds);
        let labels_status = status_from_base(labels_from_base, |b| b.status.labels);

        let mut s = String::new();
        let w = &mut s;
        let _ = writeln!(w, "# {}: made by the learn wizard (tools/learn) from a real pad.", self.name);
        let _ = writeln!(w, "#");
        let _ = writeln!(w, "# Keys: each GPIO found by pressing its key in learn mode (`measured`).");
        let _ = writeln!(
            w,
            "# Positions: placed by hand on a grid of {} mm cells ({} x {}), coarse;",
            fmt_mm(self.grid.pitch),
            self.grid.cols,
            self.grid.rows
        );
        let _ = writeln!(w, "# a measurement of the case can refine them.");
        match &ctx.base_path {
            Some(p) => {
                let _ = writeln!(w, "# LEDs, labels and sizes: from {p}, where it has the key.");
            }
            None => {
                let _ = writeln!(w, "# LEDs and labels: none (the wizard cannot see them).");
            }
        }
        let _ = writeln!(w);
        let _ = writeln!(w, "id = {}", quote(&self.id));
        let _ = writeln!(w, "name = {}", quote(&self.name));
        // The base's Fn key, when the learned pad has that key.
        if let Some(f) = base.and_then(|b| b.fn_key.as_ref()).filter(|f| self.keys.iter().any(|k| &k.name == *f)) {
            let _ = writeln!(w, "fn_key = {}", quote(f));
        }
        let _ = writeln!(w);
        let _ = writeln!(w, "[status]");
        let _ = writeln!(w, "keys = \"measured\"");
        let _ = writeln!(w, "leds = {}", status_str(leds_status));
        let _ = writeln!(w, "positions = \"measured\"");
        let _ = writeln!(w, "labels = {}", status_str(labels_status));
        let _ = writeln!(w);
        let _ = writeln!(w, "# The top face, in mm. Origin top left, x to the right, y down.");
        let _ = writeln!(w, "[plate]");
        let _ = writeln!(w, "width = {}", fmt_mm(width));
        let _ = writeln!(w, "height = {}", fmt_mm(height));
        let _ = writeln!(w);
        let _ = writeln!(w, "[sizes]");
        let _ = writeln!(w, "large = {}", fmt_mm(large));
        let _ = writeln!(w, "small = {}", fmt_mm(small));
        if let Some(jumbo) = jumbo {
            let _ = writeln!(w, "jumbo = {}", fmt_mm(jumbo));
        }
        for k in &self.keys {
            let (x, y) = self.grid.centre(k.cell);
            let _ = writeln!(w);
            let note =
                if k.bounces > 0 { format!(", bounced {} times while learning", k.bounces) } else { String::new() };
            let _ = writeln!(w, "# GPIO {}{note}", k.gpio);
            let _ = writeln!(w, "[[key]]");
            let _ = writeln!(w, "name = {}", quote(&k.name));
            let _ = writeln!(w, "x = {}", fmt_mm(x));
            let _ = writeln!(w, "y = {}", fmt_mm(y));
            let _ = writeln!(w, "size = \"{}\"", k.size.name());
            if let Some(b) = ctx.base_key(&k.name) {
                if !b.leds.is_empty() {
                    let leds: Vec<String> = b.leds.iter().map(u8::to_string).collect();
                    let _ = writeln!(w, "leds = [{}]", leds.join(", "));
                }
                let labels: Vec<String> =
                    [("xbox", &b.labels.xbox), ("ps", &b.labels.ps), ("switch", &b.labels.switch)]
                        .into_iter()
                        .filter_map(|(p, l)| l.as_ref().map(|l| format!("{p} = {}", quote(l))))
                        .collect();
                if !labels.is_empty() {
                    let _ = writeln!(w, "labels = {{ {} }}", labels.join(", "));
                }
            }
        }
        s
    }

    /// The `[[input]]` entries of a board file for the learned keys (key
    /// IDs in the order learned), for a pad with no board file.
    pub fn board_inputs_toml(&self) -> String {
        let mut s = String::from("# The key inputs, from the learn wizard. Key IDs in the order learned.\n");
        for (id, k) in self.keys.iter().enumerate() {
            let _ = write!(s, "\n[[input]]\nid = {id}\nname = {}\ngpio = {}\n", quote(&k.name), k.gpio);
        }
        s
    }

    /// Writes the model file and checks it as `padii-boards`' `build.rs`
    /// does: against the board file, or with none, against a board made
    /// of the learned keys. Returns the parsed model, or every problem.
    pub fn check(&self, ctx: &Context) -> Result<ModelFile, Vec<String>> {
        let path = format!("{}.toml", self.id);
        let model = spec::parse_model(&path, &self.to_toml(ctx))?;
        let mut errors = Vec::new();
        let mut gpios = std::collections::BTreeMap::new();
        for k in &self.keys {
            if let Some(other) = gpios.insert(k.gpio, &k.name) {
                errors.push(format!("{path}: GPIO {} is both `{other}` and `{}`", k.gpio, k.name));
            }
        }
        for (i, k) in self.keys.iter().enumerate() {
            if let Some(o) = self.in_cell(k.cell, Some(i)).filter(|o| o.gpio < k.gpio) {
                errors.push(format!("{path}: `{}` and `{}` are in the same cell", o.name, k.name));
            }
        }
        match &ctx.board {
            Some(b) => errors.extend(spec::check_model(&path, b, &model)),
            None => errors.extend(spec::check_model(&path, &self.own_board(), &model)),
        }
        if errors.is_empty() { Ok(model) } else { Err(errors) }
    }

    /// A board of the learned keys alone, for [`Draft::check`] with no
    /// board file: only the inputs matter to the model checks.
    fn own_board(&self) -> BoardFile {
        let src = format!(
            "id = \"learned\"\nname = \"learned\"\nchip = \"rp2350b\"\nflash_mb = 1\nmodels = []\ndefault_model = \"\"\n\
             common_keys = []\n[status]\ninputs = \"measured\"\nleds = \"unverified\"\nscreen = \"unverified\"\n\
             bootsel = \"unverified\"\nreserved = \"unverified\"\n[leds]\npin = 0\ncount = 255\norder = \"grb\"\n\
             [screen]\ni2c = 0\nsda = 0\nscl = 1\naddresses = []\n[bootsel]\nat_boot = []\nhotkey = []\nhold_ms = 1\n{}",
            self.board_inputs_toml()
        );
        spec::parse_board("learned", &src).expect("the generated board parses")
    }
}

/// How the learned keys compare with the base model: one line per
/// difference, empty when the keys and their GPIOs are the same. Needs
/// the board file for the base model's GPIOs.
pub fn compare_keys(ctx: &Context, draft: &Draft) -> Vec<String> {
    let (Some(base), Some(base_path)) = (&ctx.base, &ctx.base_path) else { return Vec::new() };
    let mut out = Vec::new();
    for b in &base.key {
        let gpio = ctx.board_gpio(&b.name);
        match draft.keys.iter().find(|k| k.name == b.name) {
            None => out.push(format!("`{}` (GPIO {}) is in {base_path} but was not learned", b.name, fmt_gpio(gpio))),
            Some(k) if Some(k.gpio) != gpio => {
                out.push(format!("`{}`: GPIO {} on the pad, GPIO {} in {base_path}", b.name, k.gpio, fmt_gpio(gpio)))
            }
            Some(_) => {}
        }
    }
    for k in &draft.keys {
        if ctx.base_key(&k.name).is_none() {
            out.push(format!("`{}` (GPIO {}) was learned but is not in {base_path}", k.name, k.gpio));
        }
    }
    out
}

fn fmt_gpio(g: Option<u8>) -> String {
    g.map_or_else(|| "?".into(), |g| g.to_string())
}

/// mm with one decimal, as the files write them (`30.0`).
fn fmt_mm(v: f64) -> String {
    format!("{v:.1}")
}

fn status_str(s: Status) -> &'static str {
    match s {
        Status::Measured => "\"measured\"",
        Status::Verified => "\"verified\"",
        Status::Unverified => "\"unverified\"",
    }
}

/// A TOML basic string.
fn quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if c.is_control() => {
                let _ = write!(out, "\\u{:04X}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The learned key list as text, one line per key, for a summary.
pub fn summary(draft: &Draft) -> Vec<String> {
    draft
        .keys
        .iter()
        .map(|k| {
            let size = k.size.name();
            let bounce = if k.bounces > 0 { format!(", bounced {}x", k.bounces) } else { String::new() };
            format!("GPIO {:>2}  {:<8} cell {:>2},{:<2} {size}{bounce}", k.gpio, k.name, k.cell.0, k.cell.1)
        })
        .collect()
}

/// The pins of a mask as text: `GPIO 5, 7`.
pub fn pins_text(mask: u64) -> String {
    let g = learner::gpios(mask);
    if g.is_empty() {
        return "none".into();
    }
    let list: Vec<String> = g.iter().map(u8::to_string).collect();
    format!("GPIO {}", list.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_cells_and_plate() {
        let g = Grid::default();
        assert_eq!(g.plate(), (252.0, 168.0));
        assert_eq!(g.centre((0, 0)), (12.0, 12.0));
        assert_eq!(g.centre((19, 12)), (240.0, 156.0));
        assert_eq!(g.cell_of(30.0, 66.0), (2, 5)); // 2.5 rounds up, 5.5 rounds up
        assert_eq!(g.cell_of(0.0, 1000.0), (0, 12));
        let fine = Grid { cols: 4, rows: 3, pitch: 7.5 };
        assert_eq!(fine.centre((1, 2)), (15.0, 22.5));
        assert_eq!(fine.plate(), (37.5, 30.0));
    }

    #[test]
    fn names() {
        assert!(valid_name("l3b") && valid_name("gpio5") && valid_name("a_b-c"));
        assert!(!valid_name("") && !valid_name("5x") && !valid_name("Up") && !valid_name("a b"));
        let ctx = Context::default();
        assert_eq!(ctx.default_name(7), "gpio7");
        assert_eq!(ctx.name_problem("gpio7", 7), None);
        assert!(ctx.name_problem("Gpio7", 7).is_some());
    }

    #[test]
    fn quoting() {
        assert_eq!(quote("Haute42 S16"), "\"Haute42 S16\"");
        assert_eq!(quote("a\"b\\c"), "\"a\\\"b\\\\c\"");
    }

    fn key(gpio: u8, name: &str, cell: Cell) -> LearnedKey {
        LearnedKey { gpio, name: name.into(), cell, size: Size::Large, bounces: 0 }
    }

    /// No board file: the names are the user's, the file checks against
    /// a board of the learned keys, and the inputs come out too.
    #[test]
    fn a_model_with_no_board() {
        let ctx = Context::default();
        let mut d = Draft::new(&ctx, Some("diy-pad"), Some("My \"DIY\" pad"), Grid::default());
        d.keys.push(key(2, "up", (3, 4)));
        d.keys.push(LearnedKey { size: Size::Small, bounces: 2, ..key(40, "start", (19, 0)) });
        let m = d.check(&ctx).unwrap();
        assert_eq!(m.id, "diy-pad");
        assert_eq!(m.name, "My \"DIY\" pad");
        assert_eq!(m.status.keys, Status::Measured);
        assert_eq!(m.status.leds, Status::Unverified);
        assert_eq!((m.key[0].x, m.key[0].y), (48.0, 60.0));
        assert_eq!(m.key[1].size, Size::Small);
        assert!(!d.to_toml(&ctx).contains("jumbo"));
        assert!(d.to_toml(&ctx).contains("# GPIO 40, bounced 2 times while learning"));
        let inputs = d.board_inputs_toml();
        assert!(inputs.contains("id = 1\nname = \"start\"\ngpio = 40"), "{inputs}");
        assert!(d.missing(&ctx).is_empty());
    }

    /// A jumbo key brings `jumbo` into `[sizes]`: 1.25 x large with no base.
    #[test]
    fn a_jumbo_key_writes_its_size() {
        let ctx = Context::default();
        let mut d = Draft::new(&ctx, Some("diy-pad"), None, Grid::default());
        d.keys.push(LearnedKey { size: Size::Jumbo, ..key(2, "up", (3, 4)) });
        let toml = d.to_toml(&ctx);
        assert!(toml.contains("large = 24.0\nsmall = 12.0\njumbo = 30.0\n"), "{toml}");
        assert!(toml.contains("size = \"jumbo\""), "{toml}");
        let m = d.check(&ctx).unwrap();
        assert_eq!((m.key[0].size, m.sizes.jumbo), (Size::Jumbo, Some(30.0)));
        assert!(summary(&d)[0].ends_with("jumbo"), "{:?}", summary(&d));
    }

    #[test]
    fn bad_drafts_fail_the_checks() {
        let ctx = Context::default();
        let mut d = Draft::new(&ctx, None, None, Grid::default());
        d.keys.push(key(2, "up", (3, 4)));
        d.keys.push(key(3, "up", (3, 4)));
        d.keys.push(key(3, "Bad name", (5, 5)));
        let e = d.check(&ctx).unwrap_err().join("\n");
        assert!(e.contains("GPIO 3 is both"), "{e}");
        assert!(e.contains("same cell"), "{e}");
        assert!(e.contains("listed twice"), "{e}");
        assert!(e.contains("`Bad name`"), "{e}");
    }

    #[test]
    fn suggested_cells_skip_taken_ones() {
        let ctx = Context::default();
        let mut d = Draft::new(&ctx, None, None, Grid { cols: 3, rows: 2, pitch: 12.0 });
        assert_eq!(d.suggest_cell(&ctx, "a"), (0, 0));
        d.keys.push(key(1, "a", (0, 0)));
        assert_eq!(d.suggest_cell(&ctx, "b"), (1, 0));
        d.keys.push(key(2, "b", (2, 1)));
        // After the last key, wrapping round.
        assert_eq!(d.suggest_cell(&ctx, "c"), (1, 0));
    }

    #[test]
    fn pins_as_text() {
        assert_eq!(pins_text(0), "none");
        assert_eq!(pins_text(1 << 5 | 1 << 7), "GPIO 5, 7");
    }
}

//! `learn`: the learn wizard (design §6.7). Plug the pad in holding the
//! learn boot key (R3 on the Haute42 COSMOX board), run `mise run learn`,
//! press each key, name it, put it on the grid, and write the model file.
//!
//! The logic is `padii-learn`; this is the terminal front end (crossterm).

use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use crossterm::style::{Print, Stylize};
use crossterm::terminal::{self, ClearType};
use crossterm::{cursor, execute, queue};
use padii_learn::hidraw::{self, Device};
use padii_learn::model::{self, Grid};
use padii_learn::{Context, Draft, Phase, Report, Session, Size, Timing};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

const USAGE: &str = "\
usage: learn [options]

The learn wizard: makes a model file from a pad in learn mode (the learn
identity, 1209:0003, read through hidraw). Plug the pad in holding the
learn boot key (R3 on the Haute42 COSMOX board) first.

options:
  --board B       the board: a name under crates/padii-boards/boards/, a
                  directory, or a board.toml (default: haute42-cosmox)
  --no-board      no board file: name the keys freely; the board's
                  [[input]] entries are written next to the model
  --base M        a model of the board to start from: a name in the
                  board's models/ (e.g. s16) or a file. Gives the id, the
                  name, and each key's cell, size, LEDs and labels, and
                  the summary compares the keys with it
  --id ID         the model id (default: the base's, or new-model)
  --name NAME     the display name (default: the base's, or New model)
  --out FILE      where to write (default: target/learn/<id>.toml)
  --grid CxR      the placement grid, columns x rows (default 20x13)
  --pitch MM      the cell size in mm (default 12)
  --device PATH   the hidraw node (default: found by VID:PID in sysfs)";

struct Args {
    board: Option<PathBuf>,
    base: Option<PathBuf>,
    id: Option<String>,
    name: Option<String>,
    out: Option<PathBuf>,
    grid: Grid,
    device: Option<PathBuf>,
}

fn parse_args(args: Vec<String>) -> Result<Option<Args>, String> {
    let boards = Path::new(padii_boards::BOARDS_DIR);
    let mut board: Option<String> = Some("haute42-cosmox".into());
    let mut base: Option<String> = None;
    let mut a = Args { board: None, base: None, id: None, name: None, out: None, grid: Grid::default(), device: None };
    let mut it = args.into_iter();
    while let Some(arg) = it.next() {
        let mut value = || it.next().ok_or_else(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "-h" | "--help" => return Ok(None),
            "--board" => board = Some(value()?),
            "--no-board" => board = None,
            "--base" => base = Some(value()?),
            "--id" => a.id = Some(value()?),
            "--name" => a.name = Some(value()?),
            "--out" => a.out = Some(value()?.into()),
            "--device" => a.device = Some(value()?.into()),
            "--grid" => {
                let v = value()?;
                let (c, r) = v.split_once('x').ok_or_else(|| format!("--grid {v}: use COLSxROWS, e.g. 20x13"))?;
                let parse = |s: &str| s.parse::<u16>().ok().filter(|n| (1..=60).contains(n));
                a.grid.cols = parse(c).ok_or_else(|| format!("--grid {v}: 1 to 60 columns"))?;
                a.grid.rows = parse(r).ok_or_else(|| format!("--grid {v}: 1 to 60 rows"))?;
            }
            "--pitch" => {
                let v = value()?;
                let p: f64 = v.parse().map_err(|_| format!("--pitch {v}: a number of mm"))?;
                if !(p > 0.0 && p <= 100.0 && ((p * 10.0).round() - p * 10.0).abs() < 1e-9) {
                    return Err(format!("--pitch {v}: mm from 0.1 to 100, one decimal at most"));
                }
                a.grid.pitch = p;
            }
            other => return Err(format!("unknown option `{other}`")),
        }
    }
    a.board = board.map(|b| {
        let p = PathBuf::from(&b);
        if p.is_file() {
            p
        } else if p.is_dir() {
            p.join("board.toml")
        } else {
            boards.join(b).join("board.toml")
        }
    });
    // Shorter names in the messages and the file: from the working
    // directory, when inside it.
    let cwd = std::env::current_dir().unwrap_or_default();
    let relative = |p: PathBuf| p.strip_prefix(&cwd).map(Path::to_path_buf).unwrap_or(p);
    a.board = a.board.map(relative);
    if let Some(m) = base {
        let p = PathBuf::from(&m);
        a.base = Some(if p.is_file() {
            p
        } else {
            let dir = a.board.as_ref().and_then(|b| b.parent()).ok_or("--base by name needs a board")?;
            dir.join("models").join(format!("{m}.toml"))
        });
        a.base = a.base.map(relative);
    }
    Ok(Some(a))
}

fn main() -> ExitCode {
    let args = match parse_args(std::env::args().skip(1).collect()) {
        Ok(Some(a)) => a,
        Ok(None) => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Err(e) => {
            eprintln!("learn: {e}\n\n{USAGE}");
            return ExitCode::FAILURE;
        }
    };
    let ctx = match Context::load(args.board.as_deref(), args.base.as_deref()) {
        Ok(c) => c,
        Err(errors) => {
            for e in errors {
                eprintln!("learn: {e}");
            }
            return ExitCode::FAILURE;
        }
    };
    let draft = Draft::new(&ctx, args.id.as_deref(), args.name.as_deref(), args.grid);
    let out = args.out.clone().unwrap_or_else(|| PathBuf::from("target/learn").join(format!("{}.toml", draft.id)));
    let session = Session::new(ctx, draft, Timing::default());
    let pad = spawn_reader(args.device.clone());

    let mut ui = Ui { session, out, device: "looking for the pad".into(), written: None, start: Instant::now() };
    let result = with_terminal(|| ui.run(&pad));
    match result {
        Ok(()) => {
            if let Some(w) = &ui.written {
                println!("{w}");
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("learn: {e}");
            ExitCode::FAILURE
        }
    }
}

/// What the reader thread sends.
enum FromPad {
    /// The device state, for the header line.
    Status(String),
    Mask(u64),
}

/// Finds and reads the learn device on its own thread; retries when it
/// is not there or goes away.
fn spawn_reader(device: Option<PathBuf>) -> Receiver<FromPad> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut last_status = String::new();
        let mut status = |s: String| {
            if s != last_status {
                last_status = s.clone();
                tx.send(FromPad::Status(s)).is_ok()
            } else {
                true
            }
        };
        loop {
            let node = match &device {
                Some(dev) => Some(hidraw::Node { dev: dev.clone(), sysfs: PathBuf::new() }),
                None => hidraw::find().into_iter().next(),
            };
            let Some(node) = node else {
                if !status("no learn device (1209:0003): plug the pad in holding the learn key".into()) {
                    return;
                }
                thread::sleep(Duration::from_millis(500));
                continue;
            };
            let mut dev = match Device::open(node.clone()) {
                Ok(d) => d,
                Err(e) => {
                    if !status(hidraw::access_hint(&node.dev, &e).replace('\n', " ")) {
                        return;
                    }
                    thread::sleep(Duration::from_millis(1000));
                    continue;
                }
            };
            if !status(format!("{} (1209:0003)", node.dev.display())) {
                return;
            }
            loop {
                match dev.read(Duration::from_millis(200)) {
                    Ok(Some(mask)) => {
                        if tx.send(FromPad::Mask(mask)).is_err() {
                            return;
                        }
                    }
                    Ok(None) => {}
                    Err(e) => {
                        let _ = status(format!("{}: {e}", node.dev.display()));
                        thread::sleep(Duration::from_millis(500));
                        break;
                    }
                }
            }
        }
    });
    rx
}

/// Raw mode and the alternate screen around `f`, restored on return and
/// on a panic.
fn with_terminal<T>(f: impl FnOnce() -> io::Result<T>) -> io::Result<T> {
    fn restore() {
        let _ = execute!(io::stdout(), terminal::LeaveAlternateScreen, cursor::Show);
        let _ = terminal::disable_raw_mode();
    }
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        restore();
        hook(info);
    }));
    terminal::enable_raw_mode()?;
    execute!(io::stdout(), terminal::EnterAlternateScreen, cursor::Hide)?;
    let r = f();
    restore();
    r
}

struct Ui {
    session: Session,
    out: PathBuf,
    device: String,
    /// Set after a write: the line to print at exit.
    written: Option<String>,
    start: Instant,
}

/// Where the UI is: the session's phases, or the summary.
enum Screen {
    Wizard,
    Summary(Box<Report>),
}

impl Ui {
    fn now(&self) -> u64 {
        self.start.elapsed().as_millis() as u64
    }

    fn run(&mut self, pad: &Receiver<FromPad>) -> io::Result<()> {
        let mut screen = Screen::Wizard;
        let mut quit_armed = false;
        loop {
            while let Ok(m) = pad.try_recv() {
                match m {
                    FromPad::Status(s) => self.device = s,
                    FromPad::Mask(mask) => {
                        let now = self.now();
                        self.session.feed(now, mask);
                    }
                }
            }
            let now = self.now();
            self.session.tick(now);
            self.draw(&screen)?;

            if !event::poll(Duration::from_millis(15))? {
                continue;
            }
            let Event::Key(k) = event::read()? else { continue };
            if k.kind == KeyEventKind::Release {
                continue;
            }
            if k.code == KeyCode::Char('c') && k.modifiers.contains(KeyModifiers::CONTROL) {
                return Ok(());
            }
            match &screen {
                Screen::Summary(report) => match k.code {
                    KeyCode::Char('w') => {
                        if report.errors.is_empty() {
                            self.write(report)?;
                            return Ok(());
                        }
                    }
                    KeyCode::Char('b') | KeyCode::Esc => screen = Screen::Wizard,
                    KeyCode::Char('q') => return Ok(()),
                    _ => {}
                },
                Screen::Wizard => {
                    let was_armed = std::mem::take(&mut quit_armed);
                    match self.session.phase.clone() {
                        Phase::Learning => match k.code {
                            KeyCode::Char('d') => screen = Screen::Summary(Box::new(self.session.report())),
                            KeyCode::Char('u') => self.session.undo(),
                            KeyCode::Char('q') | KeyCode::Esc => {
                                if was_armed || self.session.draft.keys.is_empty() {
                                    return Ok(());
                                }
                                quit_armed = true;
                                self.session.message = "Quit without writing? Press q again.".into();
                            }
                            _ => {}
                        },
                        Phase::Naming { .. } => self.naming_key(k),
                        Phase::Placing { .. } => match k.code {
                            KeyCode::Left | KeyCode::Char('h') => self.session.move_key(-1, 0),
                            KeyCode::Right | KeyCode::Char('l') => self.session.move_key(1, 0),
                            KeyCode::Up | KeyCode::Char('k') => self.session.move_key(0, -1),
                            KeyCode::Down | KeyCode::Char('j') => self.session.move_key(0, 1),
                            KeyCode::Char('s') => self.session.cycle_size(),
                            KeyCode::Enter => {
                                let _ = self.session.place();
                            }
                            KeyCode::Esc => self.session.undo(),
                            _ => {}
                        },
                    }
                }
            }
        }
    }

    fn naming_key(&mut self, k: KeyEvent) {
        match k.code {
            KeyCode::Enter => {
                let Phase::Naming { text, .. } = self.session.phase.clone() else { return };
                let _ = self.session.accept_name(&text);
            }
            KeyCode::Esc => self.session.undo(),
            KeyCode::Backspace => {
                if let Some(t) = self.session.name_text() {
                    t.pop();
                }
            }
            KeyCode::Char(c) if !k.modifiers.contains(KeyModifiers::CONTROL) => {
                if let Some(t) = self.session.name_text()
                    && t.len() < 24
                {
                    // Key names are lowercase.
                    t.push(c.to_ascii_lowercase());
                }
            }
            _ => {}
        }
    }

    fn write(&mut self, report: &Report) -> io::Result<()> {
        if let Some(dir) = self.out.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(&self.out, &report.toml)?;
        let mut line = format!("learn: wrote {}", self.out.display());
        if self.session.ctx.board.is_none() {
            let inputs = self.out.with_extension("inputs.toml");
            std::fs::write(&inputs, self.session.draft.board_inputs_toml())?;
            line.push_str(&format!(" and the board inputs to {}", inputs.display()));
        }
        self.written = Some(line);
        Ok(())
    }

    fn draw(&self, screen: &Screen) -> io::Result<()> {
        let mut lines: Vec<Line> = Vec::new();
        let s = &self.session;
        let board = s.ctx.board.as_ref().map_or("none".to_owned(), |b| b.id.clone());
        let base = s.ctx.base.as_ref().map_or("none".to_owned(), |b| b.id.clone());
        lines.push(vec![
            Span::bold(format!("picopadii learn wizard  {}  ", s.draft.id)),
            Span::plain(self.device.clone()),
        ]);
        let of = s.ctx.board.as_ref().map_or(String::new(), |b| format!(" of {} board inputs", b.input.len()));
        lines.push(vec![Span::plain(format!(
            "board {board}, base {base}. Held: {}. Keys learned: {}{of}.",
            model::pins_text(s.held),
            s.draft.keys.len()
        ))]);
        lines.push(vec![]);
        match screen {
            Screen::Wizard => self.wizard_lines(&mut lines),
            Screen::Summary(r) => self.summary_lines(r, &mut lines),
        }
        let mut out = io::stdout().lock();
        queue!(out, cursor::MoveTo(0, 0))?;
        // A terminal that does not say its size (0 x 0) gets 80 x 24.
        let (width, height) = terminal::size().ok().filter(|&(w, h)| w > 0 && h > 0).unwrap_or((80, 24));
        for (y, line) in lines.iter().enumerate().take(usize::from(height)) {
            queue!(out, cursor::MoveTo(0, y as u16))?;
            let mut used = 0usize;
            for span in line {
                let room = usize::from(width).saturating_sub(used);
                let text: String = span.text.chars().take(room).collect();
                used += text.chars().count();
                match span.style {
                    Style::Plain => queue!(out, Print(text))?,
                    Style::Bold => queue!(out, Print(text.bold()))?,
                    Style::Dim => queue!(out, Print(text.dim()))?,
                    Style::Reverse => queue!(out, Print(text.reverse()))?,
                    Style::Underline => queue!(out, Print(text.underlined()))?,
                }
            }
            queue!(out, terminal::Clear(ClearType::UntilNewLine))?;
        }
        queue!(out, cursor::MoveTo(0, lines.len().min(usize::from(height)) as u16))?;
        queue!(out, terminal::Clear(ClearType::FromCursorDown))?;
        out.flush()
    }

    fn wizard_lines(&self, lines: &mut Vec<Line>) {
        let s = &self.session;
        lines.push(vec![Span::bold(s.message.clone())]);
        match &s.phase {
            Phase::Naming { gpio, text, .. } => {
                lines.push(vec![Span::plain(format!("Name of GPIO {gpio}: ")), Span::reverse(format!("{text}_"))]);
            }
            _ => lines.push(vec![]),
        }
        lines.push(vec![]);
        let placing = match s.phase {
            Phase::Placing { index } => Some(index),
            _ => None,
        };
        let g = s.draft.grid;
        let list = model::summary(&s.draft);
        let border = format!("+{}+", "-".repeat(usize::from(g.cols) * 3));
        lines.push(vec![Span::plain(border.clone())]);
        for row in 0..g.rows {
            let mut line = vec![Span::plain("|")];
            for col in 0..g.cols {
                let k = s.draft.keys.iter().enumerate().rev().find(|(_, k)| k.cell == (col, row));
                line.push(match k {
                    None => Span::dim(" . "),
                    Some((i, k)) => {
                        let text = format!("{:<3}", k.name.chars().take(3).collect::<String>());
                        if Some(i) == placing {
                            Span::reverse(text)
                        } else {
                            match k.size {
                                Size::Large => Span::bold(text),
                                Size::Jumbo => Span::bold(text.to_uppercase()),
                                Size::Small => Span::underline(text),
                            }
                        }
                    }
                });
            }
            line.push(Span::plain("|  "));
            // The learned keys beside the grid, newest last.
            let first = list.len().saturating_sub(usize::from(g.rows));
            if let Some(l) = list.get(first + usize::from(row)) {
                line.push(Span::plain(l.clone()));
            }
            lines.push(line);
        }
        lines.push(vec![Span::plain(border)]);
        lines.push(vec![]);
        let help = match s.phase {
            Phase::Learning => "press a key on the pad | d done | u drop the last key | q quit",
            Phase::Naming { .. } => "type the name, Enter to take it | Esc drop this key",
            Phase::Placing { .. } => {
                "arrows or hjkl move | s size (small, large, jumbo) | Enter place | Esc drop this key"
            }
        };
        lines.push(vec![Span::dim(help)]);
        lines.push(vec![Span::dim(
            "cells: bold large, BOLD CAPITALS jumbo, underlined small; the key being placed is reversed",
        )]);
    }

    fn summary_lines(&self, r: &Report, lines: &mut Vec<Line>) {
        let s = &self.session;
        lines.push(vec![Span::bold(format!("Summary: {} keys.", s.draft.keys.len()))]);
        let mut section = |title: &str, items: Vec<String>, empty: &str| {
            lines.push(vec![]);
            if items.is_empty() {
                lines.push(vec![Span::plain(format!("{title}: {empty}"))]);
            } else {
                lines.push(vec![Span::bold(format!("{title}:"))]);
                lines.extend(items.into_iter().map(|i| vec![Span::plain(format!("  {i}"))]));
            }
        };
        if let Some(base) = &s.ctx.base {
            let title = format!("Against the base `{}`", base.id);
            section(&title, r.against_base.clone(), "the same keys on the same GPIOs");
        }
        if s.ctx.board.is_some() {
            let never: Vec<String> = r.never_seen.iter().map(|(g, n)| format!("GPIO {g} `{n}`")).collect();
            section("Board inputs never pressed", never, "none");
            let extra: Vec<String> = r.not_on_board.iter().map(|g| format!("GPIO {g}")).collect();
            section("Pins pressed that the board does not have", extra, "none");
        }
        let bounced: Vec<String> = r.bounced.iter().map(|(n, b)| format!("`{n}` bounced {b} times")).collect();
        section("Keys that bounced", bounced, "none");
        let held = if s.held_at_start == 0 { Vec::new() } else { vec![model::pins_text(s.held_at_start)] };
        section("Held at a start (stuck if nothing was pressed)", held, "none");
        section("The padii-boards checks", r.errors.clone(), "the file is good");
        lines.push(vec![]);
        let help = if r.errors.is_empty() {
            format!("w write {} | b back | q quit without writing", self.out.display())
        } else {
            "b back (fix the keys first) | q quit without writing".to_owned()
        };
        lines.push(vec![Span::bold(help)]);
    }
}

#[derive(Clone, Copy)]
enum Style {
    Plain,
    Bold,
    Dim,
    Reverse,
    Underline,
}

struct Span {
    text: String,
    style: Style,
}

impl Span {
    fn plain(t: impl Into<String>) -> Self {
        Self { text: t.into(), style: Style::Plain }
    }
    fn bold(t: impl Into<String>) -> Self {
        Self { text: t.into(), style: Style::Bold }
    }
    fn dim(t: impl Into<String>) -> Self {
        Self { text: t.into(), style: Style::Dim }
    }
    fn reverse(t: impl Into<String>) -> Self {
        Self { text: t.into(), style: Style::Reverse }
    }
    fn underline(t: impl Into<String>) -> Self {
        Self { text: t.into(), style: Style::Underline }
    }
}

type Line = Vec<Span>;

#[cfg(test)]
mod tests {
    use super::*;

    fn args(s: &str) -> Result<Option<Args>, String> {
        parse_args(s.split_whitespace().map(str::to_owned).collect())
    }

    #[test]
    fn defaults_and_names() {
        let a = args("").unwrap().unwrap();
        assert!(a.board.unwrap().ends_with("boards/haute42-cosmox/board.toml"));
        assert_eq!(a.grid, Grid::default());
        let a = args("--base s16 --grid 10x5 --pitch 7.5").unwrap().unwrap();
        assert!(a.base.unwrap().ends_with("haute42-cosmox/models/s16.toml"));
        assert_eq!(a.grid, Grid { cols: 10, rows: 5, pitch: 7.5 });
        assert!(args("--no-board").unwrap().unwrap().board.is_none());
        assert!(args("--help").unwrap().is_none());
    }

    #[test]
    fn bad_args() {
        assert!(args("--grid 10").is_err());
        assert!(args("--grid 0x5").is_err());
        assert!(args("--pitch 7.25").is_err());
        assert!(args("--pitch").is_err());
        assert!(args("--no-board --base s16").is_err());
        assert!(args("--frobnicate").is_err());
    }

    /// The default board and base load and check.
    #[test]
    fn the_s16_defaults_load() {
        let a = args("--base s16").unwrap().unwrap();
        let ctx = Context::load(a.board.as_deref(), a.base.as_deref()).unwrap();
        assert_eq!(Draft::new(&ctx, None, None, a.grid).id, "haute42-s16");
    }
}

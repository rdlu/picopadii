//! The learn wizard's logic (design §6.7, "Where the data comes from"):
//! from a real pad in learn mode to a model file.
//!
//! - [`hidraw`] finds the learn identity (`1209:0003`) and reads its pin
//!   masks;
//! - [`learner`] turns the masks into key presses: one GPIO per key, or
//!   two pins at once, a key that bounces, a pin held from the start;
//! - [`model`] keeps the learned keys (name, grid cell, size) and writes
//!   and checks the model file with `padii-boards`' own checks;
//! - [`Session`] is the wizard's flow, which a front end drives: the TUI
//!   in `tools/learn`, later gamepadii.
//!
//! No terminal and no clock here: the front end passes key strokes as
//! calls and the time as a number, so the tests run the whole flow with
//! a scripted pin stream.
#![warn(clippy::unwrap_used)]

pub mod hidraw;
pub mod learner;
pub mod model;

pub use learner::{Learner, Outcome, Timing};
pub use model::{Cell, Context, Draft, Grid, LearnedKey};
pub use padii_boards::spec::Size;

/// Where the wizard is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Waiting for the next key press.
    Learning,
    /// A new key on `gpio`: the user names it (`text` holds the default
    /// until the user edits it).
    Naming { gpio: u8, bounces: u32, text: String },
    /// The user puts key `index` on the grid.
    Placing { index: usize },
}

/// The wizard: the pad's pins in, a model file out.
#[derive(Debug)]
pub struct Session {
    pub ctx: Context,
    pub draft: Draft,
    pub learner: Learner,
    pub phase: Phase,
    /// The last message for the user (what a press gave, a refused name).
    pub message: String,
    /// Pins pressed that the board file does not have: not in the model.
    pub not_on_board: Vec<u8>,
    /// Pins that were held at a start or resume.
    pub held_at_start: u64,
    /// The pins down in the last report, in every phase.
    pub held: u64,
    /// Every two-pins-at-once press, as masks.
    pub doubles: Vec<u64>,
}

/// The end of the wizard: what to tell the user before writing.
#[derive(Debug)]
pub struct Report {
    /// The model file, if it passes the checks.
    pub toml: String,
    /// The `padii-boards` checks: empty if the file is good.
    pub errors: Vec<String>,
    /// Board inputs that were never pressed: GPIO, name.
    pub never_seen: Vec<(u8, String)>,
    /// Keys that bounced: name, bounces.
    pub bounced: Vec<(String, u32)>,
    /// Pins pressed that the board does not have.
    pub not_on_board: Vec<u8>,
    /// The differences with the base model's keys and GPIOs.
    pub against_base: Vec<String>,
}

impl Session {
    pub fn new(ctx: Context, draft: Draft, timing: Timing) -> Self {
        Self {
            ctx,
            draft,
            learner: Learner::new(timing),
            phase: Phase::Learning,
            message: "Press a key (one at a time).".into(),
            not_on_board: Vec::new(),
            held_at_start: 0,
            held: 0,
            doubles: Vec::new(),
        }
    }

    /// A report from the pad at `now` ms. Outside [`Phase::Learning`]
    /// the learner is paused: only the held pins are kept for display.
    pub fn feed(&mut self, now: u64, mask: u64) {
        self.held = mask;
        if self.phase != Phase::Learning {
            return;
        }
        if let Some(o) = self.learner.feed(now, mask) {
            self.handle(o);
        }
    }

    /// Time passes with no report.
    pub fn tick(&mut self, now: u64) {
        if self.phase == Phase::Learning
            && let Some(o) = self.learner.tick(now)
        {
            self.handle(o);
        }
    }

    fn handle(&mut self, o: Outcome) {
        match o {
            Outcome::Found { gpio, bounces } => {
                if self.ctx.board.is_some() && self.ctx.board_name(gpio).is_none() {
                    // Not in the board file: it cannot be in a model.
                    self.learner.forget_last();
                    if !self.not_on_board.contains(&gpio) {
                        self.not_on_board.push(gpio);
                    }
                    self.message = format!("GPIO {gpio} is not an input of the board file: not added. Next key.");
                    return;
                }
                let bounce = if bounces > 0 {
                    format!(" It bounced {bounces} times: a worn or dirty switch?")
                } else {
                    String::new()
                };
                self.message = format!("GPIO {gpio}.{bounce} Name it, then Enter.");
                self.phase = Phase::Naming { gpio, bounces, text: self.ctx.default_name(gpio) };
            }
            Outcome::Again { gpio, index } => {
                let name = self.draft.keys.get(index).map_or("?", |k| k.name.as_str());
                self.message = format!("GPIO {gpio} is `{name}`, learned already. Next key.");
            }
            Outcome::TwoAtOnce { gpios } => {
                self.doubles.push(gpios.iter().fold(0, |m, g| m | 1 << g));
                self.message = format!(
                    "{} in one press: press one key at a time (if it was one key, its switch shorts two pins).",
                    model::pins_text(gpios.iter().fold(0, |m, g| m | 1 << g))
                );
            }
            Outcome::HeldAtStart { gpios } => {
                let mask = gpios.iter().fold(0u64, |m, g| m | 1 << g);
                self.held_at_start |= mask;
                self.message = format!(
                    "{} held: ignored until released (if nothing is pressed, the pin is stuck low).",
                    model::pins_text(mask)
                );
            }
        }
    }

    /// Takes the name of the key in [`Phase::Naming`] and moves to
    /// placing it. A refused name keeps the phase and says why.
    pub fn accept_name(&mut self, name: &str) -> Result<(), String> {
        let Phase::Naming { gpio, bounces, .. } = self.phase else { return Err("no key to name".into()) };
        let name = name.trim();
        let problem = self
            .ctx
            .name_problem(name, gpio)
            .or_else(|| self.draft.keys.iter().any(|k| k.name == name).then(|| format!("`{name}` is taken")));
        if let Some(p) = problem {
            self.message = p.clone();
            return Err(p);
        }
        let cell = self.draft.suggest_cell(&self.ctx, name);
        let size = Draft::suggest_size(&self.ctx, name);
        self.draft.keys.push(LearnedKey { gpio, name: name.to_owned(), cell, size, bounces });
        let index = self.draft.keys.len() - 1;
        self.phase = Phase::Placing { index };
        self.message = format!("Put `{name}` on the grid: arrows move, s large/small, Enter places.");
        Ok(())
    }

    /// Edits the name being typed.
    pub fn name_text(&mut self) -> Option<&mut String> {
        match &mut self.phase {
            Phase::Naming { text, .. } => Some(text),
            _ => None,
        }
    }

    /// Moves the key being placed by whole cells, inside the grid.
    pub fn move_key(&mut self, dx: i32, dy: i32) {
        let Phase::Placing { index } = self.phase else { return };
        let g = self.draft.grid;
        let k = &mut self.draft.keys[index];
        let clamp = |v: u16, d: i32, n: u16| (i32::from(v) + d).clamp(0, i32::from(n) - 1) as u16;
        k.cell = (clamp(k.cell.0, dx, g.cols), clamp(k.cell.1, dy, g.rows));
    }

    /// Gives the key being placed the next size: small, large, jumbo,
    /// small again.
    pub fn cycle_size(&mut self) {
        let Phase::Placing { index } = self.phase else { return };
        let k = &mut self.draft.keys[index];
        k.size = match k.size {
            Size::Small => Size::Large,
            Size::Large => Size::Jumbo,
            Size::Jumbo => Size::Small,
        };
    }

    /// Back to learning, with the pins held now ignored until released.
    fn resume(&mut self) {
        if let Some(Outcome::HeldAtStart { gpios }) = self.learner.resume(self.held) {
            self.held_at_start |= gpios.iter().fold(0u64, |m, g| m | 1 << g);
        }
    }

    /// Places the key in its cell, if the cell is free, and goes back to
    /// learning.
    pub fn place(&mut self) -> Result<(), String> {
        let Phase::Placing { index } = self.phase else { return Err("no key to place".into()) };
        let k = &self.draft.keys[index];
        if let Some(o) = self.draft.in_cell(k.cell, Some(index)) {
            let p = format!("`{}` is in that cell", o.name);
            self.message = p.clone();
            return Err(p);
        }
        self.message = format!("`{}` is GPIO {}. Next key, or d when done.", k.name, k.gpio);
        self.phase = Phase::Learning;
        self.resume();
        Ok(())
    }

    /// Drops the key being named or placed, or else the last key learned.
    pub fn undo(&mut self) {
        let gone = match self.phase {
            Phase::Naming { gpio, .. } => {
                self.learner.forget_last();
                Some(format!("GPIO {gpio}"))
            }
            Phase::Placing { .. } | Phase::Learning => {
                let k = self.draft.keys.pop();
                if k.is_some() {
                    self.learner.forget_last();
                }
                k.map(|k| format!("`{}` (GPIO {})", k.name, k.gpio))
            }
        };
        self.phase = Phase::Learning;
        self.resume();
        self.message = match gone {
            Some(g) => format!("Dropped {g}. Press it again to learn it again."),
            None => "Nothing to drop.".into(),
        };
    }

    /// The end: the model file and what to tell the user.
    pub fn report(&self) -> Report {
        let errors = match self.draft.check(&self.ctx) {
            Ok(_) => Vec::new(),
            Err(e) => e,
        };
        Report {
            toml: self.draft.to_toml(&self.ctx),
            errors,
            never_seen: self.draft.missing(&self.ctx),
            bounced: self.draft.keys.iter().filter(|k| k.bounces > 0).map(|k| (k.name.clone(), k.bounces)).collect(),
            not_on_board: self.not_on_board.clone(),
            against_base: model::compare_keys(&self.ctx, &self.draft),
        }
    }
}

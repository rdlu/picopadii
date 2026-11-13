//! The whole wizard on the S16, with a scripted pin stream in place of
//! the pad: each key of `s16.toml` pressed in turn (in a shuffled order,
//! with the mistakes a person makes), the default names taken, each key
//! put in its suggested cell. The model file that comes out must pass
//! `padii-boards`' checks and have exactly the keys and GPIOs of
//! `s16.toml`.

use padii_boards::BOARDS_DIR;
use padii_boards::spec;
use padii_learn::{Context, Draft, Grid, Phase, Session, Size, Timing};
use std::path::PathBuf;

fn cosmox(file: &str) -> PathBuf {
    PathBuf::from(BOARDS_DIR).join("haute42-cosmox").join(file)
}

/// The S16's keys as `s16.toml` and `board.toml` say: (name, GPIO), in
/// file order.
fn s16_keys() -> Vec<(String, u8)> {
    let ctx = Context::load(Some(&cosmox("board.toml")), Some(&cosmox("models/s16.toml"))).unwrap();
    ctx.base.as_ref().unwrap().key.iter().map(|k| (k.name.clone(), ctx.board_gpio(&k.name).unwrap())).collect()
}

/// The fake pad: a clock and the session it feeds.
struct Pad {
    s: Session,
    t: u64,
}

impl Pad {
    fn report(&mut self, after_ms: u64, mask: u64) {
        self.t += after_ms;
        self.s.feed(self.t, mask);
    }

    /// Lets the press settle with no report.
    fn wait(&mut self, ms: u64) {
        self.t += ms;
        self.s.tick(self.t);
    }

    /// One clean press of a pin: 80 ms down, then the settle time.
    fn press(&mut self, gpio: u8) {
        self.report(300, 1 << gpio);
        self.report(80, 0);
        self.wait(200);
    }

    /// Takes the suggested name and cell, as a user pressing Enter twice.
    fn accept(&mut self) -> String {
        let Phase::Naming { text, .. } = self.s.phase.clone() else { panic!("not naming: {}", self.s.message) };
        self.s.accept_name(&text).unwrap();
        self.s.place().unwrap();
        text
    }
}

fn session(base: bool) -> Pad {
    let base = base.then(|| cosmox("models/s16.toml"));
    let ctx = Context::load(Some(&cosmox("board.toml")), base.as_deref()).unwrap();
    let draft = Draft::new(&ctx, Some("haute42-s16"), Some("Haute42 S16"), Grid::default());
    let mut pad = Pad { s: Session::new(ctx, draft, Timing::default()), t: 0 };
    pad.report(0, 0);
    pad
}

/// The learned keys, as (name, GPIO) sorted by name.
fn learned(pad: &Pad) -> Vec<(String, u8)> {
    let mut v: Vec<_> = pad.s.draft.keys.iter().map(|k| (k.name.clone(), k.gpio)).collect();
    v.sort();
    v
}

fn sorted(mut v: Vec<(String, u8)>) -> Vec<(String, u8)> {
    v.sort();
    v
}

#[test]
fn the_s16_keys_come_out_as_in_s16_toml() {
    let keys = s16_keys();
    // 20 keys measured in round 6, and Turbo (GPIO 14).
    assert_eq!(keys.len(), 21);
    assert!(keys.contains(&("turbo".into(), 14)));

    // A key held at plug-in (R3, the boot key) is ignored until released.
    let r3 = keys.iter().find(|(n, _)| n == "r3").unwrap().1;
    let mut pad = {
        let ctx = Context::load(Some(&cosmox("board.toml")), Some(&cosmox("models/s16.toml"))).unwrap();
        let draft = Draft::new(&ctx, Some("haute42-s16"), Some("Haute42 S16"), Grid::default());
        Pad { s: Session::new(ctx, draft, Timing::default()), t: 0 }
    };
    pad.report(0, 1 << r3);
    assert!(pad.s.message.contains(&format!("GPIO {r3} held")), "{}", pad.s.message);
    pad.report(500, 0);
    pad.wait(500);
    assert_eq!(pad.s.phase, Phase::Learning, "a release of a held key is no press");

    // In a shuffled order (every 8th key, mod 21: 8 and 21 share no
    // factor, so each key comes once), with mistakes.
    let order: Vec<usize> = (0..keys.len()).map(|i| (i * 8) % keys.len()).collect();
    for (step, &i) in order.iter().enumerate() {
        let (name, gpio) = &keys[i];
        match step {
            3 => {
                // Two keys at once: refused, nothing learned.
                let other = keys[(i + 1) % keys.len()].1;
                pad.report(300, 1 << gpio);
                pad.report(20, 1 << gpio | 1 << other);
                pad.report(60, 0);
                pad.wait(200);
                assert_eq!(pad.s.phase, Phase::Learning);
                assert!(pad.s.message.contains("in one press"), "{}", pad.s.message);
                pad.press(*gpio);
            }
            5 => {
                // A switch that chatters: up and down again 20 ms later.
                pad.report(300, 1 << gpio);
                pad.report(80, 0);
                pad.report(20, 1 << gpio);
                pad.report(40, 0);
                pad.wait(200);
                assert!(pad.s.message.contains("bounced 1 times"), "{}", pad.s.message);
            }
            _ => pad.press(*gpio),
        }
        assert_eq!(&pad.accept(), name, "the default name is the board's");
        if step == 8 {
            // A key pressed again: refused, nothing changes.
            let first = keys[order[0]].clone();
            pad.press(first.1);
            assert!(pad.s.message.contains("learned already"), "{}", pad.s.message);
            assert_eq!(pad.s.phase, Phase::Learning);
        }
    }

    let report = pad.s.report();
    assert_eq!(report.errors, Vec::<String>::new());
    assert!(report.never_seen.is_empty(), "{:?}", report.never_seen);
    assert!(report.not_on_board.is_empty());
    assert_eq!(report.against_base, Vec::<String>::new());
    assert_eq!(report.bounced.len(), 1);

    // The file, read back with padii-boards' code and checked against the
    // board as build.rs does: the same keys on the same GPIOs.
    assert_eq!(learned(&pad), sorted(keys.clone()));
    let board_src = std::fs::read_to_string(cosmox("board.toml")).unwrap();
    let board = spec::parse_board("board.toml", &board_src).unwrap();
    let model = spec::parse_model("learned.toml", &report.toml).unwrap();
    assert_eq!(spec::check_model("learned.toml", &board, &model), Vec::<String>::new());
    let gpio = |n: &str| board.input.iter().find(|i| i.name == n).unwrap().gpio;
    let from_file = sorted(model.key.iter().map(|k| (k.name.clone(), gpio(&k.name))).collect());
    assert_eq!(from_file, sorted(keys));
    assert_eq!(model.status.keys, spec::Status::Measured);

    // The base gave the sizes, the LEDs and the labels; the positions are
    // the base's, snapped to the grid.
    let base = spec::parse_model("s16.toml", &std::fs::read_to_string(cosmox("models/s16.toml")).unwrap()).unwrap();
    for k in &model.key {
        let b = base.key.iter().find(|b| b.name == k.name).unwrap();
        assert_eq!((k.size, &k.leds, &k.labels.xbox), (b.size, &b.leds, &b.labels.xbox), "{}", k.name);
        assert!((k.x - b.x).abs() <= 12.0 && (k.y - b.y).abs() <= 12.0, "{} moved too far", k.name);
    }
    assert_eq!(model.status.leds, base.status.leds);
    // The thumb Up key keeps its jumbo size, and the file its diameter.
    assert_eq!(model.key.iter().find(|k| k.name == "up").unwrap().size, Size::Jumbo);
    assert_eq!(model.sizes.jumbo, Some(30.0));
    // The Fn key comes from the base, the learned pad has it.
    assert_eq!(model.fn_key.as_deref(), Some("turbo"));
    // The whole build.rs check, as if the file replaced s16.toml (the
    // board's other models as they are).
    let others: Vec<(String, String, String)> = spec::parse_board("board.toml", &board_src)
        .unwrap()
        .models
        .into_iter()
        .filter(|stem| stem != "s16")
        .map(|stem| {
            let path = format!("models/{stem}.toml");
            let src = std::fs::read_to_string(cosmox(&path)).unwrap();
            (stem, path, src)
        })
        .collect();
    let mut models = vec![("s16", "models/s16.toml", report.toml.as_str())];
    models.extend(others.iter().map(|(s, p, src)| (s.as_str(), p.as_str(), src.as_str())));
    let checked = spec::check("board.toml", &board_src, &models);
    assert!(checked.is_ok(), "{:?}", checked.err());
}

/// With no base model: the board names, no LEDs or labels, the keys in
/// free cells; still the same keys and GPIOs, and a valid file.
#[test]
fn the_s16_with_no_base_model() {
    let keys = s16_keys();
    let mut pad = session(false);
    for (_, gpio) in &keys {
        pad.press(*gpio);
        pad.accept();
    }
    let report = pad.s.report();
    assert_eq!(report.errors, Vec::<String>::new());
    assert_eq!(learned(&pad), sorted(keys));
    let model = spec::parse_model("learned.toml", &report.toml).unwrap();
    assert!(model.key.iter().all(|k| k.leds.is_empty() && k.size == Size::Large));
    assert_eq!(model.status.leds, spec::Status::Unverified);
    assert_eq!(model.fn_key, None);
}

/// A key never pressed, a pin the board does not have, a renamed key and
/// an undo: the report says each.
#[test]
fn what_the_report_catches() {
    let keys = s16_keys();
    let mut pad = session(true);
    // Every key but the last.
    for (_, gpio) in &keys[..keys.len() - 1] {
        pad.press(*gpio);
        pad.accept();
    }
    // GPIO 22 is no input of the COSMOX board.
    pad.press(22);
    assert_eq!(pad.s.phase, Phase::Learning);
    assert!(pad.s.message.contains("not an input"), "{}", pad.s.message);

    // A name that is not the board's is refused, and says why.
    let (last, gpio) = keys.last().unwrap().clone();
    pad.press(gpio);
    let e = pad.s.accept_name("thumb").unwrap_err();
    assert!(e.contains(&format!("the board calls GPIO {gpio} `{last}`")), "{e}");
    let e = pad.s.accept_name(&keys[0].0).unwrap_err();
    assert!(e.contains("is GPIO"), "{e}");
    // Undo drops it; it is never seen then.
    pad.s.undo();
    let report = pad.s.report();
    assert_eq!(report.never_seen, [(gpio, last.clone())]);
    assert_eq!(report.not_on_board, [22]);
    assert_eq!(
        report.against_base,
        [format!("`{last}` (GPIO {gpio}) is in {} but was not learned", cosmox("models/s16.toml").display())]
    );
    // The board's common keys must all be in a model.
    let common = [
        "left", "down", "right", "up", "up2", "b1", "b2", "b3", "b4", "r1", "r2", "l1", "l2", "s1", "s2", "a1", "a2",
        "l3", "r3",
    ];
    if common.contains(&last.as_str()) {
        assert!(report.errors.iter().any(|e| e.contains("common key")), "{:?}", report.errors);
    }
    // Learned again after the undo.
    pad.press(gpio);
    pad.accept();
    assert!(pad.s.report().never_seen.is_empty());
}

/// Placing: the arrows stay in the grid, a taken cell is refused.
#[test]
fn placing_on_the_grid() {
    let keys = s16_keys();
    let mut pad = session(false);
    pad.press(keys[0].1);
    let Phase::Naming { text, .. } = pad.s.phase.clone() else { panic!() };
    pad.s.accept_name(&text).unwrap();
    pad.s.move_key(-5, -5);
    assert_eq!(pad.s.draft.keys[0].cell, (0, 0));
    pad.s.move_key(100, 3);
    assert_eq!(pad.s.draft.keys[0].cell, (19, 3));
    // `s` cycles small, large, jumbo; a new key starts large.
    assert_eq!(pad.s.draft.keys[0].size, Size::Large);
    pad.s.cycle_size();
    assert_eq!(pad.s.draft.keys[0].size, Size::Jumbo);
    pad.s.cycle_size();
    assert_eq!(pad.s.draft.keys[0].size, Size::Small);
    pad.s.cycle_size();
    assert_eq!(pad.s.draft.keys[0].size, Size::Large);
    pad.s.cycle_size();
    pad.s.cycle_size();
    assert_eq!(pad.s.draft.keys[0].size, Size::Small);
    pad.s.place().unwrap();

    pad.press(keys[1].1);
    let Phase::Naming { text, .. } = pad.s.phase.clone() else { panic!() };
    pad.s.accept_name(&text).unwrap();
    pad.s.move_key(19, 3);
    pad.s.move_key(0, -100);
    pad.s.move_key(0, 3);
    assert_eq!(pad.s.draft.keys[1].cell, (19, 3));
    assert!(pad.s.place().unwrap_err().contains("in that cell"));
    pad.s.move_key(-1, 0);
    pad.s.place().unwrap();
    // Reports during naming and placing are not presses.
    pad.press(keys[2].1);
    pad.press(keys[3].1);
    assert!(matches!(pad.s.phase, Phase::Naming { gpio, .. } if gpio == keys[2].1));
}

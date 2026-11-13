//! The menu's auto-repeat (round 14, `pad-rp/src/menu.rs`): a held
//! direction key steps at the press, again after `REPEAT_DELAY_MS`, then
//! each `REPEAT_EVERY_MS`, as the config service drives it (a tick each
//! 20 ms, the held keys from the snapshot).

use pad_rp_host_tests::board::{MODEL, keys};
use pad_rp_host_tests::config::Config;
use pad_rp_host_tests::layer::*;
use pad_rp_host_tests::menu::*;
use pad_rp_host_tests::mode::Mode;
use pad_rp_host_tests::zen::Calm;
use padii_boards::KeyId;

const THEMES: [&str; 3] = ["modern-b", "tiny8", "dos"];

fn ctx() -> Ctx<'static> {
    Ctx {
        model: &MODEL,
        running: Mode::XInput,
        themes: &THEMES,
        present: 0b1001,
        zen: Calm::Normal,
        about_last: u8::MAX,
    }
}

/// The menu open from the quick settings, on the factory config.
fn menu() -> (Layer, Config) {
    let mut l = Layer::new();
    l.open(Open::Layer(Which::Quick), 0);
    let mut cfg = Config::factory(&MODEL);
    l.press(OK, &mut cfg, &ctx());
    assert_eq!(l.menu.page, MenuPage::List);
    (l, cfg)
}

/// The Turbo page at 10/s.
fn turbo() -> (Layer, Config) {
    let (mut l, mut cfg) = menu();
    while l.menu.entry(&MODEL) != Entry::Turbo {
        l.press(keys::DOWN, &mut cfg, &ctx());
    }
    l.press(OK, &mut cfg, &ctx());
    assert_eq!(l.menu.page, MenuPage::Turbo { row: TurboRow::Rate, rate: 10, hold: 3000 });
    (l, cfg)
}

fn rate(l: &Layer) -> u8 {
    match l.menu.page {
        MenuPage::Turbo { rate, .. } => rate,
        p => panic!("{p:?}"),
    }
}

/// Presses `key` at `t0` and holds it until `until` (exclusive; `None`:
/// past the end), ticking each 20 ms from `t0` to `end` as the service
/// does; returns the value of `read` after each tick, with its time.
fn hold(
    l: &mut Layer,
    cfg: &mut Config,
    key: KeyId,
    (t0, until, end): (u64, Option<u64>, u64),
    read: impl Fn(&Layer) -> u8,
) -> Vec<(u64, u8)> {
    l.press(key, cfg, &ctx());
    let mut seen = vec![(t0, read(l))];
    let mut t = t0;
    while t <= end {
        let down = until.is_none_or(|u| t < u);
        l.repeat_tick(t, |k| down && k == key, cfg, &ctx());
        seen.push((t, read(l)));
        t += 20;
    }
    seen
}

/// The times at which the value changed.
fn steps(seen: &[(u64, u8)]) -> Vec<u64> {
    seen.windows(2).filter(|w| w[0].1 != w[1].1).map(|w| w[1].0).collect()
}

#[test]
fn a_press_is_one_step() {
    let (mut l, mut cfg) = turbo();
    // Down at 1000, up before the first tick: one step, no repeat.
    let seen = hold(&mut l, &mut cfg, keys::RIGHT, (1000, Some(1000), 2000), rate);
    assert_eq!(seen[0].1, 11, "the press steps at once");
    assert!(steps(&seen).is_empty(), "{seen:?}");
    assert!(!l.repeating());
    // Held just under the delay: still one step.
    let seen = hold(&mut l, &mut cfg, keys::RIGHT, (3000, Some(3000 + REPEAT_DELAY_MS), 4000), rate);
    assert_eq!(seen[0].1, 12);
    assert!(steps(&seen).is_empty(), "{seen:?}");
}

#[test]
fn a_held_key_repeats_after_the_delay_at_the_rate() {
    let (mut l, mut cfg) = turbo();
    let seen = hold(&mut l, &mut cfg, keys::RIGHT, (1000, Some(2000), 2500), rate);
    assert_eq!(seen[0].1, 11);
    let s = steps(&seen);
    // The first repeat at the delay, then each period (the 20 ms ticks
    // fall on them here), until the release.
    let want: Vec<u64> =
        (0..).map(|i| 1000 + REPEAT_DELAY_MS + i * REPEAT_EVERY_MS).take_while(|t| *t < 2000).collect();
    assert_eq!(s, want);
    assert_eq!(rate(&l), 11 + want.len() as u8);
    assert!(!l.repeating(), "the release ends it");
}

#[test]
fn the_release_stops_the_repeat() {
    let (mut l, mut cfg) = turbo();
    let seen = hold(&mut l, &mut cfg, keys::RIGHT, (1000, Some(1500), 3000), rate);
    // Steps at the press, 1400 and 1480; nothing after the release.
    assert_eq!(steps(&seen), [1400, 1480]);
    assert_eq!(rate(&l), 13);
}

#[test]
fn the_repeat_stops_at_the_end_of_the_value() {
    let (mut l, mut cfg) = turbo();
    // 10/s up to 30/s and held on: no wrap, the repeat ends.
    let seen = hold(&mut l, &mut cfg, keys::RIGHT, (1000, None, 4000), rate);
    assert_eq!(rate(&l), 30);
    assert_eq!(seen.last().unwrap().1, 30);
    assert!(!l.repeating());
    // The list wraps at a press, not on a repeat: Down held from the
    // first entry stops at the last.
    let (mut l, mut cfg) = menu();
    let n = entries(&MODEL).len() as u8;
    hold(&mut l, &mut cfg, keys::DOWN, (1000, None, 4000), |l| l.menu.cursor);
    assert_eq!(l.menu.cursor, n - 1);
    assert_eq!(l.menu.top, n - VISIBLE);
    // A new press there wraps, as before.
    l.press(keys::DOWN, &mut cfg, &ctx());
    assert_eq!((l.menu.cursor, l.menu.top), (0, 0));
}

/// Round 15: the Turbo page's hold row repeats Left/Right by 0.5 s and
/// stops at the ends (10 s, 0.5 s), as the rate does.
#[test]
fn the_menu_hold_repeats_to_its_ends() {
    let (mut l, mut cfg) = turbo();
    l.press(keys::DOWN, &mut cfg, &ctx());
    let tenths = |l: &Layer| match l.menu.page {
        MenuPage::Turbo { row: TurboRow::Hold, hold, .. } => (hold / 100) as u8,
        p => panic!("{p:?}"),
    };
    let seen = hold(&mut l, &mut cfg, keys::RIGHT, (1000, Some(1500), 3000), tenths);
    // 3.0 s: 3.5 at the press, 4.0 at 1400, 4.5 at 1480; then the release.
    assert_eq!(steps(&seen), [1400, 1480]);
    assert_eq!(tenths(&l), 45);
    hold(&mut l, &mut cfg, keys::RIGHT, (4000, None, 8000), tenths);
    assert_eq!(tenths(&l), 100);
    assert!(!l.repeating(), "no wrap: the repeat ends at 10 s");
    hold(&mut l, &mut cfg, keys::LEFT, (9000, None, 13_000), tenths);
    assert_eq!(tenths(&l), 5);
    assert!(!l.repeating(), "and at 0.5 s");
}

#[test]
fn a_page_change_stops_the_repeat() {
    let (mut l, mut cfg) = turbo();
    l.press(keys::RIGHT, &mut cfg, &ctx());
    l.repeat_tick(1000, |k| k == keys::RIGHT, &mut cfg, &ctx());
    assert!(l.repeating());
    // Back (another key) while Right is held: the list; nothing repeats.
    l.press(BACK, &mut cfg, &ctx());
    assert_eq!(l.menu.page, MenuPage::List);
    let cursor = l.menu.cursor;
    for t in (1020..2000).step_by(20) {
        l.repeat_tick(t, |k| k == keys::RIGHT, &mut cfg, &ctx());
    }
    assert_eq!((l.menu.page, l.menu.cursor), (MenuPage::List, cursor));
    assert!(!l.repeating());
    // A page that changes under a held key (the idle close, a layer):
    // the next tick ends the repeat.
    let (mut l, mut cfg) = menu();
    l.press(keys::DOWN, &mut cfg, &ctx());
    l.repeat_tick(1000, |_| true, &mut cfg, &ctx());
    l.page = Some(Page::Keys(Which::Quick));
    l.repeat_tick(1400, |_| true, &mut cfg, &ctx());
    assert!(!l.repeating());
}

#[test]
fn lists_and_value_rows_repeat_not_the_rest() {
    // The list, Up/Down: yes; Left: no.
    let (mut l, mut cfg) = menu();
    l.press(keys::DOWN, &mut cfg, &ctx());
    assert!(l.repeating());
    l.press(keys::LEFT, &mut cfg, &ctx());
    assert!(!l.repeating());
    // The Profiles page: Up/Down repeat; P1 to P5 (the press and three
    // repeats before the release).
    let (mut l, mut cfg) = menu();
    l.press(OK, &mut cfg, &ctx());
    let at = |l: &Layer| match l.menu.page {
        MenuPage::Profiles { at, .. } => at,
        p => panic!("{p:?}"),
    };
    hold(&mut l, &mut cfg, keys::DOWN, (1000, Some(1000 + REPEAT_DELAY_MS + 3 * REPEAT_EVERY_MS), 3000), at);
    assert_eq!(at(&l), 1 + 3, "the press, then three repeats");
    // The Turbo page: Up/Down pick the row (round 15) and do not repeat.
    let (mut l, mut cfg) = turbo();
    l.press(keys::UP, &mut cfg, &ctx());
    assert!(!l.repeating());
    hold(&mut l, &mut cfg, keys::DOWN, (1000, None, 3000), |l| {
        u8::from(l.menu.page == MenuPage::Turbo { row: TurboRow::Rate, rate: 10, hold: 3000 })
    });
    assert_eq!(l.menu.page, MenuPage::Turbo { row: TurboRow::Rate, rate: 10, hold: 3000 }, "two rows: Up, Down");
    // The LEDs page: the brightness row repeats Left/Right; Up/Down
    // (the rows) do not. Up from the effect row: the brightness row.
    let (mut l, mut cfg) = menu();
    while l.menu.entry(&MODEL) != Entry::Leds {
        l.press(keys::DOWN, &mut cfg, &ctx());
    }
    l.press(OK, &mut cfg, &ctx());
    l.press(keys::UP, &mut cfg, &ctx());
    assert!(!l.repeating());
    let level = |l: &Layer| match l.menu.page {
        MenuPage::Leds { brightness, .. } => brightness,
        p => panic!("{p:?}"),
    };
    let start = level(&l);
    hold(&mut l, &mut cfg, keys::LEFT, (1000, None, 4000), level);
    assert!(start > 0 && level(&l) == 0, "down to off and stops there");
    assert!(!l.repeating());
    // The layers: no repeat (their keys are functions).
    let mut l = Layer::new();
    let mut cfg = Config::factory(&MODEL);
    l.open(Open::Layer(Which::Quick), 0);
    l.press(keys::LEFT, &mut cfg, &ctx());
    assert!(!l.repeating());
}

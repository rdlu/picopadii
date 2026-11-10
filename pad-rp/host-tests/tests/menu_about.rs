//! The menu's About page (owner, 2026-11-03; `pad-rp/src/menu.rs`,
//! `pad-rp/src/about.rs`): before Maintenance at the end, read-only, the rows scroll
//! and stop at the ends; the libraries on the page match Cargo.lock.

#[path = "../../src/about.rs"]
mod about;

use pad_boards::haute42_cosmox::S13;
use pad_rp_host_tests::board::{MODEL, keys};
use pad_rp_host_tests::config::Config;
use pad_rp_host_tests::layer::*;
use pad_rp_host_tests::menu::*;
use pad_rp_host_tests::mode::Mode;
use pad_rp_host_tests::zen::Calm;

const THEMES: [&str; 2] = ["modern-b", "tiny8"];

/// The screen counted the page's rows: the window's first row goes up
/// to `last`.
fn ctx(last: u8) -> Ctx<'static> {
    Ctx { model: &MODEL, running: Mode::XInput, themes: &THEMES, present: 0b1, zen: Calm::Normal, about_last: last }
}

fn top(l: &Layer) -> u8 {
    match l.menu.page {
        MenuPage::About { top } => top,
        p => panic!("{p:?}"),
    }
}

/// The menu opened by the Fn hold, on About.
fn about_page(cfg: &mut Config, c: &Ctx) -> Layer {
    let mut l = Layer::new();
    l.open(Open::Menu, 0);
    // Up twice: past Maintenance, the last entry (2026-11-05).
    l.press(keys::UP, cfg, c);
    l.press(keys::UP, cfg, c);
    assert_eq!(l.menu.entry(&MODEL), Entry::About);
    assert_eq!(l.press(OK, cfg, c), Outcome::default());
    assert_eq!(l.menu.page, MenuPage::About { top: 0 });
    l
}

/// About is after Save, before Maintenance (owner, 2026-11-05: the
/// submenu at the end).
#[test]
fn about_is_before_maintenance() {
    for model in [&MODEL, &S13] {
        let list = entries(model);
        assert_eq!(list[list.len() - 2], Entry::About, "{}", model.id);
        assert_eq!(list[list.len() - 3], Entry::Save, "{}", model.id);
        assert_eq!(list.last(), Some(&Entry::Maintenance), "{}", model.id);
    }
    assert_eq!(Entry::About.label(), "About");
}

/// Up/Down a row, L2/R2 a page, both stop at the ends; no other key
/// does a thing; Back goes back to the list on About. No config change,
/// no unsaved mark.
#[test]
fn about_scrolls_and_changes_nothing() {
    let mut cfg = Config::factory(&MODEL);
    let c = ctx(12);
    let generation = cfg.generation();
    let mut l = about_page(&mut cfg, &c);
    let mut press = |l: &mut Layer, k| assert_eq!(l.press(k, &mut cfg, &c), Outcome::default(), "{k:?}");
    for (k, want) in [
        (keys::UP, 0),
        (keys::DOWN, 1),
        (keys::DOWN, 2),
        (keys::UP2, 1),
        (keys::R2, 6),
        (keys::R2, 11),
        (keys::R2, 12),
        (keys::DOWN, 12),
        (keys::L2, 7),
        (keys::UP, 6),
        (keys::L2, 1),
        (keys::L2, 0),
    ] {
        press(&mut l, k);
        assert_eq!(top(&l), want, "{k:?}");
    }
    // Read-only: confirm, A, Left, Right, Capture do nothing.
    for k in [OK, keys::B1, keys::LEFT, keys::RIGHT, SAVE] {
        press(&mut l, k);
        assert_eq!(l.menu.page, MenuPage::About { top: 0 }, "{k:?}");
    }
    press(&mut l, BACK);
    assert_eq!((l.menu.page, l.menu.entry(&MODEL)), (MenuPage::List, Entry::About));
    assert_eq!(l.page, Some(Page::Menu));
    assert_eq!(l.press(EXIT, &mut cfg, &c), Outcome { close: true, ..Outcome::default() });
    assert_eq!(cfg.generation(), generation);
    assert!(!cfg.unsaved());
}

/// Before the screen counted the rows (`u8::MAX`), the window moves; once
/// it knows them, a window past the end comes back first.
#[test]
fn a_window_past_the_end_comes_back() {
    let mut cfg = Config::factory(&MODEL);
    let mut l = about_page(&mut cfg, &ctx(u8::MAX));
    for _ in 0..10 {
        l.press(keys::DOWN, &mut cfg, &ctx(u8::MAX));
    }
    assert_eq!(top(&l), 10);
    l.press(keys::DOWN, &mut cfg, &ctx(4));
    assert_eq!(top(&l), 4);
    l.press(keys::UP, &mut cfg, &ctx(4));
    assert_eq!(top(&l), 3);
}

/// A held Down repeats (round 14) and stops at the last window.
#[test]
fn a_held_down_repeats_to_the_end() {
    let mut cfg = Config::factory(&MODEL);
    let c = ctx(5);
    let mut l = about_page(&mut cfg, &c);
    l.press(keys::DOWN, &mut cfg, &c);
    assert!(l.repeating());
    let mut t = 0;
    while l.repeating() && t < 5000 {
        t += 20;
        l.repeat_tick(t, |k| k == keys::DOWN, &mut cfg, &c);
    }
    assert_eq!(top(&l), 5);
    assert!(!l.repeating(), "it stops at the end");
    assert!(!cfg.unsaved());
}

#[test]
fn the_uptime_and_the_uid_text() {
    let s = |ms| about::uptime_text(ms).as_str().to_owned();
    assert_eq!(s(0), "0:00:00");
    assert_eq!(s(249_999), "0:04:09");
    assert_eq!(s(97_200_000), "27:00:00");
    assert_eq!(s(9999 * 3_600_000 + 3_599_999), "9999:59:59");
    assert_eq!(s(u64::MAX), pad_screen::menu::about::UPTIME_MAX);
    let uid = about::uid_text(&[0xE6, 0x61, 0x41, 0x03, 0xE7, 0x45, 0x2D, 0x2F]);
    assert_eq!(uid.as_str(), "e6614103e7452d2f", "as `padctl hello` prints `uid`");
}

/// The storage row (2026-11-10): `used/capacity KB`, never wider than the
/// page's pattern `99.9/99 KB`.
#[test]
fn the_storage_text() {
    let s = |u| about::storage_text(u).as_str().to_owned();
    let cap = pad_store::CAPACITY as u32;
    assert_eq!(s(None), "?");
    assert_eq!(s(Some((0, cap))), "0.0/56 KB");
    assert_eq!(s(Some((31_904, cap))), "31.2/56 KB");
    assert_eq!(s(Some((cap, cap))), "56.0/56 KB");
    assert_eq!(s(Some((u32::MAX, u32::MAX))), "97.7/98 KB", "clamped: fits the pattern");
}

/// The wake rows' text: each count up to 999, then `999+`, so the width
/// stays inside the page's patterns.
#[test]
fn the_wake_counter_text() {
    use pad_screen::menu::about::COUNT_MAX;
    let c = |n| about::count_text(n).as_str().to_owned();
    assert_eq!(c(0), "0");
    assert_eq!(c(999), "999");
    assert_eq!(c(1000), COUNT_MAX);
    assert_eq!(c(u32::MAX), COUNT_MAX);
    assert_eq!(about::pair_text(3, 2).as_str(), "3/2");
    assert_eq!(about::pair_text(1000, u32::MAX).as_str(), "999+/999+");
    assert_eq!(about::wakeup_text(true, 2).as_str(), "On 2");
    assert_eq!(about::wakeup_text(false, 0).as_str(), "Off 0");
    assert_eq!(about::wakeup_text(false, 5000).as_str(), "Off 999+");
}

/// Each library on the page, with its version, is in the firmware's
/// Cargo.lock: the list cannot go stale. (`tools/credits.py --check`
/// checks the licences against `cargo metadata`.)
#[test]
fn the_libraries_match_cargo_lock() {
    let lock = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../Cargo.lock")).unwrap();
    let mut packages = vec![];
    for block in lock.split("[[package]]").skip(1) {
        let field =
            |key: &str| block.lines().find_map(|l| l.strip_prefix(key)).map(|v| v.trim().trim_matches('"').to_owned());
        packages.push((field("name = ").unwrap(), field("version = ").unwrap()));
    }
    for c in about::CODE {
        assert!(
            packages.iter().any(|(n, v)| n == c.name && v == c.version),
            "{} {} is not in pad-rp/Cargo.lock: update about::CODE",
            c.name,
            c.version
        );
    }
    assert!(about::CODE.iter().all(|c| !c.licence.is_empty()));
    // The thanks (owner, 2026-11-03): GP2040-CE as the inspiration, not
    // as code in the build.
    assert_eq!(about::THANKS, ["GP2040-CE, the inspiration"]);
}

/// About stays open until Back (owner, 2026-11-03): no idle close on it.
/// Back to the list: the idle close counts again.
#[test]
fn about_stays_open_until_back() {
    let mut cfg = Config::factory(&MODEL);
    let c = ctx(12);
    let mut l = about_page(&mut cfg, &c);
    assert_eq!(l.deadline(), None);
    assert_eq!(l.idle(10 * IDLE_CLOSE_MS), Outcome::default());
    assert!(l.is_open());
    l.key_down(BACK, 10 * IDLE_CLOSE_MS, |_| false, &mut cfg, &c);
    assert_eq!(l.menu.entry(&MODEL), Entry::About);
    assert_eq!(l.deadline(), Some(11 * IDLE_CLOSE_MS));
    assert!(l.idle(11 * IDLE_CLOSE_MS).close);
}

//! The menu's factory reset (owner, 2026-11-05: "Yes, with a hold to
//! confirm"; `pad-rp/src/menu.rs`) in the Maintenance submenu (owner,
//! 2026-11-05: "factory reset should not be so easy to access";
//! `pad-rp/src/menu/maintenance.rs`): Start held for
//! `FACTORY_RESET_HOLD_MS` asks the config service for the reset, once;
//! a release before that, Back and Home do nothing to the config. Back
//! walks out one level at a time.

use pad_rp_host_tests::board::{MODEL, keys};
use pad_rp_host_tests::config::Config;
use pad_rp_host_tests::layer::*;
use pad_rp_host_tests::menu::*;
use pad_rp_host_tests::mode::Mode;
use pad_rp_host_tests::zen::Calm;
use padii_boards::haute42_cosmox::S13;
use padii_boards::{KeyId, Model};

const THEMES: [&str; 1] = ["modern-b"];

fn ctx() -> Ctx<'static> {
    Ctx { model: &MODEL, running: Mode::XInput, themes: &THEMES, present: 1, zen: Calm::Normal, about_last: u8::MAX }
}

/// The menu opened by the Fn hold, on the Maintenance submenu.
fn submenu() -> (Layer, Config) {
    let mut l = Layer::new();
    let mut cfg = Config::factory(&MODEL);
    l.open(Open::Menu, 0);
    // Up once: Maintenance, the last entry.
    assert_eq!(l.press(keys::UP, &mut cfg, &ctx()), Outcome::default());
    assert_eq!(l.menu.entry(&MODEL), Entry::Maintenance);
    assert_eq!(l.press(OK, &mut cfg, &ctx()), Outcome::default());
    assert_eq!(l.menu.page, MenuPage::Maintenance { at: 0 });
    (l, cfg)
}

/// The menu on the Factory reset page: the submenu, Up (around the
/// ends from Stats to the last line), Start.
fn reset_page() -> (Layer, Config) {
    let (mut l, mut cfg) = submenu();
    assert_eq!(l.press(keys::UP, &mut cfg, &ctx()), Outcome::default());
    assert_eq!(l.menu.page, MenuPage::Maintenance { at: 4 });
    assert_eq!(l.press(OK, &mut cfg, &ctx()), Outcome::default());
    assert_eq!(l.menu.page, MenuPage::FactoryReset { hold: Hold::Idle });
    (l, cfg)
}

fn reset() -> Outcome {
    Outcome { factory_reset: true, close: true, ..Outcome::default() }
}

/// The list ends with Maintenance, with or without the layers'
/// entries; Stats, Credits, Capture (2026-11-11), BOOTSEL and Factory
/// reset are only in its submenu, in that order (owner, 2026-11-10). The reset's hold is
/// longer than BOOTSEL's.
#[test]
fn the_entries_are_in_the_submenu() {
    for model in [&MODEL, &S13] {
        let list = entries(model);
        assert_eq!(list.last(), Some(&Entry::Maintenance), "{}", model.id);
        for e in MAINTENANCE {
            assert!(!list.contains(&e), "{} {e:?}", model.id);
        }
    }
    assert_eq!(MAINTENANCE, [Entry::Stats, Entry::Credits, Entry::Capture, Entry::Bootsel, Entry::FactoryReset]);
    assert_eq!(MAINTENANCE.map(Entry::label), ["Stats", "Credits", "Capture", "BOOTSEL", "Factory reset"]);
    assert_eq!(Entry::Maintenance.label(), "Maintenance");
    assert_eq!(Entry::FactoryReset.label(), "Factory reset");
    assert_eq!(FACTORY_RESET_HOLD_MS, 5000);
    const { assert!(FACTORY_RESET_HOLD_MS > BOOTSEL_HOLD_MS) };
    assert_eq!(FACTORY_RESET_HOLD_TEXT.trim_end(), "Hold Start 5 s");
}

/// The submenu opens with Start, A or Right, on Stats (2026-11-10).
/// Up/Down move around its five lines, L2/R2 go to the ends; Start, A
/// or Right opens the line's page. Nothing changes the config.
#[test]
fn the_submenu_opens_and_moves() {
    for open in [OK, keys::B1, keys::RIGHT] {
        let mut l = Layer::new();
        let mut cfg = Config::factory(&MODEL);
        l.open(Open::Menu, 0);
        l.press(keys::UP, &mut cfg, &ctx());
        assert_eq!(l.press(open, &mut cfg, &ctx()), Outcome::default(), "{open:?}");
        assert_eq!(l.menu.page, MenuPage::Maintenance { at: 0 }, "{open:?}");
    }
    let (mut l, mut cfg) = submenu();
    let mut at = vec![];
    let moves =
        [keys::DOWN, keys::DOWN, keys::DOWN, keys::DOWN, keys::DOWN, keys::UP, keys::UP2, keys::R2, keys::R2, keys::L2];
    for k in moves {
        assert_eq!(l.press(k, &mut cfg, &ctx()), Outcome::default(), "{k:?}");
        let MenuPage::Maintenance { at: a } = l.menu.page else { panic!("{:?}", l.menu.page) };
        at.push(a);
    }
    assert_eq!(at, [1, 2, 3, 4, 0, 4, 3, 4, 4, 0]);
    // L1/R1, Left, Save: nothing.
    for k in [keys::L1, keys::R1, keys::LEFT, SAVE] {
        assert_eq!(l.press(k, &mut cfg, &ctx()), Outcome::default(), "{k:?}");
        assert_eq!(l.menu.page, MenuPage::Maintenance { at: 0 }, "{k:?}");
    }
    for (open, downs, page) in [
        (OK, 0, MenuPage::Stats { top: 0 }),
        (keys::B1, 1, MenuPage::Credits { top: 0 }),
        (keys::RIGHT, 2, MenuPage::Capture),
        (keys::RIGHT, 3, MenuPage::Bootsel { hold: Hold::Idle }),
        (OK, 4, MenuPage::FactoryReset { hold: Hold::Idle }),
        (keys::B1, 4, MenuPage::FactoryReset { hold: Hold::Idle }),
    ] {
        let (mut l, mut cfg) = submenu();
        for _ in 0..downs {
            l.press(keys::DOWN, &mut cfg, &ctx());
        }
        assert_eq!(l.press(open, &mut cfg, &ctx()), Outcome::default());
        assert_eq!(l.menu.page, page, "{open:?}");
    }
    assert!(!cfg.unsaved());
}

/// Back walks out one level at a time: the entry's page goes back to
/// the submenu on that line, the submenu to the list on Maintenance,
/// the list out (the menu was the entry point). Each back key does so.
#[test]
fn back_walks_out_level_by_level() {
    for back in [BACK, keys::B2, keys::L3, keys::R3, keys::L3B] {
        let (mut l, mut cfg) = reset_page();
        assert_eq!(l.press(back, &mut cfg, &ctx()), Outcome::default());
        assert_eq!(l.menu.page, MenuPage::Maintenance { at: 4 }, "{back:?}");
        assert_eq!(l.press(back, &mut cfg, &ctx()), Outcome::default());
        assert_eq!((l.menu.page, l.menu.entry(&MODEL)), (MenuPage::List, Entry::Maintenance), "{back:?}");
        assert!(l.press(back, &mut cfg, &ctx()).close, "{back:?}");
        assert!(!l.is_open());
        // From Stats, Credits, Capture and BOOTSEL: the submenu on its
        // line.
        for line in 0..4 {
            let (mut l, mut cfg) = submenu();
            for _ in 0..line {
                l.press(keys::DOWN, &mut cfg, &ctx());
            }
            l.press(OK, &mut cfg, &ctx());
            assert_ne!(l.menu.page, MenuPage::Maintenance { at: line }, "{back:?} {line}");
            l.press(back, &mut cfg, &ctx());
            assert_eq!(l.menu.page, MenuPage::Maintenance { at: line }, "{back:?} {line}");
        }
    }
    // Home exits from each level.
    for depth in 0..3 {
        let (mut l, mut cfg) = reset_page();
        for _ in 0..depth {
            l.press(BACK, &mut cfg, &ctx());
        }
        assert!(l.press(EXIT, &mut cfg, &ctx()).close, "{depth}");
        assert!(!l.is_open());
    }
}

/// The reset comes only after the full hold, once; a release before
/// that cancels it, and the time starts again at the next press.
#[test]
fn the_hold_confirms_only_after_the_full_time() {
    let (mut l, mut cfg) = reset_page();
    // No press yet: a tick does nothing, also with Start down (the press
    // that opened the page is not a hold).
    assert!(!l.holding());
    assert_eq!(l.menu_tick(0, true), Outcome::default());
    // Other keys: nothing. A (B1) does not start the hold.
    for k in [keys::LEFT, keys::RIGHT, keys::B1, SAVE, keys::UP, keys::DOWN] {
        assert_eq!(l.press(k, &mut cfg, &ctx()), Outcome::default(), "{k:?}");
    }
    assert_eq!(l.menu.page, MenuPage::FactoryReset { hold: Hold::Idle });
    // Start down: the time starts at the next tick.
    assert_eq!(l.press(OK, &mut cfg, &ctx()), Outcome::default());
    assert!(l.holding());
    assert_eq!(l.deadline(), None, "no idle close while held");
    assert_eq!(l.menu_tick(1000, true), Outcome::default());
    assert_eq!(l.menu.page, MenuPage::FactoryReset { hold: Hold::Since(1000) });
    assert_eq!(hold_progress(Hold::Since(1000), FACTORY_RESET_HOLD_MS, 3500), Some(50));
    // A release 1 ms before the end: nothing, the hold ends.
    assert_eq!(l.menu_tick(5999, true), Outcome::default());
    assert_eq!(l.menu_tick(6000, false), Outcome::default());
    assert_eq!(l.menu.page, MenuPage::FactoryReset { hold: Hold::Idle });
    assert!(!l.holding());
    assert_eq!(l.page, Some(Page::Menu));
    // The next press starts the time again: BOOTSEL's 2 s are not enough.
    assert_eq!(l.press(OK, &mut cfg, &ctx()), Outcome::default());
    assert_eq!(l.menu_tick(10_000, true), Outcome::default());
    assert_eq!(l.menu_tick(10_000 + BOOTSEL_HOLD_MS, true), Outcome::default());
    assert_eq!(l.menu_tick(14_999, true), Outcome::default());
    // The full time: the reset, once; the layer closed.
    assert_eq!(l.menu_tick(15_000, true), reset());
    assert!(!l.is_open());
    assert_eq!(l.menu.page, MenuPage::List);
    assert_eq!(l.menu_tick(15_020, true), Outcome::default());
    assert_eq!(l.menu_tick(20_000, true), Outcome::default());
    assert!(!l.holding());
    // The page changed nothing in the config.
    assert!(!cfg.unsaved());
    assert_eq!(cfg.generation(), Config::factory(&MODEL).generation());
}

/// The reset comes from no other path: a key press never returns it.
#[test]
fn only_the_hold_asks_for_the_reset() {
    let (mut l, mut cfg) = reset_page();
    for k in [OK, OK, keys::B1, SAVE, keys::L1, keys::R1] {
        let out = l.press(k, &mut cfg, &ctx());
        assert!(!out.factory_reset, "{k:?}");
    }
    let (mut l, _) = reset_page();
    assert!(!l.idle(1_000_000).factory_reset);
}

/// Back while Start is held ends the hold: no reset comes after.
#[test]
fn back_and_home_end_the_hold() {
    for back in [BACK, keys::B2, keys::L3, keys::R3] {
        let (mut l, mut cfg) = reset_page();
        l.press(OK, &mut cfg, &ctx());
        l.menu_tick(0, true);
        assert!(l.holding());
        assert_eq!(l.press(back, &mut cfg, &ctx()), Outcome::default());
        assert!(!l.holding());
        assert_eq!(l.menu.page, MenuPage::Maintenance { at: 4 });
        assert_eq!(l.menu_tick(FACTORY_RESET_HOLD_MS * 2, true), Outcome::default());
        assert!(!cfg.unsaved());
    }
    let (mut l, mut cfg) = reset_page();
    l.press(OK, &mut cfg, &ctx());
    assert!(l.press(EXIT, &mut cfg, &ctx()).close);
    assert!(!l.is_open());
    assert_eq!(l.menu_tick(FACTORY_RESET_HOLD_MS * 2, true), Outcome::default());
}

/// L1/R1 do nothing on the submenu's pages; from the settings' pages
/// they skip Maintenance, so they never reach BOOTSEL or the reset.
#[test]
fn l1_r1_stay_out_of_the_submenu() {
    let (mut l, mut cfg) = reset_page();
    for k in [keys::L1, keys::R1] {
        l.press(k, &mut cfg, &ctx());
        assert_eq!(l.menu.page, MenuPage::FactoryReset { hold: Hold::Idle }, "{k:?}");
    }
    let mut l = Layer::new();
    l.open(Open::Menu, 0);
    l.press(OK, &mut cfg, &ctx());
    for k in [keys::R1, keys::L1] {
        for _ in 0..2 * entries(&MODEL).len() {
            l.press(k, &mut cfg, &ctx());
            assert!(!l.menu.page.in_maintenance(), "{k:?} {:?}", l.menu.page);
        }
    }
}

/// Every key of `model`, and the menu's keys that it may not have.
fn all_keys(model: &Model) -> Vec<KeyId> {
    let mut v: Vec<KeyId> = model.keys.iter().map(|k| k.id).collect();
    v.extend([OK, BACK, EXIT, SAVE, keys::UP, keys::UP2, keys::DOWN, keys::LEFT, keys::RIGHT, keys::L1, keys::R1]);
    v.extend([keys::L2, keys::R2, keys::B1, keys::B2, keys::L3, keys::R3, keys::L3B]);
    v
}

/// The owner (2026-11-05): "factory reset should not be so easy to
/// access". From the list, at any cursor, and from any page of an entry
/// on the list, no one key press and no two key presses reach the
/// reset's page or the reset (with or without the layers' entries).
#[test]
fn no_two_presses_from_the_list_reach_the_reset() {
    for model in [&MODEL, &S13] {
        let c = Ctx { model, ..ctx() };
        let all = all_keys(model);
        let mut starts = vec![];
        for cursor in 0..entries(model).len() {
            let mut l = Layer::new();
            l.open(Open::Menu, 0);
            for _ in 0..cursor {
                l.press(keys::DOWN, &mut Config::factory(&MODEL), &c);
            }
            starts.push(l);
            // The entry's page (or layer), if the entry is not Maintenance.
            if l.menu.entry(model) != Entry::Maintenance {
                l.press(OK, &mut Config::factory(&MODEL), &c);
                starts.push(l);
            }
        }
        for start in starts {
            for &a in &all {
                for &b in &all {
                    let (mut l, mut cfg) = (start, Config::factory(&MODEL));
                    for k in [a, b] {
                        let out = l.press(k, &mut cfg, &c);
                        let who = format!("{} {:?} {a:?} {b:?}", model.id, start.menu);
                        assert!(!out.factory_reset, "{who}");
                        assert!(!matches!(l.menu.page, MenuPage::FactoryReset { .. }), "{who}");
                    }
                }
            }
        }
    }
    // The shortest way: Up, Start (the submenu), Up (around the ends),
    // Start: four keys.
    let (l, _) = reset_page();
    assert_eq!(l.menu.page, MenuPage::FactoryReset { hold: Hold::Idle });
}

/// The banners of the reset.
#[test]
fn the_banners() {
    let (title, value) = Message::FactoryReset { failed: false }.text();
    assert_eq!((title, value.as_str()), ("Factory reset", "erasing"));
    let (title, value) = Message::FactoryReset { failed: true }.text();
    assert_eq!((title, value.as_str()), ("Factory reset", "failed"));
}

/// The Capture page (2026-11-11): Start asks for the arm marker, each
/// time; the page stays. A and the other keys do nothing; back goes to
/// the submenu on its line. The config does not change.
#[test]
fn start_on_the_capture_page_arms_the_next_plug_in() {
    let (mut l, mut cfg) = submenu();
    l.press(keys::DOWN, &mut cfg, &ctx());
    l.press(keys::DOWN, &mut cfg, &ctx());
    assert_eq!(l.press(OK, &mut cfg, &ctx()), Outcome::default());
    assert_eq!(l.menu.page, MenuPage::Capture);
    for k in [keys::B1, keys::LEFT, keys::RIGHT, keys::UP, keys::DOWN, SAVE, keys::L1, keys::R1] {
        assert_eq!(l.press(k, &mut cfg, &ctx()), Outcome::default(), "{k:?}");
        assert_eq!(l.menu.page, MenuPage::Capture, "{k:?}");
    }
    for _ in 0..2 {
        assert_eq!(l.press(OK, &mut cfg, &ctx()), Outcome { arm_capture: true, ..Outcome::default() });
        assert_eq!(l.menu.page, MenuPage::Capture);
    }
    assert_eq!(l.press(BACK, &mut cfg, &ctx()), Outcome::default());
    assert_eq!(l.menu.page, MenuPage::Maintenance { at: 2 });
    assert!(!cfg.unsaved());
}

//! The menu's factory reset (owner, 2026-11-05: "Yes, with a hold to
//! confirm"; `pad-rp/src/menu.rs`): Start held for
//! `FACTORY_RESET_HOLD_MS` asks the config service for the reset, once;
//! a release before that, Back and Home do nothing to the config.

use pad_boards::haute42_cosmox::S13;
use pad_rp_host_tests::board::{MODEL, keys};
use pad_rp_host_tests::config::Config;
use pad_rp_host_tests::layer::*;
use pad_rp_host_tests::menu::*;
use pad_rp_host_tests::mode::Mode;
use pad_rp_host_tests::zen::Calm;

const THEMES: [&str; 1] = ["modern-b"];

fn ctx() -> Ctx<'static> {
    Ctx { model: &MODEL, running: Mode::XInput, themes: &THEMES, present: 1, zen: Calm::Normal, about_last: u8::MAX }
}

/// The menu opened by the Fn hold, on the Factory reset page.
fn reset_page() -> (Layer, Config) {
    let mut l = Layer::new();
    let mut cfg = Config::factory(&MODEL);
    l.open(Open::Menu, 0);
    // Up three times: About, BOOTSEL, Factory reset.
    for _ in 0..3 {
        assert_eq!(l.press(keys::UP, &mut cfg, &ctx()), Outcome::default());
    }
    assert_eq!(l.menu.entry(&MODEL), Entry::FactoryReset);
    assert_eq!(l.press(OK, &mut cfg, &ctx()), Outcome::default());
    assert_eq!(l.menu.page, MenuPage::FactoryReset { hold: Hold::Idle });
    (l, cfg)
}

fn reset() -> Outcome {
    Outcome { factory_reset: true, close: true, ..Outcome::default() }
}

/// The entry sits before BOOTSEL, with or without the layers' entries,
/// and its hold is longer than BOOTSEL's.
#[test]
fn the_entry_is_before_bootsel() {
    for model in [&MODEL, &S13] {
        let list = entries(model);
        let at = list.iter().position(|e| *e == Entry::FactoryReset).unwrap();
        assert_eq!(list[at + 1], Entry::Bootsel, "{}", model.id);
        assert_eq!(list[at - 1], Entry::Save, "{}", model.id);
    }
    assert_eq!(Entry::FactoryReset.label(), "Factory reset");
    assert_eq!(FACTORY_RESET_HOLD_MS, 5000);
    const { assert!(FACTORY_RESET_HOLD_MS > BOOTSEL_HOLD_MS) };
    assert_eq!(FACTORY_RESET_HOLD_TEXT.trim_end(), "Hold Start 5 s");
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

/// Back goes back to the list (also while Start is held), Home exits;
/// both end the hold, and no reset comes after.
#[test]
fn back_and_home_leave() {
    for back in [BACK, keys::B2, keys::L3, keys::R3] {
        let (mut l, mut cfg) = reset_page();
        assert_eq!(l.press(back, &mut cfg, &ctx()), Outcome::default());
        assert_eq!((l.menu.page, l.menu.entry(&MODEL)), (MenuPage::List, Entry::FactoryReset));
        // Start held, then Back.
        l.press(OK, &mut cfg, &ctx());
        l.press(OK, &mut cfg, &ctx());
        l.menu_tick(0, true);
        assert!(l.holding());
        assert_eq!(l.press(back, &mut cfg, &ctx()), Outcome::default());
        assert!(!l.holding());
        assert_eq!(l.menu.page, MenuPage::List);
        assert_eq!(l.menu_tick(FACTORY_RESET_HOLD_MS * 2, true), Outcome::default());
        assert!(!cfg.unsaved());
    }
    let (mut l, mut cfg) = reset_page();
    l.press(OK, &mut cfg, &ctx());
    assert!(l.press(EXIT, &mut cfg, &ctx()).close);
    assert!(!l.is_open());
    assert_eq!(l.menu_tick(FACTORY_RESET_HOLD_MS * 2, true), Outcome::default());
}

/// L1/R1 go to the neighbours' pages, and from them back to this one
/// with no hold.
#[test]
fn l1_r1_pass_through_it() {
    let (mut l, mut cfg) = reset_page();
    l.press(keys::R1, &mut cfg, &ctx());
    assert_eq!(l.menu.page, MenuPage::Bootsel { hold: Hold::Idle });
    l.press(keys::L1, &mut cfg, &ctx());
    assert_eq!(l.menu.page, MenuPage::FactoryReset { hold: Hold::Idle });
    l.press(keys::L1, &mut cfg, &ctx());
    assert_eq!(l.menu.entry(&MODEL), Entry::DefaultMode, "Save has no page");
}

/// The banners of the reset.
#[test]
fn the_banners() {
    let (title, value) = Message::FactoryReset { failed: false }.text();
    assert_eq!((title, value.as_str()), ("Factory reset", "erasing"));
    let (title, value) = Message::FactoryReset { failed: true }.text();
    assert_eq!((title, value.as_str()), ("Factory reset", "failed"));
}

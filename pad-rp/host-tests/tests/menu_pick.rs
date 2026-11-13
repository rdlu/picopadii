//! A pick in a value list keeps (owner, 2026-10-29;
//! `pad-rp/src/menu/pick.rs`): A or Start in a list keeps the picked
//! row's value at once with one edit, a later back key does not drop it,
//! a back key in the list changes nothing, a pick of the value now makes
//! no edit, and only the picked row is kept.

use pad_rp_host_tests::board::{MODEL, keys};
use pad_rp_host_tests::config::{Config, Part};
use pad_rp_host_tests::layer::*;
use pad_rp_host_tests::lights_input::{LedsPreview, RumblePreview};
use pad_rp_host_tests::menu::*;
use pad_rp_host_tests::mode::Mode;
use pad_rp_host_tests::zen::Calm;
use padii_boards::KeyId;
use padii_config::{BlinkBy, LedColours, Rumble, RumbleColour, SolidColour};

const THEMES: [&str; 8] = ["mac", "dos", "unix", "modern-a", "modern-b", "commodore", "tiny8", "arcade"];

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

fn presses(l: &mut Layer, cfg: &mut Config, ks: &[KeyId]) {
    for k in ks {
        assert_eq!(l.press(*k, cfg, &ctx()), Outcome::default(), "{k:?}");
    }
}

fn changed() -> Outcome {
    Outcome { changed: true, ..Outcome::default() }
}

/// The menu on the page of `e`, on the factory config.
fn page_of(e: Entry) -> (Layer, Config) {
    let mut l = Layer::new();
    let mut cfg = Config::factory(&MODEL);
    l.open(Open::Menu, 0);
    while l.menu.entry(&MODEL) != e {
        l.press(keys::DOWN, &mut cfg, &ctx());
    }
    l.press(OK, &mut cfg, &ctx());
    assert_ne!(l.menu.page, MenuPage::List);
    (l, cfg)
}

/// A value list: its page, the keys to its row, its config part, and
/// the setting one line down from the factory value.
struct Case {
    of: ListOf,
    entry: Entry,
    to_row: &'static [KeyId],
    part: Part,
    /// The setting is the factory value one line down.
    one_down: fn(&Config) -> bool,
    /// The setting is the factory value.
    factory: fn(&Config) -> bool,
}

const CASES: [Case; 4] = [
    Case {
        of: ListOf::Effects,
        entry: Entry::Leds,
        to_row: &[],
        part: Part::Global,
        one_down: |c| c.global.led_effect == effect_choices(None)[1] && c.global.led_effect.is_some(),
        factory: |c| c.global.led_effect.is_none(),
    },
    Case {
        of: ListOf::Colours,
        entry: Entry::Leds,
        to_row: &[keys::DOWN],
        part: Part::Global,
        one_down: |c| c.global.led_colours == Some(LedColours::Default),
        factory: |c| c.global.led_colours.is_none(),
    },
    Case {
        of: ListOf::Themes,
        entry: Entry::Theme,
        to_row: &[],
        part: Part::Global,
        one_down: |c| c.global.theme.as_str() == "commodore",
        factory: |c| c.global.theme.as_str() == "modern-b",
    },
    Case {
        of: ListOf::RumbleEffects,
        entry: Entry::Rumble,
        to_row: &[],
        part: Part::Profile,
        one_down: |c| c.profile.rumble == Rumble { blink_by: BlinkBy::Rate, ..Rumble::DEFAULT },
        factory: |c| c.profile.rumble == Rumble::DEFAULT,
    },
];

/// The page of `c`, on its row, with the list open.
fn list_of(c: &Case) -> (Layer, Config) {
    let (mut l, mut cfg) = page_of(c.entry);
    presses(&mut l, &mut cfg, c.to_row);
    presses(&mut l, &mut cfg, &[OPEN_LIST]);
    assert_eq!(l.menu.page.pick_list(THEMES.len()).map(|p| p.0), Some(c.of));
    assert!((c.factory)(&cfg));
    (l, cfg)
}

/// A or Start picks and keeps at once: one edit, the generation +1, the
/// right unsaved part; the list closes on the row.
#[test]
fn a_pick_keeps_with_one_edit() {
    for c in &CASES {
        for pick in [keys::B1, OK] {
            let (mut l, mut cfg) = list_of(c);
            presses(&mut l, &mut cfg, &[keys::DOWN]);
            let generation = cfg.generation();
            assert_eq!(l.press(pick, &mut cfg, &ctx()), changed(), "{:?} {pick:?}", c.of);
            assert!((c.one_down)(&cfg), "{:?}", c.of);
            assert_eq!(cfg.generation(), generation + 1, "{:?}: one edit", c.of);
            assert_eq!(cfg.unsaved_parts().collect::<Vec<_>>(), [c.part], "{:?}", c.of);
            assert_eq!(l.menu.pick, None);
            assert_ne!(l.menu.page, MenuPage::List, "back on the row");
        }
    }
}

/// After a pick, every way off the page keeps the value: each back key,
/// L1/R1 and Home.
#[test]
fn a_later_back_keeps_the_pick() {
    for c in &CASES {
        for back in [BACK, keys::B2, keys::L3, keys::R3, keys::L3B, keys::L1, keys::R1, EXIT] {
            let (mut l, mut cfg) = list_of(c);
            presses(&mut l, &mut cfg, &[keys::DOWN]);
            l.press(keys::B1, &mut cfg, &ctx());
            let generation = cfg.generation();
            assert!(!l.press(back, &mut cfg, &ctx()).changed);
            assert!((c.one_down)(&cfg), "{:?} {back:?}", c.of);
            assert_eq!(cfg.generation(), generation, "{:?} {back:?}: no other edit", c.of);
            assert!(cfg.unsaved());
        }
    }
}

/// B (B2) in the list closes it with the value from before: no edit.
#[test]
fn b_in_the_list_changes_nothing() {
    for c in &CASES {
        let (mut l, mut cfg) = list_of(c);
        let before = l.menu.page;
        presses(&mut l, &mut cfg, &[keys::DOWN, keys::DOWN, keys::B2]);
        assert_eq!((l.menu.pick, l.menu.page), (None, before), "{:?}", c.of);
        assert_eq!(cfg.generation(), 0);
        assert!(!cfg.unsaved() && (c.factory)(&cfg));
        // A second B: the list of entries, still nothing.
        presses(&mut l, &mut cfg, &[keys::B2]);
        assert_eq!(l.menu.page, MenuPage::List);
        assert!(!cfg.unsaved());
    }
}

/// A pick of the value that the setting has makes no edit.
#[test]
fn a_pick_of_the_value_now_is_no_edit() {
    for c in &CASES {
        let (mut l, mut cfg) = list_of(c);
        presses(&mut l, &mut cfg, &[keys::B1]);
        let (mut l2, mut cfg2) = list_of(c);
        presses(&mut l2, &mut cfg2, &[keys::DOWN, keys::UP, OK]);
        for cfg in [&cfg, &cfg2] {
            assert_eq!(cfg.generation(), 0, "{:?}", c.of);
            assert!(!cfg.unsaved());
        }
        assert_eq!(l.menu.pick, None);
    }
}

/// The LEDs page: a pick keeps only its row. The colours and the
/// brightness changed with Left/Right stay a preview: a back key drops
/// them, Start keeps them.
#[test]
fn leds_a_pick_keeps_only_its_row() {
    let factory = Config::factory(&MODEL).global;
    for start in [false, true] {
        let (mut l, mut cfg) = page_of(Entry::Leds);
        // The brightness one step down, the colours to Default, then the
        // effect list: one line down, A.
        presses(&mut l, &mut cfg, &[keys::UP, keys::LEFT, keys::UP, keys::RIGHT, keys::UP, OPEN_LIST, keys::DOWN]);
        assert_eq!(l.press(keys::B1, &mut cfg, &ctx()), changed());
        let effect = effect_choices(None)[1];
        assert_eq!((cfg.global.led_effect, cfg.global.led_colours), (effect, None));
        assert_eq!(cfg.global.led_brightness, factory.led_brightness);
        // The preview shows the page: the kept effect and the rest.
        let dimmer = step_brightness(factory.led_brightness, false);
        assert_eq!(l.preview_leds(), Some(LedsPreview { effect, colours: Some(LedColours::Default) }));
        assert_eq!(l.preview_brightness(), Some(dimmer));
        if start {
            assert_eq!(l.press(OK, &mut cfg, &ctx()), changed());
            assert_eq!((cfg.global.led_colours, cfg.global.led_brightness), (Some(LedColours::Default), dimmer));
        } else {
            presses(&mut l, &mut cfg, &[BACK]);
            assert_eq!((cfg.global.led_colours, cfg.global.led_brightness), (None, factory.led_brightness));
        }
        assert_eq!(cfg.global.led_effect, effect, "the pick stays");
        assert_eq!((l.menu.page, l.preview_leds()), (MenuPage::List, None));
    }
}

/// The Theme page: a pick keeps the theme at once (the page and, after
/// Back, the screen draw in it); the bar changed with Left/Right is
/// dropped at Back.
#[test]
fn theme_a_pick_keeps_only_its_row() {
    let factory = Config::factory(&MODEL).global;
    let (mut l, mut cfg) = page_of(Entry::Theme);
    presses(&mut l, &mut cfg, &[keys::DOWN, keys::RIGHT, keys::UP, OPEN_LIST, keys::DOWN]);
    assert_eq!(l.press(keys::B1, &mut cfg, &ctx()), changed());
    assert_eq!(cfg.global.theme.as_str(), "commodore");
    assert_eq!(cfg.global.inverted_bar, factory.inverted_bar);
    let look = preview_look(l.menu.page).map(|p| (p.theme, p.inverted_bar));
    assert_eq!(look, Some((5, BAR_CHOICES[1])));
    presses(&mut l, &mut cfg, &[keys::B2]);
    assert_eq!(l.menu.page, MenuPage::List);
    assert_eq!(theme_at(&cfg, &ctx()), 5);
    assert_eq!((cfg.global.theme.as_str(), cfg.global.inverted_bar), ("commodore", factory.inverted_bar));
}

/// The Rumble page: an effect pick keeps the effect with the profile's
/// colour, not the page's; the speed changed with Left/Right is dropped
/// at Back. The preview shows the page.
#[test]
fn rumble_a_pick_keeps_only_its_row() {
    let (mut l, mut cfg) = page_of(Entry::Rumble);
    // Speed one step down, the colour to Teal, then the effect list one
    // down: Blink rate.
    presses(&mut l, &mut cfg, &[keys::UP, keys::LEFT, keys::UP, keys::RIGHT, keys::UP, OPEN_LIST, keys::DOWN]);
    let MenuPage::Rumble { colour, .. } = l.menu.page else { panic!("{:?}", l.menu.page) };
    assert_eq!(colour, 1);
    assert_eq!(l.press(keys::B1, &mut cfg, &ctx()), changed());
    let rate = Rumble { blink_by: BlinkBy::Rate, ..Rumble::DEFAULT };
    assert_eq!(cfg.profile.rumble, rate);
    assert_eq!(cfg.profile.rumble_speed, 50);
    let teal = Rumble { colour: RumbleColour::Solid(SolidColour::Teal.code()), ..rate };
    assert_eq!(l.preview_rumble(), Some(RumblePreview { rumble: teal, speed: 40 }));
    presses(&mut l, &mut cfg, &[keys::B2]);
    assert_eq!((l.menu.page, l.preview_rumble()), (MenuPage::List, None));
    assert_eq!((cfg.profile.rumble, cfg.profile.rumble_speed), (rate, 50));
    assert_eq!(cfg.unsaved_parts().collect::<Vec<_>>(), [Part::Profile]);
}

/// Two picks in a row: one edit each; Start after them has nothing more
/// to keep.
#[test]
fn two_picks_are_two_edits() {
    let (mut l, mut cfg) = page_of(Entry::Leds);
    presses(&mut l, &mut cfg, &[OPEN_LIST, keys::DOWN]);
    l.press(keys::B1, &mut cfg, &ctx());
    presses(&mut l, &mut cfg, &[keys::DOWN, OPEN_LIST, keys::DOWN]);
    assert_eq!(l.press(keys::B1, &mut cfg, &ctx()), changed());
    assert_eq!(cfg.generation(), 2);
    assert_eq!(l.press(OK, &mut cfg, &ctx()), Outcome::default());
    assert_eq!(cfg.generation(), 2);
}

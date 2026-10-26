//! The small OLED menu (M2 part G, `pad-rp/src/menu.rs`): the list, each
//! entry's picker on the RAM config, and the BOOTSEL hold.

use pad_boards::KeyId;
use pad_config::{InputMode, LedEffect, LedSetting};
use pad_rp_host_tests::board::{MODEL, keys};
use pad_rp_host_tests::config::Config;
use pad_rp_host_tests::layer::*;
use pad_rp_host_tests::menu::*;
use pad_rp_host_tests::mode::Mode;

const THEMES: [&str; 3] = ["modern-b", "tiny8", "dos"];

fn ctx() -> Ctx<'static> {
    Ctx { model: &MODEL, running: Mode::XInput, themes: &THEMES }
}

/// The layer open on the menu, on the factory config.
fn menu() -> (Layer, Config) {
    let mut l = Layer::new();
    l.open();
    let mut cfg = Config::factory(&MODEL);
    assert_eq!(l.press(MENU, &mut cfg, &ctx()), Outcome::default());
    (l, cfg)
}

fn press(l: &mut Layer, cfg: &mut Config, k: KeyId) -> Outcome {
    l.press(k, cfg, &ctx())
}

fn presses(l: &mut Layer, cfg: &mut Config, ks: &[KeyId]) {
    for k in ks {
        assert_eq!(press(l, cfg, *k), Outcome::default(), "{k:?}");
    }
}

fn changed() -> Outcome {
    Outcome { changed: true, ..Outcome::default() }
}

#[test]
fn the_list() {
    let (mut l, mut cfg) = menu();
    assert_eq!(l.page, Some(Page::Menu));
    assert_eq!((l.menu.page, l.menu.entry()), (MenuPage::List, Entry::Theme));
    // Down, Up and the S16's second Up; around the ends.
    presses(&mut l, &mut cfg, &[keys::DOWN]);
    assert_eq!(l.menu.entry(), Entry::DefaultMode);
    presses(&mut l, &mut cfg, &[keys::UP, keys::UP2]);
    assert_eq!(l.menu.entry(), Entry::Bootsel);
    presses(&mut l, &mut cfg, &[keys::DOWN]);
    assert_eq!(l.menu.entry(), Entry::Theme);
    // Other keys: nothing.
    presses(&mut l, &mut cfg, &[keys::LEFT, keys::B1, keys::L2]);
    assert_eq!((l.page, l.menu.page), (Some(Page::Menu), MenuPage::List));
    // S1: back to the keys page; A1 again: the list, the cursor kept.
    presses(&mut l, &mut cfg, &[keys::DOWN, BACK]);
    assert_eq!(l.page, Some(Page::Keys));
    presses(&mut l, &mut cfg, &[MENU]);
    assert_eq!((l.menu.page, l.menu.entry()), (MenuPage::List, Entry::DefaultMode));
    // S2: closed.
    assert_eq!(press(&mut l, &mut cfg, CLOSE), Outcome { close: true, ..Outcome::default() });
    assert!(!l.is_open());
    assert!(!cfg.unsaved());
    // The menu shows no which-key labels.
    let (l, cfg) = menu();
    assert_eq!(l.labels(&cfg, &ctx()), Labels::NONE);
}

#[test]
fn a1_or_right_opens_an_entry() {
    for open in [MENU, keys::RIGHT] {
        let (mut l, mut cfg) = menu();
        presses(&mut l, &mut cfg, &[open]);
        assert_eq!(l.menu.page, MenuPage::Theme { at: 0 });
    }
}

#[test]
fn the_theme_picker() {
    let (mut l, mut cfg) = menu();
    presses(&mut l, &mut cfg, &[MENU]);
    // The configured theme first; Left and Right around the build's.
    assert_eq!(l.menu.page, MenuPage::Theme { at: 0 });
    presses(&mut l, &mut cfg, &[keys::LEFT]);
    assert_eq!(l.menu.page, MenuPage::Theme { at: 2 });
    presses(&mut l, &mut cfg, &[keys::RIGHT, keys::RIGHT]);
    assert_eq!(l.menu.page, MenuPage::Theme { at: 1 });
    // A preview only: S1 goes back to the list with the theme unchanged.
    assert_eq!(cfg.global.theme.as_str(), "modern-b");
    presses(&mut l, &mut cfg, &[BACK]);
    assert_eq!(l.menu.page, MenuPage::List);
    assert!(!cfg.unsaved());
    // S2 closes, unchanged; the menu opens on its list again.
    presses(&mut l, &mut cfg, &[MENU, keys::RIGHT]);
    assert!(press(&mut l, &mut cfg, CLOSE).close);
    assert!(!cfg.unsaved());
    l.open();
    presses(&mut l, &mut cfg, &[MENU]);
    assert_eq!(l.menu.page, MenuPage::List);
    // A1 keeps it, in RAM, and goes back to the list.
    presses(&mut l, &mut cfg, &[MENU, keys::RIGHT]);
    assert_eq!(press(&mut l, &mut cfg, MENU), changed());
    assert_eq!(cfg.global.theme.as_str(), "tiny8");
    assert!(cfg.unsaved());
    assert_eq!((l.page, l.menu.page), (Some(Page::Menu), MenuPage::List));
    // The picker starts on it next time.
    presses(&mut l, &mut cfg, &[MENU]);
    assert_eq!(l.menu.page, MenuPage::Theme { at: 1 });
}

#[test]
fn a_theme_this_build_does_not_have_starts_on_the_default() {
    let (mut l, mut cfg) = menu();
    cfg.global.theme = "amiga".try_into().unwrap();
    let ctx = Ctx { themes: &["dos", "modern-b"], ..ctx() };
    l.press(MENU, &mut cfg, &ctx);
    assert_eq!(l.menu.page, MenuPage::Theme { at: 1 });
}

#[test]
fn the_default_mode_picker() {
    let (mut l, mut cfg) = menu();
    assert_eq!(cfg.global.default_mode, InputMode::XInput);
    presses(&mut l, &mut cfg, &[keys::DOWN, MENU]);
    assert_eq!(l.menu.page, MenuPage::DefaultMode { at: 0 });
    // XInput, HID, keyboard, Switch; no learn mode.
    presses(&mut l, &mut cfg, &[keys::LEFT]);
    assert_eq!(l.menu.page, MenuPage::DefaultMode { at: 3 });
    presses(&mut l, &mut cfg, &[keys::RIGHT, keys::RIGHT]);
    assert_eq!(MODES[1], Mode::Hid);
    // A1: the default mode in RAM; no restart (the next plug-in uses it).
    assert_eq!(press(&mut l, &mut cfg, MENU), changed());
    assert_eq!(cfg.global.default_mode, InputMode::Hid);
    assert!(cfg.unsaved());
    assert_eq!(l.menu.page, MenuPage::List);
    // S1 leaves it.
    presses(&mut l, &mut cfg, &[MENU, keys::RIGHT, BACK]);
    assert_eq!(cfg.global.default_mode, InputMode::Hid);
}

#[test]
fn the_leds_entry_has_two_axes() {
    let (mut l, mut cfg) = menu();
    assert_eq!((cfg.global.leds, cfg.global.led_brightness), (LedSetting::FromProfile, 37));
    presses(&mut l, &mut cfg, &[keys::DOWN, keys::DOWN, MENU]);
    let from = LedSetting::FromProfile;
    assert_eq!(l.menu.page, MenuPage::Leds { from, at: 0, brightness: 37 });
    assert_eq!(l.preview_brightness(), Some(37));
    // Left/Right: "From profile" and the effects the lights run (M2:
    // Pressed).
    presses(&mut l, &mut cfg, &[keys::RIGHT]);
    assert_eq!(l.menu.page, MenuPage::Leds { from, at: 1, brightness: 37 });
    presses(&mut l, &mut cfg, &[keys::RIGHT]);
    assert_eq!(l.menu.page, MenuPage::Leds { from, at: 0, brightness: 37 });
    presses(&mut l, &mut cfg, &[keys::LEFT]);
    // Up/Down: the brightness by 10 %, the lights preview it.
    presses(&mut l, &mut cfg, &[keys::UP, keys::UP2]);
    assert_eq!(l.preview_brightness(), Some(50));
    presses(&mut l, &mut cfg, &[keys::DOWN; 7]);
    assert_eq!(l.preview_brightness(), Some(0));
    presses(&mut l, &mut cfg, &[keys::UP; 6]);
    assert_eq!(l.menu.page, MenuPage::Leds { from, at: 1, brightness: 60 });
    // Nothing in RAM until A1.
    assert!(!cfg.unsaved());
    assert_eq!(press(&mut l, &mut cfg, MENU), changed());
    assert_eq!((cfg.global.leds, cfg.global.led_brightness), (LedSetting::Builtin(LedEffect::Pressed), 60));
    assert!(cfg.unsaved());
    assert_eq!(l.preview_brightness(), None);
    // S1 and S2 drop the preview.
    for leave in [BACK, CLOSE] {
        let (mut l, mut cfg) = menu();
        presses(&mut l, &mut cfg, &[keys::DOWN, keys::DOWN, MENU, keys::UP, keys::RIGHT]);
        press(&mut l, &mut cfg, leave);
        assert_eq!(l.preview_brightness(), None);
        assert!(!cfg.unsaved());
    }
}

#[test]
fn an_led_setting_the_lights_cannot_show_yet() {
    // Choices: From profile, the setting itself, then Pressed.
    for from in [LedSetting::Builtin(LedEffect::Rainbow), LedSetting::Custom(2)] {
        let c = led_choices(from);
        assert_eq!(c.as_slice(), [LedSetting::FromProfile, from, LedSetting::Builtin(LedEffect::Pressed)]);
        let (mut l, mut cfg) = menu();
        cfg.global.leds = from;
        presses(&mut l, &mut cfg, &[keys::DOWN, keys::DOWN, MENU]);
        assert_eq!(l.menu.page, MenuPage::Leds { from, at: 1, brightness: 37 });
        // A1 on it changes nothing.
        press(&mut l, &mut cfg, MENU);
        assert!(!cfg.unsaved());
    }
    assert_eq!(led_choices(LedSetting::Builtin(LedEffect::Pressed)).len(), 2);
    let names = [
        LedSetting::FromProfile,
        LedSetting::Builtin(LedEffect::Pressed),
        LedSetting::Builtin(LedEffect::FourColours),
        LedSetting::Custom(15),
    ]
    .map(led_name);
    assert_eq!(names.each_ref().map(|n| n.as_str()), ["From profile", "Pressed", "Four Colours M3", "Preset 16 M3"]);
    assert_eq!([0, 60, 100].map(brightness_text).each_ref().map(|t| t.as_str()), ["off", "60%", "100%"]);
}

#[test]
fn bootsel_is_a_hold_of_a1() {
    let (mut l, mut cfg) = menu();
    presses(&mut l, &mut cfg, &[keys::UP, MENU]);
    assert_eq!(l.menu.page, MenuPage::Bootsel { hold: Hold::Idle });
    assert!(!l.holding());
    assert_eq!(l.menu_tick(0, true), Outcome::default());
    // Other keys: nothing.
    presses(&mut l, &mut cfg, &[keys::LEFT, keys::RIGHT, keys::B1]);
    assert_eq!(l.menu.page, MenuPage::Bootsel { hold: Hold::Idle });
    // A1 down: the time starts at the next tick.
    presses(&mut l, &mut cfg, &[MENU]);
    assert!(l.holding());
    assert_eq!(hold_progress(Hold::Pressed, 5), Some(0));
    l.menu_tick(1000, true);
    assert_eq!(l.menu.page, MenuPage::Bootsel { hold: Hold::Since(1000) });
    assert_eq!(hold_progress(Hold::Since(1000), 2000), Some(50));
    // Let go before 2 s: nothing.
    assert_eq!(l.menu_tick(2900, true), Outcome::default());
    assert_eq!(l.menu_tick(2950, false), Outcome::default());
    assert_eq!(l.menu.page, MenuPage::Bootsel { hold: Hold::Idle });
    assert!(!l.holding());
    // Held 2 s: BOOTSEL, the layer closed.
    presses(&mut l, &mut cfg, &[MENU]);
    l.menu_tick(5000, true);
    assert_eq!(l.menu_tick(6999, true), Outcome::default());
    assert_eq!(l.menu_tick(7000, true), Outcome { bootsel: true, ..Outcome::default() });
    assert!(!l.is_open());
    assert!(!cfg.unsaved());
    // S1 goes back to the list, S2 closes.
    let (mut l, mut cfg) = menu();
    presses(&mut l, &mut cfg, &[keys::UP, MENU, MENU, BACK]);
    assert_eq!(l.menu.page, MenuPage::List);
    assert_eq!(l.menu_tick(10_000, true), Outcome::default());
    presses(&mut l, &mut cfg, &[MENU]);
    assert!(press(&mut l, &mut cfg, CLOSE).close);
    assert!(!l.holding());
}

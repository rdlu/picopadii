//! The small OLED menu (M2 part G, `pad-rp/src/menu.rs`): the list, each
//! entry's page on the RAM config (the theme list and its scroll, the
//! default mode list, the LEDs rows), and the BOOTSEL hold. The fixed
//! keys: Start confirms, Back goes back, Home exits.

use pad_boards::KeyId;
use pad_boards::haute42_cosmox::S13;
use pad_config::{InputMode, LedEffect, LedSetting};
use pad_rp_host_tests::board::{MODEL, keys};
use pad_rp_host_tests::config::Config;
use pad_rp_host_tests::layer::*;
use pad_rp_host_tests::menu::*;
use pad_rp_host_tests::mode::Mode;

const THEMES: [&str; 3] = ["modern-b", "tiny8", "dos"];
/// The eight themes of the build, in settings order.
const ALL_THEMES: [&str; 8] = ["mac", "dos", "unix", "modern-a", "modern-b", "commodore", "tiny8", "arcade"];

fn ctx() -> Ctx<'static> {
    Ctx { model: &MODEL, running: Mode::XInput, themes: &THEMES }
}

/// The menu open from the quick settings (Fn + Start, then Start), on the
/// factory config.
fn menu() -> (Layer, Config) {
    let mut l = Layer::new();
    l.open(Open::Layer(Which::Quick), 0);
    let mut cfg = Config::factory(&MODEL);
    assert_eq!(l.press(OK, &mut cfg, &ctx()), Outcome::default());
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

fn close() -> Outcome {
    Outcome { close: true, ..Outcome::default() }
}

#[test]
fn the_list() {
    let (mut l, mut cfg) = menu();
    assert_eq!(l.page, Some(Page::Menu));
    assert_eq!((l.menu.page, l.menu.entry(&MODEL)), (MenuPage::List, Entry::Theme));
    assert_eq!(entries(&MODEL), [Entry::Theme, Entry::DefaultMode, Entry::Leds, Entry::Bootsel]);
    // Down, Up and the S16's second Up; around the ends.
    presses(&mut l, &mut cfg, &[keys::DOWN]);
    assert_eq!(l.menu.entry(&MODEL), Entry::DefaultMode);
    presses(&mut l, &mut cfg, &[keys::UP, keys::UP2]);
    assert_eq!(l.menu.entry(&MODEL), Entry::Bootsel);
    presses(&mut l, &mut cfg, &[keys::DOWN]);
    assert_eq!(l.menu.entry(&MODEL), Entry::Theme);
    // Other keys: nothing (Capture saves only on a layer's keys page).
    presses(&mut l, &mut cfg, &[keys::LEFT, keys::B1, keys::L2, SAVE]);
    assert_eq!((l.page, l.menu.page), (Some(Page::Menu), MenuPage::List));
    // Back: back to the quick settings; Start again: the list, the cursor kept.
    presses(&mut l, &mut cfg, &[keys::DOWN, BACK]);
    assert_eq!(l.page, Some(Page::Keys(Which::Quick)));
    presses(&mut l, &mut cfg, &[OK]);
    assert_eq!((l.menu.page, l.menu.entry(&MODEL)), (MenuPage::List, Entry::DefaultMode));
    // Home: closed.
    assert_eq!(press(&mut l, &mut cfg, EXIT), close());
    assert!(!l.is_open());
    assert!(!cfg.unsaved());
}

/// Opened directly (Fn held, Fn + Home), Back on the list exits.
#[test]
fn back_from_a_menu_opened_directly_exits() {
    let mut l = Layer::new();
    let mut cfg = Config::factory(&MODEL);
    l.open(Open::Menu, 0);
    assert_eq!(l.page, Some(Page::Menu));
    assert_eq!(press(&mut l, &mut cfg, BACK), close());
    // Home too, from an entry.
    l.open(Open::Menu, 0);
    presses(&mut l, &mut cfg, &[OK, keys::DOWN]);
    assert_eq!(press(&mut l, &mut cfg, EXIT), close());
    assert!(!cfg.unsaved());
    // After a menu opened from a layer, a direct opening forgets it.
    let (mut l, mut cfg) = menu();
    l.open(Open::Menu, 0);
    assert_eq!(press(&mut l, &mut cfg, BACK), close());
}

/// A model with no Fn key: the fallback combo opens the menu, and the
/// layers are its first entries; the list scrolls.
#[test]
fn the_list_of_a_model_with_no_fn_key() {
    let ctx = Ctx { model: &S13, ..ctx() };
    let list = entries(&S13);
    assert_eq!(list.len(), 7);
    assert_eq!(&list[..3], [Entry::Layer(Which::Quick), Entry::Layer(Which::User), Entry::Layer(Which::Profiles)]);
    let mut l = Layer::new();
    let mut cfg = Config::factory(&MODEL);
    l.open(Open::Menu, 0);
    // Start on "Quick settings": that layer; Back: back to the menu.
    l.press(OK, &mut cfg, &ctx);
    assert_eq!(l.page, Some(Page::Keys(Which::Quick)));
    l.press(BACK, &mut cfg, &ctx);
    assert_eq!((l.page, l.menu.page), (Some(Page::Menu), MenuPage::List));
    // Back again: the menu was the entry point, so out.
    assert_eq!(l.press(BACK, &mut cfg, &ctx), close());
    // The window: four lines, it follows the cursor down and up.
    l.open(Open::Menu, 0);
    let mut tops = vec![];
    for _ in 0..7 {
        l.press(keys::DOWN, &mut cfg, &ctx);
        tops.push((l.menu.cursor, l.menu.top));
    }
    assert_eq!(tops, [(1, 0), (2, 0), (3, 0), (4, 1), (5, 2), (6, 3), (0, 0)]);
    l.press(keys::UP, &mut cfg, &ctx);
    assert_eq!((l.menu.cursor, l.menu.top), (6, 3));
    l.press(keys::UP, &mut cfg, &ctx);
    l.press(keys::UP, &mut cfg, &ctx);
    l.press(keys::UP, &mut cfg, &ctx);
    assert_eq!((l.menu.cursor, l.menu.top), (3, 3));
    l.press(keys::UP, &mut cfg, &ctx);
    assert_eq!((l.menu.cursor, l.menu.top), (2, 2));
    // Start on "Profiles": that layer, which Back leaves for the menu.
    l.press(OK, &mut cfg, &ctx);
    assert_eq!(l.page, Some(Page::Keys(Which::Profiles)));
}

#[test]
fn start_or_right_opens_an_entry() {
    for open in [OK, keys::RIGHT] {
        let (mut l, mut cfg) = menu();
        presses(&mut l, &mut cfg, &[open]);
        assert_eq!(l.menu.page, MenuPage::Theme { at: 0, top: 0 });
    }
}

#[test]
fn scroll_keeps_the_cursor_in_the_window() {
    // In the window: the window stays.
    assert_eq!([0, 1, 2, 3].map(|at| scroll(0, at, 8)), [0; 4]);
    assert_eq!([2, 3, 4, 5].map(|at| scroll(2, at, 8)), [2; 4]);
    // Below or above it: it moves just enough.
    assert_eq!(scroll(0, 4, 8), 1);
    assert_eq!(scroll(2, 7, 8), 4);
    assert_eq!(scroll(4, 1, 8), 1);
    // Around the ends.
    assert_eq!(scroll(4, 0, 8), 0);
    assert_eq!(scroll(0, 7, 8), 4);
    // A short list never scrolls.
    assert_eq!([0, 1, 2].map(|at| scroll(0, at, 3)), [0; 3]);
}

/// The theme list: Up/Down move the cursor (the screen previews the
/// theme under it), the window follows; Start keeps it, Back drops it.
#[test]
fn the_theme_list() {
    let ctx8 = Ctx { themes: &ALL_THEMES, ..ctx() };
    let mut l = Layer::new();
    let mut cfg = Config::factory(&MODEL);
    l.open(Open::Menu, 0);
    // Modern B (the 5th) is the configured one: the window shows it.
    l.press(OK, &mut cfg, &ctx8);
    assert_eq!(l.menu.page, MenuPage::Theme { at: 4, top: 1 });
    let mut seen = vec![];
    for _ in 0..4 {
        l.press(keys::DOWN, &mut cfg, &ctx8);
        let MenuPage::Theme { at, top } = l.menu.page else { panic!() };
        seen.push((at, top));
    }
    assert_eq!(seen, [(5, 2), (6, 3), (7, 4), (0, 0)]);
    l.press(keys::UP2, &mut cfg, &ctx8);
    assert_eq!(l.menu.page, MenuPage::Theme { at: 7, top: 4 });
    // Left and Right do nothing here.
    l.press(keys::LEFT, &mut cfg, &ctx8);
    l.press(keys::RIGHT, &mut cfg, &ctx8);
    assert_eq!(l.menu.page, MenuPage::Theme { at: 7, top: 4 });
    // A preview only: Back goes back to the list with the theme unchanged.
    assert_eq!(cfg.global.theme.as_str(), "modern-b");
    l.press(BACK, &mut cfg, &ctx8);
    assert_eq!(l.menu.page, MenuPage::List);
    assert!(!cfg.unsaved());
    // Home exits, unchanged.
    l.press(OK, &mut cfg, &ctx8);
    l.press(keys::DOWN, &mut cfg, &ctx8);
    assert_eq!(l.press(EXIT, &mut cfg, &ctx8), close());
    assert!(!cfg.unsaved());
    // Start keeps it, in RAM, and goes back to the list.
    l.open(Open::Menu, 0);
    l.press(OK, &mut cfg, &ctx8);
    l.press(keys::DOWN, &mut cfg, &ctx8);
    l.press(keys::DOWN, &mut cfg, &ctx8);
    assert_eq!(l.press(OK, &mut cfg, &ctx8), changed());
    assert_eq!(cfg.global.theme.as_str(), "tiny8");
    assert!(cfg.unsaved());
    assert_eq!((l.page, l.menu.page), (Some(Page::Menu), MenuPage::List));
    // The list starts on it next time; Start on the current one changes
    // nothing.
    l.press(OK, &mut cfg, &ctx8);
    assert_eq!(l.menu.page, MenuPage::Theme { at: 6, top: 3 });
    assert_eq!(l.press(OK, &mut cfg, &ctx8), Outcome::default());
}

#[test]
fn a_theme_this_build_does_not_have_starts_on_the_default() {
    let (mut l, mut cfg) = menu();
    cfg.global.theme = "amiga".try_into().unwrap();
    let ctx = Ctx { themes: &["dos", "modern-b"], ..ctx() };
    l.press(OK, &mut cfg, &ctx);
    assert_eq!(l.menu.page, MenuPage::Theme { at: 1, top: 0 });
}

/// The default mode list: XInput, HID, Keyboard, Switch; Start sets the
/// default (RAM), used at the next plug-in.
#[test]
fn the_default_mode_list() {
    let (mut l, mut cfg) = menu();
    assert_eq!(cfg.global.default_mode, InputMode::XInput);
    presses(&mut l, &mut cfg, &[keys::DOWN, OK]);
    // The cursor starts on the saved default (the screen checks it).
    assert_eq!(l.menu.page, MenuPage::DefaultMode { at: 0 });
    assert_eq!(MODES, [Mode::XInput, Mode::Hid, Mode::Keyboard, Mode::Switch]);
    assert_eq!(MODES.map(mode_label), ["XInput", "HID", "Keyboard", "Switch"]);
    // Up/Down, around the ends; Left/Right nothing.
    presses(&mut l, &mut cfg, &[keys::UP]);
    assert_eq!(l.menu.page, MenuPage::DefaultMode { at: 3 });
    presses(&mut l, &mut cfg, &[keys::DOWN, keys::DOWN, keys::LEFT, keys::RIGHT]);
    assert_eq!(l.menu.page, MenuPage::DefaultMode { at: 1 });
    // Start: the default mode in RAM; no restart.
    assert_eq!(press(&mut l, &mut cfg, OK), changed());
    assert_eq!(cfg.global.default_mode, InputMode::Hid);
    assert!(cfg.unsaved());
    assert_eq!(l.menu.page, MenuPage::List);
    // It opens on the new default; Back leaves it; Start on the same one
    // changes nothing.
    presses(&mut l, &mut cfg, &[OK]);
    assert_eq!(l.menu.page, MenuPage::DefaultMode { at: 1 });
    presses(&mut l, &mut cfg, &[keys::DOWN, BACK]);
    assert_eq!(cfg.global.default_mode, InputMode::Hid);
    presses(&mut l, &mut cfg, &[OK, OK]);
    assert_eq!(cfg.global.default_mode, InputMode::Hid);
}

/// The LEDs page: Up/Down select the row, Left/Right change its value;
/// the lights preview the brightness; Start keeps both, Back and Home
/// drop them.
#[test]
fn the_leds_page_has_two_rows() {
    let (mut l, mut cfg) = menu();
    assert_eq!((cfg.global.leds, cfg.global.led_brightness), (LedSetting::FromProfile, 37));
    presses(&mut l, &mut cfg, &[keys::DOWN, keys::DOWN, OK]);
    let from = LedSetting::FromProfile;
    let leds = |row, at, brightness| MenuPage::Leds { row, from, at, brightness };
    assert_eq!(l.menu.page, leds(LedRow::Effect, 0, 37));
    assert_eq!(l.preview_brightness(), Some(37));
    // The effect row: "From profile" and the effects the lights run (M2:
    // Pressed), around.
    presses(&mut l, &mut cfg, &[keys::RIGHT]);
    assert_eq!(l.menu.page, leds(LedRow::Effect, 1, 37));
    presses(&mut l, &mut cfg, &[keys::RIGHT]);
    assert_eq!(l.menu.page, leds(LedRow::Effect, 0, 37));
    presses(&mut l, &mut cfg, &[keys::LEFT]);
    assert_eq!(l.menu.page, leds(LedRow::Effect, 1, 37));
    // Down: the brightness row; Left/Right step 10 %; the lights follow.
    presses(&mut l, &mut cfg, &[keys::DOWN]);
    assert_eq!(l.menu.page, leds(LedRow::Brightness, 1, 37));
    presses(&mut l, &mut cfg, &[keys::RIGHT, keys::RIGHT]);
    assert_eq!(l.preview_brightness(), Some(50));
    presses(&mut l, &mut cfg, &[keys::LEFT; 7]);
    assert_eq!(l.preview_brightness(), Some(0));
    presses(&mut l, &mut cfg, &[keys::RIGHT; 6]);
    // Up (either Up key): back to the effect row; its value kept.
    presses(&mut l, &mut cfg, &[keys::UP2]);
    assert_eq!(l.menu.page, leds(LedRow::Effect, 1, 60));
    presses(&mut l, &mut cfg, &[keys::UP]);
    assert_eq!(l.menu.page, leds(LedRow::Brightness, 1, 60));
    // Nothing in RAM until Start.
    assert!(!cfg.unsaved());
    assert_eq!(press(&mut l, &mut cfg, OK), changed());
    assert_eq!((cfg.global.leds, cfg.global.led_brightness), (LedSetting::Builtin(LedEffect::Pressed), 60));
    assert!(cfg.unsaved());
    assert_eq!(l.preview_brightness(), None);
    // It opens on the effect row again, with the kept values.
    presses(&mut l, &mut cfg, &[OK]);
    let pressed = LedSetting::Builtin(LedEffect::Pressed);
    assert_eq!(l.menu.page, MenuPage::Leds { row: LedRow::Effect, from: pressed, at: 1, brightness: 60 });
    // Back and Home drop the preview.
    for leave in [BACK, EXIT] {
        let (mut l, mut cfg) = menu();
        presses(&mut l, &mut cfg, &[keys::DOWN, keys::DOWN, OK, keys::RIGHT, keys::DOWN, keys::RIGHT]);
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
        presses(&mut l, &mut cfg, &[keys::DOWN, keys::DOWN, OK]);
        assert_eq!(l.menu.page, MenuPage::Leds { row: LedRow::Effect, from, at: 1, brightness: 37 });
        // Start on it changes nothing.
        press(&mut l, &mut cfg, OK);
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
fn bootsel_is_a_hold_of_start() {
    let (mut l, mut cfg) = menu();
    presses(&mut l, &mut cfg, &[keys::UP, OK]);
    assert_eq!(l.menu.page, MenuPage::Bootsel { hold: Hold::Idle });
    assert!(!l.holding());
    assert_eq!(l.menu_tick(0, true), Outcome::default());
    // Other keys: nothing.
    presses(&mut l, &mut cfg, &[keys::LEFT, keys::RIGHT, keys::B1, SAVE]);
    assert_eq!(l.menu.page, MenuPage::Bootsel { hold: Hold::Idle });
    // Start down: the time starts at the next tick.
    presses(&mut l, &mut cfg, &[OK]);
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
    presses(&mut l, &mut cfg, &[OK]);
    l.menu_tick(5000, true);
    assert_eq!(l.menu_tick(6999, true), Outcome::default());
    assert_eq!(l.menu_tick(7000, true), Outcome { bootsel: true, ..Outcome::default() });
    assert!(!l.is_open());
    assert!(!cfg.unsaved());
    // Back goes back to the list, Home exits.
    let (mut l, mut cfg) = menu();
    presses(&mut l, &mut cfg, &[keys::UP, OK, OK, BACK]);
    assert_eq!(l.menu.page, MenuPage::List);
    assert_eq!(l.menu_tick(10_000, true), Outcome::default());
    presses(&mut l, &mut cfg, &[OK]);
    assert!(press(&mut l, &mut cfg, EXIT).close);
    assert!(!l.holding());
}

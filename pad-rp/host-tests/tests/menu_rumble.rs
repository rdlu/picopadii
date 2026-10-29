//! The menu's Rumble page and the dim warning (owner, 2026-10-29;
//! `pad-rp/src/menu/rumble.rs`, `pad-rp/src/layer.rs`): the active
//! profile's rumble style, blink and speed, kept with one profile edit,
//! previewed on the lights; the warning mark at a brightness of 1 % to
//! 19 %, not at 0, not from 20 %, not in zen.

use pad_boards::KeyId;
use pad_config::{BlinkBy, ColourSet, DEFAULT_RUMBLE_COLOUR, LedEffect, Rgb, RumbleLeds};
use pad_rp_host_tests::board::{MODEL, keys};
use pad_rp_host_tests::config::Config;
use pad_rp_host_tests::layer::*;
use pad_rp_host_tests::lights_input::RumblePreview;
use pad_rp_host_tests::menu::*;
use pad_rp_host_tests::mode::Mode;
use pad_rp_host_tests::zen::Calm;

const THEMES: [&str; 3] = ["modern-b", "tiny8", "dos"];

fn ctx_in(running: Mode) -> Ctx<'static> {
    Ctx { model: &MODEL, running, themes: &THEMES, present: 0b1, zen: Calm::Normal }
}

fn ctx() -> Ctx<'static> {
    ctx_in(Mode::XInput)
}

fn presses(l: &mut Layer, cfg: &mut Config, ks: &[KeyId]) {
    for k in ks {
        assert_eq!(l.press(*k, cfg, &ctx()), Outcome::default(), "{k:?}");
    }
}

/// The menu open on the Rumble page, on `cfg`.
fn rumble_on(mut cfg: Config) -> (Layer, Config) {
    let mut l = Layer::new();
    l.open(Open::Menu, 0);
    while l.menu.entry(&MODEL) != Entry::Rumble {
        l.press(keys::DOWN, &mut cfg, &ctx());
    }
    l.press(keys::B1, &mut cfg, &ctx());
    assert!(matches!(l.menu.page, MenuPage::Rumble { .. }));
    (l, cfg)
}

fn rumble() -> (Layer, Config) {
    rumble_on(Config::factory(&MODEL))
}

/// The page's row and its chosen style and speed.
fn shown(l: &Layer) -> (RumbleRow, RumbleLeds, u8) {
    let MenuPage::Rumble { row, from, style, by, speed } = l.menu.page else { panic!("{:?}", l.menu.page) };
    (row, rumble_at(from, style, by), speed)
}

fn changed() -> Outcome {
    Outcome { changed: true, ..Outcome::default() }
}

/// The list's order (a capture of the owner's choice): six plain styles,
/// a blink to each colour set, the three fast effects.
#[test]
fn the_style_list() {
    let teal = DEFAULT_RUMBLE_COLOUR;
    let list = rumble_styles(teal);
    assert_eq!(list.len(), RUMBLE_STYLES);
    assert_eq!(RUMBLE_STYLES, 26);
    let both = BlinkBy::Both;
    assert_eq!(
        list[..6],
        [
            RumbleLeds::Off,
            RumbleLeds::Dim,
            RumbleLeds::Colour(teal),
            RumbleLeds::BlinkOff(both),
            RumbleLeds::BlinkDim(both),
            RumbleLeds::BlinkColour(both, teal),
        ]
    );
    assert_eq!(list[6], RumbleLeds::BlinkSet(both, ColourSet::FourColours));
    assert_eq!(list[22], RumbleLeds::BlinkSet(both, ColourSet::Pastels));
    assert_eq!(list[23..], [LedEffect::Rainbow, LedEffect::Chase, LedEffect::Ripple].map(RumbleLeds::Fast));
    let names = style_names(RumbleLeds::DEFAULT);
    let names: Vec<&str> = names.iter().map(heapless::string::StringInner::as_str).collect();
    assert_eq!(names[..6], ["Off", "Dim", "Colour", "Blink off", "Blink dim", "Blink colour"]);
    assert_eq!((names[8], names[10], names[25]), ("Blink Lavender", "Blink Clear Purple", "Fast Ripple"));
}

/// R1 on the LEDs page goes to the Rumble page; L1 goes back.
#[test]
fn l1_r1_reach_it_next_to_the_leds() {
    let mut l = Layer::new();
    let mut cfg = Config::factory(&MODEL);
    l.open(Open::Menu, 0);
    while l.menu.entry(&MODEL) != Entry::Leds {
        l.press(keys::DOWN, &mut cfg, &ctx());
    }
    presses(&mut l, &mut cfg, &[OK, keys::R1]);
    assert_eq!(l.menu.entry(&MODEL), Entry::Rumble);
    assert!(matches!(l.menu.page, MenuPage::Rumble { .. }));
    presses(&mut l, &mut cfg, &[keys::L1]);
    assert!(matches!(l.menu.page, MenuPage::Leds { .. }));
    assert_eq!(Entry::Rumble.label(), "Rumble");
}

/// The page opens on the active profile: the factory blink off, both,
/// speed 50. The factory style blinks, so Down goes to the Blink row.
#[test]
fn it_opens_on_the_profile_and_moves_between_rows() {
    let (mut l, mut cfg) = rumble();
    assert_eq!(shown(&l), (RumbleRow::Style, RumbleLeds::BlinkOff(BlinkBy::Both), 50));
    presses(&mut l, &mut cfg, &[keys::DOWN]);
    assert_eq!(shown(&l).0, RumbleRow::Blink);
    presses(&mut l, &mut cfg, &[keys::DOWN]);
    assert_eq!(shown(&l).0, RumbleRow::Speed);
    presses(&mut l, &mut cfg, &[keys::DOWN]);
    assert_eq!(shown(&l).0, RumbleRow::Style);
    presses(&mut l, &mut cfg, &[keys::UP]);
    assert_eq!(shown(&l).0, RumbleRow::Speed);
    // Off does not blink: Up/Down skip the Blink row.
    presses(&mut l, &mut cfg, &[keys::DOWN, keys::LEFT, keys::LEFT, keys::LEFT]);
    assert_eq!(shown(&l), (RumbleRow::Style, RumbleLeds::Off, 50));
    presses(&mut l, &mut cfg, &[keys::DOWN]);
    assert_eq!(shown(&l).0, RumbleRow::Speed);
    presses(&mut l, &mut cfg, &[keys::UP]);
    assert_eq!(shown(&l).0, RumbleRow::Style);
    assert_eq!(blink_by_text(RumbleLeds::Off, BlinkBy::Rate), "-");
    assert_eq!(blink_by_text(RumbleLeds::BlinkDim(BlinkBy::Rate), BlinkBy::Rate), "Rate");
}

/// Left/Right step the style around the list; Start keeps the style and
/// the speed with one profile edit (the unsaved mark).
#[test]
fn start_keeps_with_one_profile_edit() {
    let (mut l, mut cfg) = rumble();
    let generation = cfg.generation();
    // Left from Blink off (3): Colour; Right four times: Lavender's blink.
    presses(&mut l, &mut cfg, &[keys::LEFT]);
    assert_eq!(shown(&l).1, RumbleLeds::Colour(DEFAULT_RUMBLE_COLOUR));
    presses(&mut l, &mut cfg, &[keys::RIGHT, keys::RIGHT, keys::RIGHT, keys::RIGHT, keys::RIGHT, keys::RIGHT]);
    assert_eq!(shown(&l).1, RumbleLeds::BlinkSet(BlinkBy::Both, ColourSet::Lavender));
    // The Blink row: Right is Rate. The Speed row: Right twice is 70.
    presses(&mut l, &mut cfg, &[keys::DOWN, keys::RIGHT, keys::DOWN, keys::RIGHT, keys::RIGHT]);
    assert_eq!(shown(&l), (RumbleRow::Speed, RumbleLeds::BlinkSet(BlinkBy::Rate, ColourSet::Lavender), 70));
    assert!(!cfg.unsaved(), "a choice is not in RAM before Start");
    assert_eq!(l.press(OK, &mut cfg, &ctx()), changed());
    assert_eq!(l.menu.page, MenuPage::List);
    assert_eq!(cfg.profile.rumble_leds, RumbleLeds::BlinkSet(BlinkBy::Rate, ColourSet::Lavender));
    assert_eq!(cfg.profile.rumble_speed, 70);
    assert_eq!(cfg.generation(), generation + 1, "one edit");
    assert!(cfg.unsaved());
    assert_eq!(cfg.unsaved_parts().collect::<Vec<_>>(), [pad_rp_host_tests::config::Part::Profile]);
    assert_eq!(cfg.global, Config::factory(&MODEL).global, "not a global setting");
}

/// Start with nothing changed changes nothing; A on the Speed row (no
/// value list) confirms as Start does.
#[test]
fn start_with_no_change_is_no_edit() {
    let (mut l, mut cfg) = rumble();
    presses(&mut l, &mut cfg, &[keys::RIGHT, keys::LEFT, OK]);
    assert!(!cfg.unsaved());
    let (mut l, mut cfg) = rumble();
    presses(&mut l, &mut cfg, &[keys::UP, keys::B1]);
    assert_eq!(l.menu.page, MenuPage::List);
    assert!(!cfg.unsaved());
}

/// Each back key and Home drop the choice; the preview ends.
#[test]
fn back_drops_the_choice() {
    for back in [BACK, keys::B2, keys::L3, keys::R3, keys::L3B] {
        let (mut l, mut cfg) = rumble();
        presses(&mut l, &mut cfg, &[keys::RIGHT, keys::UP, keys::RIGHT]);
        assert!(l.preview_rumble().is_some());
        presses(&mut l, &mut cfg, &[back]);
        assert_eq!(l.menu.page, MenuPage::List, "{back:?}");
        assert_eq!(l.preview_rumble(), None);
        assert!(!cfg.unsaved());
    }
    let (mut l, mut cfg) = rumble();
    presses(&mut l, &mut cfg, &[keys::RIGHT]);
    assert!(l.press(EXIT, &mut cfg, &ctx()).close);
    assert_eq!(l.preview_rumble(), None);
    assert_eq!(cfg.profile.rumble_leds, RumbleLeds::DEFAULT);
}

/// The speed goes in steps of 10 from 0 to 100, no wrap; a value from the
/// PC off the steps goes to the next step that way.
#[test]
fn the_speed_steps() {
    assert_eq!(RUMBLE_SPEED_STEP, 10);
    assert_eq!([0, 5, 50, 55, 95, 100, 200].map(|s| step_speed(s, true)), [10, 10, 60, 60, 100, 100, 100]);
    assert_eq!([0, 5, 50, 55, 95, 100, 200].map(|s| step_speed(s, false)), [0, 0, 40, 50, 90, 90, 90]);
    let (mut l, mut cfg) = rumble();
    presses(&mut l, &mut cfg, &[keys::UP]);
    for _ in 0..8 {
        presses(&mut l, &mut cfg, &[keys::RIGHT]);
    }
    assert_eq!(shown(&l).2, 100);
    presses(&mut l, &mut cfg, &[keys::RIGHT]);
    assert_eq!(shown(&l).2, 100, "no wrap");
    assert_eq!(speed_text(100).as_str(), "100");
}

/// A held Right on the Speed row repeats and stops at 100.
#[test]
fn a_held_right_repeats_the_speed() {
    let (mut l, mut cfg) = rumble();
    presses(&mut l, &mut cfg, &[keys::UP, keys::RIGHT]);
    assert_eq!(shown(&l).2, 60);
    assert!(l.repeating());
    let held = |k: KeyId| k == keys::RIGHT;
    let mut now = 0;
    while l.repeating() && now < 5000 {
        l.repeat_tick(now, held, &mut cfg, &ctx());
        now += 20;
    }
    assert_eq!(shown(&l).2, 100);
}

/// A (B1) on the Style row opens its value list: the style from before
/// checked, Up/Down move and the preview follows, a back key goes back to
/// it, A picks and keeps at once (owner, 2026-10-29).
#[test]
fn the_style_list_opens_on_a() {
    let (mut l, mut cfg) = rumble();
    presses(&mut l, &mut cfg, &[OPEN_LIST]);
    assert_eq!(l.menu.pick, Some(Pick { top: 0, before: 3 }));
    assert_eq!(l.menu.page.pick_list(THEMES.len()), Some((ListOf::RumbleStyles, 3, RUMBLE_STYLES)));
    presses(&mut l, &mut cfg, &[keys::DOWN]);
    let dim = RumbleLeds::BlinkDim(BlinkBy::Both);
    assert_eq!(l.preview_rumble(), Some(RumblePreview { leds: dim, speed: 50 }));
    presses(&mut l, &mut cfg, &[keys::B2]);
    assert_eq!((l.menu.pick, shown(&l).1), (None, RumbleLeds::BlinkOff(BlinkBy::Both)));
    // R2 pages down and stops at the last line: Fast Ripple.
    presses(&mut l, &mut cfg, &[OPEN_LIST, keys::R2, keys::R2, keys::R2, keys::R2, keys::R2]);
    assert_eq!(shown(&l).1, RumbleLeds::Fast(LedEffect::Ripple));
    assert_eq!(l.press(keys::B1, &mut cfg, &ctx()), changed());
    assert_eq!(l.menu.pick, None);
    assert_eq!(cfg.profile.rumble_leds, RumbleLeds::Fast(LedEffect::Ripple));
    assert_eq!(l.press(OK, &mut cfg, &ctx()), Outcome::default());
    assert_eq!(cfg.profile.rumble_leds, RumbleLeds::Fast(LedEffect::Ripple));
}

/// The colour of Colour and Blink colour is the profile's: the menu
/// keeps it (an arbitrary RGB is PC-only); with none, the default teal.
#[test]
fn the_colour_is_kept() {
    let mut cfg = Config::factory(&MODEL);
    let pink = Rgb(0xFF_40C0);
    cfg.edit_profile(|p| p.rumble_leds = RumbleLeds::BlinkColour(BlinkBy::Depth, pink));
    let (mut l, mut cfg) = rumble_on(cfg);
    assert_eq!(shown(&l).1, RumbleLeds::BlinkColour(BlinkBy::Depth, pink));
    // Left three times: Colour, in the same pink, and the blink kept.
    presses(&mut l, &mut cfg, &[keys::LEFT, keys::LEFT, keys::LEFT]);
    assert_eq!(shown(&l).1, RumbleLeds::Colour(pink));
    presses(&mut l, &mut cfg, &[keys::RIGHT, keys::RIGHT]);
    assert_eq!(shown(&l).1, RumbleLeds::BlinkDim(BlinkBy::Depth));
    // From the factory style, Colour is the default teal.
    assert_eq!(rumble_rgb(RumbleLeds::DEFAULT), DEFAULT_RUMBLE_COLOUR);
    // Every stored style is on its own list, at its place.
    for r in rumble_styles(pink) {
        for by in BlinkBy::ALL {
            let r = with_blink_by(r, by);
            assert_eq!(rumble_at(r, style_index(r), r.blink().unwrap_or_default()), r, "{r:?}");
        }
    }
}

/// A mode with no rumble (HID, keyboard, Switch): the page still edits
/// the profile.
#[test]
fn the_page_works_in_a_mode_with_no_rumble() {
    for running in [Mode::Hid, Mode::Keyboard, Mode::Switch] {
        let ctx = ctx_in(running);
        let mut l = Layer::new();
        let mut cfg = Config::factory(&MODEL);
        l.open(Open::Menu, 0);
        while l.menu.entry(&MODEL) != Entry::Rumble {
            l.press(keys::DOWN, &mut cfg, &ctx);
        }
        l.press(OK, &mut cfg, &ctx);
        l.press(keys::RIGHT, &mut cfg, &ctx);
        assert_eq!(l.press(OK, &mut cfg, &ctx), changed(), "{running:?}");
        assert_eq!(cfg.profile.rumble_leds, RumbleLeds::BlinkDim(BlinkBy::Both));
    }
}

/// The preview: only while the Rumble page (or its list) shows, with the
/// chosen style and speed; never on another page.
#[test]
fn the_preview_follows_the_page() {
    let (mut l, mut cfg) = rumble();
    assert_eq!(l.preview_rumble(), Some(RumblePreview { leds: RumbleLeds::DEFAULT, speed: 50 }));
    presses(&mut l, &mut cfg, &[keys::UP, keys::LEFT]);
    assert_eq!(l.preview_rumble(), Some(RumblePreview { leds: RumbleLeds::DEFAULT, speed: 40 }));
    assert_eq!(l.preview_leds(), None);
    presses(&mut l, &mut cfg, &[keys::L1]);
    assert_eq!(l.preview_rumble(), None);
    assert!(l.preview_leds().is_some());
}

/// The dim warning (owner, 2026-10-29): 1 % to 19 %, not off, not from
/// 20 %, not in zen or off.
#[test]
fn the_dim_warning() {
    assert_eq!(DIM_WARNING_BELOW, 20);
    for p in 0..=100u8 {
        assert_eq!(dim_warning(p, Calm::Normal), (1..20).contains(&p), "{p}");
        assert!(!dim_warning(p, Calm::Zen) && !dim_warning(p, Calm::Off), "{p}");
    }
    // The brightness banner has it; others never.
    assert!(Message::Brightness(15).warns(Calm::Normal));
    assert!(!Message::Brightness(15).warns(Calm::Zen));
    assert!(!Message::Brightness(0).warns(Calm::Normal));
    assert!(!Message::Brightness(20).warns(Calm::Normal));
    assert!(!Message::Leds(true).warns(Calm::Normal));
    // Every brightness step below 20 gets it: 1, 7, 10, 15.
    let dim: Vec<u8> = BRIGHTNESS_STEPS.iter().copied().filter(|p| dim_warning(*p, Calm::Normal)).collect();
    assert_eq!(dim, [1, 7, 10, 15]);
}

/// Bright- (R2 in the quick settings) from 20 % shows the banner with
/// the warning (15 %); Bright+ back to 20 % without it.
#[test]
fn the_brightness_key_banner_warns() {
    let mut l = Layer::new();
    let mut cfg = Config::factory(&MODEL);
    cfg.edit_global(|g| g.led_brightness = 20);
    l.open(Open::Layer(Which::Quick), 0);
    let out = l.press(keys::R2, &mut cfg, &ctx());
    assert_eq!(out.message, Some(Message::Brightness(15)));
    assert!(out.message.is_some_and(|m| m.warns(Calm::Normal)));
    let out = l.press(keys::L2, &mut cfg, &ctx());
    assert_eq!(out.message, Some(Message::Brightness(20)));
    assert!(!out.message.is_some_and(|m| m.warns(Calm::Normal)));
}

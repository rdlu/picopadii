//! The menu's Rumble page and the dim warning (owner, 2026-10-29;
//! `pad-rp/src/menu/rumble.rs`, `pad-rp/src/layer.rs`): the active
//! profile's rumble effect, colour and speed, kept with one profile
//! edit, previewed on the lights; the warning mark at a brightness of 1 %
//! to 19 %, not at 0, not from 20 %, not in zen.

use pad_rp_host_tests::board::{MODEL, keys};
use pad_rp_host_tests::config::Config;
use pad_rp_host_tests::layer::*;
use pad_rp_host_tests::lights_input::RumblePreview;
use pad_rp_host_tests::menu::*;
use pad_rp_host_tests::mode::Mode;
use pad_rp_host_tests::zen::Calm;
use padii_boards::KeyId;
use padii_config::{BlinkBy, Rgb, Rumble, RumbleColour, RumbleEffect, SolidColour};

const THEMES: [&str; 3] = ["modern-b", "tiny8", "dos"];

fn ctx_in(running: Mode) -> Ctx<'static> {
    Ctx { model: &MODEL, running, themes: &THEMES, present: 0b1, zen: Calm::Normal, about_last: u8::MAX }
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

/// The page's row and its chosen rumble and speed.
fn shown(l: &Layer) -> (RumbleRow, Rumble, u8) {
    let MenuPage::Rumble { row, from, effect, colour, speed } = l.menu.page else { panic!("{:?}", l.menu.page) };
    (row, rumble_at(from, effect, colour), speed)
}

fn changed() -> Outcome {
    Outcome { changed: true, ..Outcome::default() }
}

fn of(e: RumbleEffect) -> Rumble {
    Rumble::of(e)
}

fn solid(c: SolidColour) -> RumbleColour {
    RumbleColour::Solid(c.code())
}

/// The Effect list (owner, 2026-10-29): padii-config's effects in their
/// order, with the blink by rate and by depth after Blink.
#[test]
fn the_effect_list() {
    let names = effect_names(Rumble::DEFAULT);
    assert_eq!(
        names[..],
        [
            "Off",
            "Dim",
            "Colour",
            "Blink",
            "Blink rate",
            "Blink depth",
            "Blink dim",
            "Fast rainbow",
            "Fast chase",
            "Earthquake",
            "Lightning",
            "Fire",
            "Glacier melt"
        ]
    );
    let picks = effect_picks(Rumble::DEFAULT);
    assert_eq!(picks[4], EffectPick { effect: RumbleEffect::Blink.code(), by: Some(BlinkBy::Rate) });
    assert_eq!(picks[6], EffectPick { effect: RumbleEffect::BlinkDim.code(), by: None });
    // A code this build does not know: an entry at the end.
    let unknown = Rumble { effect: 200, ..Rumble::DEFAULT };
    assert_eq!(effect_names(unknown).last(), Some(&"Unknown"));
    assert_eq!(effect_names(unknown).len(), RUMBLE_EFFECTS);
}

/// The Colour list: the own colour (`None` for the blink, `Default` for
/// Colour and Lightning), the solid colours; `Custom` for an exact colour,
/// `Unknown` for a code this build does not know.
#[test]
fn the_colour_list() {
    let names = colour_names(Rumble::DEFAULT, RumbleEffect::Blink);
    assert_eq!(
        names[..],
        ["None", "Teal", "White", "Red", "Orange", "Yellow", "Green", "Cyan", "Blue", "Indigo", "Purple", "Pink"]
    );
    assert_eq!(colour_names(Rumble::DEFAULT, RumbleEffect::Lightning)[0], "Default");
    let exact = Rumble { colour: RumbleColour::Exact(Rgb(0x123456)), ..Rumble::DEFAULT };
    assert_eq!(colour_names(exact, RumbleEffect::Blink)[..3], ["None", "Custom", "Teal"]);
    let unknown = Rumble { colour: RumbleColour::Solid(99), ..Rumble::DEFAULT };
    assert_eq!(colour_names(unknown, RumbleEffect::Blink).last(), Some(&"Unknown"));
    for c in COLOUR_TEXTS {
        assert!(c.len() <= 16);
    }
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

/// The page opens on the active profile: the factory Blink, no colour,
/// speed 50. The blink uses a colour, so Down goes to the Colour row.
#[test]
fn it_opens_on_the_profile_and_moves_between_rows() {
    let (mut l, mut cfg) = rumble();
    assert_eq!(shown(&l), (RumbleRow::Effect, Rumble::DEFAULT, 50));
    presses(&mut l, &mut cfg, &[keys::DOWN]);
    assert_eq!(shown(&l).0, RumbleRow::Colour);
    presses(&mut l, &mut cfg, &[keys::DOWN]);
    assert_eq!(shown(&l).0, RumbleRow::Speed);
    presses(&mut l, &mut cfg, &[keys::DOWN]);
    assert_eq!(shown(&l).0, RumbleRow::Effect);
    presses(&mut l, &mut cfg, &[keys::UP]);
    assert_eq!(shown(&l).0, RumbleRow::Speed);
    // Off uses no colour: Up/Down skip the Colour row.
    presses(&mut l, &mut cfg, &[keys::DOWN, keys::LEFT, keys::LEFT, keys::LEFT]);
    assert_eq!(shown(&l), (RumbleRow::Effect, of(RumbleEffect::Off), 50));
    presses(&mut l, &mut cfg, &[keys::DOWN]);
    assert_eq!(shown(&l).0, RumbleRow::Speed);
    presses(&mut l, &mut cfg, &[keys::UP]);
    assert_eq!(shown(&l).0, RumbleRow::Effect);
    // So does Fire (its own palette): Left twice from Off, around.
    for _ in 0..2 {
        presses(&mut l, &mut cfg, &[keys::LEFT]);
    }
    assert_eq!(shown(&l).1, of(RumbleEffect::Fire));
    presses(&mut l, &mut cfg, &[keys::DOWN]);
    assert_eq!(shown(&l).0, RumbleRow::Speed);
}

/// Left/Right step the effect and the colour around their lists; Start
/// keeps the effect, the colour and the speed with one profile edit.
#[test]
fn start_keeps_with_one_profile_edit() {
    let (mut l, mut cfg) = rumble();
    let generation = cfg.generation();
    // Left from Blink (3): Colour; Right eight times: Lightning.
    presses(&mut l, &mut cfg, &[keys::LEFT]);
    assert_eq!(shown(&l).1, of(RumbleEffect::Colour));
    for _ in 0..8 {
        presses(&mut l, &mut cfg, &[keys::RIGHT]);
    }
    assert_eq!(shown(&l).1, of(RumbleEffect::Lightning));
    // The Colour row: Right three times is Red. The Speed row: Right
    // twice is 70.
    presses(
        &mut l,
        &mut cfg,
        &[keys::DOWN, keys::RIGHT, keys::RIGHT, keys::RIGHT, keys::DOWN, keys::RIGHT, keys::RIGHT],
    );
    let want = Rumble { colour: solid(SolidColour::Red), ..of(RumbleEffect::Lightning) };
    assert_eq!(shown(&l), (RumbleRow::Speed, want, 70));
    assert!(!cfg.unsaved(), "a choice is not in RAM before Start");
    assert_eq!(l.press(OK, &mut cfg, &ctx()), changed());
    assert_eq!(l.menu.page, MenuPage::List);
    assert_eq!((cfg.profile.rumble, cfg.profile.rumble_speed), (want, 70));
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
    assert_eq!(cfg.profile.rumble, Rumble::DEFAULT);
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

/// A (B1) on the Effect row opens its value list: the effect from before
/// checked, Up/Down move and the preview follows, a back key goes back to
/// it, A picks and keeps at once (owner, 2026-10-29). The Colour row has
/// a list too.
#[test]
fn the_value_lists_open_on_a() {
    let (mut l, mut cfg) = rumble();
    presses(&mut l, &mut cfg, &[OPEN_LIST]);
    assert_eq!(l.menu.pick, Some(Pick { top: 0, before: 3 }));
    assert_eq!(l.menu.page.pick_list(THEMES.len()), Some((ListOf::RumbleEffects, 3, 13)));
    presses(&mut l, &mut cfg, &[keys::DOWN]);
    let rate = Rumble { blink_by: BlinkBy::Rate, ..Rumble::DEFAULT };
    assert_eq!(l.preview_rumble(), Some(RumblePreview { rumble: rate, speed: 50 }));
    presses(&mut l, &mut cfg, &[keys::B2]);
    assert_eq!((l.menu.pick, shown(&l).1), (None, Rumble::DEFAULT));
    // R2 pages down and stops at the last line: Glacier melt.
    presses(&mut l, &mut cfg, &[OPEN_LIST, keys::R2, keys::R2, keys::R2, keys::R2, keys::R2]);
    assert_eq!(shown(&l).1, of(RumbleEffect::GlacierMelt));
    assert_eq!(l.press(keys::B1, &mut cfg, &ctx()), changed());
    assert_eq!(l.menu.pick, None);
    assert_eq!(cfg.profile.rumble, of(RumbleEffect::GlacierMelt));
    assert_eq!(l.press(OK, &mut cfg, &ctx()), Outcome::default());
    assert_eq!(cfg.profile.rumble, of(RumbleEffect::GlacierMelt));
    // The Colour list, from the blink: a pick keeps the colour only.
    let (mut l, mut cfg) = rumble();
    presses(&mut l, &mut cfg, &[keys::DOWN, OPEN_LIST]);
    assert_eq!(l.menu.page.pick_list(THEMES.len()), Some((ListOf::RumbleColours, 0, 12)));
    presses(&mut l, &mut cfg, &[keys::DOWN, keys::DOWN]);
    assert_eq!(l.press(keys::B1, &mut cfg, &ctx()), changed());
    assert_eq!(cfg.profile.rumble, Rumble { colour: solid(SolidColour::White), ..Rumble::DEFAULT });
}

/// An exact colour from the PC is kept: `Custom` on the list; a change of
/// the effect keeps it and the profile's `BlinkBy`. Every stored rumble is
/// on its own lists, at its place.
#[test]
fn an_exact_colour_is_kept() {
    let mut cfg = Config::factory(&MODEL);
    let pink = RumbleColour::Exact(Rgb(0xFF_40C0));
    let stored = Rumble { colour: pink, blink_by: BlinkBy::Depth, ..Rumble::DEFAULT };
    cfg.edit_profile(|p| p.rumble = stored);
    let (mut l, mut cfg) = rumble_on(cfg);
    assert_eq!(shown(&l).1, stored);
    let MenuPage::Rumble { effect, colour, .. } = l.menu.page else { panic!() };
    assert_eq!((effect, colour), (5, 1), "Blink depth, Custom");
    // Left three times: Colour, in the same pink.
    presses(&mut l, &mut cfg, &[keys::LEFT, keys::LEFT, keys::LEFT]);
    assert_eq!(shown(&l).1, Rumble { effect: RumbleEffect::Colour.code(), ..stored });
    // Right four times: Blink dim, by depth (the profile's).
    presses(&mut l, &mut cfg, &[keys::RIGHT, keys::RIGHT, keys::RIGHT, keys::RIGHT]);
    assert_eq!(shown(&l).1, Rumble { effect: RumbleEffect::BlinkDim.code(), ..stored });
    for e in effect_picks(stored) {
        for c in colour_picks(stored) {
            let r = Rumble { effect: e.effect, colour: c, blink_by: e.by.unwrap_or(BlinkBy::Rate) };
            assert_eq!(rumble_at(r, effect_index(r), colour_index(r)), r, "{r:?}");
        }
    }
}

/// A stored code this build does not know (a downgrade): the page shows
/// `Unknown`, and Start with no change keeps the codes.
#[test]
fn an_unknown_code_is_kept() {
    let mut cfg = Config::factory(&MODEL);
    let stored = Rumble { effect: 200, colour: RumbleColour::Solid(99), ..Rumble::DEFAULT };
    cfg.edit_profile(|p| p.rumble = stored);
    let generation = cfg.generation();
    let (mut l, mut cfg) = rumble_on(cfg);
    let MenuPage::Rumble { effect, colour, .. } = l.menu.page else { panic!() };
    assert_eq!((effect, colour), (13, 12));
    assert_eq!(shown(&l).1, stored);
    assert_eq!(rumble_value(stored), "Unknown");
    presses(&mut l, &mut cfg, &[OK]);
    assert_eq!((cfg.profile.rumble, cfg.generation()), (stored, generation));
    assert_eq!(rumble_value(Rumble { blink_by: BlinkBy::Depth, ..Rumble::DEFAULT }), "Blink depth");
    assert_eq!(rumble_value(of(RumbleEffect::Fire)), "Fire");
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
        assert_eq!(cfg.profile.rumble, Rumble { blink_by: BlinkBy::Rate, ..Rumble::DEFAULT });
    }
}

/// The preview: only while the Rumble page (or its list) shows, with the
/// chosen rumble and speed; never on another page.
#[test]
fn the_preview_follows_the_page() {
    let (mut l, mut cfg) = rumble();
    assert_eq!(l.preview_rumble(), Some(RumblePreview { rumble: Rumble::DEFAULT, speed: 50 }));
    presses(&mut l, &mut cfg, &[keys::UP, keys::LEFT]);
    assert_eq!(l.preview_rumble(), Some(RumblePreview { rumble: Rumble::DEFAULT, speed: 40 }));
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

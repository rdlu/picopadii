//! The Fn key's layers (M2 part E, `pad-rp/src/layer.rs`): the entry
//! points, each page's keys on the RAM config, the adjust and go keys,
//! the idle close, the BOOTSEL hotkey's keys, the labels of the which-key
//! view, and the Fn key from the model (`config::fn_setup`) through the
//! pipeline.

use pad_rp_host_tests::board::{self, MODEL, keys};
use pad_rp_host_tests::config::{self, Config, FALLBACK_COMBO_MS};
use pad_rp_host_tests::layer::*;
use pad_rp_host_tests::menu::{Entry, MenuPage};
use pad_rp_host_tests::mode::Mode;
use pad_rp_host_tests::zen::Calm;
use padii_boards::KeyId;
use padii_boards::haute42_cosmox::S13;
use padii_config::*;
use padii_core::{Action, Buttons, DpadMode, Frame, KeyPass, Opened, PinSample, Pipeline, SocdMode, SystemKeys};

const THEMES: [&str; 3] = ["modern-b", "tiny8", "dos"];
const QUICK: Page = Page::Keys(Which::Quick);
const PROFILES: Page = Page::Keys(Which::Profiles);

fn ctx(running: Mode) -> Ctx<'static> {
    // Slots 0–2 hold a profile.
    Ctx { model: &MODEL, running, themes: &THEMES, present: 0b111, zen: Calm::Normal, about_last: u8::MAX }
}

/// The quick settings layer open (Fn + Start), on the factory config.
fn open() -> (Layer, Config) {
    let mut l = Layer::new();
    l.open(Open::Layer(Which::Quick), 0);
    (l, Config::factory(&MODEL))
}

/// The profiles layer open (Fn + Capture), on the factory config.
fn profiles() -> (Layer, Config) {
    let mut l = Layer::new();
    l.open(Open::Layer(Which::Profiles), 0);
    (l, Config::factory(&MODEL))
}

fn press(l: &mut Layer, cfg: &mut Config, k: KeyId) -> Outcome {
    l.press(k, cfg, &ctx(Mode::XInput))
}

fn close() -> Outcome {
    Outcome { close: true, ..Outcome::default() }
}

fn label(l: &Layer, cfg: &Config, running: Mode, k: KeyId) -> (&'static str, bool) {
    let i = MODEL.keys.iter().position(|x| x.id == k).unwrap();
    let labels = l.labels(cfg, &ctx(running));
    (labels.text[i], labels.marked >> i & 1 == 1)
}

#[test]
fn closed_does_nothing() {
    let mut l = Layer::new();
    let mut cfg = Config::factory(&MODEL);
    assert_eq!(press(&mut l, &mut cfg, keys::LEFT), Outcome::default());
    assert_eq!(l.labels(&cfg, &ctx(Mode::XInput)), Labels::NONE);
    assert_eq!(l.deadline(), None);
    assert!(!cfg.unsaved());
}

/// Fn held alone, Fn + Home and the fallback combo open the menu; Fn +
/// Start the quick settings layer, Fn + Select the user layer, Fn +
/// Capture the profiles layer (owner, 2026-10-26).
#[test]
fn the_entry_points() {
    let cases = [
        (Opened::LongHold, Some(Page::Menu)),
        (Opened::FnHome, Some(Page::Menu)),
        (Opened::Combo, Some(Page::Menu)),
        (Opened::FnStart, Some(QUICK)),
        (Opened::FnSelect, Some(Page::Keys(Which::Variants))),
        (Opened::FnCapture, Some(Page::Keys(Which::Profiles))),
    ];
    for (how, page) in cases {
        let to = Open::of(how);
        assert_eq!(Open::from_code(to.code()), Some(to));
        let mut l = Layer::new();
        l.open(to, 0);
        assert_eq!(l.page, page, "{how:?}");
        assert_eq!(l.menu.page, MenuPage::List);
    }
    assert_eq!(Open::from_code(0), None);
    let all = [Which::Quick, Which::Variants, Which::Profiles];
    assert_eq!(all.map(Which::title), ["Quick settings", "Variants", "Profiles"]);
}

/// Start (S2) opens the menu, Home (A1) exits, Back (S1) goes back a
/// level (here: out), Capture (A2) saves.
#[test]
fn the_fixed_keys() {
    for k in [EXIT, BACK] {
        let (mut l, mut cfg) = open();
        assert_eq!(press(&mut l, &mut cfg, k), close());
        assert!(!l.is_open());
    }
    // Start: the menu (tests/menu.rs); Back comes back to the layer.
    let (mut l, mut cfg) = open();
    assert_eq!(press(&mut l, &mut cfg, OK), Outcome::default());
    assert_eq!(l.page, Some(Page::Menu));
    assert_eq!(press(&mut l, &mut cfg, keys::LEFT), Outcome::default());
    assert_eq!(l.page, Some(Page::Menu));
    press(&mut l, &mut cfg, BACK);
    assert_eq!(l.page, Some(QUICK));
    press(&mut l, &mut cfg, OK);
    assert_eq!(press(&mut l, &mut cfg, EXIT), close());
    // Capture: save, then close (a go key).
    let (mut l, mut cfg) = open();
    assert_eq!(press(&mut l, &mut cfg, SAVE), Outcome { save: true, close: true, ..Outcome::default() });
    assert_eq!((OK, EXIT, BACK, SAVE), (keys::S2, keys::A1, keys::S1, keys::A2));
}

/// The variant layer's view of a profile with the variants 10–17:
/// favourites 11, 12 and 15; the recent ones 13 and 14; 10 active.
fn variant_keys() -> VariantKeys {
    let mut v = VariantKeys::NONE;
    for (i, id) in (10..18).enumerate() {
        v.ids[i] = id;
    }
    v.count = 8;
    v.favourites = [Some(11), Some(12), Some(15), None, None, None];
    v.recent = [Some(13), Some(14)];
    v.active = Some(10);
    v
}

/// The variant layer open (Fn + Select) on `v`.
fn variants(v: VariantKeys) -> (Layer, Config) {
    let mut l = Layer::new();
    l.variants = v;
    l.open(Open::Layer(Which::Variants), 0);
    (l, Config::factory(&MODEL))
}

fn pick(id: u8) -> Outcome {
    Outcome { variant: Some(id), message: Some(Message::Variant(Some(id))), close: true, ..Outcome::default() }
}

/// The variant layer (2026-11-11, configuration §7.1.2; it replaced the
/// user layer): the favourites on B3, B4, R1, L1, B1, B2, the recent ones
/// on R2 and L2, Up opens the Variant page; the fixed keys as in every
/// layer.
#[test]
fn the_variant_layer() {
    assert_eq!(FAVOURITE_KEYS, [keys::B3, keys::B4, keys::R1, keys::L1, keys::B1, keys::B2]);
    assert_eq!((RECENT_KEYS, LIST_KEY), ([keys::R2, keys::L2], keys::UP));
    for (k, id) in [(keys::B3, 11), (keys::B4, 12), (keys::R1, 15), (keys::R2, 13), (keys::L2, 14)] {
        let (mut l, mut cfg) = variants(variant_keys());
        assert_eq!(press(&mut l, &mut cfg, k), pick(id), "{k:?}");
        assert!(!l.is_open());
        assert!(!cfg.unsaved(), "a pick is no setting");
    }
    // Keys with no variant, and the other keys: nothing.
    let (mut l, mut cfg) = variants(variant_keys());
    for k in [keys::L1, keys::B1, keys::B2, keys::LEFT, keys::RIGHT, keys::DOWN, keys::UP2, keys::L3] {
        assert_eq!(press(&mut l, &mut cfg, k), Outcome::default(), "{k:?}");
        assert_eq!(l.page, Some(Page::Keys(Which::Variants)));
    }
    // The labels: F1.. for the favourites, Last and Prev, the active one
    // marked (none of these here), List on Up; the fixed keys.
    let at = |l: &Layer, cfg: &Config, k| label(l, cfg, Mode::XInput, k);
    assert_eq!(at(&l, &cfg, keys::B3), ("F1", false));
    assert_eq!(at(&l, &cfg, keys::R1), ("F3", false));
    assert_eq!(at(&l, &cfg, keys::L1), ("", false));
    assert_eq!(at(&l, &cfg, keys::R2), ("Last", false));
    assert_eq!(at(&l, &cfg, keys::L2), ("Prev", false));
    assert_eq!(at(&l, &cfg, keys::UP), ("List", false));
    assert_eq!([OK, EXIT, BACK, SAVE].map(|k| at(&l, &cfg, k).0), ["Menu", "Exit", "Back", "Save"]);
    l.variants.active = Some(12);
    assert_eq!(at(&l, &cfg, keys::B4), ("F2", true));
    // A keep-open layer stays after a pick.
    cfg.global.keep_layer_open = true;
    assert_eq!(press(&mut l, &mut cfg, keys::B3), Outcome { close: false, ..pick(11) });
    assert_eq!(l.page, Some(Page::Keys(Which::Variants)));
    // Up: the Variant page, on the active variant.
    press(&mut l, &mut cfg, keys::UP);
    assert_eq!((l.page, l.menu.page), (Some(Page::Menu), MenuPage::Variants { at: 2, top: 0 }));
    // A profile with no list: no pick, no page; the fixed keys only.
    let (mut l, mut cfg) = variants(VariantKeys::NONE);
    for k in [keys::B3, keys::R2, keys::UP] {
        assert_eq!(press(&mut l, &mut cfg, k), Outcome::default(), "{k:?}");
        assert_eq!(l.page, Some(Page::Keys(Which::Variants)));
    }
    assert_eq!(at(&l, &cfg, keys::UP), ("", false));
    // Start: the menu; Back there: back to this layer. Capture saves.
    press(&mut l, &mut cfg, OK);
    assert_eq!(l.page, Some(Page::Menu));
    press(&mut l, &mut cfg, BACK);
    assert_eq!(l.page, Some(Page::Keys(Which::Variants)));
    assert_eq!(press(&mut l, &mut cfg, SAVE), Outcome { save: true, close: true, ..Outcome::default() });
}

/// The Variant page (2026-11-11): Up/Down move around the ends, L2/R2 a
/// page, confirm picks, Y (B4) marks a favourite in the profile, back
/// goes to the variant layer when its Up key opened the page, else to
/// the list.
#[test]
fn the_variant_page() {
    let mut v = variant_keys();
    v.favourites = [None; 6];
    let (mut l, mut cfg) = variants(v);
    cfg.edit_profile(|p| {
        p.variants = (10..18).collect();
    });
    let saved = cfg.clone();
    press(&mut l, &mut cfg, keys::UP);
    assert_eq!(l.menu.page, MenuPage::Variants { at: 0, top: 0 });
    press(&mut l, &mut cfg, keys::UP);
    assert_eq!(l.menu.page, MenuPage::Variants { at: 7, top: 3 }, "around the end");
    press(&mut l, &mut cfg, keys::L2);
    assert_eq!(l.menu.page, MenuPage::Variants { at: 2, top: 0 });
    press(&mut l, &mut cfg, keys::DOWN);
    // Y: a favourite (a setting: unsaved), again: none.
    let out = press(&mut l, &mut cfg, pad_rp_host_tests::menu::FAVOURITE_KEY);
    assert_eq!(out, Outcome { changed: true, message: Some(Message::Favourite(Some(true))), ..Outcome::default() });
    assert_eq!(cfg.profile.favourites.as_slice(), [13]);
    assert_eq!(l.variants.favourites[0], Some(13));
    let out = press(&mut l, &mut cfg, keys::B4);
    assert_eq!(out.message, Some(Message::Favourite(Some(false))));
    assert!(cfg.profile.favourites.is_empty());
    let _ = saved;
    // Start picks the variant under the cursor.
    assert_eq!(press(&mut l, &mut cfg, OK), pick(13));
    // The game slot's favourites are not the menu's.
    let mut v = variant_keys();
    v.game = true;
    let (mut l, mut cfg) = variants(v);
    press(&mut l, &mut cfg, keys::UP);
    assert_eq!(press(&mut l, &mut cfg, keys::B4), Outcome::default());
    // Back: the variant layer, as its Up key opened the page; the menu's
    // cursor is on the Variants entry.
    press(&mut l, &mut cfg, BACK);
    assert_eq!(l.page, Some(Page::Keys(Which::Variants)));
    assert_eq!(l.menu.entry(&MODEL), Entry::Variants);
    // From the menu's list: Back goes to the list.
    press(&mut l, &mut cfg, OK);
    assert_eq!((l.page, l.menu.page), (Some(Page::Menu), MenuPage::List));
    press(&mut l, &mut cfg, OK);
    assert!(matches!(l.menu.page, MenuPage::Variants { .. }));
    press(&mut l, &mut cfg, BACK);
    assert_eq!((l.page, l.menu.page), (Some(Page::Menu), MenuPage::List));
    // Back on the list: the layer the menu came from.
    press(&mut l, &mut cfg, BACK);
    assert_eq!(l.page, Some(Page::Keys(Which::Variants)));
}

/// The profiles layer's Up key (2026-11-11): "List", it opens the
/// menu's Profiles page on the active slot; Back goes back to the
/// layer. A pick is a go key, as on the page from the menu. P12 (slot
/// 11) is on the page only.
#[test]
fn up_opens_the_profiles_page_from_the_profiles_layer() {
    let (mut l, mut cfg) = profiles();
    assert_eq!(label(&l, &cfg, Mode::XInput, keys::UP), ("List", false));
    assert_eq!(press(&mut l, &mut cfg, LIST_KEY), Outcome::default());
    assert_eq!((l.page, l.menu.page), (Some(Page::Menu), MenuPage::Profiles { at: 0, top: 0 }));
    assert_eq!(l.menu.entry(&MODEL), Entry::Profiles);
    // Back: the profiles layer.
    press(&mut l, &mut cfg, BACK);
    assert_eq!(l.page, Some(PROFILES));
    // P12 from the page: an empty slot says so, the page stays.
    press(&mut l, &mut cfg, keys::UP);
    for _ in 0..11 {
        press(&mut l, &mut cfg, keys::DOWN);
    }
    assert!(matches!(l.menu.page, MenuPage::Profiles { at: 11, .. }));
    assert_eq!(press(&mut l, &mut cfg, OK), Outcome { message: Some(Message::Empty(11)), ..Outcome::default() });
    assert_eq!(Message::Empty(11).text().1.as_str(), "P12: empty");
    // A stored P12: a go key.
    let c = Ctx { present: 1 << 11 | 1, ..ctx(Mode::XInput) };
    assert_eq!(l.press(OK, &mut cfg, &c), Outcome { switch: Some(11), close: true, ..Outcome::default() });
    assert!(!l.is_open());
    // Keep open: the page stays after a pick, and Back still goes to the
    // layer.
    let (mut l, mut cfg) = profiles();
    cfg.global.keep_layer_open = true;
    press(&mut l, &mut cfg, keys::UP);
    press(&mut l, &mut cfg, keys::DOWN);
    assert_eq!(press(&mut l, &mut cfg, OK), Outcome { switch: Some(1), ..Outcome::default() });
    assert!(matches!((l.page, l.menu.page), (Some(Page::Menu), MenuPage::Profiles { at: 1, .. })));
    press(&mut l, &mut cfg, BACK);
    assert_eq!(l.page, Some(PROFILES));
    // The prompt (unsaved changes): another key cancels to the page;
    // Back from there goes to the layer.
    let (mut l, mut cfg) = profiles();
    cfg.edit_profile(|p| p.settings.socd = SocdMode::Neutral);
    press(&mut l, &mut cfg, keys::UP);
    press(&mut l, &mut cfg, keys::DOWN);
    press(&mut l, &mut cfg, OK);
    assert_eq!(l.page, Some(Page::Prompt { slot: 1, from_menu: true }));
    press(&mut l, &mut cfg, keys::DOWN);
    assert!(matches!((l.page, l.menu.page), (Some(Page::Menu), MenuPage::Profiles { .. })));
    press(&mut l, &mut cfg, BACK);
    assert_eq!(l.page, Some(PROFILES));
    // A group key goes to another page: Back there goes to the list.
    press(&mut l, &mut cfg, keys::UP);
    press(&mut l, &mut cfg, keys::R1);
    assert!(matches!(l.menu.page, MenuPage::Variants { .. }));
    press(&mut l, &mut cfg, BACK);
    assert_eq!((l.page, l.menu.page), (Some(Page::Menu), MenuPage::List));
    // From the menu's list: Back on the page goes to the list.
    let (mut l, mut cfg) = profiles();
    press(&mut l, &mut cfg, OK);
    l.menu.cursor = pad_rp_host_tests::menu::entries(&MODEL).iter().position(|e| *e == Entry::Profiles).unwrap() as u8;
    press(&mut l, &mut cfg, OK);
    assert!(matches!(l.menu.page, MenuPage::Profiles { .. }));
    press(&mut l, &mut cfg, BACK);
    assert_eq!((l.page, l.menu.page), (Some(Page::Menu), MenuPage::List));
}

/// The adjust keys leave the layer open, the banner showing the new
/// value (owner, round 8).
#[test]
fn an_adjust_key_changes_the_ram_config_shows_the_value_and_stays() {
    let (mut l, mut cfg) = open();
    assert_eq!(cfg.profile.settings.socd, SocdMode::LastWins);
    let out = press(&mut l, &mut cfg, keys::LEFT);
    assert_eq!(
        out,
        Outcome { changed: true, message: Some(Message::Socd(SocdMode::UpPriority)), ..Outcome::default() }
    );
    assert_eq!(l.page, Some(QUICK));
    assert_eq!(cfg.profile.settings.socd, SocdMode::UpPriority);
    assert!(cfg.unsaved() && cfg.switch_loses_changes());
    // The D-pad mode, three times round.
    let out = press(&mut l, &mut cfg, keys::DOWN);
    assert_eq!(out.message, Some(Message::Dpad(DpadMode::LeftStick)));
    assert!(!out.close && l.page == Some(QUICK));
    press(&mut l, &mut cfg, keys::DOWN);
    press(&mut l, &mut cfg, keys::DOWN);
    assert_eq!(cfg.profile.settings.dpad_mode, DpadMode::Digital);
    // Every adjust key of the factory layout and the theme key.
    cfg.global.quick.set(keys::L3, QuickFn::ThemeCycle).unwrap();
    for k in [keys::B1, keys::B2, keys::R2, keys::L2, keys::LEFT, keys::DOWN, keys::RIGHT, keys::UP, keys::L3] {
        let out = press(&mut l, &mut cfg, k);
        assert!(!out.close && out.message.is_some(), "{k:?}: {out:?}");
        assert_eq!(l.page, Some(QUICK), "{k:?}");
    }
}

#[test]
fn brightness_and_the_leds_key() {
    // Values off the list (from the PC) go to the next step.
    assert_eq!([0, 5, 37, 40, 67, 95, 100].map(|p| step_brightness(p, true)), [1, 7, 40, 50, 70, 100, 100]);
    assert_eq!([0, 5, 37, 40, 67, 100, 200].map(|p| step_brightness(p, false)), [0, 1, 30, 30, 60, 90, 90]);
    // Up from off walks every step; down walks them back.
    let mut walk = vec![0];
    while let Some(&p) = walk.last().filter(|p| **p < 100) {
        walk.push(step_brightness(p, true));
    }
    assert_eq!(walk, [0, 1, 7, 10, 15, 20, 30, 40, 50, 60, 70, 80, 90, 100]);
    assert_eq!(walk, BRIGHTNESS_STEPS);
    for w in walk.windows(2) {
        assert_eq!(step_brightness(w[1], false), w[0]);
    }
    let (mut l, mut cfg) = open();
    assert_eq!(cfg.global.led_brightness, 67);
    assert_eq!(press(&mut l, &mut cfg, keys::L2).message, Some(Message::Brightness(70)));
    assert_eq!(press(&mut l, &mut cfg, keys::R2).message, Some(Message::Brightness(60)));
    assert_eq!(press(&mut l, &mut cfg, keys::R2).message, Some(Message::Brightness(50)));
    assert_eq!(press(&mut l, &mut cfg, keys::R2).message, Some(Message::Brightness(40)));
    assert_eq!(press(&mut l, &mut cfg, keys::R2).message, Some(Message::Brightness(30)));
    // Off, then on again at the level it had.
    assert_eq!(press(&mut l, &mut cfg, keys::RIGHT).message, Some(Message::Leds(false)));
    assert_eq!(cfg.global.led_brightness, 0);
    assert_eq!(press(&mut l, &mut cfg, keys::RIGHT).message, Some(Message::Leds(true)));
    assert_eq!(cfg.global.led_brightness, 30);
    assert!(l.is_open());
    // Off and saved off: on gives the default level.
    let mut l2 = Layer::new();
    l2.open(Open::Layer(Which::Quick), 0);
    cfg.global.led_brightness = 0;
    l2.press(keys::RIGHT, &mut cfg, &ctx(Mode::XInput));
    assert_eq!(cfg.global.led_brightness, DEFAULT_LED_BRIGHTNESS);
}

fn fx(effect: LedEffect) -> Option<EffectChoice> {
    Some(EffectChoice::Effect(EffectSpeed::new(effect)))
}

/// Round 18: the colour keys (B1 back, B2 on) step the global colours
/// through the menu's list (From profile, the default colours, each
/// colour set, around), in RAM; the effect stays; the banner names them.
#[test]
fn the_colour_keys_step_the_colours() {
    let (mut l, mut cfg) = open();
    assert_eq!(cfg.global.led_colours, None);
    let out = press(&mut l, &mut cfg, keys::B2);
    assert_eq!(out.message, Some(Message::Colour(Some(LedColours::Default))));
    assert!(out.changed && l.is_open());
    assert_eq!(cfg.global.led_colours, Some(LedColours::Default));
    let out = press(&mut l, &mut cfg, keys::B2);
    assert_eq!(out.message, Some(Message::Colour(Some(LedColours::Set(ColourSet::FourColours)))));
    press(&mut l, &mut cfg, keys::B1);
    press(&mut l, &mut cfg, keys::B1);
    assert_eq!(cfg.global.led_colours, None);
    assert!(!cfg.unsaved());
    // Back from "From profile": the last colour set.
    let out = press(&mut l, &mut cfg, keys::B1);
    assert_eq!(out.message, Some(Message::Colour(Some(LedColours::Set(ColourSet::Pastels)))));
    assert_eq!(cfg.global.led_effect, None);
    assert_eq!(Message::Colour(Some(LedColours::Set(ColourSet::ClearPurple))).text().1.as_str(), "Clear Purple");
}

/// M3 part C: the effect key (Up) steps the global effect through the
/// menu's list (From profile, then each effect, around), in RAM; the
/// colours stay; the layer stays open, the banner names the setting.
#[test]
fn the_effect_key_cycles_the_led_setting() {
    let (mut l, mut cfg) = open();
    assert_eq!(cfg.global.led_effect, None);
    let mut seen = vec![];
    for _ in 0..LedEffect::ALL.len() + 1 {
        let out = press(&mut l, &mut cfg, keys::UP);
        let Some(Message::Effect(s)) = out.message else { panic!("no effect banner: {out:?}") };
        assert!(out.changed && l.is_open());
        assert_eq!(cfg.global.led_effect, s);
        seen.push(s);
    }
    let mut want: Vec<_> = LedEffect::ALL.into_iter().map(fx).collect();
    want.push(None);
    assert_eq!(seen, want);
    assert_eq!(cfg.global.led_colours, None);
    // Back at the start: nothing differs from the flash.
    assert!(!cfg.unsaved());
    press(&mut l, &mut cfg, keys::UP);
    assert!(cfg.unsaved());
    // A preset's old effect (set by gamepadii) steps to the first effect.
    cfg.global.led_effect = Some(EffectChoice::OfPreset(3));
    assert_eq!(effect_cycle(&mut cfg).message, Some(Message::Effect(fx(LedEffect::Pressed))));
    // The shift layer's system action does the same.
    let out = shift_action(KeyAction::LedEffectCycle, &mut cfg, None);
    assert_eq!(out.message, Some(Message::Effect(fx(LedEffect::Static))));
}

/// The profiles layer (Fn + Capture): a slot per key (round 9). The go
/// keys (a profile, the picker, save) close the layer, unless the
/// keep-open setting is on.
#[test]
fn a_profile_key_switches_and_asks_first_when_the_profile_has_unsaved_changes() {
    // Not in the quick settings layer, even with a favourite in the
    // quick table (ignored since round 9).
    let (mut l, mut cfg) = open();
    cfg.global.quick.set(keys::R1, QuickFn::Favorite(2)).unwrap();
    assert_eq!(press(&mut l, &mut cfg, keys::R1), Outcome::default());
    assert_eq!(l.page, Some(QUICK));
    assert_eq!(label(&l, &cfg, Mode::XInput, keys::R1).0, "");
    // Nothing unsaved: switch at once, and close.
    let (mut l, mut cfg) = profiles();
    assert_eq!(press(&mut l, &mut cfg, keys::R1), Outcome { switch: Some(2), close: true, ..Outcome::default() });
    // The active profile's own key: nothing but the close.
    let (mut l, mut cfg) = profiles();
    assert_eq!(press(&mut l, &mut cfg, keys::B3), close());
    // Only the globals unsaved: they survive a switch, no prompt.
    let (mut l, mut cfg) = profiles();
    cfg.edit_global(|g| g.led_brightness = 80);
    assert_eq!(press(&mut l, &mut cfg, keys::B4).switch, Some(1));

    // The profile changed: the prompt.
    let unsaved = || {
        let (l, mut cfg) = profiles();
        cfg.edit_profile(|p| p.settings.socd = SocdMode::Neutral);
        (l, cfg)
    };
    let (mut l, mut cfg) = unsaved();
    assert_eq!(press(&mut l, &mut cfg, keys::R1), Outcome::default());
    assert_eq!(l.page, Some(Page::Prompt { slot: 2, from_menu: false }));
    // Capture: save, then switch.
    assert_eq!(
        press(&mut l, &mut cfg, SAVE),
        Outcome { save: true, switch: Some(2), close: true, ..Outcome::default() }
    );
    // The same switch again: discard and switch.
    let (mut l, mut cfg) = unsaved();
    press(&mut l, &mut cfg, keys::R1);
    assert_eq!(press(&mut l, &mut cfg, keys::R1), Outcome { switch: Some(2), close: true, ..Outcome::default() });
    // Home exits; anything else cancels, and does nothing else: another
    // profile key, Start, a key of the menu's confirm (B1 is P5 here).
    let (mut l, mut cfg) = unsaved();
    press(&mut l, &mut cfg, keys::R1);
    assert_eq!(press(&mut l, &mut cfg, EXIT), close());
    assert!(!l.is_open());
    for k in [keys::B4, OK, keys::B1] {
        let (mut l, mut cfg) = unsaved();
        press(&mut l, &mut cfg, keys::R1);
        assert_eq!(press(&mut l, &mut cfg, k), Outcome::default(), "{k:?}");
        assert_eq!(l.page, Some(PROFILES));
        assert_eq!(cfg.profile.settings.socd, SocdMode::Neutral);
    }
    // Kept open: the switch leaves the layer on the keys page.
    let (mut l, mut cfg) = unsaved();
    cfg.global.keep_layer_open = true;
    press(&mut l, &mut cfg, keys::R1);
    assert_eq!(press(&mut l, &mut cfg, keys::R1), Outcome { switch: Some(2), ..Outcome::default() });
    assert_eq!(l.page, Some(PROFILES));
    let (mut l, mut cfg) = profiles();
    cfg.global.keep_layer_open = true;
    assert_eq!(press(&mut l, &mut cfg, SAVE), Outcome { save: true, ..Outcome::default() });
    assert_eq!(press(&mut l, &mut cfg, keys::B4), Outcome { switch: Some(1), ..Outcome::default() });
    assert_eq!(l.page, Some(PROFILES));
}

/// P1–P11 and P13–P16 on the 15 keys that are not the fixed four, Fn
/// or Up, in the order of `PROFILE_KEYS`; Up is "List" (2026-11-11: P12
/// is on the Profiles page only); the active one marked, the empty ones
/// dim; an empty one says so and stays; the S13 has no P16.
#[test]
fn the_profiles_layer_has_every_slot() {
    let (mut l, mut cfg) = profiles();
    let c = ctx(Mode::XInput);
    let labels = l.labels(&cfg, &c);
    let fixed = [OK, EXIT, BACK, SAVE, keys::TURBO];
    let mut seen = vec![];
    for (i, k) in MODEL.keys.iter().enumerate() {
        let t = labels.text[i];
        if fixed.contains(&k.id) {
            assert!(!t.starts_with('P'), "{k:?}");
            continue;
        }
        if k.id == LIST_KEY {
            assert_eq!(t, "List");
            assert_eq!(profile_slot(&MODEL, k.id), None);
            assert_eq!(labels.dim >> i & 1, 0, "the list key is never dim");
            continue;
        }
        seen.push(t);
        let slot = profile_slot(&MODEL, k.id).unwrap();
        assert_eq!(t, slot_label(slot));
        assert_eq!(labels.marked >> i & 1 == 1, slot == 0, "{t}");
        assert_eq!(labels.dim >> i & 1 == 1, slot > 2, "{t}: empty slots dim");
    }
    assert_eq!(seen.len(), 15);
    assert!(!seen.contains(&"P12"));
    let order: Vec<_> =
        PROFILE_KEYS.iter().map(|k| k.map(|k| MODEL.keys.iter().find(|x| x.id == k).unwrap().id)).collect();
    assert_eq!(
        order,
        [
            Some(keys::B3),
            Some(keys::B4),
            Some(keys::R1),
            Some(keys::L1),
            Some(keys::B1),
            Some(keys::B2),
            Some(keys::R2),
            Some(keys::L2),
            Some(keys::LEFT),
            Some(keys::DOWN),
            Some(keys::RIGHT),
            None,
            Some(keys::L3),
            Some(keys::R3),
            Some(keys::UP2),
            Some(keys::L3B)
        ]
    );
    // An empty slot: a banner, the layer stays, nothing changes.
    assert_eq!(press(&mut l, &mut cfg, keys::L3B), Outcome { message: Some(Message::Empty(15)), ..Outcome::default() });
    assert_eq!(Message::Empty(15).text().1.as_str(), "P16: empty");
    assert_eq!(l.page, Some(PROFILES));
    // A stored slot on a left-hand key.
    let c = Ctx { present: 1 << 8 | 1, ..c };
    assert_eq!(l.press(keys::LEFT, &mut cfg, &c), Outcome { switch: Some(8), close: true, ..Outcome::default() });
    // The S13: no second L3, so P1–P11 and P13–P15.
    let s13 = Ctx { model: &S13, ..ctx(Mode::XInput) };
    let mut l = Layer::new();
    l.open(Open::Layer(Which::Profiles), 0);
    let t = l.labels(&cfg, &s13).text;
    let shown: Vec<_> = t.iter().filter(|x| x.starts_with('P')).collect();
    assert_eq!(shown.len(), 14);
    assert!(t.contains(&"List"));
    assert!(!t.contains(&"P16"));
    assert_eq!(profile_slot(&S13, keys::L3B), None);
}

#[test]
fn the_input_mode_picker() {
    let (mut l, mut cfg) = open();
    press(&mut l, &mut cfg, keys::UP2);
    assert_eq!(l.page, Some(Page::Picker));
    // The labels: each boot key's mode, the running one marked; no learn.
    assert_eq!(label(&l, &cfg, Mode::XInput, keys::B1), ("SwPro", false));
    assert_eq!(label(&l, &cfg, Mode::XInput, keys::B2), ("Xbox", true));
    assert_eq!(label(&l, &cfg, Mode::XInput, keys::B3), ("HID", false));
    assert_eq!(label(&l, &cfg, Mode::XInput, keys::B4), ("", false));
    assert_eq!(label(&l, &cfg, Mode::XInput, keys::L2), ("Switch", false));
    assert_eq!(label(&l, &cfg, Mode::XInput, keys::R1), ("XIn++", false));
    assert_eq!(label(&l, &cfg, Mode::XInput, keys::R2), ("Kbd", false));
    assert_eq!(label(&l, &cfg, Mode::XInput, keys::R3), ("", false));
    assert_eq!(label(&l, &cfg, Mode::XInput, keys::UP2), ("", false), "no pending mode: no apply now");
    assert_eq!(label(&l, &cfg, Mode::XInput, EXIT), ("Exit", false));
    assert_eq!(label(&l, &cfg, Mode::XInput, BACK), ("Back", false));
    // Learn and the keys with no mode: nothing.
    for k in [keys::R3, keys::LEFT, keys::UP2, SAVE, OK] {
        assert_eq!(press(&mut l, &mut cfg, k), Outcome::default(), "{k:?}");
        assert_eq!(l.page, Some(Page::Picker));
    }
    // Another mode: a restart in it, picked (it becomes the default).
    let out = press(&mut l, &mut cfg, keys::B1);
    assert_eq!(out.restart, Some(Restart { mode: Mode::SwitchPro, picked: true }));
    assert!(!l.is_open());
    assert!(!cfg.unsaved(), "the restart's hand-off sets the default");
    // The running mode: the default mode in RAM, no restart; a go key.
    let (mut l, mut cfg) = open();
    cfg.edit_global(|g| g.default_mode = InputMode::Hid);
    press(&mut l, &mut cfg, keys::UP2);
    let out = press(&mut l, &mut cfg, keys::B2);
    assert_eq!(
        out,
        Outcome { close: true, changed: true, message: Some(Message::DefaultMode(Mode::XInput)), ..Outcome::default() }
    );
    assert_eq!(cfg.global.default_mode, InputMode::XInput);
    // Back goes back to the keys, Home exits.
    let (mut l, mut cfg) = open();
    press(&mut l, &mut cfg, keys::UP2);
    press(&mut l, &mut cfg, BACK);
    assert_eq!(l.page, Some(QUICK));
    press(&mut l, &mut cfg, keys::UP2);
    assert_eq!(press(&mut l, &mut cfg, EXIT), close());
}

#[test]
fn apply_now_restarts_in_the_pending_mode() {
    let (mut l, mut cfg) = open();
    cfg.profile.mode = Some(InputMode::Switch);
    press(&mut l, &mut cfg, keys::UP2);
    assert_eq!(label(&l, &cfg, Mode::XInput, keys::UP2), ("Now", false));
    let out = press(&mut l, &mut cfg, keys::UP2);
    assert_eq!(out.restart, Some(Restart { mode: Mode::Switch, picked: false }));
    // Running in the profile's mode: nothing pending.
    let (mut l, mut cfg) = open();
    cfg.profile.mode = Some(InputMode::Switch);
    l.press(keys::UP2, &mut cfg, &ctx(Mode::Switch));
    assert_eq!(l.press(keys::UP2, &mut cfg, &ctx(Mode::Switch)), Outcome::default());
}

#[test]
fn the_theme_key_cycles_the_themes_of_the_build() {
    let (mut l, mut cfg) = open();
    cfg.global.quick.set(keys::L3, QuickFn::ThemeCycle).unwrap();
    let mut seen = vec![];
    for _ in 0..4 {
        match press(&mut l, &mut cfg, keys::L3).message {
            Some(Message::Theme(t)) => seen.push(t),
            m => panic!("{m:?}"),
        }
    }
    assert_eq!(seen, ["tiny8", "dos", "modern-b", "tiny8"]);
}

/// The layer closes by itself 10 s after the last key, from any page,
/// dropping a choice not kept; never while Start is held on BOOTSEL.
#[test]
fn the_idle_close() {
    let (mut l, mut cfg) = open();
    l.touch(1000);
    assert_eq!(l.deadline(), Some(1000 + IDLE_CLOSE_MS));
    assert_eq!(l.idle(1000 + IDLE_CLOSE_MS - 1), Outcome::default());
    // A key moves the time.
    l.touch(5000);
    assert_eq!(l.idle(1000 + IDLE_CLOSE_MS), Outcome::default());
    assert_eq!(l.idle(5000 + IDLE_CLOSE_MS), close());
    assert!(!l.is_open());
    assert_eq!(l.deadline(), None);
    assert_eq!(l.idle(100_000), Outcome::default());
    // From the menu: an entry's preview is dropped.
    let mut l = Layer::new();
    l.open(Open::Menu, 0);
    while l.menu.entry(&MODEL) != Entry::Leds {
        press(&mut l, &mut cfg, keys::DOWN);
    }
    press(&mut l, &mut cfg, OK);
    press(&mut l, &mut cfg, keys::RIGHT);
    assert!(l.preview_brightness().is_some());
    assert_eq!(l.idle(IDLE_CLOSE_MS), close());
    assert_eq!((l.page, l.menu.page, l.preview_brightness()), (None, MenuPage::List, None));
    assert!(!cfg.unsaved());
    // Opening again starts the time again.
    l.open(Open::Layer(Which::Profiles), 50_000);
    assert_eq!(l.deadline(), Some(50_000 + IDLE_CLOSE_MS));
    // Start held on BOOTSEL: no idle close; its release counts as a key.
    let mut l = Layer::new();
    l.open(Open::Menu, 0);
    // Up once: Maintenance, the last entry (2026-11-05); its submenu
    // opens on Stats (2026-11-10), BOOTSEL is three lines down (after
    // Capture, 2026-11-11).
    press(&mut l, &mut cfg, keys::UP);
    press(&mut l, &mut cfg, OK);
    press(&mut l, &mut cfg, keys::DOWN);
    press(&mut l, &mut cfg, keys::DOWN);
    press(&mut l, &mut cfg, keys::DOWN);
    press(&mut l, &mut cfg, OK);
    press(&mut l, &mut cfg, OK);
    assert!(l.holding());
    assert_eq!(l.deadline(), None);
    l.menu_tick(9000, true);
    assert_eq!(l.idle(15_000), Outcome::default());
    l.menu_tick(10_500, false);
    assert_eq!(l.deadline(), Some(10_500 + IDLE_CLOSE_MS));
}

/// S1 + S2 + A1 is the BOOTSEL hotkey (core 0's, from anywhere): in a
/// layer, one of its keys pressed while another is held is dropped.
#[test]
fn the_bootsel_hotkey_keys_do_nothing_together() {
    let held = |hs: &'static [KeyId]| move |k| hs.contains(&k);
    for k in HOTKEY {
        assert!(!in_hotkey(k, held(&[])), "{k:?} alone acts");
        assert!(!in_hotkey(k, held(&[keys::B1, keys::TURBO])), "{k:?} with other keys acts");
    }
    assert!(in_hotkey(OK, held(&[BACK])));
    assert!(in_hotkey(EXIT, held(&[BACK, OK])));
    assert!(in_hotkey(BACK, held(&[EXIT])));
    assert!(!in_hotkey(SAVE, held(&[BACK, OK])), "Capture is not in the hotkey");
    assert!(!in_hotkey(keys::B1, held(&[BACK, OK])));
    // The same keys as core 0's hotkey mask.
    let mask = HOTKEY.iter().fold(0u64, |m, k| m | pin(&MODEL, *k));
    assert_eq!(mask, board::BOOTSEL_HOTKEY);
}

#[test]
fn the_keys_page_labels() {
    // The profiles layer: P1–P16 and the fixed keys.
    let (l, cfg) = profiles();
    let at = |k| label(&l, &cfg, Mode::XInput, k);
    assert_eq!(at(keys::B3), ("P1", true), "the active profile is marked");
    assert_eq!([at(keys::B4).0, at(keys::R1).0, at(keys::L1).0], ["P2", "P3", "P4"]);
    assert_eq!([at(keys::B1).0, at(keys::LEFT).0, at(keys::UP2).0], ["P5", "P9", "P15"]);
    assert_eq!([at(keys::A2).0, at(keys::S2).0, at(keys::S1).0, at(keys::A1).0], ["Save", "Menu", "Back", "Exit"]);
    // The quick settings layer: the other quick functions.
    let (l, cfg) = open();
    let at = |k| label(&l, &cfg, Mode::XInput, k);
    assert_eq!([at(keys::B3).0, at(keys::B4).0, at(keys::R1).0, at(keys::L1).0], ["", "", "", ""]);
    assert_eq!([at(keys::B1).0, at(keys::B2).0, at(keys::R2).0, at(keys::L2).0], ["Col-", "Col+", "Bri-", "Bri+"]);
    assert_eq!(
        [at(keys::UP2).0, at(keys::LEFT).0, at(keys::DOWN).0, at(keys::RIGHT).0, at(keys::UP).0],
        ["Mode", "SOCD", "Dpad", "LED", "Efx"]
    );
    assert_eq!([at(keys::A2).0, at(keys::S2).0, at(keys::S1).0, at(keys::A1).0], ["Save", "Menu", "Back", "Exit"]);
    // Round 15: ZEN on R3.
    assert_eq!([at(keys::TURBO).0, at(keys::L3).0, at(keys::R3).0, at(keys::L3B).0], ["", "", "ZEN", ""]);
    // Every label is short.
    for f in [QuickFn::Favorite(15), QuickFn::ThemeCycle, QuickFn::LedEffectCycle, QuickFn::ZenCycle] {
        assert!(quick_label(f).len() <= 4);
    }
    // The menu and the prompt show none.
    let mut l = Layer::new();
    l.open(Open::Menu, 0);
    assert_eq!(l.labels(&cfg, &ctx(Mode::XInput)), Labels::NONE);
}

/// Round 15: the ZEN key (R3) in the quick settings cycles zen → off →
/// normal from the state as asked, as a Fn tap, also with the tap's
/// cycle off; it closes the layer (also with "keep open": the state shows
/// only with the layer closed), the banner says which; no config change.
#[test]
fn the_zen_key() {
    for (from, to, text) in
        [(Calm::Normal, Calm::Zen, "on"), (Calm::Zen, Calm::Off, "off"), (Calm::Off, Calm::Normal, "normal")]
    {
        let (mut l, mut cfg) = open();
        cfg.global.zen_tap = false;
        cfg.global.keep_layer_open = true;
        let c = Ctx { zen: from, ..ctx(Mode::XInput) };
        let out = l.press(keys::R3, &mut cfg, &c);
        assert_eq!(
            out,
            Outcome { zen: Some(to), close: true, message: Some(Message::Zen(to)), ..Outcome::default() },
            "{from:?}"
        );
        assert!(!l.is_open());
        assert_eq!(Message::Zen(to).text(), ("Zen", text.try_into().unwrap()));
        assert!(!cfg.global.zen_tap, "no config change");
    }
    // The S13 has R3 too.
    let s13 = Ctx { model: &S13, ..ctx(Mode::XInput) };
    let (mut l, mut cfg) = open();
    assert_eq!(l.press(keys::R3, &mut cfg, &s13).zen, Some(Calm::Zen));
}

#[test]
fn texts() {
    assert_eq!(Message::Socd(SocdMode::UpPriority).text(), ("SOCD", "up priority".try_into().unwrap()));
    assert_eq!(Message::Brightness(60).text().1.as_str(), "60%");
    assert_eq!(Message::Brightness(0).text().1.as_str(), "off");
    assert_eq!(Message::Effect(fx(LedEffect::Rainbow)).text(), ("LED effect", "Rainbow".try_into().unwrap()));
    assert_eq!(Message::Effect(Some(EffectChoice::OfPreset(2))).text().1.as_str(), "Preset 3");
    assert_eq!(Message::Colour(None).text(), ("LED colours", "From profile".try_into().unwrap()));
    let lines = prompt_lines(2, false);
    assert_eq!(
        [lines[0].as_str(), lines[1].as_str(), lines[2].as_str()],
        ["Unsaved changes", "A2: save", "P3 again: discard"]
    );
    assert_eq!(prompt_lines(2, true)[2].as_str(), "Start again: discard");
}

// --- the Fn key from the model -------------------------------------------------

fn pin(model: &padii_boards::Model, k: KeyId) -> u64 {
    1 << model.key(k).unwrap().gpio
}

#[test]
fn fn_setup_from_the_model_and_the_globals() {
    let cfg = Config::factory(&MODEL);
    let s = config::fn_setup(&cfg.global, &cfg.profile, &MODEL);
    assert_eq!(s.fn_pin, 1 << 14, "the S16's Turbo key, GPIO 14");
    assert_eq!(
        (s.start_pin, s.home_pin, s.select_pin, s.capture_pin, s.combo),
        (pin(&MODEL, keys::S2), pin(&MODEL, keys::A1), pin(&MODEL, keys::S1), pin(&MODEL, keys::A2), 0)
    );
    assert_eq!(s.hold_us, 3_000_000, "3 s since 2026-10-26");
    assert_eq!(s.tap, Action::None, "turbo: the zen cycle, no pulse");
    assert_eq!(s.tap_us, 300_000, "a tap is quick (round 12)");
    // The S13 has no Fn key: the combo S1 + S2 for 1 s.
    let g13 = factory_global(&S13);
    let s = config::fn_setup(&g13, &factory_default(&S13), &S13);
    assert_eq!((s.fn_pin, s.combo), (0, pin(&S13, keys::S1) | pin(&S13, keys::S2)));
    assert_eq!(s.combo_us, FALLBACK_COMBO_MS * 1000);
    // The combo never includes the BOOTSEL hotkey's A1.
    assert_eq!(s.combo & pin(&S13, keys::A1), 0);
    assert_eq!(board::BOOTSEL_HOTKEY & s.combo, s.combo);
    assert_ne!(board::BOOTSEL_HOTKEY, s.combo);
    // A button tap and the hold time from the globals (a record saved
    // with 5000 keeps it).
    let mut cfg = Config::factory(&MODEL);
    cfg.profile.fn_tap = KeyAction::Button(Button::North);
    cfg.global.fn_hold_ms = 5000;
    let s = config::fn_setup(&cfg.global, &cfg.profile, &MODEL);
    assert_eq!((s.tap, s.hold_us), (Action::Button(Buttons::NORTH), 5_000_000));
    // Learn mode: no Fn key, every key reaches the host.
    assert_eq!(cfg.runtime(&MODEL, Mode::Learn).fn_setup, padii_core::FnSetup::NONE);
}

/// The input loop's passes with the factory S16 config.
struct Loop {
    pipeline: Pipeline,
    sys: SystemKeys,
    rt: config::Runtime,
}

impl Loop {
    fn new(cfg: &Config) -> Self {
        let rt = cfg.runtime(&MODEL, Mode::XInput);
        Self { pipeline: Pipeline::new(rt.settings, 0), sys: SystemKeys::new(rt.fn_setup), rt }
    }

    /// One pass with `held` at `t` µs: the pass, the frame, and the
    /// debounced sample (what the screen's key map draws).
    fn run(&mut self, held: &[KeyId], t: u64, close: bool) -> (KeyPass, Frame, PinSample) {
        let s = self.pipeline.debounce(p(held), t);
        let pass = self.sys.update(s, t, close);
        let mut f = Frame::default();
        self.pipeline.map_keys(&pass, t, &self.rt.pin_map, &self.rt.shift_map, &mut f);
        (pass, f, s)
    }
}

fn p(keys: &[KeyId]) -> PinSample {
    PinSample(keys.iter().fold(0, |m, k| m | pin(&MODEL, *k)))
}

/// Fn + Start opens the quick settings, the report is neutral, the keys held
/// wait for release.
#[test]
fn the_input_loop_with_the_layer() {
    let mut cfg = Config::factory(&MODEL);
    cfg.profile.shift.set(keys::B1, KeyAction::Button(Button::North)).unwrap();
    let mut lp = Loop::new(&cfg);
    // B1 alone: A. Fn + B1: its Fn + key action, Y. Fn alone: nothing.
    assert_eq!(lp.run(&[keys::B1], 0, false).1.buttons, Buttons::SOUTH);
    lp.run(&[], 1000, false);
    assert_eq!(lp.run(&[keys::TURBO], 2000, false).1.buttons, Buttons::NONE);
    assert_eq!(lp.run(&[keys::TURBO, keys::B1], 3000, false).1.buttons, Buttons::NORTH);
    lp.run(&[], 4000, false);
    // Fn, then Start: open, neutral.
    lp.run(&[keys::TURBO], 5000, false);
    let (pass, f, _) = lp.run(&[keys::TURBO, keys::S2], 6000, false);
    assert_eq!(pass.opened, Some(Opened::FnStart));
    assert_eq!(f, Frame::default());
    let (pass, f, _) = lp.run(&[keys::B1, keys::LEFT], 7000, false);
    assert_eq!(f, Frame::default());
    assert_eq!(pass.presses, p(&[keys::B1, keys::LEFT]));
    // Closed with B1 held: nothing until it is let go.
    assert_eq!(lp.run(&[keys::B1], 8000, true).1.buttons, Buttons::NONE);
    assert_eq!(lp.run(&[keys::B1, keys::B2], 9000, false).1.buttons, Buttons::EAST);
    lp.run(&[], 10_000, false);
    assert_eq!(lp.run(&[keys::B1], 11_000, false).1.buttons, Buttons::SOUTH);
}

/// Each entry point from the input loop to the page, and the key that
/// opened it does nothing in the layer until it is released: a Start
/// that opened the quick settings does not open the menu as well.
#[test]
fn each_entry_point_through_the_input_loop() {
    let cfg0 = Config::factory(&MODEL);
    let ms = 1000;
    for (key, page) in [
        (keys::S2, Some(QUICK)),
        (keys::A1, Some(Page::Menu)),
        (keys::S1, Some(Page::Keys(Which::Variants))),
        (keys::A2, Some(Page::Keys(Which::Profiles))),
    ] {
        let mut cfg = cfg0.clone();
        let mut lp = Loop::new(&cfg);
        let mut layer = Layer::new();
        lp.run(&[keys::TURBO], 0, false);
        let (pass, f, _) = lp.run(&[keys::TURBO, key], ms, false);
        layer.open(Open::of(pass.opened.unwrap()), 1);
        assert_eq!(layer.page, page, "{key:?}");
        assert_eq!(f, Frame::default());
        // Held on: no press; Fn up: no press either.
        assert_eq!(lp.run(&[keys::TURBO, key], 2 * ms, false).0.presses, PinSample(0));
        assert_eq!(lp.run(&[key], 3 * ms, false).0.presses, PinSample(0));
        assert_eq!(layer.page, page);
        // Released and pressed again: it acts in the layer (Start opens
        // the menu or keeps; Home exits; Back backs out; Capture saves).
        lp.run(&[], 4 * ms, false);
        let (pass, _, _) = lp.run(&[key], 5 * ms, false);
        assert_eq!(pass.presses, p(&[key]));
        let out = layer.press(key, &mut cfg, &ctx(Mode::XInput));
        match key {
            keys::S2 => assert_eq!(layer.page, Some(Page::Menu)),
            keys::A1 | keys::S1 => assert!(out.close && !layer.is_open(), "{key:?}"),
            _ => assert!(out.save, "{key:?}"),
        }
    }
    // Fn held alone for the hold time: the menu.
    let mut lp = Loop::new(&cfg0);
    lp.run(&[keys::TURBO], 0, false);
    assert_eq!(lp.run(&[keys::TURBO], 2_999_999, false).0.opened, None);
    assert_eq!(lp.run(&[keys::TURBO], 3_000_000, false).0.opened, Some(Opened::LongHold));
    assert_eq!(Open::of(Opened::LongHold), Open::Menu);
}

/// Round 15: the menu hold kept on the Turbo page reaches the input loop
/// at once. Fn held alone opens the menu at 3 s; there Turbo, the hold
/// row, 1.5 s, Start: the change posts a new runtime (as the config
/// service does), core 0 applies it between two passes, and from then on
/// Fn held alone opens the menu at 1.5 s. A tap is still a tap.
#[test]
fn the_menu_hold_from_the_turbo_page_reaches_the_input_loop() {
    let ms = 1000;
    let mut cfg = Config::factory(&MODEL);
    let mut lp = Loop::new(&cfg);
    lp.run(&[keys::TURBO], 0, false);
    assert_eq!(lp.run(&[keys::TURBO], 3000 * ms, false).0.opened, Some(Opened::LongHold));
    let mut layer = Layer::new();
    layer.open(Open::of(Opened::LongHold), 3000);
    assert_eq!(layer.page, Some(Page::Menu));
    lp.run(&[], 3100 * ms, false);
    // The menu's keys (core 0 sends the presses; here straight to the layer).
    while layer.menu.entry(&MODEL) != Entry::Turbo {
        press(&mut layer, &mut cfg, keys::DOWN);
    }
    for k in [OK, keys::DOWN, keys::LEFT, keys::LEFT, keys::LEFT] {
        assert_eq!(press(&mut layer, &mut cfg, k), Outcome::default(), "{k:?}");
    }
    assert!(matches!(layer.menu.page, MenuPage::Turbo { hold: 1500, .. }), "{:?}", layer.menu.page);
    let out = press(&mut layer, &mut cfg, OK);
    assert!(out.changed);
    assert_eq!(cfg.global.fn_hold_ms, 1500);
    // The service posts the runtime; core 0 takes it before the next pass.
    let rt = cfg.runtime(&MODEL, Mode::XInput);
    let (mut pm, mut sm) = (rt.pin_map, rt.shift_map);
    rt.apply(&mut lp.pipeline, &mut pm, &mut sm, &mut lp.sys);
    lp.rt = rt;
    assert_eq!(lp.sys.setup.hold_us, 1_500_000);
    // Home exits the menu; the layer closes on core 0.
    assert!(press(&mut layer, &mut cfg, EXIT).close);
    lp.run(&[], 4000 * ms, true);
    assert!(!lp.sys.is_open());
    // Fn held alone: the menu at 1.5 s, not before.
    let t0 = 5000 * ms;
    lp.run(&[keys::TURBO], t0, false);
    assert_eq!(lp.run(&[keys::TURBO], t0 + 1_499_999, false).0.opened, None);
    assert_eq!(lp.run(&[keys::TURBO], t0 + 1_500_000, false).0.opened, Some(Opened::LongHold));
    lp.run(&[], t0 + 1600 * ms, true);
    // A tap (down and up within 300 ms) is still a tap, not the menu.
    let t1 = 8000 * ms;
    lp.run(&[keys::TURBO], t1, false);
    let pass = lp.run(&[], t1 + 200 * ms, false).0;
    assert!(pass.tapped && pass.opened.is_none());
}

/// Fn + S1 + S2 + A1 together opens nothing (the BOOTSEL hotkey, which
/// core 0 checks on the raw sample, Fn or not); one after the other the
/// first opens its layer and the service drops the others.
#[test]
fn fn_with_the_bootsel_hotkey() {
    let hotkey = [keys::S1, keys::S2, keys::A1];
    let mut lp = Loop::new(&Config::factory(&MODEL));
    lp.run(&[keys::TURBO], 0, false);
    let (pass, _, s) = lp.run(&[keys::TURBO, keys::S1, keys::S2, keys::A1], 1000, false);
    assert_eq!(pass.opened, None);
    assert_eq!(s.0 & board::BOOTSEL_HOTKEY, board::BOOTSEL_HOTKEY, "core 0's hotkey sees it");
    assert_eq!(lp.run(&[keys::TURBO, keys::S1, keys::S2, keys::A1], 3_500_000, false).0.opened, None);
    // One after the other: Select opens the user layer, then Start and Home are
    // presses that the service drops (S1 is held).
    let mut lp = Loop::new(&Config::factory(&MODEL));
    let mut layer = Layer::new();
    lp.run(&[keys::TURBO], 0, false);
    let (pass, _, _) = lp.run(&[keys::TURBO, keys::S1], 1000, false);
    layer.open(Open::of(pass.opened.unwrap()), 0);
    for (n, k) in [keys::S2, keys::A1].into_iter().enumerate() {
        let held: Vec<KeyId> = [keys::TURBO].into_iter().chain(hotkey[..n + 2].iter().copied()).collect();
        let (pass, _, s) = lp.run(&held, 2000 + n as u64 * 1000, false);
        assert_eq!(pass.presses, p(&[k]));
        let is_held = |x: KeyId| s.is_pressed(usize::from(MODEL.key(x).unwrap().gpio));
        assert!(in_hotkey(k, is_held), "{k:?} dropped");
        // The service's take of the press: dropped, but the idle close
        // counts from it.
        let mut cfg = Config::factory(&MODEL);
        let at = 2 + n as u64;
        assert_eq!(layer.key_down(k, at, is_held, &mut cfg, &ctx(Mode::XInput)), Outcome::default());
        assert_eq!(layer.deadline(), Some(at + IDLE_CLOSE_MS));
    }
    assert_eq!(layer.page, Some(Page::Keys(Which::Variants)));
    // Start alone (no other hotkey key held) acts: the menu.
    let mut cfg = Config::factory(&MODEL);
    assert_eq!(layer.key_down(OK, 9, |_| false, &mut cfg, &ctx(Mode::XInput)), Outcome::default());
    assert_eq!(layer.page, Some(Page::Menu));
}

/// The Fn key never reaches the host, but the screen's key map shows it
/// while held (round 8, T3): the snapshot carries the debounced sample,
/// and the key map lights the Turbo key from it.
#[test]
fn the_fn_key_shows_on_the_key_map_and_never_reaches_the_host() {
    let mut lp = Loop::new(&Config::factory(&MODEL));
    let turbo = MODEL.keys.iter().position(|k| k.id == keys::TURBO).unwrap();
    for t in [0, 1000, 2_000_000, 2_999_000] {
        let (pass, f, s) = lp.run(&[keys::TURBO], t, false);
        assert_eq!((f.buttons, pass.game), (Buttons::NONE, PinSample(0)), "{t}");
        assert_eq!(padii_screen::key_mask(&MODEL, s.0) >> turbo & 1, 1, "{t}: the key map");
    }
    // Released before the hold time but after the tap time (round 12:
    // 300 ms): no tap, and the key map lets go.
    let (pass, f, s) = lp.run(&[], 3_000_000 - 1, false);
    assert!(!pass.tapped);
    assert_eq!((f.buttons, padii_screen::key_mask(&MODEL, s.0) >> turbo & 1), (Buttons::NONE, 0));
}

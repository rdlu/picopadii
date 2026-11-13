//! The menu's value lists, groups and pages (owner, 2026-10-28, in the
//! style of ES-DE; `pad-rp/src/menu.rs`): A (B1) opens a vertical list
//! of a long value row, L1/R1 go to the previous and next entry's page,
//! L2/R2 go a page up and down in a vertical list.

use pad_rp_host_tests::board::{MODEL, keys};
use pad_rp_host_tests::config::Config;
use pad_rp_host_tests::layer::*;
use pad_rp_host_tests::lights_input::LedsPreview;
use pad_rp_host_tests::menu::*;
use pad_rp_host_tests::mode::Mode;
use pad_rp_host_tests::zen::Calm;
use padii_boards::KeyId;
use padii_boards::haute42_cosmox::S13;
use padii_config::{ColourSet, EffectChoice, EffectSpeed, LedColours, LedEffect};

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

/// The menu open from the quick settings, on the factory config.
fn menu() -> (Layer, Config) {
    let mut l = Layer::new();
    l.open(Open::Layer(Which::Quick), 0);
    let mut cfg = Config::factory(&MODEL);
    l.press(OK, &mut cfg, &ctx());
    assert_eq!(l.menu.page, MenuPage::List);
    (l, cfg)
}

fn presses(l: &mut Layer, cfg: &mut Config, ks: &[KeyId]) {
    for k in ks {
        assert_eq!(l.press(*k, cfg, &ctx()), Outcome::default(), "{k:?}");
    }
}

/// The menu on the page of `e`.
fn page_of(e: Entry) -> (Layer, Config) {
    let (mut l, mut cfg) = menu();
    while l.menu.entry(&MODEL) != e {
        l.press(keys::DOWN, &mut cfg, &ctx());
    }
    l.press(OK, &mut cfg, &ctx());
    (l, cfg)
}

fn fx(effect: LedEffect) -> Option<EffectChoice> {
    Some(EffectChoice::Effect(EffectSpeed::new(effect)))
}

/// The LEDs page from the factory settings (both "From profile").
fn leds(row: LedRow, effect: u8, colours: u8) -> MenuPage {
    MenuPage::Leds { row, effect_from: None, effect, colours_from: None, colours, brightness: 67 }
}

/// A on the effect row opens its list on the row's value; Up/Down move
/// and the lights follow; A picks, keeps the value at once (owner,
/// 2026-10-29) and goes back to the row.
#[test]
fn a_opens_the_effect_list_and_picks() {
    let (mut l, mut cfg) = page_of(Entry::Leds);
    assert_eq!(l.menu.pick, None);
    presses(&mut l, &mut cfg, &[OPEN_LIST]);
    assert_eq!(l.menu.pick, Some(Pick { top: 0, before: 0 }));
    assert_eq!(l.menu.page.pick_list(THEMES.len()), Some((ListOf::Effects, 0, effect_choices(None).len())));
    // Down twice: Static, the preview follows the cursor.
    presses(&mut l, &mut cfg, &[keys::DOWN, keys::DOWN]);
    assert_eq!(l.menu.page, leds(LedRow::Effect, 2, 0));
    assert_eq!(l.preview_leds(), Some(LedsPreview { effect: fx(LedEffect::Static), colours: None }));
    // Left/Right do nothing in the list.
    presses(&mut l, &mut cfg, &[keys::LEFT, keys::RIGHT]);
    assert_eq!(l.menu.page, leds(LedRow::Effect, 2, 0));
    // A picks: back to the row with Static, kept in RAM at once.
    assert_eq!(l.press(keys::B1, &mut cfg, &ctx()), Outcome { changed: true, ..Outcome::default() });
    assert_eq!((l.menu.pick, l.menu.page), (None, leds(LedRow::Effect, 2, 0)));
    assert_eq!(cfg.global.led_effect, fx(LedEffect::Static));
    // Start on the page has nothing more to keep.
    assert_eq!(l.press(OK, &mut cfg, &ctx()), Outcome::default());
    assert_eq!(cfg.global.led_effect, fx(LedEffect::Static));
}

/// Start in a list picks too (it confirms, as A does), and keeps.
#[test]
fn start_picks_in_a_list() {
    let (mut l, mut cfg) = page_of(Entry::Leds);
    presses(&mut l, &mut cfg, &[OPEN_LIST, keys::DOWN]);
    assert_eq!(l.press(OK, &mut cfg, &ctx()), Outcome { changed: true, ..Outcome::default() });
    assert_eq!((l.menu.pick, l.menu.page), (None, leds(LedRow::Effect, 1, 0)));
    assert_eq!(cfg.global.led_effect, effect_choices(None)[1]);
}

/// Each back key closes the list with the value from before: the
/// preview goes back too. B (B2) is a back key since round 9.
#[test]
fn a_back_key_closes_the_list_with_no_change() {
    for back in [BACK, keys::B2, keys::L3, keys::R3, keys::L3B] {
        let (mut l, mut cfg) = page_of(Entry::Leds);
        // The colours row: Default, then the list.
        presses(&mut l, &mut cfg, &[keys::DOWN, keys::RIGHT, OPEN_LIST]);
        assert_eq!(l.menu.pick, Some(Pick { top: 0, before: 1 }));
        presses(&mut l, &mut cfg, &[keys::DOWN, keys::DOWN, keys::DOWN]);
        let lavender = Some(LedColours::Set(ColourSet::Lavender));
        assert_eq!(l.preview_leds().map(|p| p.colours), Some(lavender));
        presses(&mut l, &mut cfg, &[back]);
        assert_eq!((l.menu.pick, l.menu.page), (None, leds(LedRow::Colours, 0, 1)), "{back:?}");
        assert_eq!(l.preview_leds().map(|p| p.colours), Some(Some(LedColours::Default)));
        // A second back: the list of entries, nothing kept.
        presses(&mut l, &mut cfg, &[back]);
        assert_eq!(l.menu.page, MenuPage::List);
        assert!(!cfg.unsaved());
    }
}

/// The new keys are no back key and no confirm key.
#[test]
fn the_new_keys_are_not_back_or_confirm_keys() {
    for k in [keys::L1, keys::R1, keys::L2, keys::R2] {
        assert!(!goes_back(k) && !confirms(k), "{k:?}");
    }
    assert_eq!((group_key(keys::L1), group_key(keys::R1)), (Some(false), Some(true)));
    assert_eq!((page_key(keys::L2), page_key(keys::R2)), (Some(false), Some(true)));
    assert_eq!(OPEN_LIST, keys::B1);
    assert!(confirms(OPEN_LIST));
}

/// The Theme page's theme row has a list: the page's theme follows the
/// cursor. The bar and sidebar rows have none: A confirms.
#[test]
fn the_theme_list() {
    let (mut l, mut cfg) = page_of(Entry::Theme);
    // modern-b: the factory theme, index 4; four lines show (each name
    // in its bar font), so the window starts at 1.
    presses(&mut l, &mut cfg, &[OPEN_LIST]);
    assert_eq!(l.menu.pick, Some(Pick { top: 1, before: 4 }));
    presses(&mut l, &mut cfg, &[keys::DOWN, keys::DOWN]);
    assert_eq!(preview_look(l.menu.page).map(|p| p.theme), Some(6));
    assert_eq!(l.menu.pick.map(|p| p.top), Some(3));
    // Home exits: nothing kept.
    assert!(l.press(EXIT, &mut cfg, &ctx()).close);
    assert_eq!(l.menu.pick, None);
    assert_eq!(cfg.global.theme.as_str(), "modern-b");
    // Pick tiny8 (kept at once), then A on the Bar row confirms the page.
    let (mut l, mut cfg) = page_of(Entry::Theme);
    presses(&mut l, &mut cfg, &[OPEN_LIST, keys::DOWN, keys::DOWN]);
    assert_eq!(l.press(OPEN_LIST, &mut cfg, &ctx()), Outcome { changed: true, ..Outcome::default() });
    assert_eq!(cfg.global.theme.as_str(), "tiny8");
    presses(&mut l, &mut cfg, &[keys::DOWN, keys::RIGHT]);
    assert_eq!(l.menu.page.pick_list(THEMES.len()), None);
    assert_eq!(l.press(keys::B1, &mut cfg, &ctx()), Outcome { changed: true, ..Outcome::default() });
    assert_eq!((l.menu.page, cfg.global.theme.as_str()), (MenuPage::List, "tiny8"));
    assert_eq!(cfg.global.inverted_bar, Some(false));
}

/// Rows with no list: A confirms as before (Turbo, Zen, the
/// brightness).
#[test]
fn rows_with_no_list() {
    let (mut l, mut cfg) = page_of(Entry::Turbo);
    assert_eq!(l.menu.page.pick_list(THEMES.len()), None);
    l.press(keys::B1, &mut cfg, &ctx());
    assert_eq!((l.menu.page, l.menu.pick), (MenuPage::List, None));
    let (mut l, mut cfg) = page_of(Entry::Leds);
    presses(&mut l, &mut cfg, &[keys::UP]);
    assert_eq!(l.menu.page.pick_list(THEMES.len()), None);
    l.press(keys::B1, &mut cfg, &ctx());
    assert_eq!(l.menu.page, MenuPage::List);
}

/// L2/R2 in a value list: a page (five lines) up and down, the window a
/// page on, stopped at the ends (ES-DE's jump keys); Up/Down still wrap.
#[test]
fn l2_r2_page_a_value_list() {
    let n = colour_choices(None).len() as u8;
    assert!(n > 2 * VISIBLE, "the colours fill more than two pages");
    let (mut l, mut cfg) = page_of(Entry::Leds);
    presses(&mut l, &mut cfg, &[keys::DOWN, OPEN_LIST]);
    let at = |l: &Layer| (l.menu.page.pick_list(THEMES.len()).map(|p| p.1), l.menu.pick.map(|p| p.top));
    presses(&mut l, &mut cfg, &[keys::R2]);
    assert_eq!(at(&l), (Some(5), Some(5)));
    presses(&mut l, &mut cfg, &[keys::R2, keys::R2, keys::R2, keys::R2, keys::R2]);
    assert_eq!(at(&l), (Some(n - 1), Some(n - VISIBLE)), "stopped at the end");
    presses(&mut l, &mut cfg, &[keys::L2]);
    assert_eq!(at(&l), (Some(n - 1 - VISIBLE), Some(n - 2 * VISIBLE)));
    presses(&mut l, &mut cfg, &[keys::L2, keys::L2, keys::L2, keys::L2, keys::L2]);
    assert_eq!(at(&l), (Some(0), Some(0)), "stopped at the start");
    // Up wraps to the end; the window follows.
    presses(&mut l, &mut cfg, &[keys::UP]);
    assert_eq!(at(&l), (Some(n - 1), Some(n - VISIBLE)));
    // The preview followed: back to the value from before at Back.
    presses(&mut l, &mut cfg, &[BACK]);
    assert_eq!(l.menu.page, leds(LedRow::Colours, 0, 0));
}

#[test]
fn page_stops_at_the_ends() {
    assert_eq!(page(0, 0, 16, true), (5, 5));
    assert_eq!(page(5, 5, 16, true), (10, 10));
    assert_eq!(page(10, 10, 16, true), (15, 11));
    assert_eq!(page(15, 11, 16, true), (15, 11));
    assert_eq!(page(15, 11, 16, false), (10, 6));
    assert_eq!(page(2, 0, 16, false), (0, 0));
    // A short list: to its ends.
    assert_eq!(page(1, 0, 4, true), (3, 0));
    assert_eq!(page(3, 0, 4, false), (0, 0));
}

/// The theme list shows four lines, as padii-screen draws it (each name in
/// its bar font, owner 2026-10-28): its window and its L2/R2 page are
/// four lines; the other lists keep five.
#[test]
fn the_theme_list_pages_by_its_four_lines() {
    assert_eq!(usize::from(THEME_LIST_VISIBLE), padii_screen::menu::PREVIEW_VISIBLE);
    assert_eq!(usize::from(VISIBLE), padii_screen::menu::VISIBLE);
    assert_eq!(
        (ListOf::Themes.visible(), ListOf::Effects.visible(), ListOf::Colours.visible()),
        (THEME_LIST_VISIBLE, VISIBLE, VISIBLE)
    );
    let n = THEMES.len();
    assert_eq!(n, 8, "the host tests build every theme");
    let (mut l, mut cfg) = page_of(Entry::Theme);
    let at = |l: &Layer| (l.menu.page.pick_list(n).map(|p| p.1), l.menu.pick.map(|p| p.top));
    // From modern-b (4): the window 1..=4.
    presses(&mut l, &mut cfg, &[OPEN_LIST]);
    assert_eq!(at(&l), (Some(4), Some(1)));
    // R2: four lines on, stopped at the end (the window 4..=7).
    presses(&mut l, &mut cfg, &[keys::R2]);
    assert_eq!(at(&l), (Some(7), Some(4)));
    presses(&mut l, &mut cfg, &[keys::L2]);
    assert_eq!(at(&l), (Some(3), Some(0)));
    // Down to the window's last line: the window stays.
    presses(&mut l, &mut cfg, &[keys::L2, keys::DOWN, keys::DOWN, keys::DOWN]);
    assert_eq!(at(&l), (Some(3), Some(0)));
    // One more: the window moves one line.
    presses(&mut l, &mut cfg, &[keys::DOWN]);
    assert_eq!(at(&l), (Some(4), Some(1)));
}

/// L2/R2 on the list of entries and on the list pages.
#[test]
fn l2_r2_page_the_lists() {
    let (mut l, mut cfg) = menu();
    let n = entries(&MODEL).len() as u8;
    presses(&mut l, &mut cfg, &[keys::R2]);
    assert_eq!((l.menu.cursor, l.menu.top), (5, 5));
    presses(&mut l, &mut cfg, &[keys::R2, keys::R2]);
    assert_eq!((l.menu.cursor, l.menu.top), (n - 1, n - VISIBLE));
    presses(&mut l, &mut cfg, &[keys::L2, keys::L2, keys::L2]);
    assert_eq!((l.menu.cursor, l.menu.top), (0, 0));
    // Profiles: sixteen slots.
    let (mut l, mut cfg) = page_of(Entry::Profiles);
    presses(&mut l, &mut cfg, &[keys::R2]);
    assert_eq!(l.menu.page, MenuPage::Profiles { at: 5, top: 5 });
    presses(&mut l, &mut cfg, &[keys::R2, keys::R2, keys::R2]);
    assert_eq!(l.menu.page, MenuPage::Profiles { at: 15, top: 11 });
    presses(&mut l, &mut cfg, &[keys::L2]);
    assert_eq!(l.menu.page, MenuPage::Profiles { at: 10, top: 6 });
    // SOCD (five modes, last wins): to the ends.
    let (mut l, mut cfg) = page_of(Entry::Socd);
    presses(&mut l, &mut cfg, &[keys::R2]);
    assert_eq!(l.menu.page, MenuPage::Socd { at: 4 });
    presses(&mut l, &mut cfg, &[keys::L2]);
    assert_eq!(l.menu.page, MenuPage::Socd { at: 0 });
    // Input mode, D-pad, default mode.
    let (mut l, mut cfg) = page_of(Entry::InputMode);
    presses(&mut l, &mut cfg, &[keys::R2]);
    assert_eq!(l.menu.page, MenuPage::InputMode { at: 7 });
    let (mut l, mut cfg) = page_of(Entry::Dpad);
    presses(&mut l, &mut cfg, &[keys::R2]);
    assert_eq!(l.menu.page, MenuPage::Dpad { at: 2 });
    let (mut l, mut cfg) = page_of(Entry::DefaultMode);
    presses(&mut l, &mut cfg, &[keys::R2, keys::L2]);
    assert_eq!(l.menu.page, MenuPage::DefaultMode { at: 2 });
    // L2/R2 on a value page (no list open): nothing.
    let (mut l, mut cfg) = page_of(Entry::Leds);
    presses(&mut l, &mut cfg, &[keys::R2, keys::L2]);
    assert_eq!(l.menu.page, leds(LedRow::Effect, 0, 0));
}

/// The entry of the page now.
fn on(l: &Layer) -> Entry {
    assert_ne!(l.menu.page, MenuPage::List);
    l.menu.entry(&MODEL)
}

/// L1/R1 on an entry's page: the previous and next entry's page, around,
/// Save, Maintenance and Controller (submenus, 2026-11-05 and
/// 2026-11-08) skipped; the list's cursor follows.
#[test]
fn l1_r1_change_the_group() {
    let (mut l, mut cfg) = page_of(Entry::Leds);
    let mut seen = vec![];
    for _ in 0..entries(&MODEL).len() {
        presses(&mut l, &mut cfg, &[keys::R1]);
        seen.push(on(&l));
    }
    assert_eq!(
        seen,
        [
            Entry::Rumble,
            Entry::Zen,
            Entry::Theme,
            Entry::DefaultMode,
            Entry::Profiles,
            Entry::Variants,
            Entry::InputMode,
            Entry::Socd,
            Entry::Dpad,
            Entry::Turbo,
            Entry::Leds,
            Entry::Rumble,
            Entry::Zen,
            Entry::Theme,
        ]
    );
    // L1: back; the page opens on the settings now.
    presses(&mut l, &mut cfg, &[keys::L1, keys::L1, keys::L1, keys::L1]);
    assert_eq!(on(&l), Entry::Turbo);
    assert_eq!(l.menu.page, MenuPage::Turbo { row: TurboRow::Rate, rate: 10, hold: 3000 });
    // Back: the list, on that entry.
    presses(&mut l, &mut cfg, &[BACK]);
    assert_eq!((l.menu.page, l.menu.entry(&MODEL)), (MenuPage::List, Entry::Turbo));
    // On the list itself: nothing.
    presses(&mut l, &mut cfg, &[keys::L1, keys::R1]);
    assert_eq!((l.menu.page, l.menu.entry(&MODEL)), (MenuPage::List, Entry::Turbo));
}

/// A choice not kept is dropped at L1/R1, as at Back; in an open list,
/// L1/R1 close it with the value from before, then go.
#[test]
fn l1_r1_drop_a_choice_not_kept() {
    let (mut l, mut cfg) = page_of(Entry::Leds);
    presses(&mut l, &mut cfg, &[keys::RIGHT, keys::R1]);
    assert_eq!(on(&l), Entry::Rumble);
    assert_eq!((l.preview_leds(), cfg.unsaved()), (None, false));
    presses(&mut l, &mut cfg, &[keys::L1]);
    assert_eq!(l.menu.page, leds(LedRow::Effect, 0, 0));
    // From an open list.
    presses(&mut l, &mut cfg, &[OPEN_LIST, keys::DOWN, keys::L1]);
    assert_eq!((on(&l), l.menu.pick), (Entry::Turbo, None));
    assert_eq!(cfg.global.led_effect, None);
}

/// A model with no Fn key: the layers' entries have no page; L1 from
/// Profiles goes around to Default mode (past Maintenance, the last
/// entry, and Save), then to Theme.
#[test]
fn l1_r1_skip_the_layers() {
    let ctx = Ctx { model: &S13, ..ctx() };
    let mut l = Layer::new();
    let mut cfg = Config::factory(&MODEL);
    l.open(Open::Menu, 0);
    while l.menu.entry(&S13) != Entry::Profiles {
        l.press(keys::DOWN, &mut cfg, &ctx);
    }
    l.press(OK, &mut cfg, &ctx);
    l.press(keys::L1, &mut cfg, &ctx);
    assert_eq!((l.page, l.menu.entry(&S13)), (Some(Page::Menu), Entry::DefaultMode));
    assert!(matches!(l.menu.page, MenuPage::DefaultMode { .. }), "{:?}", l.menu.page);
    l.press(keys::L1, &mut cfg, &ctx);
    assert_eq!(l.menu.entry(&S13), Entry::Theme);
    l.press(keys::R1, &mut cfg, &ctx);
    l.press(keys::R1, &mut cfg, &ctx);
    assert_eq!(l.menu.entry(&S13), Entry::Profiles);
}

/// A held Down repeats in a value list and stops at its end.
#[test]
fn a_held_key_repeats_in_a_list() {
    let (mut l, mut cfg) = page_of(Entry::Leds);
    presses(&mut l, &mut cfg, &[OPEN_LIST, keys::DOWN]);
    assert!(l.repeating());
    let n = effect_choices(None).len() as u8;
    let mut t = 0;
    while t < 5000 {
        l.repeat_tick(t, |k| k == keys::DOWN, &mut cfg, &ctx());
        t += 20;
    }
    assert_eq!(l.menu.page, leds(LedRow::Effect, n - 1, 0), "the repeat stops at the end");
    assert!(!l.repeating());
    assert!(l.menu.pick.is_some());
}

/// The layer closes (idle or Home): the list closes with it.
#[test]
fn a_new_open_has_no_list() {
    let (mut l, mut cfg) = page_of(Entry::Leds);
    presses(&mut l, &mut cfg, &[OPEN_LIST]);
    l.idle(100_000);
    assert!(!l.is_open());
    l.open(Open::Menu, 200_000);
    assert_eq!((l.menu.page, l.menu.pick), (MenuPage::List, None));
}

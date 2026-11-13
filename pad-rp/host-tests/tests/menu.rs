//! The small OLED menu (M2 part G, `pad-rp/src/menu.rs`): the list, each
//! entry's page on the RAM config (the Theme page's rows, the
//! default mode list, the LEDs rows), and the BOOTSEL hold. The fixed
//! keys: Start confirms, Back goes back, Home exits.

use pad_rp_host_tests::board::{MODEL, keys};
use pad_rp_host_tests::config::Config;
use pad_rp_host_tests::layer::*;
use pad_rp_host_tests::lights_input::LedsPreview;
use pad_rp_host_tests::menu::*;
use pad_rp_host_tests::mode::Mode;
use pad_rp_host_tests::zen::Calm;
use padii_boards::KeyId;
use padii_boards::haute42_cosmox::S13;
use padii_config::{ColourSet, EffectChoice, EffectSpeed, InputMode, LedColours, LedEffect, Sidebar};

const THEMES: [&str; 3] = ["modern-b", "tiny8", "dos"];
/// The eight themes of the build, in settings order.
const ALL_THEMES: [&str; 8] = ["mac", "dos", "unix", "modern-a", "modern-b", "commodore", "tiny8", "arcade"];

fn ctx() -> Ctx<'static> {
    // Slots 0 and 3 hold a profile.
    Ctx {
        model: &MODEL,
        running: Mode::XInput,
        themes: &THEMES,
        present: 0b1001,
        zen: Calm::Normal,
        about_last: u8::MAX,
    }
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

/// Moves the list's cursor to `e` (Down) and opens it (Start).
fn open_entry(l: &mut Layer, cfg: &mut Config, ctx: &Ctx, e: Entry) {
    assert_eq!(l.menu.page, MenuPage::List);
    for _ in 0..entries(ctx.model).len() {
        if l.menu.entry(ctx.model) == e {
            break;
        }
        l.press(keys::DOWN, cfg, ctx);
    }
    assert_eq!(l.menu.entry(ctx.model), e);
    l.press(OK, cfg, ctx);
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
    assert_eq!((l.menu.page, l.menu.entry(&MODEL)), (MenuPage::List, Entry::Profiles));
    // Round 9: everything the quick settings layer has, too.
    assert_eq!(
        entries(&MODEL),
        [
            Entry::Profiles,
            Entry::Variants,
            Entry::InputMode,
            Entry::Socd,
            Entry::Dpad,
            Entry::Turbo,
            Entry::Leds,
            Entry::Rumble,
            Entry::Controller,
            Entry::Zen,
            Entry::Theme,
            Entry::DefaultMode,
            Entry::Save,
            Entry::Maintenance
        ]
    );
    // Down, Up and the S16's second Up; around the ends.
    presses(&mut l, &mut cfg, &[keys::DOWN]);
    assert_eq!(l.menu.entry(&MODEL), Entry::Variants);
    presses(&mut l, &mut cfg, &[keys::UP, keys::UP2]);
    assert_eq!(l.menu.entry(&MODEL), Entry::Maintenance, "the last entry (2026-11-05)");
    assert_eq!((l.menu.cursor, l.menu.top), (13, 9), "the list scrolls");
    presses(&mut l, &mut cfg, &[keys::DOWN]);
    assert_eq!(l.menu.entry(&MODEL), Entry::Profiles);
    // Other keys: nothing (Capture saves only on a layer's keys page).
    presses(&mut l, &mut cfg, &[keys::LEFT, keys::L2, keys::R1, SAVE]);
    assert_eq!((l.page, l.menu.page), (Some(Page::Menu), MenuPage::List));
    // Back: back to the quick settings; Start again: the list, the cursor kept.
    presses(&mut l, &mut cfg, &[keys::DOWN, BACK]);
    assert_eq!(l.page, Some(Page::Keys(Which::Quick)));
    presses(&mut l, &mut cfg, &[OK]);
    assert_eq!((l.menu.page, l.menu.entry(&MODEL)), (MenuPage::List, Entry::Variants));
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
    assert_eq!(list.len(), 15);
    assert_eq!(list.last(), Some(&Entry::Maintenance));
    assert_eq!(&list[..3], [Entry::Layer(Which::Quick), Entry::Profiles, Entry::Variants]);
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
    // The window: five lines (round 14), it follows the cursor down and up.
    l.open(Open::Menu, 0);
    let mut tops = vec![];
    for _ in 0..15 {
        l.press(keys::DOWN, &mut cfg, &ctx);
        tops.push((l.menu.cursor, l.menu.top));
    }
    assert_eq!(
        tops,
        [
            (1, 0),
            (2, 0),
            (3, 0),
            (4, 0),
            (5, 1),
            (6, 2),
            (7, 3),
            (8, 4),
            (9, 5),
            (10, 6),
            (11, 7),
            (12, 8),
            (13, 9),
            (14, 10),
            (0, 0)
        ]
    );
    l.press(keys::UP, &mut cfg, &ctx);
    assert_eq!((l.menu.cursor, l.menu.top), (14, 10));
    // Start on "Quick settings": that layer, which Back leaves for the
    // menu.
    l.open(Open::Menu, 0);
    open_entry(&mut l, &mut cfg, &ctx, Entry::Layer(Which::Quick));
    assert_eq!(l.page, Some(Page::Keys(Which::Quick)));
    l.press(keys::B2, &mut cfg, &ctx);
    assert_eq!(l.page, Some(Page::Keys(Which::Quick)), "B2 is not back in a layer");
    l.press(BACK, &mut cfg, &ctx);
    assert_eq!(l.page, Some(Page::Menu));
}

#[test]
fn start_or_right_opens_an_entry() {
    for open in [OK, keys::RIGHT] {
        let (mut l, mut cfg) = menu();
        presses(&mut l, &mut cfg, &[open]);
        assert_eq!(l.menu.page, MenuPage::Profiles { at: 0, top: 0 });
    }
}

#[test]
fn scroll_keeps_the_cursor_in_the_window() {
    // Five lines show (round 14: the smaller title bar).
    assert_eq!(VISIBLE, 5);
    // In the window: the window stays.
    assert_eq!([0, 1, 2, 3, 4].map(|at| scroll(0, at, 9)), [0; 5]);
    assert_eq!([2, 3, 4, 5, 6].map(|at| scroll(2, at, 9)), [2; 5]);
    // Below or above it: it moves just enough.
    assert_eq!(scroll(0, 5, 9), 1);
    assert_eq!(scroll(2, 8, 9), 4);
    assert_eq!(scroll(4, 1, 9), 1);
    // Around the ends.
    assert_eq!(scroll(4, 0, 9), 0);
    assert_eq!(scroll(0, 8, 9), 4);
    // A short list never scrolls (SOCD's five modes since round 14).
    assert_eq!([0, 1, 2, 3, 4].map(|at| scroll(0, at, 5)), [0; 5]);
}

/// padii-screen draws as many lines as the menu scrolls by.
#[test]
fn the_screen_shows_the_lines_the_menu_scrolls_by() {
    assert_eq!(usize::from(VISIBLE), padii_screen::menu::VISIBLE);
}

fn theme_page(row: ThemeRow, at: u8, bar: Option<bool>, sidebar: Option<Sidebar>) -> MenuPage {
    MenuPage::Theme { row, at, bar, sidebar }
}

/// The Theme page (round 11): three rows; Up/Down pick the row (around
/// the ends), Left/Right change its value; the preview is the whole look.
#[test]
fn the_theme_page_rows() {
    let ctx8 = Ctx { themes: &ALL_THEMES, ..ctx() };
    let mut l = Layer::new();
    let mut cfg = Config::factory(&MODEL);
    l.open(Open::Menu, 0);
    // Modern B (the 5th) is the configured one; the bar and the sidebar
    // are not set (the theme's own).
    open_entry(&mut l, &mut cfg, &ctx8, Entry::Theme);
    assert_eq!(l.menu.page, theme_page(ThemeRow::Theme, 4, None, None));
    // Left/Right on the theme row go through the themes, around the ends.
    let mut seen = vec![];
    for k in [keys::RIGHT, keys::RIGHT, keys::RIGHT, keys::RIGHT, keys::LEFT] {
        l.press(k, &mut cfg, &ctx8);
        let MenuPage::Theme { at, .. } = l.menu.page else { panic!() };
        seen.push(at);
    }
    assert_eq!(seen, [5, 6, 7, 0, 7]);
    // Down: the bar row; Left/Right: Theme, Normal, Inverted, around.
    l.press(keys::DOWN, &mut cfg, &ctx8);
    let mut seen = vec![];
    for k in [keys::RIGHT, keys::RIGHT, keys::RIGHT, keys::LEFT] {
        l.press(k, &mut cfg, &ctx8);
        let MenuPage::Theme { row, bar, .. } = l.menu.page else { panic!() };
        assert_eq!(row, ThemeRow::Bar);
        seen.push(bar);
    }
    assert_eq!(seen, [Some(false), Some(true), None, Some(true)]);
    // Down: the sidebar row; then around to the theme row; Up back.
    l.press(keys::DOWN, &mut cfg, &ctx8);
    l.press(keys::RIGHT, &mut cfg, &ctx8);
    l.press(keys::RIGHT, &mut cfg, &ctx8);
    assert_eq!(l.menu.page, theme_page(ThemeRow::Sidebar, 7, Some(true), Some(Sidebar::Icons)));
    l.press(keys::DOWN, &mut cfg, &ctx8);
    assert_eq!(l.menu.page, theme_page(ThemeRow::Theme, 7, Some(true), Some(Sidebar::Icons)));
    l.press(keys::UP2, &mut cfg, &ctx8);
    assert_eq!(l.menu.page, theme_page(ThemeRow::Sidebar, 7, Some(true), Some(Sidebar::Icons)));
    // The screen draws the page in all three.
    let look = Look { theme: 7, inverted_bar: Some(true), sidebar: Some(Sidebar::Icons) };
    assert_eq!(preview_look(l.menu.page), Some(look));
    // Nothing in RAM changed yet.
    assert_eq!(cfg.global.theme.as_str(), "modern-b");
    assert_eq!((cfg.global.inverted_bar, cfg.global.sidebar), (None, None));
    assert!(!cfg.unsaved());
}

/// Back (and every back key) drops all three; Home exits without them.
#[test]
fn the_theme_page_drops_on_back_and_home() {
    for back in [BACK, keys::B2, keys::L3, keys::R3, keys::L3B] {
        let (mut l, mut cfg) = menu();
        open_entry(&mut l, &mut cfg, &ctx(), Entry::Theme);
        presses(&mut l, &mut cfg, &[keys::RIGHT, keys::DOWN, keys::RIGHT, keys::DOWN, keys::LEFT, back]);
        assert_eq!(l.menu.page, MenuPage::List, "{back:?}");
        assert_eq!(cfg.global.theme.as_str(), "modern-b");
        assert_eq!((cfg.global.inverted_bar, cfg.global.sidebar), (None, None));
        assert!(!cfg.unsaved());
        assert_eq!(preview_look(l.menu.page), None);
    }
    let (mut l, mut cfg) = menu();
    open_entry(&mut l, &mut cfg, &ctx(), Entry::Theme);
    presses(&mut l, &mut cfg, &[keys::RIGHT, keys::DOWN, keys::RIGHT]);
    assert_eq!(l.press(EXIT, &mut cfg, &ctx()), close());
    assert_eq!((cfg.global.theme.as_str(), cfg.global.inverted_bar), ("modern-b", None));
    assert!(!cfg.unsaved());
}

/// Confirm (Start, A) keeps all three in RAM (the unsaved icon) and goes
/// back to the list; the page opens on them next time.
#[test]
fn the_theme_page_keeps_all_three() {
    for ok in [OK, keys::B1] {
        let (mut l, mut cfg) = menu();
        open_entry(&mut l, &mut cfg, &ctx(), Entry::Theme);
        // Tiny8, inverted, text.
        presses(&mut l, &mut cfg, &[keys::RIGHT, keys::DOWN, keys::LEFT, keys::DOWN, keys::RIGHT]);
        assert_eq!(l.press(ok, &mut cfg, &ctx()), changed(), "{ok:?}");
        assert_eq!((l.page, l.menu.page), (Some(Page::Menu), MenuPage::List));
        assert_eq!(cfg.global.theme.as_str(), "tiny8");
        assert_eq!((cfg.global.inverted_bar, cfg.global.sidebar), (Some(true), Some(Sidebar::Text)));
        assert!(cfg.unsaved());
        l.press(OK, &mut cfg, &ctx());
        assert_eq!(l.menu.page, theme_page(ThemeRow::Theme, 1, Some(true), Some(Sidebar::Text)));
        // Confirm with nothing changed changes nothing.
        assert_eq!(l.press(ok, &mut cfg, &ctx()), Outcome::default());
    }
}

/// "Auto" (not set) stays not set: a confirm that leaves the bar and
/// the sidebar there stores `None`, not the theme's choice; and back to
/// "Auto" from a set value is `None` again.
#[test]
fn the_theme_page_keeps_not_set() {
    let (mut l, mut cfg) = menu();
    open_entry(&mut l, &mut cfg, &ctx(), Entry::Theme);
    // Only the theme changes.
    presses(&mut l, &mut cfg, &[keys::RIGHT]);
    assert_eq!(l.press(OK, &mut cfg, &ctx()), changed());
    assert_eq!((cfg.global.inverted_bar, cfg.global.sidebar), (None, None));
    // Set both, keep; then both back to "Auto", keep.
    open_entry(&mut l, &mut cfg, &ctx(), Entry::Theme);
    presses(&mut l, &mut cfg, &[keys::DOWN, keys::RIGHT, keys::DOWN, keys::RIGHT, keys::RIGHT]);
    assert_eq!(l.press(OK, &mut cfg, &ctx()), changed());
    assert_eq!((cfg.global.inverted_bar, cfg.global.sidebar), (Some(false), Some(Sidebar::Icons)));
    open_entry(&mut l, &mut cfg, &ctx(), Entry::Theme);
    presses(&mut l, &mut cfg, &[keys::DOWN, keys::LEFT, keys::DOWN, keys::RIGHT]);
    assert_eq!(l.menu.page, theme_page(ThemeRow::Sidebar, 1, None, None));
    assert_eq!(l.press(OK, &mut cfg, &ctx()), changed());
    assert_eq!((cfg.global.inverted_bar, cfg.global.sidebar), (None, None));
    // Back at the factory theme too: nothing differs from the flash.
    open_entry(&mut l, &mut cfg, &ctx(), Entry::Theme);
    presses(&mut l, &mut cfg, &[keys::LEFT]);
    assert_eq!(l.press(OK, &mut cfg, &ctx()), changed());
    assert!(!cfg.unsaved(), "changed and changed back: nothing to save");
}

/// The padii-screen page's value names follow the menu's choices.
#[test]
fn the_theme_page_values_match_the_screen() {
    use padii_screen::menu::{BAR_VALUES, SIDEBAR_VALUES};
    let bar = BAR_CHOICES.map(|b| match b {
        None => "Auto",
        Some(false) => "Normal",
        Some(true) => "Inverted",
    });
    assert_eq!(bar, BAR_VALUES);
    let sidebar = SIDEBAR_CHOICES.map(|s| match s {
        None => "Auto",
        Some(Sidebar::Text) => "Text",
        Some(Sidebar::Icons) => "Icons",
    });
    assert_eq!(sidebar, SIDEBAR_VALUES);
}

#[test]
fn a_theme_this_build_does_not_have_starts_on_the_default() {
    let (mut l, mut cfg) = menu();
    cfg.global.theme = "amiga".try_into().unwrap();
    let ctx = Ctx { themes: &["dos", "modern-b"], ..ctx() };
    open_entry(&mut l, &mut cfg, &ctx, Entry::Theme);
    assert_eq!(l.menu.page, theme_page(ThemeRow::Theme, 1, None, None));
    // A confirm of the bar alone keeps the unknown theme as it is.
    l.press(keys::DOWN, &mut cfg, &ctx);
    l.press(keys::RIGHT, &mut cfg, &ctx);
    assert_eq!(l.press(OK, &mut cfg, &ctx), changed());
    assert_eq!((cfg.global.theme.as_str(), cfg.global.inverted_bar), ("amiga", Some(false)));
}

/// The Turbo page on the rate row, the hold at the factory 3 s.
fn rate_page(rate: u8) -> MenuPage {
    MenuPage::Turbo { row: TurboRow::Rate, rate, hold: 3000 }
}

/// The Turbo page on the hold row, the rate at the factory 10/s.
fn hold_page(hold: u16) -> MenuPage {
    MenuPage::Turbo { row: TurboRow::Hold, rate: 10, hold }
}

/// The Turbo page (round 13): the rate; Left/Right by 1 within 2–30,
/// stopping at the ends; Start keeps it (the global turbo rate, in RAM:
/// the input loop gets it with the next runtime), Back drops it.
#[test]
fn the_turbo_page_sets_the_rate() {
    let (mut l, mut cfg) = menu();
    assert_eq!(cfg.global.turbo_rate, 10);
    assert_eq!(rate_text(10).as_str(), "10/s");
    open_entry(&mut l, &mut cfg, &ctx(), Entry::Turbo);
    assert_eq!(l.menu.page, rate_page(10));
    // Right, Right, Left; Up, Down: the hold row and back (round 15).
    presses(&mut l, &mut cfg, &[keys::RIGHT, keys::RIGHT, keys::LEFT, keys::UP, keys::DOWN]);
    assert_eq!(l.menu.page, rate_page(11));
    // Back drops it.
    presses(&mut l, &mut cfg, &[BACK]);
    assert_eq!((l.menu.page, cfg.global.turbo_rate), (MenuPage::List, 10));
    assert!(!cfg.unsaved());
    // The ends: 30 and 2, no wrap around.
    presses(&mut l, &mut cfg, &[OK]);
    for _ in 0..40 {
        presses(&mut l, &mut cfg, &[keys::RIGHT]);
    }
    assert_eq!(l.menu.page, rate_page(30));
    for _ in 0..40 {
        presses(&mut l, &mut cfg, &[keys::LEFT]);
    }
    assert_eq!(l.menu.page, rate_page(2));
    // Start keeps it: the global field, unsaved (the floppy); the runtime has it.
    assert_eq!(press(&mut l, &mut cfg, OK), changed());
    assert_eq!((l.menu.page, cfg.global.turbo_rate), (MenuPage::List, 2));
    assert!(cfg.unsaved());
    assert_eq!(cfg.runtime(&MODEL, Mode::XInput).turbo_rate, 2);
    // It opens on the kept rate; Start on the same rate changes nothing.
    presses(&mut l, &mut cfg, &[OK]);
    assert_eq!(l.menu.page, rate_page(2));
    assert_eq!(press(&mut l, &mut cfg, OK), Outcome::default());
    // Back to 10: the flash's again, nothing unsaved.
    presses(&mut l, &mut cfg, &[OK]);
    for _ in 0..8 {
        presses(&mut l, &mut cfg, &[keys::RIGHT]);
    }
    assert_eq!(press(&mut l, &mut cfg, OK), changed());
    assert_eq!(cfg.global.turbo_rate, 10);
    assert!(!cfg.unsaved());
    // Home on the page: closed, nothing kept.
    presses(&mut l, &mut cfg, &[OK, keys::RIGHT]);
    assert_eq!(press(&mut l, &mut cfg, EXIT), close());
    assert_eq!(cfg.global.turbo_rate, 10);
}

/// Round 15: the Turbo page's second row, the menu hold (how long the Fn
/// key held alone opens the menu, the global `fn_hold_ms`). Up/Down pick
/// the row, Left/Right step it by 0.5 s within 0.5–10 s, stopping at the
/// ends; Start keeps the rate and the hold in one edit, Back drops both.
#[test]
fn the_turbo_page_sets_the_menu_hold() {
    let (mut l, mut cfg) = menu();
    assert_eq!(cfg.global.fn_hold_ms, 3000);
    open_entry(&mut l, &mut cfg, &ctx(), Entry::Turbo);
    // Down: the hold row; Up, Down: the rate row and back.
    presses(&mut l, &mut cfg, &[keys::DOWN]);
    assert_eq!(l.menu.page, hold_page(3000));
    presses(&mut l, &mut cfg, &[keys::UP]);
    assert_eq!(l.menu.page, rate_page(10));
    presses(&mut l, &mut cfg, &[keys::DOWN, keys::LEFT, keys::LEFT, keys::LEFT, keys::RIGHT]);
    assert_eq!(l.menu.page, hold_page(2000));
    // Back drops it; the page opens again on the rate row and 3 s.
    presses(&mut l, &mut cfg, &[BACK]);
    assert_eq!((l.menu.page, cfg.global.fn_hold_ms), (MenuPage::List, 3000));
    assert!(!cfg.unsaved());
    presses(&mut l, &mut cfg, &[OK]);
    assert_eq!(l.menu.page, rate_page(10));
    // The ends: 10 s and 0.5 s, no wrap around.
    presses(&mut l, &mut cfg, &[keys::DOWN]);
    for _ in 0..30 {
        presses(&mut l, &mut cfg, &[keys::RIGHT]);
    }
    assert_eq!(l.menu.page, hold_page(10_000));
    for _ in 0..30 {
        presses(&mut l, &mut cfg, &[keys::LEFT]);
    }
    assert_eq!(l.menu.page, hold_page(500));
    // 1.5 s and 12/s: Start keeps both, one edit, unsaved; the runtime's
    // Fn setup has the hold.
    presses(&mut l, &mut cfg, &[keys::RIGHT, keys::RIGHT, keys::UP, keys::RIGHT, keys::RIGHT]);
    assert_eq!(l.menu.page, MenuPage::Turbo { row: TurboRow::Rate, rate: 12, hold: 1500 });
    assert_eq!(press(&mut l, &mut cfg, OK), changed());
    assert_eq!((l.menu.page, cfg.global.turbo_rate, cfg.global.fn_hold_ms), (MenuPage::List, 12, 1500));
    assert!(cfg.unsaved());
    let rt = cfg.runtime(&MODEL, Mode::XInput);
    assert_eq!((rt.turbo_rate, rt.fn_setup.hold_us), (12, 1_500_000));
    // It opens on the kept values; Start on them changes nothing.
    presses(&mut l, &mut cfg, &[OK]);
    assert_eq!(l.menu.page, MenuPage::Turbo { row: TurboRow::Rate, rate: 12, hold: 1500 });
    assert_eq!(press(&mut l, &mut cfg, OK), Outcome::default());
    // Only the hold back to 3 s: still unsaved (the rate differs).
    presses(&mut l, &mut cfg, &[OK, keys::DOWN, keys::RIGHT, keys::RIGHT, keys::RIGHT]);
    assert_eq!(press(&mut l, &mut cfg, OK), changed());
    assert_eq!((cfg.global.turbo_rate, cfg.global.fn_hold_ms), (12, 3000));
    assert!(cfg.unsaved());
    // The rate back to 10 too: the flash's again, nothing unsaved.
    presses(&mut l, &mut cfg, &[OK, keys::LEFT, keys::LEFT]);
    assert_eq!(press(&mut l, &mut cfg, OK), changed());
    assert_eq!((cfg.global.turbo_rate, cfg.global.fn_hold_ms), (10, 3000));
    assert!(!cfg.unsaved());
    // Home on the page: closed, nothing kept.
    presses(&mut l, &mut cfg, &[OK, keys::DOWN, keys::LEFT]);
    assert_eq!(press(&mut l, &mut cfg, EXIT), close());
    assert_eq!(cfg.global.fn_hold_ms, 3000);
}

/// A hold set from the PC off the half seconds (3.2 s): shown in tenths,
/// the first step goes to the half second on that side.
#[test]
fn the_menu_hold_off_the_half_seconds() {
    let (mut l, mut cfg) = menu();
    cfg.global.fn_hold_ms = 3200;
    open_entry(&mut l, &mut cfg, &ctx(), Entry::Turbo);
    presses(&mut l, &mut cfg, &[keys::DOWN]);
    assert_eq!(l.menu.page, MenuPage::Turbo { row: TurboRow::Hold, rate: 10, hold: 3200 });
    presses(&mut l, &mut cfg, &[keys::LEFT]);
    assert_eq!(l.menu.page, hold_page(3000));
    assert_eq!((step_hold(3200, true), step_hold(3000, true), step_hold(3000, false)), (3500, 3500, 2500));
    assert_eq!((step_hold(500, false), step_hold(10_000, true), step_hold(9800, true)), (500, 10_000, 10_000));
    assert_eq!(hold_text(3200).as_str(), "3.2 s");
}

/// The values' texts: every rate and every half second, as the page's
/// font is chosen from them (N15); the range and the guard against a
/// hold as short as a tap.
#[test]
fn the_turbo_page_values() {
    let rates: Vec<_> = TURBO_RATES.map(rate_text).collect();
    assert_eq!(rates.iter().map(heapless::string::StringInner::as_str).collect::<Vec<_>>(), RATE_TEXTS);
    let holds: Vec<_> = HOLD_RANGE_MS.step_by(usize::from(HOLD_STEP_MS)).map(hold_text).collect();
    assert_eq!(holds.iter().map(heapless::string::StringInner::as_str).collect::<Vec<_>>(), HOLD_TEXTS);
    assert_eq!((HOLD_TEXTS[0], HOLD_TEXTS[5], HOLD_TEXTS[19]), ("0.5 s", "3.0 s", "10.0 s"));
    assert_eq!(HOLD_RANGE_MS, 500..=10_000);
    assert_eq!(HOLD_STEP_MS, 500);
    // The shortest hold is longer than a tap (300 ms): a quick press stays a tap.
    assert!(u64::from(*HOLD_RANGE_MS.start()) * 1000 > padii_core::fnkey::TAP_MAX_US);
}

/// The default mode list: XInput++, Switch Pro, Switch 2 Pro, Xbox, HID,
/// Keyboard, Switch (owner, 2026-10-30), PS3 (M6, last until a console
/// test); Start sets the default (RAM), used at the next plug-in.
#[test]
fn the_default_mode_list() {
    let (mut l, mut cfg) = menu();
    assert_eq!(cfg.global.default_mode, InputMode::XInput);
    open_entry(&mut l, &mut cfg, &ctx(), Entry::DefaultMode);
    // The cursor starts on the saved default (the screen checks it).
    assert_eq!(l.menu.page, MenuPage::DefaultMode { at: 3 });
    assert_eq!(
        MODES,
        [
            Mode::XInputPlus,
            Mode::SwitchPro,
            Mode::Switch2Pro,
            Mode::XInput,
            Mode::Hid,
            Mode::Keyboard,
            Mode::Switch,
            Mode::Ps3
        ]
    );
    assert_eq!(
        MODES.map(mode_label),
        ["XInput++", "Switch Pro", "Switch 2 Pro", "Xbox", "HID", "Keyboard", "Switch", "PS3"]
    );
    // Up/Down, around the ends; Left/Right nothing.
    presses(&mut l, &mut cfg, &[keys::UP, keys::UP, keys::UP, keys::UP]);
    assert_eq!(l.menu.page, MenuPage::DefaultMode { at: 7 });
    presses(&mut l, &mut cfg, &[keys::DOWN]);
    assert_eq!(l.menu.page, MenuPage::DefaultMode { at: 0 });
    presses(&mut l, &mut cfg, &[keys::DOWN, keys::DOWN, keys::DOWN, keys::DOWN, keys::LEFT, keys::RIGHT]);
    assert_eq!(l.menu.page, MenuPage::DefaultMode { at: 4 });
    // Start: the default mode in RAM; no restart.
    assert_eq!(press(&mut l, &mut cfg, OK), changed());
    assert_eq!(cfg.global.default_mode, InputMode::Hid);
    assert!(cfg.unsaved());
    assert_eq!(l.menu.page, MenuPage::List);
    // It opens on the new default; Back leaves it; Start on the same one
    // changes nothing.
    presses(&mut l, &mut cfg, &[OK]);
    assert_eq!(l.menu.page, MenuPage::DefaultMode { at: 4 });
    presses(&mut l, &mut cfg, &[keys::DOWN, BACK]);
    assert_eq!(cfg.global.default_mode, InputMode::Hid);
    presses(&mut l, &mut cfg, &[OK, OK]);
    assert_eq!(cfg.global.default_mode, InputMode::Hid);
}

fn fx(effect: LedEffect) -> Option<EffectChoice> {
    Some(EffectChoice::Effect(EffectSpeed::new(effect)))
}

/// The LEDs page from the factory settings (both "From profile").
fn leds(row: LedRow, effect: u8, colours: u8, brightness: u8) -> MenuPage {
    MenuPage::Leds { row, effect_from: None, effect, colours_from: None, colours, brightness }
}

/// The LEDs page (round 18: three rows): Up/Down select the row,
/// Left/Right change its value; the lights preview the effect, the
/// colours and the brightness; Start keeps all three in one edit, Back
/// and Home drop them.
#[test]
fn the_leds_page_has_three_rows() {
    let (mut l, mut cfg) = menu();
    let g = &cfg.global;
    assert_eq!((g.led_effect, g.led_colours, g.led_brightness), (None, None, 67));
    open_entry(&mut l, &mut cfg, &ctx(), Entry::Leds);
    assert_eq!(l.menu.page, leds(LedRow::Effect, 0, 0, 67));
    assert_eq!(l.preview_brightness(), Some(67));
    assert_eq!(l.preview_leds(), Some(LedsPreview { effect: None, colours: None }));
    // The effect row: "From profile" and the effects the lights run (M3:
    // all of them, Pressed first), around.
    let last = LedEffect::ALL.len() as u8;
    presses(&mut l, &mut cfg, &[keys::RIGHT]);
    assert_eq!(l.menu.page, leds(LedRow::Effect, 1, 0, 67));
    // M3 part C: the lights show the chosen setting at once too.
    assert_eq!(l.preview_leds(), Some(LedsPreview { effect: fx(LedEffect::Pressed), colours: None }));
    presses(&mut l, &mut cfg, &[keys::RIGHT]);
    assert_eq!(l.preview_leds().unwrap().effect, fx(LedEffect::Static));
    presses(&mut l, &mut cfg, &[keys::LEFT]);
    presses(&mut l, &mut cfg, &[keys::LEFT, keys::LEFT]);
    assert_eq!(l.menu.page, leds(LedRow::Effect, last, 0, 67));
    presses(&mut l, &mut cfg, &[keys::RIGHT, keys::RIGHT]);
    assert_eq!(l.menu.page, leds(LedRow::Effect, 1, 0, 67));
    // Down: the colours row: "From profile", the default colours, each
    // colour set; the effect kept.
    presses(&mut l, &mut cfg, &[keys::DOWN]);
    assert_eq!(l.menu.page, leds(LedRow::Colours, 1, 0, 67));
    presses(&mut l, &mut cfg, &[keys::RIGHT]);
    assert_eq!(l.preview_leds().unwrap().colours, Some(LedColours::Default));
    presses(&mut l, &mut cfg, &[keys::RIGHT, keys::RIGHT, keys::RIGHT]);
    let lavender = Some(LedColours::Set(ColourSet::Lavender));
    assert_eq!(l.preview_leds(), Some(LedsPreview { effect: fx(LedEffect::Pressed), colours: lavender }));
    // Left past "From profile": around to the last colour set.
    presses(&mut l, &mut cfg, &[keys::LEFT; 5]);
    assert_eq!(l.preview_leds().unwrap().colours, Some(LedColours::Set(ColourSet::Pastels)));
    presses(&mut l, &mut cfg, &[keys::RIGHT; 5]);
    // Down: the brightness row; Left/Right walk the brightness steps
    // (67 is off the list: to 70); the lights follow.
    presses(&mut l, &mut cfg, &[keys::DOWN]);
    assert_eq!(l.menu.page, leds(LedRow::Brightness, 1, 4, 67));
    presses(&mut l, &mut cfg, &[keys::RIGHT, keys::RIGHT]);
    assert_eq!(l.preview_brightness(), Some(80));
    presses(&mut l, &mut cfg, &[keys::LEFT; 9]);
    assert_eq!(l.preview_brightness(), Some(7));
    presses(&mut l, &mut cfg, &[keys::LEFT; 2]);
    assert_eq!(l.preview_brightness(), Some(0));
    presses(&mut l, &mut cfg, &[keys::RIGHT; 9]);
    // Down again: around to the effect row; Up (either Up key) back.
    presses(&mut l, &mut cfg, &[keys::DOWN]);
    assert_eq!(l.menu.page, leds(LedRow::Effect, 1, 4, 60));
    presses(&mut l, &mut cfg, &[keys::UP2]);
    assert_eq!(l.menu.page, leds(LedRow::Brightness, 1, 4, 60));
    presses(&mut l, &mut cfg, &[keys::UP]);
    assert_eq!(l.menu.page, leds(LedRow::Colours, 1, 4, 60));
    // Nothing in RAM until Start.
    assert!(!cfg.unsaved());
    assert_eq!(press(&mut l, &mut cfg, OK), changed());
    let g = &cfg.global;
    assert_eq!((g.led_effect, g.led_colours, g.led_brightness), (fx(LedEffect::Pressed), lavender, 60));
    assert!(cfg.unsaved());
    assert_eq!((l.preview_brightness(), l.preview_leds()), (None, None));
    // It opens on the effect row again, with the kept values.
    presses(&mut l, &mut cfg, &[OK]);
    let want = MenuPage::Leds {
        row: LedRow::Effect,
        effect_from: fx(LedEffect::Pressed),
        effect: 1,
        colours_from: lavender,
        colours: 4,
        brightness: 60,
    };
    assert_eq!(l.menu.page, want);
    // Back and Home drop the preview.
    for leave in [BACK, EXIT] {
        let (mut l, mut cfg) = menu();
        open_entry(&mut l, &mut cfg, &ctx(), Entry::Leds);
        presses(&mut l, &mut cfg, &[keys::RIGHT, keys::DOWN, keys::RIGHT, keys::DOWN, keys::RIGHT]);
        press(&mut l, &mut cfg, leave);
        assert_eq!((l.preview_brightness(), l.preview_leds()), (None, None));
        assert!(!cfg.unsaved());
    }
}

/// An effect keeps the setting's speed (the page has no speed row).
#[test]
fn the_effects_keep_the_speed() {
    let slow = Some(EffectChoice::Effect(EffectSpeed { effect: LedEffect::Chase, speed: 10 }));
    let c = effect_choices(slow);
    assert_eq!(c.len(), LedEffect::ALL.len() + 1);
    assert_eq!(c[0], None);
    assert!(c[1..].iter().all(|e| matches!(e, Some(EffectChoice::Effect(EffectSpeed { speed: 10, .. })))));
    assert!(c.contains(&slow));
}

#[test]
fn a_preset_setting_is_kept() {
    // Choices: From profile, the setting itself, then every effect from
    // Pressed (the menu offers no presets: gamepadii sets them).
    let effect_from = Some(EffectChoice::OfPreset(2));
    let c = effect_choices(effect_from);
    assert_eq!(c[..3], [None, effect_from, fx(LedEffect::Pressed)]);
    assert_eq!(c.len(), LedEffect::ALL.len() + 2);
    let colours_from = Some(LedColours::Custom(2));
    let c = colour_choices(colours_from);
    assert_eq!(c[..3], [None, colours_from, Some(LedColours::Default)]);
    assert_eq!(c.len(), ColourSet::ALL.len() + 3);
    assert_eq!(colour_choices(None).len(), ColourSet::ALL.len() + 2);
    let (mut l, mut cfg) = menu();
    cfg.global.led_effect = effect_from;
    cfg.global.led_colours = colours_from;
    open_entry(&mut l, &mut cfg, &ctx(), Entry::Leds);
    let want = MenuPage::Leds { row: LedRow::Effect, effect_from, effect: 1, colours_from, colours: 1, brightness: 67 };
    assert_eq!(l.menu.page, want);
    // Start on it changes nothing (the setting was set past the edits,
    // so the config differs from the flash already).
    let generation = cfg.generation();
    assert_eq!(press(&mut l, &mut cfg, OK), Outcome::default());
    assert_eq!(
        (cfg.generation(), cfg.global.led_effect, cfg.global.led_colours),
        (generation, effect_from, colours_from)
    );
    let names = [None, fx(LedEffect::Pressed), Some(EffectChoice::OfPreset(15))].map(effect_name);
    assert_eq!(names.each_ref().map(heapless::string::StringInner::as_str), ["From profile", "Pressed", "Preset 16"]);
    let names =
        [None, Some(LedColours::Default), Some(LedColours::Set(ColourSet::FourColours)), Some(LedColours::Custom(15))]
            .map(colours_name);
    assert_eq!(
        names.each_ref().map(heapless::string::StringInner::as_str),
        ["From profile", "Default", "Four Colours", "Preset 16"]
    );
    assert_eq!(
        [0, 60, 100].map(brightness_text).each_ref().map(heapless::string::StringInner::as_str),
        ["off", "60%", "100%"]
    );
}

#[test]
fn bootsel_is_a_hold_of_start() {
    let (mut l, mut cfg) = menu();
    // Up: Maintenance (the last entry); its submenu opens on Stats
    // (2026-11-10), BOOTSEL is three lines down (after Capture, 2026-11-11).
    presses(&mut l, &mut cfg, &[keys::UP, OK, keys::DOWN, keys::DOWN, keys::DOWN, OK]);
    assert_eq!(l.menu.page, MenuPage::Bootsel { hold: Hold::Idle });
    assert!(!l.holding());
    assert_eq!(l.menu_tick(0, true), Outcome::default());
    // Other keys: nothing.
    presses(&mut l, &mut cfg, &[keys::LEFT, keys::RIGHT, keys::UP, keys::DOWN, keys::B1, SAVE, keys::L1, keys::R1]);
    assert_eq!(l.menu.page, MenuPage::Bootsel { hold: Hold::Idle });
    // Start down: the time starts at the next tick.
    presses(&mut l, &mut cfg, &[OK]);
    assert!(l.holding());
    assert_eq!(hold_progress(Hold::Pressed, BOOTSEL_HOLD_MS, 5), Some(0));
    l.menu_tick(1000, true);
    assert_eq!(l.menu.page, MenuPage::Bootsel { hold: Hold::Since(1000) });
    assert_eq!(hold_progress(Hold::Since(1000), BOOTSEL_HOLD_MS, 2000), Some(50));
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
    // Back goes back to the submenu (also while held), Home exits.
    let (mut l, mut cfg) = menu();
    presses(&mut l, &mut cfg, &[keys::UP, OK, keys::DOWN, keys::DOWN, keys::DOWN, OK, OK, BACK]);
    assert_eq!(l.menu.page, MenuPage::Maintenance { at: 3 });
    assert_eq!(l.menu_tick(10_000, true), Outcome::default());
    presses(&mut l, &mut cfg, &[OK]);
    assert_eq!(l.menu.page, MenuPage::Bootsel { hold: Hold::Idle });
    presses(&mut l, &mut cfg, &[OK]);
    assert!(press(&mut l, &mut cfg, EXIT).close);
    assert!(!l.holding());
}

/// Round 9 (owner): A (B1) confirms as Start does; B (B2), L3, R3 (and
/// the second L3) go back as Back does; the big thumb Up stays Up (some
/// models have no other Up).
#[test]
fn a_confirms_and_b_l3_r3_go_back() {
    for back in [BACK, keys::B2, keys::L3, keys::R3, keys::L3B] {
        let (mut l, mut cfg) = menu();
        open_entry(&mut l, &mut cfg, &ctx(), Entry::Theme);
        presses(&mut l, &mut cfg, &[back]);
        assert_eq!(l.menu.page, MenuPage::List, "{back:?}");
        // On the list: back to the layer the menu came from.
        presses(&mut l, &mut cfg, &[back]);
        assert_eq!(l.page, Some(Page::Keys(Which::Quick)), "{back:?}");
    }
    for ok in [OK, keys::B1] {
        let (mut l, mut cfg) = menu();
        presses(&mut l, &mut cfg, &[keys::UP; 8]);
        assert_eq!(l.menu.entry(&MODEL), Entry::Leds, "the thumb Up moves up");
        presses(&mut l, &mut cfg, &[ok]);
        assert!(matches!(l.menu.page, MenuPage::Leds { .. }), "{ok:?}");
        // The brightness row has no value list: A confirms there
        // (2026-10-28: on the effect row it opens the list).
        presses(&mut l, &mut cfg, &[keys::UP]);
        assert_eq!(press(&mut l, &mut cfg, ok), Outcome::default(), "nothing changed");
        assert_eq!(l.menu.page, MenuPage::List);
    }
    assert!(!confirms(keys::UP) && !goes_back(keys::UP));
}

/// The menu's Profiles page: every slot, the cursor on the active one;
/// confirm switches (a go key), an empty slot says so, unsaved changes
/// ask first, and the confirm key again discards.
#[test]
fn the_profiles_page() {
    let (mut l, mut cfg) = menu();
    open_entry(&mut l, &mut cfg, &ctx(), Entry::Profiles);
    assert_eq!(l.menu.page, MenuPage::Profiles { at: 0, top: 0 });
    // Up: around to P16, the window at the end.
    presses(&mut l, &mut cfg, &[keys::UP2]);
    assert_eq!(l.menu.page, MenuPage::Profiles { at: 15, top: 11 });
    // Empty: a banner, the page stays.
    let out = press(&mut l, &mut cfg, keys::B1);
    assert_eq!(out, Outcome { message: Some(Message::Empty(15)), ..Outcome::default() });
    assert!(matches!(l.menu.page, MenuPage::Profiles { .. }));
    // P4 (slot 3) holds a profile: switch and close.
    presses(&mut l, &mut cfg, &[keys::DOWN, keys::DOWN, keys::DOWN, keys::DOWN]);
    assert_eq!(l.menu.page, MenuPage::Profiles { at: 3, top: 0 });
    assert_eq!(press(&mut l, &mut cfg, OK), Outcome { switch: Some(3), close: true, ..Outcome::default() });
    // With unsaved changes: the prompt; Start again discards.
    let (mut l, mut cfg) = menu();
    cfg.edit_profile(|p| p.settings.four_way = true);
    open_entry(&mut l, &mut cfg, &ctx(), Entry::Profiles);
    presses(&mut l, &mut cfg, &[keys::DOWN, keys::DOWN, keys::DOWN, OK]);
    assert_eq!(l.page, Some(Page::Prompt { slot: 3, from_menu: true }));
    assert_eq!(press(&mut l, &mut cfg, keys::B1), Outcome { switch: Some(3), close: true, ..Outcome::default() });
    // A cancel goes back to the menu.
    let (mut l, mut cfg) = menu();
    cfg.edit_profile(|p| p.settings.four_way = true);
    open_entry(&mut l, &mut cfg, &ctx(), Entry::Profiles);
    presses(&mut l, &mut cfg, &[keys::DOWN, keys::DOWN, keys::DOWN, OK, keys::LEFT]);
    assert_eq!(l.page, Some(Page::Menu));
}

/// Input mode: another mode restarts the pad in it (picked: it becomes
/// the default); the running one becomes the default mode.
#[test]
fn the_input_mode_page() {
    let (mut l, mut cfg) = menu();
    open_entry(&mut l, &mut cfg, &ctx(), Entry::InputMode);
    assert_eq!(l.menu.page, MenuPage::InputMode { at: 3 }, "on the running one");
    presses(&mut l, &mut cfg, &[keys::DOWN]);
    let out = press(&mut l, &mut cfg, OK);
    assert_eq!(out.restart, Some(Restart { mode: Mode::Hid, picked: true }));
    assert!(!l.is_open());
    let (mut l, mut cfg) = menu();
    cfg.edit_global(|g| g.default_mode = InputMode::Switch);
    open_entry(&mut l, &mut cfg, &ctx(), Entry::InputMode);
    let out = press(&mut l, &mut cfg, OK);
    assert_eq!(out.message, Some(Message::DefaultMode(Mode::XInput)));
    assert_eq!(cfg.global.default_mode, InputMode::XInput);
}

/// SOCD and D-pad: the active profile's setting, in RAM.
#[test]
fn the_socd_and_dpad_pages() {
    let (mut l, mut cfg) = menu();
    open_entry(&mut l, &mut cfg, &ctx(), Entry::Socd);
    assert_eq!(l.menu.page, MenuPage::Socd { at: 1 }, "last wins, the factory SOCD");
    presses(&mut l, &mut cfg, &[keys::DOWN]);
    assert_eq!(press(&mut l, &mut cfg, keys::B1), changed());
    assert_eq!(cfg.profile.settings.socd, padii_core::SocdMode::UpPriority);
    open_entry(&mut l, &mut cfg, &ctx(), Entry::Dpad);
    assert_eq!(l.menu.page, MenuPage::Dpad { at: 0 });
    presses(&mut l, &mut cfg, &[keys::UP]);
    assert_eq!(press(&mut l, &mut cfg, OK), changed());
    assert_eq!(cfg.profile.settings.dpad_mode, padii_core::DpadMode::RightStick);
    assert_eq!(SOCD_MODES.map(socd_label), ["Neutral", "Last wins", "Up priority", "First wins", "Off"]);
}

/// Save: at once, from the list; the menu stays.
#[test]
fn the_save_entry() {
    let (mut l, mut cfg) = menu();
    while l.menu.entry(&MODEL) != Entry::Save {
        press(&mut l, &mut cfg, keys::DOWN);
    }
    assert_eq!(press(&mut l, &mut cfg, OK), Outcome { save: true, ..Outcome::default() });
    assert_eq!((l.page, l.menu.page), (Some(Page::Menu), MenuPage::List));
}

/// N15 (round 9): only the Theme page draws in another look; the LEDs
/// page's Left/Right never do.
#[test]
fn only_the_theme_page_previews_a_look() {
    let (mut l, mut cfg) = menu();
    open_entry(&mut l, &mut cfg, &ctx(), Entry::Leds);
    for k in [keys::RIGHT, keys::RIGHT, keys::LEFT, keys::DOWN, keys::RIGHT] {
        presses(&mut l, &mut cfg, &[k]);
        assert_eq!(preview_look(l.menu.page), None);
    }
    presses(&mut l, &mut cfg, &[BACK]);
    open_entry(&mut l, &mut cfg, &ctx(), Entry::Theme);
    presses(&mut l, &mut cfg, &[keys::RIGHT]);
    assert_eq!(preview_look(l.menu.page), Some(Look { theme: 1, inverted_bar: None, sidebar: None }));
}

/// Round 15: the Zen page. Two rows: the state now (Normal, Zen, Off;
/// around the ends, not saved) and Tap (the global `zen_tap`). Up/Down
/// pick the row, Left/Right change it; Start keeps both: the state goes
/// to core 0 in the outcome (it shows once the menu closes), the tap is
/// a global edit (the floppy); Back drops both.
#[test]
fn the_zen_page() {
    let (mut l, mut cfg) = menu();
    assert!(cfg.global.zen_tap);
    open_entry(&mut l, &mut cfg, &ctx(), Entry::Zen);
    assert_eq!(l.menu.page, MenuPage::Zen { row: ZenRow::Now, now: Calm::Normal, tap: true });
    // Right: Zen, Off, Normal, around; Left back.
    presses(&mut l, &mut cfg, &[keys::RIGHT, keys::RIGHT, keys::RIGHT, keys::LEFT]);
    assert_eq!(l.menu.page, MenuPage::Zen { row: ZenRow::Now, now: Calm::Off, tap: true });
    // Down: the tap row; Left/Right toggle it; Up: back.
    presses(&mut l, &mut cfg, &[keys::DOWN, keys::RIGHT]);
    assert_eq!(l.menu.page, MenuPage::Zen { row: ZenRow::Tap, now: Calm::Off, tap: false });
    presses(&mut l, &mut cfg, &[keys::UP]);
    assert_eq!(l.menu.page, MenuPage::Zen { row: ZenRow::Now, now: Calm::Off, tap: false });
    // Back drops both.
    presses(&mut l, &mut cfg, &[BACK]);
    assert_eq!((l.menu.page, cfg.global.zen_tap), (MenuPage::List, true));
    assert!(!cfg.unsaved());
    // The state only: no config change, the state in the outcome.
    presses(&mut l, &mut cfg, &[OK, keys::RIGHT]);
    assert_eq!(press(&mut l, &mut cfg, OK), Outcome { zen: Some(Calm::Zen), ..Outcome::default() });
    assert!(!cfg.unsaved());
    // The page opens on the state as asked (core 1 reads `zen::wanted`).
    let zen_ctx = Ctx { zen: Calm::Zen, ..ctx() };
    l.press(OK, &mut cfg, &zen_ctx);
    assert_eq!(l.menu.page, MenuPage::Zen { row: ZenRow::Now, now: Calm::Zen, tap: true });
    // Start with nothing changed: nothing.
    assert_eq!(l.press(OK, &mut cfg, &zen_ctx), Outcome::default());
    // Both: Off and the tap off, one confirm.
    l.press(OK, &mut cfg, &zen_ctx);
    for k in [keys::RIGHT, keys::DOWN, keys::LEFT] {
        l.press(k, &mut cfg, &zen_ctx);
    }
    let out = l.press(OK, &mut cfg, &zen_ctx);
    assert_eq!(out, Outcome { zen: Some(Calm::Off), changed: true, ..Outcome::default() });
    assert!(!cfg.global.zen_tap && cfg.unsaved());
    // The runtime: a Fn tap no longer cycles zen.
    assert!(!cfg.runtime(&MODEL, Mode::XInput).zen_tap);
    // The tap on again: the flash's value, nothing unsaved.
    presses(&mut l, &mut cfg, &[OK, keys::DOWN, keys::RIGHT]);
    assert_eq!(press(&mut l, &mut cfg, OK), changed());
    assert!(cfg.global.zen_tap && !cfg.unsaved());
    // Home on the page: closed, nothing kept.
    presses(&mut l, &mut cfg, &[OK, keys::RIGHT, keys::DOWN, keys::RIGHT]);
    assert_eq!(press(&mut l, &mut cfg, EXIT), close());
    assert!(cfg.global.zen_tap);
}

/// The Zen page's texts: the same values as padii-screen's (the page's
/// font is chosen from those).
#[test]
fn the_zen_page_texts() {
    assert_eq!(ZEN_STATES.map(zen_label), padii_screen::menu::ZEN_VALUES);
    assert_eq!([on_off(true), on_off(false)], padii_screen::menu::TAP_VALUES);
    assert_eq!(Entry::Zen.label(), "Zen");
}

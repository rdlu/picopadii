//! The mockup content of §6.8.1, and the comparison sheets, drawn by
//! padii-screen as the firmware draws them.

use embedded_graphics::mono_font::{MonoTextStyle, ascii::FONT_4X6};
use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::prelude::*;
use embedded_graphics::text::{Baseline, Text};
use padii_boards::haute42_cosmox::{BOARD, S16};
use padii_boards::{Model, Platform};
use padii_config::InputMode;
use padii_core::{Buttons, Dpad, DpadMode, SocdMode};
use padii_screen::icons::{
    BOLT, BOLT_BAR, BarIcon, CHIP, CHIP_BAR, DISPLAY, DISPLAY_BAR, DPAD, DPAD_BAR, MOON, MOON_BAR, PAD, PAD_BAR,
    PROFILES, PROFILES_BAR, QUICK, QUICK_BAR, RUMBLE_BAR, SAVE, SOCD, SOCD_BAR, SUN, SUN_BAR, USER, USER_BAR,
};
use padii_screen::keys::{KeyState, Pill, SHAPE_5, SHAPE_7, SHAPE_9, SHAPE_11, pill::pill_length};
use padii_screen::{
    Canvas, HEIGHT, HeldMark, History, Item, Led, Level, MAX_KEYS, MacroInputs, MainScreen, Names, Part, Presses, Row,
    Theme, Title, ValueRow, View, WIDTH, WhichKey,
};

/// The key of `model` with this board input name, as a mask bit.
fn key(screen: &MainScreen, name: &str) -> u32 {
    let model: &Model = screen.model;
    let input = screen.board.input_by_name(name).unwrap_or_else(|| panic!("no input {name}"));
    let i = model.keys.iter().position(|k| k.id == input.id).unwrap_or_else(|| panic!("no key {name}"));
    1 << i
}

/// The history of the mockup: ↓ ↘ → A, a pause, then ↓+LB still held.
/// The buttons as the host gets them, after the map.
pub fn history() -> History {
    let (a, lb, none) = (Buttons::SOUTH, Buttons::TL, Buttons::NONE);
    let down_right = Dpad(Dpad::DOWN.0 | Dpad::RIGHT.0);
    let mut h = History::default();
    for (t, d, b) in [
        (0, Dpad::DOWN, none),
        (100, down_right, none),
        (200, Dpad::RIGHT, none),
        (250, Dpad::NONE, none),
        (300, Dpad::NONE, a),
        (350, Dpad::NONE, none),
        (1500, Dpad::DOWN, lb),
    ] {
        h.update(t, d, b);
    }
    h
}

/// The history with turbo counts (round 13): B, A held as turbo for 12
/// pulses then released (`A×12`), and ↓+RB still held at 150 (`↓+RB×99+`).
pub fn turbo_history() -> History {
    let mut h = History::default();
    let mut p = Presses::NONE;
    h.update_counted(0, Dpad::NONE, Buttons::NONE, &p);
    h.update_counted(20, Dpad::NONE, Buttons::EAST, &p);
    h.update_counted(100, Dpad::NONE, Buttons::NONE, &p);
    h.update_counted(200, Dpad::NONE, Buttons::SOUTH, &p);
    p.buttons[Buttons::SOUTH.0.trailing_zeros() as usize] = 11;
    h.update_counted(1300, Dpad::NONE, Buttons::SOUTH, &p);
    h.update_counted(1320, Dpad::NONE, Buttons::NONE, &p);
    h.update_counted(1400, Dpad::DOWN, Buttons::TR, &p);
    p.buttons[Buttons::TR.0.trailing_zeros() as usize] = 149;
    h.update_counted(1500, Dpad::DOWN, Buttons::TR, &p);
    h
}

/// The macro mark (2026-11-10, design §6.8.1): B pressed and released,
/// a macro's ↓ ↘ → (released) and its A (held), and LB held with it.
pub fn macro_history() -> History {
    let mut h = History::default();
    let p = Presses::NONE;
    let (none, b, a, lb) = (Buttons::NONE, Buttons::EAST, Buttons::SOUTH, Buttons::TL);
    let down_right = Dpad(Dpad::DOWN.0 | Dpad::RIGHT.0);
    let from = |buttons, dpad| MacroInputs { buttons, dpad };
    let steps = [
        (0, Dpad::NONE, b, MacroInputs::NONE),
        (60, Dpad::NONE, none, MacroInputs::NONE),
        (300, Dpad::DOWN, none, from(none, Dpad::DOWN)),
        (360, down_right, none, from(none, down_right)),
        (420, Dpad::RIGHT, none, from(none, Dpad::RIGHT)),
        (480, Dpad::NONE, a, from(a, Dpad::NONE)),
        (600, Dpad::NONE, a | lb, from(a, Dpad::NONE)),
    ];
    for (t, d, buttons, m) in steps {
        h.update_with_macro(t, d, buttons, &p, m);
    }
    h
}

/// The history names of each platform, one band each, with the name on
/// the right: A, ↓+LB, Start, a pause, then Guide held; learn mode has
/// no map, so it names the keys B1, L1, S2, A1 (and no D-pad).
pub fn draw_names<D: Canvas>(target: &mut D, theme: Theme) -> Result<(), D::Error> {
    let label = MonoTextStyle::new(&FONT_4X6, BinaryColor::On);
    let bands = [
        ("Xbox", Names::Platform(Platform::Xbox)),
        ("Switch", Names::Platform(Platform::Switch)),
        ("PS3", Names::Platform(Platform::Ps3)),
        ("Learn", Names::Keys),
    ];
    for (i, (name, names)) in bands.into_iter().enumerate() {
        let screen = MainScreen::new(&BOARD, &S16, theme, names);
        let steps = [
            (0, Dpad::NONE, Buttons::SOUTH, "b1"),
            (100, Dpad::NONE, Buttons::NONE, ""),
            (200, Dpad::DOWN, Buttons::TL, "l1"),
            (300, Dpad::NONE, Buttons::NONE, ""),
            (400, Dpad::NONE, Buttons::START, "s2"),
            (450, Dpad::NONE, Buttons::NONE, ""),
            (1500, Dpad::NONE, Buttons::MODE, "a1"),
        ];
        let mut h = History::default();
        for (t, d, b, k) in steps {
            if names == Names::Keys {
                h.update_keys(t, Dpad::NONE, if k.is_empty() { 0 } else { key(&screen, k) });
            } else {
                h.update(t, d, b);
            }
        }
        let bottom = (i as i32 + 1) * HEIGHT / 4;
        screen.draw_history(target, &h, theme.held, bottom)?;
        let (top, _) = screen.history_band(theme.held, bottom);
        let x = WIDTH - 4 * name.len() as i32;
        Text::with_baseline(name, Point::new(x, (top + 1 + bottom) / 2), label, Baseline::Middle).draw(target)?;
    }
    Ok(())
}

/// The screen of the mockup: P1 Tekken, unsaved; Down, LB and RT pressed.
pub fn view<'a>(screen: &MainScreen, history: &'a History) -> View<'a> {
    View { pressed: key(screen, "down") | key(screen, "l1") | key(screen, "r2"), ..view_base(history) }
}

/// The macro mockup: LB pressed (the macro's key gives no button).
pub fn macro_view<'a>(screen: &MainScreen, history: &'a History) -> View<'a> {
    View { pressed: key(screen, "l1"), ..view_base(history) }
}

/// [`view`] with no key pressed.
fn view_base(history: &History) -> View<'_> {
    View {
        profile: 1,
        profile_name: "Tekken",
        unsaved: true,
        mode: "Xbox",
        pending: false,
        socd: SocdMode::LastWins,
        dpad_mode: DpadMode::Digital,
        led: Led::Level(60),
        pressed: 0,
        turbo: 0,
        history,
        host: None,
        name_ms: 0,
        bar_right: "",
    }
}

/// Turbo marks (round 12): the mockup with turbo on B1, B2, Left and
/// the thumb Up, B1 and Left pressed (a turbo key held: filled, the ring
/// dark).
pub fn turbo_view<'a>(screen: &MainScreen, history: &'a History) -> View<'a> {
    View {
        pressed: key(screen, "b1") | key(screen, "left") | key(screen, "l1"),
        turbo: key(screen, "b1") | key(screen, "b2") | key(screen, "left") | key(screen, "up"),
        ..view(screen, history)
    }
}

/// The zen screen (round 12): a long name, the mode pending or not.
pub fn zen_view<'a>(screen: &MainScreen, history: &'a History, name: &'a str, pending: bool) -> View<'a> {
    View { profile_name: name, pending, mode: if pending { "Switch" } else { "Xbox" }, ..view(screen, history) }
}

/// The four ways to mark a held entry, one history band each, with the
/// name of each on the right.
pub fn draw_held_styles<D: Canvas>(target: &mut D, screen: &MainScreen, history: &History) -> Result<(), D::Error> {
    let label = MonoTextStyle::new(&FONT_4X6, BinaryColor::On);
    for (i, held) in HeldMark::ALL.into_iter().enumerate() {
        let bottom = (i as i32 + 1) * HEIGHT / 4;
        screen.draw_history(target, history, held, bottom)?;
        let (top, _) = screen.history_band(held, bottom);
        let x = WIDTH - 4 * held.name().len() as i32;
        Text::with_baseline(held.name(), Point::new(x, (top + 1 + bottom) / 2), label, Baseline::Middle)
            .draw(target)?;
    }
    Ok(())
}

/// A demo of the four key states, for each shape size: normal, pressed,
/// turbo, turbo and pressed. Columns are states, rows are sizes.
pub fn draw_key_states<D: Canvas>(target: &mut D) -> Result<(), D::Error> {
    let label = MonoTextStyle::new(&FONT_4X6, BinaryColor::On);
    let states = [
        ("key", KeyState { pressed: false, turbo: false }),
        ("press", KeyState { pressed: true, turbo: false }),
        ("turbo", KeyState { pressed: false, turbo: true }),
        ("t+prs", KeyState { pressed: true, turbo: true }),
    ];
    for (col, (name, _)) in states.iter().enumerate() {
        Text::with_baseline(name, Point::new(24 + col as i32 * 26, 0), label, Baseline::Top).draw(target)?;
    }
    let rows = [("11", &SHAPE_11, 14), ("9", &SHAPE_9, 28), ("7", &SHAPE_7, 40), ("5", &SHAPE_5, 51)];
    for (name, shape, y) in rows {
        Text::with_baseline(name, Point::new(2, y), label, Baseline::Middle).draw(target)?;
        for (col, (_, state)) in states.iter().enumerate() {
            shape.draw(target, Point::new(34 + col as i32 * 26, y), *state)?;
        }
    }
    Ok(())
}

/// The four key states of pills (M4 part F), as [`draw_key_states`]:
/// the C16-S's pills (39 mm on 24 mm keys) at 9 px and 120 degrees, at
/// 9 px and 60 degrees, and at 7 px and 0 degrees.
pub fn draw_pill_states<D: Canvas>(target: &mut D) -> Result<(), D::Error> {
    let label = MonoTextStyle::new(&FONT_4X6, BinaryColor::On);
    let names = ["key", "press", "turbo", "t+prs"];
    let states = [(false, false), (true, false), (false, true), (true, true)];
    for (col, name) in names.iter().enumerate() {
        Text::with_baseline(name, Point::new(24 + col as i32 * 26, 0), label, Baseline::Top).draw(target)?;
    }
    for (name, width, angle, y) in [("9/120", 9, 120, 16), ("9/60", 9, 60, 34), ("7/0", 7, 0, 53)] {
        Text::with_baseline(name, Point::new(0, y), label, Baseline::Middle).draw(target)?;
        let pill = Pill::new(width, pill_length(width, 390, 240), angle).expect("a pill width");
        for (col, &(pressed, turbo)) in states.iter().enumerate() {
            pill.draw(target, Point::new(34 + col as i32 * 26, y), KeyState { pressed, turbo })?;
        }
    }
    Ok(())
}

/// Any model's main screen (`--model`): `v` 0 with no key pressed, 1
/// with every other key pressed and every third with turbo (all four
/// states show).
pub fn model_view<'a>(screen: &MainScreen, history: &'a History, v: usize) -> View<'a> {
    let n = screen.model.keys.len().min(MAX_KEYS);
    let every = |step: usize| (0..n).step_by(step).fold(0u32, |m, i| m | 1 << i);
    let (pressed, turbo) = if v == 0 { (0, 0) } else { (every(2), every(3)) };
    View { pressed, turbo, ..view_base(history) }
}

/// The quick settings layer's keys page (the labels of pad-rp's
/// `layer.rs` with the factory quick functions; its host tests check
/// them).
pub const KEYS_PAGE: [(&str, &str); 14] = [
    ("b1", "Col-"),
    ("b2", "Col+"),
    ("r2", "Bri-"),
    ("l2", "Bri+"),
    ("up2", "Mode"),
    ("left", "SOCD"),
    ("down", "Dpad"),
    ("right", "LED"),
    ("up", "Efx"),
    ("r3", "ZEN"),
    ("a2", "Save"),
    ("a1", "Exit"),
    ("s1", "Back"),
    ("s2", "Menu"),
];

/// The input mode picker in Xbox mode, with a pending mode ("apply now").
pub const PICKER_PAGE: [(&str, &str); 7] =
    [("b1", "Switch"), ("b2", "Xbox"), ("b3", "HID"), ("r2", "Kbd"), ("up2", "Now"), ("s1", "Back"), ("a1", "Exit")];

/// The profiles layer (round 9): P1–P11 and P13–P16 on the 15 keys that
/// are not the fixed four, Fn or Up, in pad-rp's `PROFILE_KEYS` order;
/// "List" on Up (2026-11-11: P12 is on the Profiles page only); P1
/// active.
pub const PROFILES_PAGE: [(&str, &str); 20] = [
    ("b3", "P1"),
    ("b4", "P2"),
    ("r1", "P3"),
    ("l1", "P4"),
    ("b1", "P5"),
    ("b2", "P6"),
    ("r2", "P7"),
    ("l2", "P8"),
    ("left", "P9"),
    ("down", "P10"),
    ("right", "P11"),
    ("up", "List"),
    ("l3", "P13"),
    ("r3", "P14"),
    ("up2", "P15"),
    ("l3b", "P16"),
    ("a2", "Save"),
    ("a1", "Exit"),
    ("s1", "Back"),
    ("s2", "Menu"),
];

/// The empty slots of the profiles preview (drawn dim): all but P1, P2,
/// P3 and P9.
pub const EMPTY_SLOTS: [&str; 11] = ["l1", "b1", "b2", "r2", "l2", "down", "right", "l3", "r3", "up2", "l3b"];

/// The variant layer (2026-11-11): four favourites, the two recent
/// variants, the Variant page's key, the fixed keys. The active one is
/// marked.
pub const VARIANT_PAGE: [(&str, &str); 11] = [
    ("b3", "Scorp"),
    ("b4", "SubZ"),
    ("r1", "Kitana"),
    ("l1", "Liu"),
    ("r2", "Jax"),
    ("l2", "Sonya"),
    ("up", "List"),
    ("a2", "Save"),
    ("a1", "Exit"),
    ("s1", "Back"),
    ("s2", "Menu"),
];

/// The variant layer's keys that hold a variant.
const VARIANT_KEYS: [&str; 8] = ["b1", "b2", "b3", "b4", "r1", "l1", "r2", "l2"];

/// The variant layer: the short names in boxes placed for the longest
/// name, as pad-rp's screen.rs draws it.
pub fn draw_variant_layer<D: Canvas>(target: &mut D, model: &'static Model, theme: Theme) -> Result<(), D::Error> {
    let (l, mask, _) = labels(model, &VARIANT_PAGE, &["b4"], &[]);
    let probe = labels(model, &VARIANT_KEYS.map(|k| (k, "x")), &[], &[]).0;
    let probe_keys =
        probe.iter().enumerate().filter(|(i, t)| !t.is_empty() && !l[*i].is_empty()).fold(0, |m, (i, _)| m | 1 << i);
    let wk = padii_screen::variant_layer(model, &theme, &l, probe_keys, Some(&USER_BAR), "Variants")
        .expect("the layer fits (padii-screen's tests)");
    wk.draw(target, &theme, Some(&USER_BAR), "Variants", false, &l, mask, 0)
}

/// The Variant page: a cast of 24, the cursor on the active one.
pub fn draw_variant_page<D: Canvas>(target: &mut D, theme: Theme) -> Result<(), D::Error> {
    let row = |name, favourite, active| padii_screen::VariantRow { name, favourite, active };
    let rows = [
        row("Liu Kang", true, false),
        row("Sub-Zero", true, true),
        row("Ultimate Scorpion 12", false, false),
        row("Kitana", true, false),
        row("Jax", false, false),
    ];
    let title = Title::new(Some(&USER_BAR), "Variants", false);
    let fits = padii_screen::draw_variant_page(target, &theme, title, &rows, 24, 4, 3)?;
    assert!(fits, "{}: the Variant page does not fit", theme.id);
    Ok(())
}

/// Labels by key name on `model`, and the masks of the `marked` and
/// the `dim` keys.
fn labels(
    model: &Model,
    named: &[(&str, &'static str)],
    marked: &[&str],
    dim: &[&str],
) -> ([&'static str; MAX_KEYS], u32, u32) {
    let mut l = [""; MAX_KEYS];
    let (mut mask, mut dimmed) = (0, 0);
    for (name, text) in named {
        let input = BOARD.input_by_name(name).unwrap_or_else(|| panic!("no input {name}"));
        if let Some(i) = model.keys.iter().position(|k| k.id == input.id) {
            l[i] = text;
            if marked.contains(name) {
                mask |= 1 << i;
            }
            if dim.contains(name) {
                dimmed |= 1 << i;
            }
        }
    }
    (l, mask, dimmed)
}

/// A which-key page under its title bar (and the note "to be defined"
/// when given); returns the names of the bar's and the labels' fonts.
pub fn draw_which_key<D: Canvas>(
    target: &mut D,
    model: &'static Model,
    theme: Theme,
    page: &[(&str, &'static str)],
    marked: &[&str],
    title: &str,
    note: Option<&str>,
) -> Result<(&'static str, &'static str), D::Error> {
    let dim: &[&str] = if title == "Profiles" { &EMPTY_SLOTS } else { &[] };
    let (l, mask, dim) = labels(model, page, marked, dim);
    // The layer's icon left of the title, as pad-rp's screen.rs picks it.
    let lead: &BarIcon = match title {
        "Profiles" => &PROFILES_BAR,
        "Variants" => &USER_BAR,
        _ => &QUICK_BAR,
    };
    let wk = WhichKey::new(model, &theme, &l, Some(lead), title).expect("the page fits (padii-screen's tests)");
    wk.draw(target, &theme, Some(lead), title, true, &l, mask, dim)?;
    if let Some(n) = note {
        assert!(wk.draw_note(target, n)?, "{}: the note does not fit", theme.id);
    }
    Ok((wk.bar.name, wk.font.name))
}

/// The main screen with a message banner over it (an adjust key: the
/// layer stays open under it in the firmware).
pub fn draw_banner<D: Canvas>(target: &mut D, screen: &MainScreen, history: &History) -> Result<(), D::Error> {
    screen.draw(target, &view(screen, history))?;
    padii_screen::draw_banner(target, &screen.theme, "SOCD", "last wins")?;
    Ok(())
}

/// The main screen with the brightness banner at 15 %: the dim warning
/// before the value (owner, 2026-10-29).
pub fn draw_banner_dim<D: Canvas>(target: &mut D, screen: &MainScreen, history: &History) -> Result<(), D::Error> {
    screen.draw(target, &view(screen, history))?;
    let warn = Some(&padii_screen::icons::WARN_BAR);
    padii_screen::draw_banner_marked(target, &screen.theme, "LED brightness", "15%", warn)?;
    Ok(())
}

/// The prompt of a profile switch with unsaved changes.
pub fn draw_prompt<D: Canvas>(target: &mut D, theme: Theme) -> Result<(), D::Error> {
    padii_screen::draw_text_page(target, &theme, &["Unsaved changes", "A2: save", "P3 again: discard"])?;
    Ok(())
}

/// The menu's list (M2 part G), the entry at `cursor` selected; the
/// values as pad-rp's screen shows them. `layers`: the list of a model
/// with no Fn key (the layers first; it scrolls from `top`).
pub fn draw_menu<D: Canvas>(
    target: &mut D,
    theme: Theme,
    cursor: usize,
    top: usize,
    unsaved: bool,
    layers: bool,
) -> Result<(), D::Error> {
    let items = menu_items(theme, layers, false);
    let fits = padii_screen::draw_menu_list(target, &theme, "Menu", unsaved, &items, cursor, top)?;
    assert!(fits, "{}: the menu list does not fit", theme.id);
    Ok(())
}

/// The list of a build with the host port (2026-11-08): the Controller
/// entry after Rumble, the cursor on it.
pub fn draw_menu_controller<D: Canvas>(target: &mut D, theme: Theme) -> Result<(), D::Error> {
    let items = menu_items(theme, false, true);
    let fits = padii_screen::draw_menu_list(target, &theme, "Menu", false, &items, 7, 4)?;
    assert!(fits, "{}: the menu list does not fit", theme.id);
    Ok(())
}

/// The menu's lines: the layers on a model with no Fn key, the Controller
/// entry in a build with the host port.
fn menu_items(theme: Theme, layers: bool, controller: bool) -> Vec<Item<'static>> {
    let mut items = Vec::new();
    if layers {
        items.extend([
            Item { icon: &QUICK, label: "Quick settings", value: "" },
            Item { icon: &USER, label: "Variants", value: "" },
        ]);
    }
    // Round 9: everything the quick settings layer has, too.
    items.extend([
        Item { icon: &PROFILES, label: "Profiles", value: "P1" },
        Item { icon: &PAD, label: "Input mode", value: "Xbox" },
        Item { icon: &SOCD, label: "SOCD", value: "Last wins" },
        Item { icon: &DPAD, label: "D-pad", value: "D-pad" },
        Item { icon: &BOLT, label: "Turbo", value: "10/s" },
        Item { icon: &SUN, label: "LEDs", value: "60%" },
        Item { icon: &padii_screen::icons::RUMBLE, label: "Rumble", value: "Blink off" },
    ]);
    if controller {
        items.push(Item { icon: &padii_screen::icons::PAD_LINK, label: "Controller", value: "Relay" });
    }
    items.extend([
        Item { icon: &MOON, label: "Zen", value: "Normal" },
        Item { icon: &DISPLAY, label: "Theme", value: theme.short },
        Item { icon: &PAD, label: "Default mode", value: "Xbox" },
        Item { icon: &SAVE, label: "Save", value: "" },
        Item { icon: &padii_screen::icons::WRENCH, label: "Maintenance", value: "" },
    ]);
    items
}

/// The Theme page (round 11): the page in `theme` (the chosen theme with
/// the chosen bar and sidebar style), the row `selected` framed, the
/// Bar and Sidebar values by index (`padii_screen::menu::BAR_VALUES`).
pub fn draw_menu_theme<D: Canvas>(
    target: &mut D,
    theme: Theme,
    selected: usize,
    bar: usize,
    sidebar: usize,
) -> Result<(), D::Error> {
    let keep = [Part::Text("Start keep "), Part::Dot, Part::Text(" Back")];
    let fits =
        padii_screen::draw_theme_page(target, &theme, title(&DISPLAY_BAR, "Theme"), selected, bar, sidebar, &keep)?;
    assert!(fits, "{}: the Theme page does not fit", theme.id);
    Ok(())
}

/// The default mode list in the menu order (owner, 2026-10-30): Xbox
/// running (`now`), HID the saved default (checked), the cursor on
/// Keyboard.
pub fn draw_menu_mode<D: Canvas>(target: &mut D, theme: Theme) -> Result<(), D::Error> {
    let rows = InputMode::MENU_ORDER.map(|m| Row {
        text: m.name(),
        font: None,
        tag: if m == InputMode::XInput { "now" } else { "" },
        checked: m == InputMode::Hid,
    });
    let note = [Part::Text("applies at next plug-in")];
    let fits = padii_screen::draw_list_page(target, &theme, title(&PAD_BAR, "Default mode"), &rows, 5, 1, &note)?;
    assert!(fits, "{}: the mode list does not fit", theme.id);
    Ok(())
}

/// The LEDs entry: the effect, colours or brightness row selected; `dim`:
/// the brightness at 15 %, with the dim warning (owner, 2026-10-29).
pub fn draw_menu_leds<D: Canvas>(target: &mut D, theme: Theme, selected: usize, dim: bool) -> Result<(), D::Error> {
    let keep = [Part::Text("Start keep "), Part::Dot, Part::Text(" Back")];
    let effects = ["From profile", "Pressed", "Static", "Rainbow", "Chase", "Ripple"];
    let colours = ["From profile", "Default", "Four Colours", "Clear Purple", "Lavender"];
    let rows = [
        padii_screen::ValueRow { label: padii_screen::menu::EFFECT, value: "Ripple", choices: &effects },
        padii_screen::ValueRow { label: padii_screen::menu::COLOURS, value: "Lavender", choices: &colours },
    ];
    let level = if dim { Level::brightness("15%", 2, true) } else { Level::brightness("60%", 6, false) };
    let fits = padii_screen::draw_level_page(target, &theme, title(&SUN_BAR, "LEDs"), selected, &rows, &level, &keep)?;
    assert!(fits, "{}: the LEDs page does not fit", theme.id);
    Ok(())
}

/// pad-rp's rumble effect names (`menu::effect_names`, 2026-10-29).
const RUMBLE_EFFECTS: [&str; 13] = [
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
    "Glacier melt",
];

/// pad-rp's Colour row texts (`menu::colour_names`, `COLOUR_TEXTS`).
const RUMBLE_COLOURS: [&str; 16] = [
    "Default", "None", "Custom", "Teal", "White", "Red", "Orange", "Yellow", "Green", "Cyan", "Blue", "Indigo",
    "Purple", "Pink", "Unknown", "-",
];

/// The Rumble entry (owner, 2026-10-29): the effect, the colour or the
/// speed row selected; `xinput`: the bottom line of XInput (else the
/// note of a mode with no rumble). Lightning in red.
pub fn draw_menu_rumble<D: Canvas>(
    target: &mut D,
    theme: Theme,
    selected: usize,
    xinput: bool,
) -> Result<(), D::Error> {
    let keep = [Part::Text("Start keep "), Part::Dot, Part::Text(" Back")];
    let note = [Part::Text("Mode has no rumble")];
    let rows = [
        padii_screen::ValueRow { label: padii_screen::menu::EFFECT, value: "Lightning", choices: &RUMBLE_EFFECTS },
        padii_screen::ValueRow { label: padii_screen::menu::COLOUR, value: "Red", choices: &RUMBLE_COLOURS },
    ];
    let footer: &[Part] = if xinput { &keep } else { &note };
    let level = Level::speed("50", 5);
    let fits =
        padii_screen::draw_level_page(target, &theme, title(&RUMBLE_BAR, "Rumble"), selected, &rows, &level, footer)?;
    assert!(fits, "{}: the Rumble page does not fit", theme.id);
    Ok(())
}

/// The value lists (owner, 2026-10-28): what A (B1) opens on the LEDs'
/// effect and colours rows and on the Theme page's theme row.
#[derive(Clone, Copy, Debug)]
pub enum ValueList {
    /// Pressed checked, the cursor on Rainbow.
    Effects,
    /// Default checked, the cursor on Glacier (scrolled).
    Colours,
    /// The theme checked (the list draws in it), the cursor one line
    /// on; each name in its theme's bar font.
    Themes,
    /// The rumble effects (owner, 2026-10-29): Blink checked, the
    /// cursor on Lightning (scrolled).
    RumbleEffects,
}

/// A value list, as pad-rp's screen draws it.
pub fn draw_menu_value_list<D: Canvas>(target: &mut D, theme: Theme, list: ValueList) -> Result<(), D::Error> {
    // pad-rp's `effect_choices` and `colour_choices` from "From profile".
    let effects = ["From profile", "Pressed", "Static", "Rainbow", "Chase", "Ripple"];
    let colours = [
        "From profile",
        "Default",
        "Four Colours",
        "Symbols",
        "Lavender",
        "Grape",
        "Clear Purple",
        "Glacier",
        "Clear Pink",
        "Dot Matrix",
        "Brick",
        "Primary",
        "Big Green",
        "Indigo",
        "Jewels",
        "Arcade Four",
        "Red Trio",
        "Violet Six",
        "Pastels",
    ];
    let themes = padii_screen::themes::THEMES;
    let here = themes.iter().position(|t| t.id == theme.id).unwrap_or(0);
    // The theme list: the cursor one line on from the theme (the last
    // one: one line back), the window as pad-rp's menu keeps it.
    let next = if here + 1 < themes.len() { here + 1 } else { here.saturating_sub(1) };
    let visible = padii_screen::menu::PREVIEW_VISIBLE;
    let open_top = here.saturating_sub(visible - 1).min(themes.len().saturating_sub(visible));
    let next_top = if next < open_top {
        next
    } else if next >= open_top + visible {
        next + 1 - visible
    } else {
        open_top
    };
    let plain = |names: &[&'static str], before: usize| -> Vec<Row<'static>> {
        names.iter().enumerate().map(|(i, text)| Row { text, font: None, tag: "", checked: i == before }).collect()
    };

    let (icon, text, rows, cursor, top): (_, _, Vec<Row>, _, _) = match list {
        ValueList::RumbleEffects => {
            let rows = RUMBLE_EFFECTS
                .iter()
                .enumerate()
                .map(|(i, text)| Row { text, font: None, tag: "", checked: i == 3 })
                .collect();
            (&RUMBLE_BAR, padii_screen::menu::EFFECT, rows, 10, 6)
        }
        ValueList::Effects => (&SUN_BAR, padii_screen::menu::EFFECT, plain(&effects, 1), 3, 0),
        ValueList::Colours => (&SUN_BAR, padii_screen::menu::COLOURS, plain(&colours, 1), 7, 3),
        // Each name in its theme's bar font; the list around them in the
        // theme from before (owner, 2026-10-28).
        ValueList::Themes => {
            let rows = themes
                .iter()
                .enumerate()
                .map(|(i, t)| Row { text: t.short, font: Some(t.bar), tag: "", checked: i == here })
                .collect();
            (&DISPLAY_BAR, "Theme", rows, next, next_top)
        }
    };
    let fits = padii_screen::draw_list_page(target, &theme, title(icon, text), &rows, cursor, top, &[])?;
    assert!(fits, "{}: the {list:?} list does not fit", theme.id);
    Ok(())
}

/// The menu's Profiles page (round 9): every slot with its name, the
/// empty ones tagged, P1 active, the cursor on P3.
pub fn draw_menu_profiles<D: Canvas>(target: &mut D, theme: Theme) -> Result<(), D::Error> {
    let names = ["Default", "Tekken", "SF6"];
    let texts: Vec<String> = (0..16)
        .map(|i| match names.get(i) {
            Some(n) => format!("P{} {n}", i + 1),
            None => format!("P{}", i + 1),
        })
        .collect();
    let rows: Vec<Row> = texts
        .iter()
        .enumerate()
        .map(|(i, t)| Row { text: t, font: None, tag: if i < 3 { "" } else { "empty" }, checked: i == 0 })
        .collect();
    let fits = padii_screen::draw_list_page(target, &theme, title(&PROFILES_BAR, "Profiles"), &rows, 2, 0, &[])?;
    assert!(fits, "{}: the profiles page does not fit", theme.id);
    Ok(())
}

/// The menu's SOCD page: last wins checked, the cursor on up priority.
pub fn draw_menu_socd<D: Canvas>(target: &mut D, theme: Theme) -> Result<(), D::Error> {
    let names = ["Neutral", "Last wins", "Up priority", "First wins", "Off"];
    let rows: Vec<Row> =
        names.iter().enumerate().map(|(i, t)| Row { text: t, font: None, tag: "", checked: i == 1 }).collect();
    let fits = padii_screen::draw_list_page(target, &theme, title(&SOCD_BAR, "SOCD"), &rows, 2, 0, &[])?;
    assert!(fits, "{}: the SOCD page does not fit", theme.id);
    Ok(())
}

/// The menu's D-pad page: D-pad checked, the cursor on Left stick.
pub fn draw_menu_dpad<D: Canvas>(target: &mut D, theme: Theme) -> Result<(), D::Error> {
    let names = ["D-pad", "Left stick", "Right stick"];
    let rows: Vec<Row> =
        names.iter().enumerate().map(|(i, t)| Row { text: t, font: None, tag: "", checked: i == 0 }).collect();
    let fits = padii_screen::draw_list_page(target, &theme, title(&DPAD_BAR, "D-pad"), &rows, 1, 0, &[])?;
    assert!(fits, "{}: the D-pad page does not fit", theme.id);
    Ok(())
}

/// The menu's Input mode page in the menu order (owner, 2026-10-30):
/// Xbox running, the cursor on Switch, the HORI mode (the list scrolled
/// by two lines; Switch 2 Pro, the longest name, shows).
pub fn draw_menu_input<D: Canvas>(target: &mut D, theme: Theme) -> Result<(), D::Error> {
    let rows = InputMode::MENU_ORDER.map(|m| Row {
        text: m.name(),
        font: None,
        tag: if m == InputMode::XInput { "now" } else { "" },
        checked: false,
    });
    let note = [Part::Text("restarts the pad")];
    let fits = padii_screen::draw_list_page(target, &theme, title(&PAD_BAR, "Input mode"), &rows, 6, 2, &note)?;
    assert!(fits, "{}: the input mode page does not fit", theme.id);
    Ok(())
}

/// The modes of the Stats page's font (as the firmware's `ABOUT_MODES`):
/// the menu order, then learn mode.
const ABOUT_MODES: [&str; InputMode::MENU_ORDER.len() + 1] = {
    let mut out = [InputMode::Learn.name(); InputMode::MENU_ORDER.len() + 1];
    let mut i = 0;
    while i < InputMode::MENU_ORDER.len() {
        out[i] = InputMode::MENU_ORDER[i].name();
        i += 1;
    }
    out
};

/// The Stats page (owner, 2026-11-10; the About page's top before) with
/// the values of a pad: a default name, Xbox, 1 h 2 min up.
pub fn stats_page() -> padii_screen::AboutPage<'static> {
    padii_screen::AboutPage::Stats(&padii_screen::Stats {
        firmware: "picopadii",
        version: "2026.44.0",
        build: "ff88db4a1b2c+",
        name: "Haute42 COSMOX S16 9AB9",
        model: "Haute42 COSMOX S16",
        chip: "RP2040",
        uid: "e6614103e7452d2f",
        // The memory rows (2026-11-13): the RP2040's default build of
        // 2026-11-13 (`arm-none-eabi-size`, tools/ram-text.py), two
        // variants, one profile with images, a saved capture.
        program: "541/1760 KB",
        variants: "1.2/120 KB",
        capture: "4.8/32 KB",
        images: "2.4/64 KB",
        // padii-store's worst case of the schema (its budget test).
        storage: "31.2/56 KB",
        ram: "205/256 KB",
        stack0: "20.1/51 KB",
        stack1: "23.6/32 KB",
        mode: "Xbox",
        modes: &ABOUT_MODES,
        usb: true,
        channel: "2.0",
        uptime: "1:02:03",
        // Three sleeps: two ended by the host, one by Home's signal.
        sleep: "3/2",
        wakeup: "On 3",
        home: "1/0",
        signal: "1/0",
        reset: "1",
        config: "1/0",
        init: "0",
    })
}

/// The Credits page (owner, 2026-11-10; the About page's end before)
/// with the firmware's libraries and thanks.
pub fn credits_page() -> padii_screen::AboutPage<'static> {
    padii_screen::AboutPage::Credits(&padii_screen::Credits {
        code: &crate::about::CODE,
        thanks: &crate::about::THANKS,
    })
}

/// The Stats page from the row of heading `group` (0 Firmware, the top;
/// 1 Device; 2 Memory; 3 Now); past the last heading, the last window.
pub fn draw_menu_stats<D: Canvas>(target: &mut D, theme: Theme, group: usize) -> Result<(), D::Error> {
    draw_about(target, theme, &stats_page(), "Stats", group)
}

/// The Credits page from the row of heading `group` (0 Fonts, the top;
/// 1 Code; 2 Thanks); past the last heading, the last window.
pub fn draw_menu_credits<D: Canvas>(target: &mut D, theme: Theme, group: usize) -> Result<(), D::Error> {
    draw_about(target, theme, &credits_page(), "Credits", group)
}

fn draw_about<D: Canvas>(
    target: &mut D,
    theme: Theme,
    page: &padii_screen::AboutPage,
    name: &'static str,
    group: usize,
) -> Result<(), D::Error> {
    use padii_screen::menu::about::{about_layout, for_each_row};
    let font = about_layout(&theme, page).font;
    let mut headings = Vec::new();
    let mut n = 0;
    for_each_row(font, page, |r| {
        if r.heading {
            headings.push(n);
        }
        n += 1;
    });
    let top = headings.get(group).copied().unwrap_or(usize::MAX);
    let shown = padii_screen::draw_about_page(target, &theme, title(&padii_screen::icons::INFO_BAR, name), page, top)?;
    assert!(shown.fits, "{}: the {name} page does not fit", theme.id);
    Ok(())
}

/// The crash page (design §6.8.7): a stall of core 1 with the longest
/// message, or a hard fault.
pub fn draw_crash<D: Canvas>(target: &mut D, theme: Theme, hard_fault: bool) -> Result<(), D::Error> {
    use core::fmt::Write as _;
    use padii_core::crash::{Kind, Record};
    let r = if hard_fault {
        let mut r = Record::new(Kind::HardFault, 1, 0x1000_4D2C, 0x1000_4C91, 754_312);
        let _ = r.write_str("HardFault");
        r
    } else {
        let mut r = Record::new(Kind::Panic, 2, 0, 0, 1_843_207);
        let _ =
            r.write_str("src/watch.rs:127: c1 stall beat b=91412 o=0b000703 l=00000002 c=00000105 e=00000004 s=29184");
        r
    };
    let shown = padii_screen::draw_crash_page(target, &theme, &r)?;
    assert!(shown.fits, "{}: the crash page does not fit", theme.id);
    Ok(())
}

/// The Maintenance submenu (owner, 2026-11-05), `cursor` on its line
/// (0 Stats, 1 Credits, 2 BOOTSEL, 3 Factory reset; owner, 2026-11-10):
/// pad-rp's `menu::MAINTENANCE`.
pub fn draw_menu_maintenance<D: Canvas>(target: &mut D, theme: Theme, cursor: usize) -> Result<(), D::Error> {
    let items = [
        Item { icon: &padii_screen::icons::INFO, label: "Stats", value: "" },
        Item { icon: &padii_screen::icons::INFO, label: "Credits", value: "" },
        Item { icon: &CHIP, label: "BOOTSEL", value: "" },
        Item { icon: &padii_screen::icons::WARN, label: "Factory reset", value: "" },
    ];
    let t = title(&padii_screen::icons::WRENCH_BAR, "Maintenance");
    let fits = padii_screen::draw_titled_menu_list(target, &theme, t, &items, cursor, 0)?;
    assert!(fits, "{}: the Maintenance submenu does not fit", theme.id);
    Ok(())
}

/// The BOOTSEL confirmation, Start held for half the time.
pub fn draw_menu_bootsel<D: Canvas>(target: &mut D, theme: Theme) -> Result<(), D::Error> {
    let back = [Part::Text("Back to leave")];
    let fits =
        padii_screen::draw_hold_page(target, &theme, title(&CHIP_BAR, "BOOTSEL"), "Hold Start 2 s", Some(50), &back)?;
    assert!(fits, "{}: the BOOTSEL page does not fit", theme.id);
    Ok(())
}

/// The factory reset's confirmation (owner, 2026-11-05), Start held for
/// half the time. The footer as the firmware's (`pad-rp/src/screen.rs`).
pub fn draw_menu_factory_reset<D: Canvas>(target: &mut D, theme: Theme) -> Result<(), D::Error> {
    let footer = [Part::Text("Hold Start 5 s "), Part::Dot, Part::Text(" Back")];
    let t = title(&padii_screen::icons::WARN_BAR, "Factory reset");
    let lines = &padii_screen::menu::RESET_LINES;
    let fits = padii_screen::draw_warning_hold_page(target, &theme, t, lines, Some(50), &footer)?;
    assert!(fits, "{}: the factory reset page does not fit", theme.id);
    Ok(())
}

/// The menu's Turbo page (round 13; round 15: the menu hold too): the
/// rate at 10/s, the hold at 3.0 s, `selected` framed (0 the rate, 1
/// the hold). The choices as pad-rp's `menu::RATE_TEXTS` and
/// `menu::HOLD_TEXTS`.
pub fn draw_menu_turbo<D: Canvas>(target: &mut D, theme: Theme, selected: usize) -> Result<(), D::Error> {
    let keep = [Part::Text("Start keep "), Part::Dot, Part::Text(" Back")];
    let rates: Vec<String> = (2..=30).map(|r| format!("{r}/s")).collect();
    let holds: Vec<String> = (1..=20).map(|n| format!("{}.{} s", n / 2, n % 2 * 5)).collect();
    let rates: Vec<&str> = rates.iter().map(String::as_str).collect();
    let holds: Vec<&str> = holds.iter().map(String::as_str).collect();
    let rows = [
        ValueRow { label: padii_screen::menu::RATE, value: "10/s", choices: &rates },
        ValueRow { label: padii_screen::menu::HOLD, value: "3.0 s", choices: &holds },
    ];
    let fits = padii_screen::draw_value_page(target, &theme, title(&BOLT_BAR, "Turbo"), &rows, selected, &keep)?;
    assert!(fits, "{}: the Turbo page does not fit", theme.id);
    Ok(())
}

/// The menu's Zen page (round 15): the state now Zen, the tap on,
/// `selected` framed (0 the state, 1 the tap).
pub fn draw_menu_zen<D: Canvas>(target: &mut D, theme: Theme, selected: usize) -> Result<(), D::Error> {
    use padii_screen::menu::{NOW, TAP, TAP_VALUES, ZEN_VALUES};
    let keep = [Part::Text("Start keep "), Part::Dot, Part::Text(" Back")];
    let rows = [
        ValueRow { label: NOW, value: "Zen", choices: &ZEN_VALUES },
        ValueRow { label: TAP, value: "On", choices: &TAP_VALUES },
    ];
    let fits = padii_screen::draw_value_page(target, &theme, title(&MOON_BAR, "Zen"), &rows, selected, &keep)?;
    assert!(fits, "{}: the Zen page does not fit", theme.id);
    Ok(())
}

/// A menu page's title with its icon (round 13), unsaved: the floppy
/// shows how the icons line up.
fn title(icon: &'static BarIcon, text: &'static str) -> Title<'static> {
    Title::new(Some(icon), text, true)
}

/// The status marks: the main screen with unsaved changes and a pending
/// mode.
pub fn status_view<'a>(screen: &MainScreen, history: &'a History) -> View<'a> {
    View { unsaved: true, pending: true, ..view(screen, history) }
}

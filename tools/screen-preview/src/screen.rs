//! The mockup content of §6.8.1, and the comparison sheets, drawn by
//! pad-screen as the firmware draws them.

use embedded_graphics::mono_font::{MonoTextStyle, ascii::FONT_4X6};
use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::prelude::*;
use embedded_graphics::text::{Baseline, Text};
use pad_boards::haute42_cosmox::{BOARD, S16};
use pad_boards::{Model, Platform};
use pad_core::{Buttons, Dpad, DpadMode, SocdMode};
use pad_screen::icons::{CHIP, DISPLAY, PAD, SUN};
use pad_screen::keys::{KeyState, SHAPE_5, SHAPE_7, SHAPE_9, SHAPE_11};
use pad_screen::menu::{LEFT, RIGHT, UP_DOWN};
use pad_screen::{
    HEIGHT, HeldMark, History, Item, Led, MAX_KEYS, MainScreen, Names, Part, Theme, View, WIDTH, WhichKey,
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

/// The history names of each platform, one band each, with the name on
/// the right: A, ↓+LB, Start, a pause, then Guide held; learn mode has
/// no map, so it names the keys B1, L1, S2, A1 (and no D-pad).
pub fn draw_names<D: DrawTarget<Color = BinaryColor>>(target: &mut D, theme: Theme) -> Result<(), D::Error> {
    let label = MonoTextStyle::new(&FONT_4X6, BinaryColor::On);
    let bands = [
        ("Xbox", Names::Platform(Platform::Xbox)),
        ("Switch", Names::Platform(Platform::Switch)),
        ("PS", Names::Platform(Platform::Ps)),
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
    View {
        profile: 1,
        profile_name: "Tekken",
        unsaved: true,
        mode: "XInput",
        pending: false,
        socd: SocdMode::LastWins,
        dpad_mode: DpadMode::Digital,
        led: Led::Level(60),
        pressed: key(screen, "down") | key(screen, "l1") | key(screen, "r2"),
        turbo: 0,
        history,
    }
}

/// The four ways to mark a held entry, one history band each, with the
/// name of each on the right.
pub fn draw_held_styles<D: DrawTarget<Color = BinaryColor>>(
    target: &mut D,
    screen: &MainScreen,
    history: &History,
) -> Result<(), D::Error> {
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
pub fn draw_key_states<D: DrawTarget<Color = BinaryColor>>(target: &mut D) -> Result<(), D::Error> {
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

/// The system layer's keys page (the labels of pad-rp's `layer.rs` with
/// the factory quick functions; its host tests check them), profile 1
/// active.
pub const KEYS_PAGE: [(&str, &str); 17] = [
    ("b3", "P1"),
    ("b4", "P2"),
    ("r1", "P3"),
    ("l1", "P4"),
    ("b1", "Col-"),
    ("b2", "Col+"),
    ("r2", "Bri-"),
    ("l2", "Bri+"),
    ("up2", "Mode"),
    ("left", "SOCD"),
    ("down", "Dpad"),
    ("right", "LED"),
    ("up", "Efx"),
    ("a2", "Save"),
    ("a1", "Menu"),
    ("s1", "Back"),
    ("s2", "Exit"),
];

/// The input mode picker in XInput, with a pending mode ("apply now").
pub const PICKER_PAGE: [(&str, &str); 7] =
    [("b1", "Switch"), ("b2", "XInput"), ("b3", "HID"), ("r2", "Kbd"), ("up2", "Now"), ("s1", "Back"), ("s2", "Exit")];

/// Labels by key name on `model`, and the mask of the `marked` keys.
fn labels(model: &Model, named: &[(&str, &'static str)], marked: &[&str]) -> ([&'static str; MAX_KEYS], u32) {
    let mut l = [""; MAX_KEYS];
    let mut mask = 0;
    for (name, text) in named {
        let input = BOARD.input_by_name(name).unwrap_or_else(|| panic!("no input {name}"));
        if let Some(i) = model.keys.iter().position(|k| k.id == input.id) {
            l[i] = text;
            if marked.contains(name) {
                mask |= 1 << i;
            }
        }
    }
    (l, mask)
}

/// A which-key page; returns the name of the font it used.
pub fn draw_which_key<D: DrawTarget<Color = BinaryColor>>(
    target: &mut D,
    model: &'static Model,
    theme: Theme,
    page: &[(&str, &'static str)],
    marked: &[&str],
) -> Result<&'static str, D::Error> {
    let (l, mask) = labels(model, page, marked);
    let wk = WhichKey::new(model, &theme, &l).expect("the page fits (pad-screen's tests)");
    wk.draw(target, &l, mask)?;
    Ok(wk.font.name)
}

/// The main screen with a message banner over it (a cycle key, and the
/// layer closed after it).
pub fn draw_banner<D: DrawTarget<Color = BinaryColor>>(
    target: &mut D,
    screen: &MainScreen,
    history: &History,
) -> Result<(), D::Error> {
    screen.draw(target, &view(screen, history))?;
    pad_screen::draw_banner(target, &screen.theme, "SOCD", "last wins")?;
    Ok(())
}

/// The prompt of a profile switch with unsaved changes.
pub fn draw_prompt<D: DrawTarget<Color = BinaryColor>>(target: &mut D, theme: Theme) -> Result<(), D::Error> {
    pad_screen::draw_text_page(target, &theme, &["Unsaved changes", "A2: save", "P3 again: discard"])?;
    Ok(())
}

/// The menu's list (M2 part G), the entry at `cursor` selected; the
/// values as pad-rp's screen shows them.
pub fn draw_menu<D: DrawTarget<Color = BinaryColor>>(
    target: &mut D,
    theme: Theme,
    cursor: usize,
    unsaved: bool,
) -> Result<(), D::Error> {
    let items = [
        Item { icon: &DISPLAY, label: "Theme", value: theme.short },
        Item { icon: &PAD, label: "Default mode", value: "XInput" },
        Item { icon: &SUN, label: "LEDs", value: "60%" },
        Item { icon: &CHIP, label: "BOOTSEL", value: "" },
    ];
    let fits = pad_screen::draw_menu_list(target, &theme, "Menu", unsaved, &items, cursor)?;
    assert!(fits, "{}: the menu list does not fit", theme.id);
    Ok(())
}

/// The theme entry: the main screen in `screen`'s theme, the key map
/// live, and the picker line naming the theme (`at` of `n`).
pub fn draw_menu_theme<D: DrawTarget<Color = BinaryColor>>(
    target: &mut D,
    screen: &MainScreen,
    history: &History,
    at: usize,
    n: usize,
) -> Result<(), D::Error> {
    let value = format!(" {} {}/{n} ", screen.theme.short, at + 1);
    let line = [Part::Mark(&LEFT), Part::Text(&value), Part::Mark(&RIGHT), Part::Text(" A1 keep")];
    let fits = screen.draw_picker(target, &view(screen, history), &line)?;
    assert!(fits, "{}: the theme picker does not fit", screen.theme.id);
    Ok(())
}

/// The default mode entry: a text page over the picker line.
pub fn draw_menu_mode<D: DrawTarget<Color = BinaryColor>>(target: &mut D, theme: Theme) -> Result<(), D::Error> {
    let line = [Part::Mark(&LEFT), Part::Text(" Switch "), Part::Mark(&RIGHT), Part::Text(" A1 next plug-in")];
    let lines = ["Default input mode", "Running now: XInput"];
    let fits = pad_screen::draw_picker_page(target, &theme, &lines, &line, None)?;
    assert!(fits, "{}: the mode picker does not fit", theme.id);
    Ok(())
}

/// The LEDs entry: the main screen at the brightness it shows (the
/// lights show it too), the effect and the brightness on the line.
pub fn draw_menu_leds<D: DrawTarget<Color = BinaryColor>>(
    target: &mut D,
    screen: &MainScreen,
    history: &History,
) -> Result<(), D::Error> {
    let line = [
        Part::Mark(&LEFT),
        Part::Text(" Pressed "),
        Part::Mark(&RIGHT),
        Part::Text(" "),
        Part::Mark(&UP_DOWN),
        Part::Text(" 60% A1 keep"),
    ];
    let fits = screen.draw_picker(target, &view(screen, history), &line)?;
    assert!(fits, "{}: the LED picker does not fit", screen.theme.id);
    Ok(())
}

/// The BOOTSEL confirmation, A1 held for half the time.
pub fn draw_menu_bootsel<D: DrawTarget<Color = BinaryColor>>(target: &mut D, theme: Theme) -> Result<(), D::Error> {
    let line = [Part::Text("A1 hold 2 s: BOOTSEL "), Part::Dot, Part::Text(" S1 back")];
    let fits = pad_screen::draw_picker_page(target, &theme, &["BOOTSEL", "for a new firmware"], &line, Some(50))?;
    assert!(fits, "{}: the BOOTSEL page does not fit", theme.id);
    Ok(())
}

/// The status marks: the main screen with unsaved changes and a pending
/// mode.
pub fn status_view<'a>(screen: &MainScreen, history: &'a History) -> View<'a> {
    View { unsaved: true, pending: true, ..view(screen, history) }
}

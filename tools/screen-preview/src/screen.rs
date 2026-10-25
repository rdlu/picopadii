//! The mockup content of §6.8.1, and the comparison sheets, drawn by
//! pad-screen as the firmware draws them.

use embedded_graphics::mono_font::{MonoTextStyle, ascii::FONT_4X6};
use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::prelude::*;
use embedded_graphics::text::{Baseline, Text};
use pad_boards::haute42_cosmox::{BOARD, S16};
use pad_boards::{Model, Platform};
use pad_core::{Buttons, Dpad, DpadMode, SocdMode};
use pad_screen::keys::{KeyState, SHAPE_5, SHAPE_7, SHAPE_9, SHAPE_11};
use pad_screen::{HEIGHT, HeldMark, History, Led, MainScreen, Names, Theme, View, WIDTH};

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

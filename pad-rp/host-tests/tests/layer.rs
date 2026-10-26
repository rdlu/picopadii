//! The system layer (M2 part E, `pad-rp/src/layer.rs`): each page's keys
//! on the RAM config, the labels of the which-key view, and the Fn key
//! from the model (`config::fn_setup`) through the pipeline.

use pad_boards::KeyId;
use pad_boards::haute42_cosmox::S13;
use pad_config::*;
use pad_core::{Action, Buttons, DpadMode, Frame, KeyPass, Opened, PinSample, Pipeline, SocdMode, SystemKeys};
use pad_rp_host_tests::board::{self, MODEL, keys};
use pad_rp_host_tests::config::{self, Config, FALLBACK_COMBO_MS};
use pad_rp_host_tests::layer::*;
use pad_rp_host_tests::mode::Mode;

const THEMES: [&str; 3] = ["modern-b", "tiny8", "dos"];

fn ctx(running: Mode) -> Ctx<'static> {
    Ctx { model: &MODEL, running, themes: &THEMES }
}

fn open() -> (Layer, Config) {
    let mut l = Layer::new();
    l.open();
    (l, Config::factory(&MODEL))
}

fn press(l: &mut Layer, cfg: &mut Config, k: KeyId) -> Outcome {
    l.press(k, cfg, &ctx(Mode::XInput))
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
    assert!(!cfg.unsaved());
}

#[test]
fn the_fixed_keys() {
    for k in [CLOSE, BACK] {
        let (mut l, mut cfg) = open();
        assert_eq!(press(&mut l, &mut cfg, k), Outcome { close: true, ..Outcome::default() });
        assert!(!l.is_open());
    }
    // A1: the menu placeholder; S1 back, S2 close; other keys nothing.
    let (mut l, mut cfg) = open();
    assert_eq!(press(&mut l, &mut cfg, MENU), Outcome::default());
    assert_eq!(l.page, Some(Page::Menu));
    assert_eq!(press(&mut l, &mut cfg, keys::LEFT), Outcome::default());
    assert_eq!(l.page, Some(Page::Menu));
    press(&mut l, &mut cfg, BACK);
    assert_eq!(l.page, Some(Page::Keys));
    press(&mut l, &mut cfg, MENU);
    assert!(press(&mut l, &mut cfg, CLOSE).close);
    // A2: save, then close.
    let (mut l, mut cfg) = open();
    assert_eq!(press(&mut l, &mut cfg, SAVE), Outcome { save: true, close: true, ..Outcome::default() });
}

#[test]
fn a_cycle_key_changes_the_ram_config_shows_the_value_and_closes() {
    let (mut l, mut cfg) = open();
    assert_eq!(cfg.profile.settings.socd, SocdMode::LastWins);
    let out = press(&mut l, &mut cfg, keys::LEFT);
    assert_eq!(
        out,
        Outcome {
            close: true,
            changed: true,
            message: Some(Message::Socd(SocdMode::UpPriority)),
            ..Outcome::default()
        }
    );
    assert_eq!(cfg.profile.settings.socd, SocdMode::UpPriority);
    assert!(cfg.unsaved() && cfg.switch_loses_changes());
    // The D-pad mode, with the layer kept open.
    let (mut l, mut cfg) = open();
    cfg.global.keep_layer_open = true;
    let out = press(&mut l, &mut cfg, keys::DOWN);
    assert_eq!(out.message, Some(Message::Dpad(DpadMode::LeftStick)));
    assert!(!out.close && l.page == Some(Page::Keys));
    press(&mut l, &mut cfg, keys::DOWN);
    press(&mut l, &mut cfg, keys::DOWN);
    assert_eq!(cfg.profile.settings.dpad_mode, DpadMode::Digital);
}

#[test]
fn brightness_and_the_leds_key() {
    assert_eq!([0, 5, 37, 40, 95, 100].map(|p| step_brightness(p, true)), [10, 10, 40, 50, 100, 100]);
    assert_eq!([0, 5, 37, 40, 100].map(|p| step_brightness(p, false)), [0, 0, 30, 30, 90]);
    let (mut l, mut cfg) = open();
    cfg.global.keep_layer_open = true;
    assert_eq!(press(&mut l, &mut cfg, keys::L2).message, Some(Message::Brightness(40)));
    assert_eq!(press(&mut l, &mut cfg, keys::R2).message, Some(Message::Brightness(30)));
    // Off, then on again at the level it had.
    assert_eq!(press(&mut l, &mut cfg, keys::RIGHT).message, Some(Message::Leds(false)));
    assert_eq!(cfg.global.led_brightness, 0);
    assert_eq!(press(&mut l, &mut cfg, keys::RIGHT).message, Some(Message::Leds(true)));
    assert_eq!(cfg.global.led_brightness, 30);
    // Off and saved off: on gives the default level.
    let mut l2 = Layer::new();
    l2.open();
    cfg.global.led_brightness = 0;
    l2.press(keys::RIGHT, &mut cfg, &ctx(Mode::XInput));
    assert_eq!(cfg.global.led_brightness, DEFAULT_LED_BRIGHTNESS);
}

#[test]
fn colour_and_effect_say_not_yet_and_change_nothing() {
    for (k, m) in [(keys::B1, Message::Colour), (keys::B2, Message::Colour), (keys::UP, Message::Effect)] {
        let (mut l, mut cfg) = open();
        let out = press(&mut l, &mut cfg, k);
        assert_eq!(out, Outcome { close: true, message: Some(m), ..Outcome::default() });
        assert!(!cfg.unsaved());
    }
}

#[test]
fn a_favourite_switches_and_asks_first_when_the_profile_has_unsaved_changes() {
    // Nothing unsaved: switch at once.
    let (mut l, mut cfg) = open();
    assert_eq!(press(&mut l, &mut cfg, keys::R1), Outcome { switch: Some(2), close: true, ..Outcome::default() });
    // The active profile's own key: nothing but the close.
    let (mut l, mut cfg) = open();
    assert_eq!(press(&mut l, &mut cfg, keys::B3), Outcome { close: true, ..Outcome::default() });
    // Only the globals unsaved: they survive a switch, no prompt.
    let (mut l, mut cfg) = open();
    cfg.edit_global(|g| g.led_brightness = 80);
    assert_eq!(press(&mut l, &mut cfg, keys::B4).switch, Some(1));

    // The profile changed: the prompt.
    let unsaved = || {
        let (l, mut cfg) = open();
        cfg.edit_profile(|p| p.settings.socd = SocdMode::Neutral);
        (l, cfg)
    };
    let (mut l, mut cfg) = unsaved();
    assert_eq!(press(&mut l, &mut cfg, keys::R1), Outcome::default());
    assert_eq!(l.page, Some(Page::Prompt { slot: 2 }));
    // A2: save, then switch.
    assert_eq!(
        press(&mut l, &mut cfg, SAVE),
        Outcome { save: true, switch: Some(2), close: true, ..Outcome::default() }
    );
    // The same switch again: discard and switch.
    let (mut l, mut cfg) = unsaved();
    press(&mut l, &mut cfg, keys::R1);
    assert_eq!(press(&mut l, &mut cfg, keys::R1), Outcome { switch: Some(2), close: true, ..Outcome::default() });
    // Anything else cancels, and does nothing else: another favourite,
    // S2, a cycle key.
    for k in [keys::B4, CLOSE, keys::LEFT] {
        let (mut l, mut cfg) = unsaved();
        press(&mut l, &mut cfg, keys::R1);
        assert_eq!(press(&mut l, &mut cfg, k), Outcome::default(), "{k:?}");
        assert_eq!(l.page, Some(Page::Keys));
        assert_eq!(cfg.profile.settings.socd, SocdMode::Neutral);
    }
    // Kept open: the switch leaves the layer on the keys page.
    let (mut l, mut cfg) = unsaved();
    cfg.global.keep_layer_open = true;
    press(&mut l, &mut cfg, keys::R1);
    assert_eq!(press(&mut l, &mut cfg, keys::R1), Outcome { switch: Some(2), ..Outcome::default() });
    assert_eq!(l.page, Some(Page::Keys));
}

#[test]
fn the_input_mode_picker() {
    let (mut l, mut cfg) = open();
    press(&mut l, &mut cfg, keys::UP2);
    assert_eq!(l.page, Some(Page::Picker));
    // The labels: each boot key's mode, the running one marked; no learn.
    assert_eq!(label(&l, &cfg, Mode::XInput, keys::B1), ("Switch", false));
    assert_eq!(label(&l, &cfg, Mode::XInput, keys::B2), ("XInput", true));
    assert_eq!(label(&l, &cfg, Mode::XInput, keys::B3), ("HID", false));
    assert_eq!(label(&l, &cfg, Mode::XInput, keys::R2), ("Kbd", false));
    assert_eq!(label(&l, &cfg, Mode::XInput, keys::R3), ("", false));
    assert_eq!(label(&l, &cfg, Mode::XInput, keys::UP2), ("", false), "no pending mode: no apply now");
    assert_eq!(label(&l, &cfg, Mode::XInput, CLOSE), ("Exit", false));
    // Learn and the keys with no mode: nothing.
    for k in [keys::R3, keys::LEFT, keys::UP2, SAVE] {
        assert_eq!(press(&mut l, &mut cfg, k), Outcome::default(), "{k:?}");
        assert_eq!(l.page, Some(Page::Picker));
    }
    // Another mode: a restart in it, picked (it becomes the default).
    let out = press(&mut l, &mut cfg, keys::B1);
    assert_eq!(out.restart, Some(Restart { mode: Mode::Switch, picked: true }));
    assert!(!l.is_open());
    assert!(!cfg.unsaved(), "the restart's hand-off sets the default");
    // The running mode: the default mode in RAM, no restart.
    let (mut l, mut cfg) = open();
    cfg.edit_global(|g| g.default_mode = InputMode::Hid);
    press(&mut l, &mut cfg, keys::UP2);
    let out = press(&mut l, &mut cfg, keys::B2);
    assert_eq!(
        out,
        Outcome { close: true, changed: true, message: Some(Message::DefaultMode(Mode::XInput)), ..Outcome::default() }
    );
    assert_eq!(cfg.global.default_mode, InputMode::XInput);
    // S1 goes back to the keys.
    let (mut l, mut cfg) = open();
    press(&mut l, &mut cfg, keys::UP2);
    press(&mut l, &mut cfg, BACK);
    assert_eq!(l.page, Some(Page::Keys));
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
    cfg.global.keep_layer_open = true;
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

#[test]
fn the_keys_page_labels() {
    let (l, cfg) = open();
    let at = |k| label(&l, &cfg, Mode::XInput, k);
    assert_eq!(at(keys::B3), ("P1", true), "the active profile's favourite is marked");
    assert_eq!([at(keys::B4).0, at(keys::R1).0, at(keys::L1).0], ["P2", "P3", "P4"]);
    assert_eq!([at(keys::B1).0, at(keys::B2).0, at(keys::R2).0, at(keys::L2).0], ["Col-", "Col+", "Bri-", "Bri+"]);
    assert_eq!(
        [at(keys::UP2).0, at(keys::LEFT).0, at(keys::DOWN).0, at(keys::RIGHT).0, at(keys::UP).0],
        ["Mode", "SOCD", "Dpad", "LED", "Efx"]
    );
    assert_eq!([at(SAVE).0, at(MENU).0, at(BACK).0, at(CLOSE).0], ["Save", "Menu", "Back", "Exit"]);
    assert_eq!([at(keys::TURBO).0, at(keys::L3).0, at(keys::R3).0, at(keys::L3B).0], ["", "", "", ""]);
    // Every label is short.
    for f in [QuickFn::Favorite(15), QuickFn::ThemeCycle, QuickFn::LedEffectCycle] {
        assert!(quick_label(f).len() <= 4);
    }
}

#[test]
fn texts() {
    assert_eq!(Message::Socd(SocdMode::UpPriority).text(), ("SOCD", "up priority".try_into().unwrap()));
    assert_eq!(Message::Brightness(60).text().1.as_str(), "60%");
    assert_eq!(Message::Brightness(0).text().1.as_str(), "off");
    assert_eq!(Message::Effect.text().1.as_str(), "Pressed only");
    let lines = prompt_lines(2);
    assert_eq!(
        [lines[0].as_str(), lines[1].as_str(), lines[2].as_str()],
        ["Unsaved changes", "A2: save", "P3 again: discard"]
    );
}

// --- the Fn key from the model -------------------------------------------------

fn pin(model: &pad_boards::Model, k: KeyId) -> u64 {
    1 << model.key(k).unwrap().gpio
}

#[test]
fn fn_setup_from_the_model_and_the_globals() {
    let cfg = Config::factory(&MODEL);
    let s = config::fn_setup(&cfg.global, &cfg.profile, &MODEL);
    assert_eq!(s.fn_pin, 1 << 14, "the S16's Turbo key, GPIO 14");
    assert_eq!((s.start_pin, s.combo), (pin(&MODEL, keys::S2), 0));
    assert_eq!(s.hold_us, 5_000_000);
    assert_eq!(s.tap, Action::None, "turbo: no engine yet");
    // The S13 has no Fn key: the combo S1 + S2 for 1 s.
    let g13 = factory_global(&S13);
    let s = config::fn_setup(&g13, &factory_default(&S13), &S13);
    assert_eq!((s.fn_pin, s.combo), (0, pin(&S13, keys::S1) | pin(&S13, keys::S2)));
    assert_eq!(s.combo_us, FALLBACK_COMBO_MS * 1000);
    // The combo never includes the BOOTSEL hotkey's A1.
    assert_eq!(s.combo & pin(&S13, keys::A1), 0);
    assert_eq!(board::BOOTSEL_HOTKEY & s.combo, s.combo);
    assert_ne!(board::BOOTSEL_HOTKEY, s.combo);
    // A button tap and the hold time from the globals.
    let mut cfg = Config::factory(&MODEL);
    cfg.profile.fn_tap = KeyAction::Button(Button::North);
    cfg.global.fn_hold_ms = 800;
    let s = config::fn_setup(&cfg.global, &cfg.profile, &MODEL);
    assert_eq!((s.tap, s.hold_us), (Action::Button(Buttons::NORTH), 800_000));
    // Learn mode: no Fn key, every key reaches the host.
    assert_eq!(cfg.runtime(&MODEL, Mode::Learn).fn_setup, pad_core::FnSetup::NONE);
}

/// The input loop's pass with the factory S16 profile: Fn + Start opens
/// the layer, the report is neutral, the keys held wait for release.
#[test]
fn the_input_loop_with_the_layer() {
    let mut cfg = Config::factory(&MODEL);
    cfg.profile.shift.set(keys::B1, KeyAction::Button(Button::North)).unwrap();
    let rt = cfg.runtime(&MODEL, Mode::XInput);
    let mut pipeline = Pipeline::new(rt.settings, 0);
    let mut sys = SystemKeys::new(rt.fn_setup);
    let p = |keys: &[KeyId]| PinSample(keys.iter().fold(0, |m, k| m | pin(&MODEL, *k)));
    let mut run = |held: &[KeyId], t: u64, close: bool| -> (KeyPass, Frame) {
        let s = pipeline.debounce(p(held), t);
        let pass = sys.update(s, t, close);
        let mut f = Frame::default();
        pipeline.map_keys(&pass, &rt.pin_map, &rt.shift_map, &mut f);
        (pass, f)
    };
    // B1 alone: A. Fn + B1: the shift layer's Y. Fn alone: nothing.
    assert_eq!(run(&[keys::B1], 0, false).1.buttons, Buttons::SOUTH);
    run(&[], 1000, false);
    assert_eq!(run(&[keys::TURBO], 2000, false).1.buttons, Buttons::NONE);
    assert_eq!(run(&[keys::TURBO, keys::B1], 3000, false).1.buttons, Buttons::NORTH);
    run(&[], 4000, false);
    // Fn, then Start: open, neutral.
    run(&[keys::TURBO], 5000, false);
    let (pass, f) = run(&[keys::TURBO, keys::S2], 6000, false);
    assert_eq!(pass.opened, Some(Opened::FnStart));
    assert_eq!(f, Frame::default());
    let (pass, f) = run(&[keys::B1, keys::LEFT], 7000, false);
    assert_eq!(f, Frame::default());
    assert_eq!(pass.presses, p(&[keys::B1, keys::LEFT]));
    // Closed with B1 held: nothing until it is let go.
    assert_eq!(run(&[keys::B1], 8000, true).1.buttons, Buttons::NONE);
    assert_eq!(run(&[keys::B1, keys::B2], 9000, false).1.buttons, Buttons::EAST);
    run(&[], 10_000, false);
    assert_eq!(run(&[keys::B1], 11_000, false).1.buttons, Buttons::SOUTH);
}

//! padctl's text of the enum values: the same strings as before the
//! stable keys (pad-config `Keyed`, 2026-10-29). The expected strings
//! are written by hand, not from the code under test.

use pad_boards::{Board, Model};
use pad_proto::pad_config::{
    BlinkBy, ColourSet, Direction, DpadModeCode, EffectSpeed, GlobalRecord, InputMode, KeyAction, LedColours,
    LedEffect, ProfileRecord, Sidebar, SocdCode,
};
use padctl::global;
use padctl::{leds, profile};

fn s16() -> (&'static Board, &'static Model) {
    global::model_of("haute42-cosmox", "haute42-s16").unwrap()
}

fn profile_value(rec: &ProfileRecord, field: &str) -> String {
    let (board, model) = s16();
    let lines = profile::lines(rec, 0, board, model).unwrap();
    lines.iter().find(|l| l.field == field).unwrap().value.clone()
}

fn global_value(rec: &GlobalRecord, field: &str) -> String {
    let (board, model) = s16();
    let lines = global::lines(rec, board, model).unwrap();
    lines.iter().find(|l| l.field == field).unwrap().value.clone()
}

#[test]
fn socd_and_dpad_mode() {
    let socd = [
        (SocdCode::Neutral, "neutral"),
        (SocdCode::LastWins, "last-wins"),
        (SocdCode::UpPriority, "up-priority"),
        (SocdCode::FirstWins, "first-wins"),
        (SocdCode::Off, "off"),
    ];
    for (c, want) in socd {
        let rec = ProfileRecord { socd: Some(c), ..Default::default() };
        assert_eq!(profile_value(&rec, "socd"), want);
    }
    let dpad = [
        (DpadModeCode::Digital, "digital"),
        (DpadModeCode::LeftStick, "left-stick"),
        (DpadModeCode::RightStick, "right-stick"),
    ];
    for (c, want) in dpad {
        let rec = ProfileRecord { dpad_mode: Some(c), ..Default::default() };
        assert_eq!(profile_value(&rec, "dpad_mode"), want);
    }
}

#[test]
fn the_fn_tap() {
    use pad_proto::pad_config::Button;
    let actions = [
        (KeyAction::None, "none"),
        (KeyAction::Button(Button::South), "south"),
        (KeyAction::Button(Button::Tl2), "tl2"),
        (KeyAction::Button(Button::Misc1), "misc1"),
        (KeyAction::Button(Button::C), "c"),
        (KeyAction::Button(Button::Gripl), "gripl"),
        (KeyAction::Button(Button::Gripr), "gripr"),
        (KeyAction::Dpad(Direction::Up), "dpad-up"),
        (KeyAction::Dpad(Direction::Right), "dpad-right"),
        (KeyAction::Turbo, "turbo"),
        (KeyAction::SocdCycle, "socd-cycle"),
        (KeyAction::DpadCycle, "dpad-cycle"),
        (KeyAction::BrightnessDown, "brightness-down"),
        (KeyAction::BrightnessUp, "brightness-up"),
        (KeyAction::LedEffectCycle, "led-effect-cycle"),
        (KeyAction::ProfilePrev, "profile-prev"),
        (KeyAction::ProfileNext, "profile-next"),
    ];
    for (a, want) in actions {
        let rec = ProfileRecord { fn_tap: Some(a), ..Default::default() };
        assert_eq!(profile_value(&rec, "fn_tap"), want, "{a:?}");
    }
}

#[test]
fn sidebar_and_default_mode() {
    for (s, want) in [(Sidebar::Text, "text"), (Sidebar::Icons, "icons")] {
        let rec = GlobalRecord { sidebar: Some(s), ..Default::default() };
        assert_eq!(global_value(&rec, "sidebar"), want);
        let mut set = GlobalRecord::default();
        global::set(&mut set, &format!("sidebar={want}")).unwrap();
        assert_eq!(set.sidebar, Some(s));
    }
    let modes = [
        (InputMode::XInput, "xinput"),
        (InputMode::Hid, "hid"),
        (InputMode::Keyboard, "keyboard"),
        (InputMode::Switch, "switch"),
        (InputMode::SwitchPro, "switch-pro"),
        (InputMode::XInputPlus, "xinput-plus"),
        (InputMode::Switch2Pro, "switch2-pro"),
        (InputMode::Ps3, "ps3"),
    ];
    for (m, want) in modes {
        let rec = GlobalRecord { default_mode: Some(m), ..Default::default() };
        assert_eq!(global_value(&rec, "default_mode"), want);
        let mut set = GlobalRecord::default();
        global::set(&mut set, &format!("default_mode={want}")).unwrap();
        assert_eq!(set.default_mode, Some(m));
    }
    assert_eq!(global::mode_name(InputMode::Learn), "learn");
    assert!(global::set(&mut GlobalRecord::default(), "default_mode=learn").is_err());
    assert!(global::set(&mut GlobalRecord::default(), "default_mode=x-input").is_err());
}

#[test]
fn effects_colours_and_blink_by() {
    let effects = ["pressed", "static", "rainbow", "chase", "ripple"];
    for (e, want) in LedEffect::ALL.into_iter().zip(effects) {
        assert_eq!(leds::show_effect(EffectSpeed { effect: e, speed: 80 }), format!("{want}:80"));
        assert_eq!(leds::effect(want), Ok(e));
    }
    let sets = [
        "four-colours",
        "symbols",
        "lavender",
        "grape",
        "clear-purple",
        "glacier",
        "clear-pink",
        "dot-matrix",
        "brick",
        "primary",
        "big-green",
        "indigo",
        "jewels",
        "arcade-four",
        "red-trio",
        "violet-six",
        "pastels",
    ];
    for (s, want) in ColourSet::ALL.into_iter().zip(sets) {
        assert_eq!(leds::show_colours(LedColours::Set(s)), want);
        assert_eq!(leds::colours(want), Ok(LedColours::Set(s)));
    }
    // The loose forms that padctl takes stay.
    assert_eq!(leds::colour_set("Four Colours"), Ok(ColourSet::FourColours));
    assert_eq!(leds::colour_set("four_colours"), Ok(ColourSet::FourColours));
    assert_eq!(leds::effect("Ripple"), Ok(LedEffect::Ripple));
    assert!(leds::effect("lavender").unwrap_err().contains("a colour set"));
    for (b, want) in [(BlinkBy::Both, "both"), (BlinkBy::Rate, "rate"), (BlinkBy::Depth, "depth")] {
        assert_eq!(leds::show_blink_by(b), want);
        assert_eq!(leds::blink_by(want), Ok(b));
        assert_eq!(leds::blink_by(&want.to_uppercase()), Ok(b));
    }
}

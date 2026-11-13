//! padctl's text of the enum values: the same strings as before the
//! stable keys (padii-config `Keyed`, 2026-10-29). The expected strings
//! are written by hand, not from the code under test.

use padctl::global;
use padctl::{leds, profile};
use padii_boards::{Board, Model};
use padii_proto::padii_config::{
    BlinkBy, ColourSet, Direction, DpadModeCode, EffectSpeed, GlobalRecord, InputMode, KeyAction, LedColours,
    LedEffect, ProfileRecord, Sidebar, SocdCode,
};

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
    use padii_proto::padii_config::Button;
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

/// `set profile` takes every profile setting by the same key that `get
/// profile` shows (2026-11-11), and `default` clears it.
#[test]
fn set_profile_settings_by_their_keys() {
    let socd = ["neutral", "last-wins", "up-priority", "first-wins", "off"];
    let dpad = ["digital", "left-stick", "right-stick"];
    let modes = ["xinput-plus", "switch-pro", "switch2-pro", "xinput", "hid", "keyboard", "switch", "ps3"];
    let mut edits: Vec<(&str, &str)> = vec![("fn_tap", "south"), ("fn_tap", "dpad-up"), ("fn_tap", "profile-next")];
    edits.extend(socd.iter().map(|v| ("socd", *v)));
    edits.extend(dpad.iter().map(|v| ("dpad_mode", *v)));
    edits.extend(modes.iter().map(|v| ("mode", *v)));
    for (field, want) in edits {
        let mut rec = ProfileRecord::default();
        profile::set(&mut rec, &format!("{field}={want}")).unwrap();
        assert_eq!(profile_value(&rec, field), want, "{field}");
        profile::set(&mut rec, &format!("{field}=default")).unwrap();
        assert_eq!(rec, ProfileRecord::default(), "{field}=default clears it");
    }
    for field in ["four_way", "invert_x", "invert_y"] {
        let mut rec = ProfileRecord::default();
        profile::set(&mut rec, &format!("{field}=true")).unwrap();
        assert_eq!(profile_value(&rec, field), "true");
        profile::set(&mut rec, &format!("{field}=off")).unwrap();
        assert_eq!(profile_value(&rec, field), "false");
        profile::set(&mut rec, &format!("{field}=default")).unwrap();
        assert_eq!(rec, ProfileRecord::default(), "{field}=default clears it");
    }
    let mut rec = ProfileRecord::default();
    profile::set(&mut rec, "turbo=b2,b1 l1").unwrap();
    assert_eq!(profile_value(&rec, "turbo"), "b1 b2 l1");
    profile::set(&mut rec, "turbo=none").unwrap();
    assert_eq!(rec.turbo, None);
    for bad in [
        "socd=neutrals",
        "socd=LastWins",
        "dpad_mode=left",
        "dpad_mode=1",
        "four_way=maybe",
        "invert_x=",
        "fn_tap=jump",
        "mode=learn",
        "mode=x-input",
        "turbo=b1,x9",
    ] {
        assert!(profile::set(&mut ProfileRecord::default(), bad).is_err(), "{bad}");
    }
    let e = profile::set(&mut ProfileRecord::default(), "dpad_mode=left").unwrap_err();
    assert!(e.contains("digital, left-stick, right-stick"), "{e}");
}

/// The edited profile's CBOR, from FIELDS.md (the Profile table and the
/// codes), written by hand.
#[test]
fn set_profile_settings_golden_cbor() {
    let mut rec = ProfileRecord::default();
    for e in [
        "socd=first-wins",
        "dpad_mode=left-stick",
        "four_way=true",
        "invert_x=false",
        "invert_y=true",
        "fn_tap=turbo",
        "mode=switch-pro",
        "turbo=b2 b1",
    ] {
        profile::set(&mut rec, e).unwrap();
    }
    #[rustfmt::skip]
    let want = [
        0xA8,
        0x02, 0x03,             // socd: FirstWins
        0x03, 0x01,             // dpad_mode: LeftStick
        0x04, 0xF5,             // four_way: true
        0x05, 0xF4,             // invert_x: false
        0x06, 0xF5,             // invert_y: true
        0x07, 0x81, 0x03,       // fn_tap: [3] Turbo
        0x09, 0x05,             // mode: SwitchPro
        0x0B, 0x82, 0x04, 0x05, // turbo: b1 (4), b2 (5), sorted
    ];
    assert_eq!(profile::encode(&rec).unwrap(), want);
}

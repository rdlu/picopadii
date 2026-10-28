//! The LED theme in the schema (M2 part H): the codes, the preset
//! sections, their validation, and `resolve_leds`.

use minicbor::Encoder;
use minicbor::encode::write::Cursor;
use pad_boards::KeyId;
use pad_boards::haute42_cosmox::{BOARD, S13, S16, keys};
use pad_config::*;

fn cbor(f: impl FnOnce(&mut Encoder<&mut Cursor<&mut [u8]>>)) -> Vec<u8> {
    let mut buf = [0u8; 512];
    let mut cur = Cursor::new(&mut buf[..]);
    f(&mut Encoder::new(&mut cur));
    let n = cur.position();
    buf[..n].to_vec()
}

fn encode<T: minicbor::Encode<()>>(x: &T) -> Vec<u8> {
    let mut buf = [0u8; 64];
    let mut cur = Cursor::new(&mut buf[..]);
    minicbor::encode(x, &mut cur).unwrap();
    let n = cur.position();
    buf[..n].to_vec()
}

#[test]
fn effect_codes_are_stable() {
    let codes: Vec<(u8, &str)> = LedEffect::ALL.iter().map(|e| (e.code(), e.name())).collect();
    assert_eq!(
        codes,
        [
            (0, "Pressed"),
            (1, "Static"),
            (2, "Rainbow"),
            (3, "Chase"),
            (4, "Ripple"),
            (16, "Four Colours"),
            (17, "Symbols"),
            (18, "Lavender"),
            (19, "Grape"),
            (20, "Clear Purple"),
            (21, "Glacier"),
            (22, "Clear Pink"),
            (23, "Dot Matrix"),
            (24, "Brick"),
            (25, "Primary"),
            (26, "Big Green"),
            (27, "Indigo"),
            (28, "Jewels"),
        ]
    );
    for e in LedEffect::ALL {
        // The wire code is the `code()` (one byte below 24, two from
        // 24 up), and it decodes back.
        assert_eq!(encode(&e), encode(&e.code()));
        assert_eq!(minicbor::decode::<LedEffect>(&encode(&e.code())).unwrap(), e);
        assert_eq!(e.is_animation(), e.code() <= 15);
        // An OLED menu row: at most 12 characters.
        assert!(e.name().len() <= 12, "{}", e.name());
    }
    // M3 runs every effect.
    assert!(LedEffect::ALL.iter().all(|e| e.implemented()));
    // Codes 5-15 and 29 up are free: they read as "not set".
    assert!(minicbor::decode::<LedEffect>(&[0x05]).is_err());
    assert!(minicbor::decode::<LedEffect>(&[0x18, 29]).is_err());
    assert_eq!(LedRef::default(), LedRef::Builtin(LedEffect::Pressed));

    assert_eq!(encode(&LedRef::Builtin(LedEffect::Ripple)), [0x82, 0x00, 0x04]);
    assert_eq!(encode(&LedRef::Custom(3)), [0x82, 0x01, 0x03]);
    assert_eq!(encode(&LedSetting::FromProfile), [0x81, 0x00]);
    assert_eq!(encode(&LedSetting::Builtin(LedEffect::Symbols)), [0x82, 0x01, 0x11]);
    assert_eq!(encode(&LedSetting::Custom(15)), [0x82, 0x02, 0x0F]);
    assert_eq!(encode(&Rgb::new(0x12, 0x34, 0x56)), [0x1A, 0x00, 0x12, 0x34, 0x56]);
    let c = Rgb(0x123456);
    assert_eq!((c.r(), c.g(), c.b()), (0x12, 0x34, 0x56));
}

#[test]
fn the_factory_leds_are_the_m1_behaviour() {
    let g = factory_global(&S16);
    assert_eq!(g.leds, LedSetting::FromProfile);
    assert_eq!(g.led_fallback, LedRef::Builtin(LedEffect::Pressed));
    let p = factory_default(&S16);
    assert_eq!(p.leds, None);
    assert_eq!(resolve_leds(&g, &p, |_| false), LedRef::Builtin(LedEffect::Pressed));
    // The factory profile writes no field 10, so its hash is the M2 part A one.
    assert_eq!(p.to_record().leds, None);
}

#[test]
fn an_unknown_led_code_is_not_set() {
    // Profile {10: [0, 99], 4: true}: an effect from a newer firmware.
    let bytes = cbor(|e| {
        e.map(2).unwrap().u8(10).unwrap().array(2).unwrap().u8(0).unwrap().u8(99).unwrap();
        e.u8(4).unwrap().bool(true).unwrap();
    });
    let r: ProfileRecord = decode_section(&bytes).unwrap();
    assert_eq!(r, ProfileRecord { four_way: Some(true), ..Default::default() });
    // Global {11: [7], 12: [5, 1], 5: 40}: a new kind of setting and of ref.
    let bytes = cbor(|e| {
        e.map(3).unwrap().u8(11).unwrap().array(1).unwrap().u8(7).unwrap();
        e.u8(12).unwrap().array(2).unwrap().u8(5).unwrap().u8(1).unwrap();
        e.u8(5).unwrap().u8(40).unwrap();
    });
    let r: GlobalRecord = decode_section(&bytes).unwrap();
    assert_eq!(r, GlobalRecord { led_brightness: Some(40), ..Default::default() });
    // Preset {3: 40, 4: 10}: an unknown effect; the speed still reads.
    let bytes = cbor(|e| {
        e.map(2).unwrap().u8(3).unwrap().u8(40).unwrap().u8(4).unwrap().u8(10).unwrap();
    });
    let r: LedPresetRecord = decode_section(&bytes).unwrap();
    assert_eq!(r, LedPresetRecord { speed: Some(10), ..Default::default() });
}

#[test]
fn an_empty_preset_record_is_dark_and_still() {
    let p = LedPresetRecord::default().resolve(2, &S16).unwrap();
    assert_eq!(p, LedPreset::default());
    assert_eq!(p.effect, LedEffect::Static);
    assert_eq!(p.speed, 50);
    assert!(p.colours.is_empty());
    // The full record round-trips.
    let mut buf = [0u8; MAX_LED_PRESET_LEN];
    let n = encode_section(&p.to_record(), &mut buf).unwrap();
    let back: LedPresetRecord = decode_section(&buf[..n]).unwrap();
    assert_eq!(back.resolve(2, &S16).unwrap(), p);
}

#[test]
fn preset_colours_are_sorted_by_key() {
    let rec = LedPresetRecord {
        colours: Some(KeyMap([(keys::R1, Rgb(1)), (keys::B1, Rgb(2))].into_iter().collect())),
        ..Default::default()
    };
    let p = rec.resolve(0, &S16).unwrap();
    let order: Vec<KeyId> = p.colours.iter().map(|(k, _)| k).collect();
    let mut sorted = order.clone();
    sorted.sort();
    assert_eq!(order, sorted);
}

#[test]
fn a_preset_is_checked_against_the_model() {
    let err = |rec: LedPresetRecord, model| rec.resolve(4, model).unwrap_err().named(&BOARD).to_string();
    let colours = |k, c| Some(KeyMap([(k, c)].into_iter().collect()));

    let rec = LedPresetRecord { colours: colours(keys::L3B, Rgb(0xFF)), ..Default::default() };
    assert!(rec.resolve(4, &S16).is_ok());
    assert_eq!(err(rec, &S13), "led_preset[4].colours[l3b]: key not on this model");

    let rec = LedPresetRecord {
        colours: Some(KeyMap([(keys::B1, Rgb(1)), (keys::B1, Rgb(2))].into_iter().collect())),
        ..Default::default()
    };
    assert_eq!(err(rec, &S16), "led_preset[4].colours[b1]: key set twice");

    let rec = LedPresetRecord { colours: colours(keys::B1, Rgb(0x0100_0000)), ..Default::default() };
    assert_eq!(err(rec, &S16), "led_preset[4].colours[b1]: out of range (0–16777215)");

    let rec = LedPresetRecord { pressed: Some(Rgb(u32::MAX)), ..Default::default() };
    assert_eq!(err(rec, &S16), "led_preset[4].pressed: out of range (0–16777215)");

    let rec = LedPresetRecord { speed: Some(101), ..Default::default() };
    assert_eq!(err(rec, &S16), "led_preset[4].speed: out of range (0–100)");

    // A colour set is not an animation: a preset has its own colours.
    let rec = LedPresetRecord { effect: Some(LedEffect::FourColours), ..Default::default() };
    assert_eq!(err(rec, &S16), "led_preset[4].effect: out of range (0–15)");
    let rec = LedPresetRecord { effect: Some(LedEffect::Ripple), ..Default::default() };
    assert_eq!(rec.resolve(4, &S16).unwrap().effect, LedEffect::Ripple);

    // The name has the profile name's rules.
    let rec = LedPresetRecord { name: Some(WireText::TooLong(17)), ..Default::default() };
    assert_eq!(err(rec, &S16), "led_preset[4].name: longer than 16 bytes");
    let rec = LedPresetRecord { name: WireText::new("ÁÉÍÓÚÀÈÌ"), ..Default::default() };
    assert_eq!(rec.resolve(4, &S16).unwrap().name.as_str(), "ÁÉÍÓÚÀÈÌ");
}

#[test]
fn a_custom_slot_out_of_range_is_refused() {
    let p = ProfileRecord { leds: Some(LedRef::Custom(16)), ..Default::default() };
    assert_eq!(p.resolve(Slot::Stored(1), &S16).unwrap_err().to_string(), "profile[1].leds: out of range (0–15)");
    let p = ProfileRecord { leds: Some(LedRef::Custom(15)), ..Default::default() };
    assert_eq!(p.resolve(Slot::Game, &S16).unwrap().leds, Some(LedRef::Custom(15)));

    let g = GlobalRecord { leds: Some(LedSetting::Custom(16)), ..Default::default() };
    assert_eq!(g.resolve(&S16).unwrap_err().to_string(), "global.leds: out of range (0–15)");
    let g = GlobalRecord { led_fallback: Some(LedRef::Custom(200)), ..Default::default() };
    assert_eq!(g.resolve(&S16).unwrap_err().to_string(), "global.led_fallback: out of range (0–15)");
    let g = GlobalRecord {
        leds: Some(LedSetting::Builtin(LedEffect::Rainbow)),
        led_fallback: Some(LedRef::Custom(2)),
        ..Default::default()
    };
    let g = g.resolve(&S16).unwrap();
    assert_eq!((g.leds, g.led_fallback), (LedSetting::Builtin(LedEffect::Rainbow), LedRef::Custom(2)));
}

#[test]
fn an_empty_preset_slot_is_found_across_sections() {
    let has = |n: u8| n == 2;
    let p = Profile { leds: Some(LedRef::Custom(3)), ..factory_default(&S16) };
    let e = p.check_presets(SectionId::Profile(5), has).unwrap_err();
    assert_eq!(e.kind, ErrorKind::NoPreset);
    assert_eq!(e.to_string(), "profile[5].leds: no LED preset in this slot");
    let p = Profile { leds: Some(LedRef::Custom(2)), ..factory_default(&S16) };
    assert!(p.check_presets(SectionId::Profile(5), has).is_ok());
    assert!(factory_default(&S16).check_presets(SectionId::GameSlot, has).is_ok());

    let g = Global { leds: LedSetting::Custom(7), ..factory_global(&S16) };
    assert_eq!(g.check_presets(has).unwrap_err().to_string(), "global.leds: no LED preset in this slot");
    let g = Global { led_fallback: LedRef::Custom(7), ..factory_global(&S16) };
    assert_eq!(g.check_presets(has).unwrap_err().to_string(), "global.led_fallback: no LED preset in this slot");
    assert!(factory_global(&S16).check_presets(has).is_ok());
}

/// `resolve_leds`: the global setting, then the profile's own, then the
/// fallback; an empty preset slot is skipped.
#[test]
fn resolve_picks_the_effective_lights() {
    use LedEffect::*;
    let g = |leds, led_fallback| Global { leds, led_fallback, ..factory_global(&S16) };
    let p = |leds| Profile { leds, ..factory_default(&S16) };
    let all = |_| true;
    let none = |_| false;
    let only = |s: u8| move |n: u8| n == s;

    // From profile: the profile's own choice.
    let from = g(LedSetting::FromProfile, LedRef::Builtin(Pressed));
    assert_eq!(resolve_leds(&from, &p(Some(LedRef::Builtin(Ripple))), all), LedRef::Builtin(Ripple));
    assert_eq!(resolve_leds(&from, &p(Some(LedRef::Custom(4))), all), LedRef::Custom(4));
    // No choice: the fallback.
    assert_eq!(resolve_leds(&from, &p(None), all), LedRef::Builtin(Pressed));
    let from_custom = g(LedSetting::FromProfile, LedRef::Custom(1));
    assert_eq!(resolve_leds(&from_custom, &p(None), all), LedRef::Custom(1));
    // The profile's preset is gone: the fallback; that one gone too: Pressed.
    assert_eq!(resolve_leds(&from_custom, &p(Some(LedRef::Custom(4))), only(1)), LedRef::Custom(1));
    assert_eq!(resolve_leds(&from_custom, &p(Some(LedRef::Custom(4))), none), LedRef::Builtin(Pressed));

    // A global built-in wins over the profile.
    let forced = g(LedSetting::Builtin(Symbols), LedRef::Builtin(Pressed));
    assert_eq!(resolve_leds(&forced, &p(Some(LedRef::Custom(4))), all), LedRef::Builtin(Symbols));
    assert_eq!(resolve_leds(&forced, &p(None), none), LedRef::Builtin(Symbols));

    // A global custom preset wins too, while it exists.
    let forced = g(LedSetting::Custom(6), LedRef::Builtin(Static));
    assert_eq!(resolve_leds(&forced, &p(Some(LedRef::Builtin(Chase))), all), LedRef::Custom(6));
    // Gone: the fallback, not the profile's own (the user chose one for all).
    assert_eq!(resolve_leds(&forced, &p(Some(LedRef::Builtin(Chase))), none), LedRef::Builtin(Static));
}

#[test]
fn sections_by_id_include_presets() {
    let rec = LedPresetRecord { name: WireText::new("Blue"), speed: Some(20), ..Default::default() };
    let mut buf = [0u8; MAX_SECTION_LEN];
    let n = encode_section(&rec, &mut buf).unwrap();
    let s = Section::decode(SectionId::LedPreset(9), &buf[..n]).unwrap();
    assert_eq!(s.id(), SectionId::LedPreset(9));
    assert_eq!(s, Section::LedPreset(9, rec.clone()));
    assert_eq!(SectionId::LedPreset(9).max_len(), MAX_LED_PRESET_LEN);
    assert!(matches!(
        decode_section::<LedPresetRecord>(&vec![0xA0; MAX_LED_PRESET_LEN + 1]),
        Err(CodecError::TooLarge)
    ));

    let mut m = rec.clone();
    m.merge_from(&LedPresetRecord { effect: Some(LedEffect::Chase), ..Default::default() });
    assert_eq!(m, LedPresetRecord { effect: Some(LedEffect::Chase), ..rec });
}

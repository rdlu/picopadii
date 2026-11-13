//! The LED theme in the schema (M2 part H; split in M3): the codes, the
//! effect and colours fields, the old values, the preset sections, their
//! validation, and `resolve_leds`. The expected bytes are written by
//! hand from the CDDL, not from the encoder.

use minicbor::Encoder;
use minicbor::encode::write::Cursor;
use padii_boards::KeyId;
use padii_boards::haute42_cosmox::{BOARD, S13, S16, keys};
use padii_config::*;
use std::path::PathBuf;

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

fn section<R: Record>(r: &R) -> Vec<u8> {
    let mut buf = [0u8; MAX_SECTION_LEN];
    let n = encode_section(r, &mut buf).unwrap();
    buf[..n].to_vec()
}

fn fixture(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn fx(effect: LedEffect, speed: u8) -> EffectChoice {
    EffectChoice::Effect(EffectSpeed { effect, speed })
}

#[test]
fn effect_and_colour_set_codes_are_stable() {
    let codes: Vec<(u8, &str)> = LedEffect::ALL.iter().map(|e| (e.code(), e.name())).collect();
    assert_eq!(codes, [(0, "Pressed"), (1, "Static"), (2, "Rainbow"), (3, "Chase"), (4, "Ripple")]);
    // The colour sets keep the codes they had as effects before the split.
    let codes: Vec<(u8, &str)> = ColourSet::ALL.iter().map(|e| (e.code(), e.name())).collect();
    assert_eq!(
        codes,
        [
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
            (29, "Arcade Four"),
            (30, "Red Trio"),
            (32, "Violet Six"),
            (33, "Pastels"),
        ]
    );
    for e in LedEffect::ALL {
        assert_eq!(encode(&e), encode(&e.code()));
        assert_eq!(minicbor::decode::<LedEffect>(&encode(&e.code())).unwrap(), e);
        assert!(e.implemented());
    }
    for s in ColourSet::ALL {
        assert_eq!(encode(&s), encode(&s.code()));
        assert_eq!(minicbor::decode::<ColourSet>(&encode(&s.code())).unwrap(), s);
        // An OLED menu row: at most 12 characters.
        assert!(s.name().len() <= 12, "{}", s.name());
    }
    // A colour set is not an effect, and an effect not a colour set.
    assert!(minicbor::decode::<LedEffect>(&[0x10]).is_err());
    assert!(minicbor::decode::<ColourSet>(&[0x02]).is_err());
    // Codes 5-15 and 34 up are free. 31 (Black Six) is retired: an
    // unknown code, never used again.
    assert!(minicbor::decode::<LedEffect>(&[0x05]).is_err());
    assert!(minicbor::decode::<ColourSet>(&[0x18, 34]).is_err());
    assert!(minicbor::decode::<ColourSet>(&[0x18, 0x1F]).unwrap_err().is_unknown_variant());
    assert!(!ColourSet::ALL.iter().any(|s| s.code() == 31));
    // From 24 up, a code takes two bytes (CBOR: 0x18, then the value).
    assert_eq!(encode(&ColourSet::ArcadeFour), [0x18, 0x1D]);
    assert_eq!(encode(&LedColours::Set(ColourSet::Pastels)), [0x82, 0x01, 0x18, 0x21]);
    assert_eq!(minicbor::decode::<LedColours>(&[0x82, 0x01, 0x18, 0x1E]).unwrap(), LedColours::Set(ColourSet::RedTrio));

    assert_eq!(encode(&EffectSpeed { effect: LedEffect::Ripple, speed: 80 }), [0x82, 0x04, 0x18, 0x50]);
    assert_eq!(encode(&LedColours::Default), [0x81, 0x00]);
    assert_eq!(encode(&LedColours::Set(ColourSet::Lavender)), [0x82, 0x01, 0x12]);
    assert_eq!(encode(&LedColours::Custom(15)), [0x82, 0x02, 0x0F]);
    assert_eq!(encode(&Rgb::new(0x12, 0x34, 0x56)), [0x1A, 0x00, 0x12, 0x34, 0x56]);
    let c = Rgb(0x123456);
    assert_eq!((c.r(), c.g(), c.b()), (0x12, 0x34, 0x56));
    // The speed is required: one encoding for each value.
    assert!(minicbor::decode::<EffectSpeed>(&[0x81, 0x02]).is_err());
}

#[test]
fn the_old_codes_still_decode() {
    use OldLedCode::{Effect, Set};
    assert_eq!(encode(&OldLedRef::Builtin(Effect(LedEffect::Ripple))), [0x82, 0x00, 0x04]);
    assert_eq!(encode(&OldLedRef::Builtin(Set(ColourSet::Lavender))), [0x82, 0x00, 0x12]);
    assert_eq!(encode(&OldLedRef::Custom(3)), [0x82, 0x01, 0x03]);
    assert_eq!(encode(&OldLedSetting::FromProfile), [0x81, 0x00]);
    assert_eq!(encode(&OldLedSetting::Builtin(Set(ColourSet::Symbols))), [0x82, 0x01, 0x11]);
    assert_eq!(encode(&OldLedSetting::Custom(15)), [0x82, 0x02, 0x0F]);
    for (bytes, want) in [
        ([0x82, 0x00, 0x00], OldLedRef::Builtin(Effect(LedEffect::Pressed))),
        ([0x82, 0x00, 0x02], OldLedRef::Builtin(Effect(LedEffect::Rainbow))),
        ([0x82, 0x00, 0x12], OldLedRef::Builtin(Set(ColourSet::Lavender))),
        ([0x82, 0x01, 0x05], OldLedRef::Custom(5)),
    ] {
        assert_eq!(minicbor::decode::<OldLedRef>(&bytes).unwrap(), want);
    }
    // Codes 5-15 were free before too.
    assert!(minicbor::decode::<OldLedRef>(&[0x82, 0x00, 0x05]).unwrap_err().is_unknown_variant());
}

/// The old values map to an effect and colours with the same look
/// (decisions, 2026-10-28): `[0, 18]` Lavender is Pressed + Lavender (a
/// set tinted a pressed key before too),
/// `[0, 2]` Rainbow is Rainbow + the default colours, `[1, slot]` the
/// preset's colours and its old effect.
#[test]
fn an_old_value_keeps_its_look() {
    let p = |leds| ProfileRecord { leds: Some(leds), ..Default::default() }.resolve(Slot::Stored(0), &S16).unwrap();
    let lavender = p(OldLedRef::Builtin(OldLedCode::Set(ColourSet::Lavender)));
    assert_eq!(lavender.led_effect, Some(fx(LedEffect::Pressed, 50)));
    assert_eq!(lavender.led_colours, Some(LedColours::Set(ColourSet::Lavender)));
    let rainbow = p(OldLedRef::Builtin(OldLedCode::Effect(LedEffect::Rainbow)));
    assert_eq!(rainbow.led_effect, Some(fx(LedEffect::Rainbow, 50)));
    assert_eq!(rainbow.led_colours, Some(LedColours::Default));
    let custom = p(OldLedRef::Custom(4));
    assert_eq!(custom.led_effect, Some(EffectChoice::OfPreset(4)));
    assert_eq!(custom.led_colours, Some(LedColours::Custom(4)));
    // The preset's old effect, else Static at 50.
    let chase = EffectSpeed { effect: LedEffect::Chase, speed: 80 };
    assert_eq!(EffectChoice::OfPreset(4).with_preset(Some(chase)), chase);
    assert_eq!(EffectChoice::OfPreset(4).with_preset(None), EffectSpeed::STATIC);
    assert_eq!(fx(LedEffect::Ripple, 9).with_preset(Some(chase)), EffectSpeed { effect: LedEffect::Ripple, speed: 9 });

    // A new field at the same level wins over the old one, field by field.
    let both = ProfileRecord {
        leds: Some(OldLedRef::Builtin(OldLedCode::Set(ColourSet::Lavender))),
        led_effect: Some(EffectSpeed { effect: LedEffect::Ripple, speed: 70 }),
        ..Default::default()
    }
    .resolve(Slot::Stored(0), &S16)
    .unwrap();
    assert_eq!(both.led_effect, Some(fx(LedEffect::Ripple, 70)));
    assert_eq!(both.led_colours, Some(LedColours::Set(ColourSet::Lavender)));
    // Written again, it has the new fields only.
    let rec = both.to_record();
    assert_eq!((rec.leds, rec.led_colours), (None, Some(LedColours::Set(ColourSet::Lavender))));
}

/// The owner's S16 has `leds = [1, 0]` (Pressed for every profile) and
/// `led_fallback = [0, 0]` saved before the split: it still runs
/// Pressed with the default colours, for every profile. A save writes the
/// new fields in place of the old ones.
#[test]
fn the_owners_saved_global_still_runs_pressed() {
    let bytes = fixture("global-s16-old-leds-pressed.cbor");
    let rec: GlobalRecord = decode_section(&bytes).unwrap();
    assert_eq!(rec.leds, Some(OldLedSetting::Builtin(OldLedCode::Effect(LedEffect::Pressed))));
    assert_eq!(rec.led_fallback, Some(OldLedRef::Builtin(OldLedCode::Effect(LedEffect::Pressed))));
    let g = rec.resolve(&S16).unwrap();
    assert_eq!(g.led_effect, Some(EffectChoice::DEFAULT));
    assert_eq!(g.led_colours, Some(LedColours::Default));
    assert_eq!((g.effect_fallback, g.colours_fallback), (EffectChoice::DEFAULT, LedColours::Default));
    let lavender = Profile { led_colours: Some(LedColours::Set(ColourSet::Lavender)), ..factory_default(&S16) };
    let want = LedChoice { effect: EffectChoice::DEFAULT, colours: LedColours::Default };
    assert_eq!(resolve_leds(&g, &lavender, |_| true), want);
    // The save: `[2, 0, 50]`... in the new fields, no old field.
    let sparse = g.to_sparse_record(&S16);
    assert_eq!((sparse.leds, sparse.led_fallback), (None, None));
    assert_eq!(sparse.led_effect, Some(EffectSpeed::DEFAULT));
    assert_eq!(sparse.led_colours, Some(LedColours::Default));
    assert_eq!(GlobalRecord { schema: None, ..sparse }.resolve(&S16).unwrap(), g);

    // The factory record of before the split: "From profile", Pressed.
    // It has the M1 boot keys in full, so its B1 stays the HORI mode
    // over the factory Switch Pro (2026-10-30).
    let old = decode_section::<GlobalRecord>(&fixture("global-s16-before-split.cbor")).unwrap();
    let mut want = factory_global(&S16);
    want.boot_keys.set(keys::B1, Some(InputMode::Switch)).unwrap();
    assert_eq!(old.resolve(&S16).unwrap(), want);
}

#[test]
fn the_factory_leds_are_the_m1_behaviour() {
    let g = factory_global(&S16);
    assert_eq!((g.led_effect, g.led_colours), (None, None));
    assert_eq!((g.effect_fallback, g.colours_fallback), (EffectChoice::DEFAULT, LedColours::Default));
    assert_eq!(EffectChoice::DEFAULT, fx(LedEffect::Pressed, 50));
    let p = factory_default(&S16);
    assert_eq!((p.led_effect, p.led_colours), (None, None));
    assert_eq!(resolve_leds(&g, &p, |_| false), LedChoice::default());
    assert_eq!(LedChoice::default(), LedChoice { effect: EffectChoice::DEFAULT, colours: LedColours::Default });
    // The factory profile writes no LED field, so its hash is unchanged.
    let r = p.to_record();
    assert_eq!((r.leds, r.led_effect, r.led_colours), (None, None, None));
    // The factory global writes none either (fields 11 and 12 are gone
    // from its record since the split).
    let r = g.to_record();
    assert_eq!((r.leds, r.led_fallback, r.led_effect, r.led_colours), (None, None, None, None));
    assert_eq!((r.effect_fallback, r.colours_fallback), (None, None));
}

/// Golden bytes, written by hand: the factory profile with `{14: [2,
/// 0]}`, the colours of preset 0 and the global fallback's effect (what
/// `padctl set profile 0 led_colours=custom:0` sends).
#[test]
fn golden_custom_colours() {
    let p = Profile { led_colours: Some(LedColours::Custom(0)), ..factory_default(&S16) };
    let want = fixture("profile-colours-custom-s16.cbor");
    let factory = fixture("factory-profile-s16.cbor");
    assert_eq!(want[0], factory[0] + 1);
    assert_eq!(&want[1..factory.len()], &factory[1..]);
    assert_eq!(&want[factory.len()..], [0x0E, 0x82, 0x02, 0x00]);
    assert_eq!(section(&p.to_record()), want);
    assert_eq!(decode_section::<ProfileRecord>(&want).unwrap().resolve(Slot::Stored(0), &S16).unwrap(), p);
}

/// Golden bytes, written by hand: the factory profile with
/// `{13: [3, 80], 14: [1, 18]}` (Chase at 80 %, Lavender), and the
/// factory global with `{15: [2, 50], 16: [1, 16], 17: [3, 30],
/// 18: [2, 3]}`.
#[test]
fn golden_split_fields() {
    let p = Profile {
        led_effect: Some(fx(LedEffect::Chase, 80)),
        led_colours: Some(LedColours::Set(ColourSet::Lavender)),
        ..factory_default(&S16)
    };
    let want = fixture("profile-leds-split-s16.cbor");
    let factory = fixture("factory-profile-s16.cbor");
    assert_eq!(want[0], factory[0] + 2);
    assert_eq!(&want[1..factory.len()], &factory[1..]);
    assert_eq!(&want[factory.len()..], [0x0D, 0x82, 0x03, 0x18, 0x50, 0x0E, 0x82, 0x01, 0x12]);
    assert_eq!(section(&p.to_record()), want);
    assert_eq!(decode_section::<ProfileRecord>(&want).unwrap().resolve(Slot::Stored(0), &S16).unwrap(), p);
    assert_ne!(p.content_hash(), factory_default(&S16).content_hash());

    let g = Global {
        led_effect: Some(fx(LedEffect::Rainbow, 50)),
        led_colours: Some(LedColours::Set(ColourSet::FourColours)),
        effect_fallback: fx(LedEffect::Chase, 30),
        colours_fallback: LedColours::Custom(3),
        ..factory_global(&S16)
    };
    let want = fixture("global-leds-split-s16.cbor");
    let factory = fixture("factory-global-s16.cbor");
    assert_eq!(want[0], factory[0] + 4);
    assert_eq!(&want[1..factory.len()], &factory[1..]);
    assert_eq!(
        &want[factory.len()..],
        [0x0F, 0x82, 0x02, 0x18, 0x32, 0x10, 0x82, 0x01, 0x10, 0x11, 0x82, 0x03, 0x18, 0x1E, 0x12, 0x82, 0x02, 0x03]
    );
    assert_eq!(section(&g.to_record()), want);
    assert_eq!(decode_section::<GlobalRecord>(&want).unwrap().resolve(&S16).unwrap(), g);
}

#[test]
fn an_unknown_led_code_is_not_set() {
    // Profile {13: [9, 50], 14: [1, 99], 4: true}: from a newer firmware.
    let bytes = cbor(|e| {
        e.map(3).unwrap().u8(13).unwrap().array(2).unwrap().u8(9).unwrap().u8(50).unwrap();
        e.u8(14).unwrap().array(2).unwrap().u8(1).unwrap().u8(99).unwrap();
        e.u8(4).unwrap().bool(true).unwrap();
    });
    let r: ProfileRecord = decode_section(&bytes).unwrap();
    assert_eq!(r, ProfileRecord { four_way: Some(true), ..Default::default() });
    // Profile {10: [0, 99]}: an old field with an unknown code.
    let bytes = cbor(|e| {
        e.map(1).unwrap().u8(10).unwrap().array(2).unwrap().u8(0).unwrap().u8(99).unwrap();
    });
    assert_eq!(decode_section::<ProfileRecord>(&bytes).unwrap(), ProfileRecord::default());
    // Global {11: [7], 12: [5, 1], 16: [6], 5: 40}: new kinds of values.
    let bytes = cbor(|e| {
        e.map(4).unwrap().u8(11).unwrap().array(1).unwrap().u8(7).unwrap();
        e.u8(12).unwrap().array(2).unwrap().u8(5).unwrap().u8(1).unwrap();
        e.u8(16).unwrap().array(1).unwrap().u8(6).unwrap();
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

/// Black Six (code 31) is retired (owner, 2026-10-28). A pad or a host
/// can still hold it: it reads as "not set", and the fallback applies.
#[test]
fn the_retired_black_six_reads_as_not_set() {
    // `[1, 31]`, a colour set with code 31: an unknown variant.
    let black_six = [0x82, 0x01, 0x18, 0x1F];
    assert!(minicbor::decode::<LedColours>(&black_six).unwrap_err().is_unknown_variant());
    // Global {16: [1, 31], 18: [1, 31], 5: 40}: led_colours and
    // colours_fallback read as not set; the other fields still read.
    let mut bytes = vec![0xA3, 0x10];
    bytes.extend(black_six);
    bytes.push(0x12);
    bytes.extend(black_six);
    bytes.extend([0x05, 0x18, 0x28]);
    let r: GlobalRecord = decode_section(&bytes).unwrap();
    assert_eq!(r, GlobalRecord { led_brightness: Some(40), ..Default::default() });
    // Resolved: no global colours, and the factory fallback colours.
    let g = r.resolve(&S16).unwrap();
    assert_eq!((g.led_colours, g.colours_fallback), (None, LedColours::Default));
    // Profile {14: [1, 31]}: the profile's colours read as not set.
    let mut bytes = vec![0xA1, 0x0E];
    bytes.extend(black_six);
    assert_eq!(decode_section::<ProfileRecord>(&bytes).unwrap(), ProfileRecord::default());
}

#[test]
fn a_preset_is_colours_only() {
    let p = LedPresetRecord::default().resolve(2, &S16).unwrap();
    assert_eq!(p, LedPreset::default());
    assert!(p.colours.is_empty());
    assert_eq!((p.pressed, p.old_effect), (None, None));
    // A new preset writes no effect and no speed.
    let rec = p.to_record();
    assert_eq!((rec.effect, rec.speed), (None, None));
    let back: LedPresetRecord = decode_section(&section(&rec)).unwrap();
    assert_eq!(back.resolve(2, &S16).unwrap(), p);

    // An old record keeps its effect and speed for an old `[1, slot]`.
    let old = LedPresetRecord { effect: Some(LedEffect::Chase), speed: Some(80), ..Default::default() };
    let p = old.resolve(2, &S16).unwrap();
    assert_eq!(p.old_effect, Some(EffectSpeed { effect: LedEffect::Chase, speed: 80 }));
    assert_eq!(p.to_record().resolve(2, &S16).unwrap(), p);
    // A speed alone: the old default effect, Static.
    let old = LedPresetRecord { speed: Some(20), ..Default::default() };
    assert_eq!(old.resolve(2, &S16).unwrap().old_effect, Some(EffectSpeed { effect: LedEffect::Static, speed: 20 }));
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

    // The name has the profile name's rules.
    let rec = LedPresetRecord { name: Some(WireText::TooLong(17)), ..Default::default() };
    assert_eq!(err(rec, &S16), "led_preset[4].name: longer than 16 bytes");
    let rec = LedPresetRecord { name: WireText::new("ÁÉÍÓÚÀÈÌ"), ..Default::default() };
    assert_eq!(rec.resolve(4, &S16).unwrap().name.as_str(), "ÁÉÍÓÚÀÈÌ");
}

#[test]
fn values_out_of_range_are_refused() {
    let p = ProfileRecord { led_colours: Some(LedColours::Custom(16)), ..Default::default() };
    assert_eq!(
        p.resolve(Slot::Stored(1), &S16).unwrap_err().to_string(),
        "profile[1].led_colours: out of range (0–15)"
    );
    let p = ProfileRecord { leds: Some(OldLedRef::Custom(16)), ..Default::default() };
    assert_eq!(p.resolve(Slot::Stored(1), &S16).unwrap_err().to_string(), "profile[1].leds: out of range (0–15)");
    let p =
        ProfileRecord { led_effect: Some(EffectSpeed { effect: LedEffect::Chase, speed: 101 }), ..Default::default() };
    assert_eq!(p.resolve(Slot::Game, &S16).unwrap_err().to_string(), "game.led_effect: out of range (0–100)");
    let p = ProfileRecord { led_colours: Some(LedColours::Custom(15)), ..Default::default() };
    assert_eq!(p.resolve(Slot::Game, &S16).unwrap().led_colours, Some(LedColours::Custom(15)));

    let g = GlobalRecord { leds: Some(OldLedSetting::Custom(16)), ..Default::default() };
    assert_eq!(g.resolve(&S16).unwrap_err().to_string(), "global.leds: out of range (0–15)");
    let g = GlobalRecord { led_fallback: Some(OldLedRef::Custom(200)), ..Default::default() };
    assert_eq!(g.resolve(&S16).unwrap_err().to_string(), "global.led_fallback: out of range (0–15)");
    let g = GlobalRecord { colours_fallback: Some(LedColours::Custom(16)), ..Default::default() };
    assert_eq!(g.resolve(&S16).unwrap_err().to_string(), "global.colours_fallback: out of range (0–15)");
    let g = GlobalRecord {
        effect_fallback: Some(EffectSpeed { effect: LedEffect::Static, speed: 200 }),
        ..Default::default()
    };
    assert_eq!(g.resolve(&S16).unwrap_err().to_string(), "global.effect_fallback: out of range (0–100)");
}

#[test]
fn an_empty_preset_slot_is_found_across_sections() {
    let has = |n: u8| n == 2;
    let p = Profile { led_colours: Some(LedColours::Custom(3)), ..factory_default(&S16) };
    let e = p.check_presets(SectionId::Profile(5), has).unwrap_err();
    assert_eq!(e.kind, ErrorKind::NoPreset);
    assert_eq!(e.to_string(), "profile[5].led_colours: no LED preset in this slot");
    let p = Profile { led_effect: Some(EffectChoice::OfPreset(3)), ..factory_default(&S16) };
    assert_eq!(
        p.check_presets(SectionId::Profile(5), has).unwrap_err().to_string(),
        "profile[5].led_effect: no LED preset in this slot"
    );
    let p = Profile { led_colours: Some(LedColours::Custom(2)), ..factory_default(&S16) };
    assert!(p.check_presets(SectionId::Profile(5), has).is_ok());
    assert!(factory_default(&S16).check_presets(SectionId::GameSlot, has).is_ok());

    let g = Global { led_colours: Some(LedColours::Custom(7)), ..factory_global(&S16) };
    assert_eq!(g.check_presets(has).unwrap_err().to_string(), "global.led_colours: no LED preset in this slot");
    let g = Global { colours_fallback: LedColours::Custom(7), ..factory_global(&S16) };
    assert_eq!(g.check_presets(has).unwrap_err().to_string(), "global.colours_fallback: no LED preset in this slot");
    assert!(factory_global(&S16).check_presets(has).is_ok());
}

/// `resolve_leds`: for the effect and the colours each, the global
/// setting, then the profile's own, then the fallback; an empty preset
/// slot is skipped.
#[test]
fn resolve_picks_the_effect_and_the_colours_each_on_its_own() {
    use LedEffect::*;
    let lavender = LedColours::Set(ColourSet::Lavender);
    let g = |effect, colours| Global { led_effect: effect, led_colours: colours, ..factory_global(&S16) };
    let p = |effect, colours| Profile { led_effect: effect, led_colours: colours, ..factory_default(&S16) };
    let pick = |e, c| LedChoice { effect: e, colours: c };
    let all = |_| true;
    let none = |_| false;

    // From profile: the profile's own, each on its own.
    let from = g(None, None);
    let ripple = Some(fx(Ripple, 50));
    assert_eq!(resolve_leds(&from, &p(ripple, Some(lavender)), all), pick(fx(Ripple, 50), lavender));
    assert_eq!(resolve_leds(&from, &p(ripple, None), all), pick(fx(Ripple, 50), LedColours::Default));
    assert_eq!(resolve_leds(&from, &p(None, Some(lavender)), all), pick(EffectChoice::DEFAULT, lavender));
    // The profile's preset is gone: the fallback.
    let custom = Some(LedColours::Custom(4));
    assert_eq!(resolve_leds(&from, &p(ripple, custom), none), pick(fx(Ripple, 50), LedColours::Default));
    assert_eq!(resolve_leds(&from, &p(ripple, custom), all), pick(fx(Ripple, 50), LedColours::Custom(4)));
    // An old preset value: its effect is skipped with the preset too.
    let old = p(Some(EffectChoice::OfPreset(4)), custom);
    assert_eq!(resolve_leds(&from, &old, all), pick(EffectChoice::OfPreset(4), LedColours::Custom(4)));
    assert_eq!(resolve_leds(&from, &old, none), LedChoice::default());

    // A global effect wins over the profile's; the colours stay its own.
    let forced = g(Some(fx(Chase, 80)), None);
    assert_eq!(resolve_leds(&forced, &p(ripple, Some(lavender)), all), pick(fx(Chase, 80), lavender));
    // Global colours with the profile's effect.
    let forced = g(None, Some(LedColours::Set(ColourSet::Brick)));
    assert_eq!(
        resolve_leds(&forced, &p(ripple, Some(lavender)), all),
        pick(fx(Ripple, 50), LedColours::Set(ColourSet::Brick))
    );
    // A global preset that is gone: the fallback, not the profile's own.
    let forced = Global { colours_fallback: lavender, ..g(None, Some(LedColours::Custom(6))) };
    assert_eq!(
        resolve_leds(&forced, &p(None, Some(LedColours::Set(ColourSet::Grape))), none),
        pick(EffectChoice::DEFAULT, lavender)
    );
}

#[test]
fn sections_by_id_include_presets() {
    let rec = LedPresetRecord { name: WireText::new("Blue"), pressed: Some(Rgb(20)), ..Default::default() };
    let n = section(&rec);
    let s = Section::decode(SectionId::LedPreset(9), &n).unwrap();
    assert_eq!(s.id(), SectionId::LedPreset(9));
    assert_eq!(s, Section::LedPreset(9, rec.clone()));
    assert_eq!(SectionId::LedPreset(9).max_len(), MAX_LED_PRESET_LEN);
    assert!(matches!(
        decode_section::<LedPresetRecord>(&vec![0xA0; MAX_LED_PRESET_LEN + 1]),
        Err(CodecError::TooLarge)
    ));

    let mut m = rec.clone();
    m.merge_from(&LedPresetRecord { colours: Some(KeyMap::new()), ..Default::default() });
    assert_eq!(m, LedPresetRecord { colours: Some(KeyMap::new()), ..rec });

    let mut g = GlobalRecord::default();
    g.merge_from(&GlobalRecord { led_colours: Some(LedColours::Default), ..Default::default() });
    assert_eq!(g.led_colours, Some(LedColours::Default));
    let mut p = ProfileRecord::default();
    p.merge_from(&ProfileRecord { led_effect: Some(EffectSpeed::STATIC), ..Default::default() });
    assert_eq!(p.led_effect, Some(EffectSpeed::STATIC));
}

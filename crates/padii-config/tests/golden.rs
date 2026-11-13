//! Golden bytes: the factory sections of the S16 and the factory
//! profile's hash. Re-blessed in round 9 (2026-10-26):
//! `factory-global-s16.cbor` (the factory quick table lost its four
//! favourites, field 8 has 9 entries); again in round 15 (2026-10-27):
//! the zen cycle (quick code 12) on R3, field 8 has 10 entries; again
//! on 2026-10-28: the factory LED brightness (field 5) is 67, not 37
//! (the brightness became a perceived level, the light stays the same);
//! again on 2026-10-30: the factory boot keys (field 10 has 7 entries:
//! B1 switch-pro, L2 switch, R1 xinput-plus; owner's decision).
//! A change in the encoding fails here; a deliberate one
//! rewrites the fixtures with `PAD_CONFIG_BLESS=1 cargo test -p
//! padii-config --test golden` and is reviewed as a wire change (gamepadii
//! and padii-proto test against the same bytes).

use padii_boards::haute42_cosmox::S16;
use padii_config::*;
use std::path::PathBuf;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
}

fn check<R: Record + PartialEq + core::fmt::Debug>(name: &str, rec: &R) {
    let mut buf = [0u8; MAX_SECTION_LEN];
    let n = encode_section(rec, &mut buf).unwrap();
    let bytes = &buf[..n];
    let path = fixture(name);
    if std::env::var_os("PAD_CONFIG_BLESS").is_some() {
        std::fs::write(&path, bytes).unwrap();
    }
    let want = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert_eq!(bytes, &want[..], "{name}: the encoding changed");
    // The fixture decodes to the same record.
    assert_eq!(&decode_section::<R>(&want).unwrap(), rec);
}

#[test]
fn factory_global() {
    check("factory-global-s16.cbor", &padii_config::factory_global(&S16).to_record());
}

#[test]
fn factory_profile() {
    check("factory-profile-s16.cbor", &factory_default(&S16).to_record());
}

#[test]
fn factory_meta() {
    check("factory-meta.cbor", &padii_config::factory_meta().to_record());
}

#[test]
fn model_id() {
    check("model-s16.cbor", &ModelRecord::for_model(&S16));
}

/// The hash of the factory profile: the CRC-32 of the profile fixture's
/// bytes without field 0 (the schema version), so a host can check it.
#[test]
fn factory_profile_hash() {
    let p = factory_default(&S16);
    let hash = p.content_hash();
    println!("factory profile hash: {hash:#010x}");
    let path = fixture("factory-profile-s16.crc32");
    if std::env::var_os("PAD_CONFIG_BLESS").is_some() {
        std::fs::write(&path, format!("{hash:08x}\n")).unwrap();
    }
    let want = std::fs::read_to_string(&path).unwrap();
    assert_eq!(u32::from_str_radix(want.trim(), 16).unwrap(), hash, "the profile hash changed");

    // The same value from the bytes: the fixture is {0: 1, 1: …, …}; with
    // field 0 left out the map has one entry less.
    let bytes = std::fs::read(fixture("factory-profile-s16.cbor")).unwrap();
    assert_eq!(&bytes[..3], &[0xA9, 0x00, 0x01], "{{0: 1, …}} with 9 fields");
    let mut content = vec![0xA8];
    content.extend_from_slice(&bytes[3..]);
    assert_eq!(padii_config::crc::crc32(&content), hash);

    // A rename or a cycle flag does not touch it: they are another section.
    let renamed = ProfileMeta { name: "Fight".try_into().unwrap(), enabled: false };
    assert_ne!(renamed, padii_config::factory_meta());
    assert_eq!(factory_default(&S16).content_hash(), hash);
}

/// A custom LED preset for the S16: the four face buttons and the
/// shoulder keys in colours, a white press (M2 part H). padii-proto puts
/// the same record in its preset fixtures.
fn sample_preset() -> LedPreset {
    use padii_boards::haute42_cosmox::keys;
    let mut colours = KeyMap::new();
    for (k, c) in [
        (keys::B1, Rgb::new(0, 0, 255)),
        (keys::B2, Rgb::new(255, 0, 0)),
        (keys::B3, Rgb::new(0, 255, 0)),
        (keys::B4, Rgb::new(255, 255, 0)),
        (keys::R1, Rgb::new(255, 0, 255)),
        (keys::L1, Rgb::new(0, 255, 255)),
    ] {
        colours.set(k, c).unwrap();
    }
    LedPreset {
        name: "Arcade".try_into().unwrap(),
        colours,
        pressed: Some(Rgb::new(255, 255, 255)),
        // Written before M3's split: the fixture has fields 3 and 4.
        old_effect: Some(EffectSpeed::STATIC),
    }
}

#[test]
fn led_preset() {
    let p = sample_preset();
    check("led-preset-s16.cbor", &p.to_record());
    assert_eq!(p.to_record().resolve(0, &S16).unwrap(), p);
}

/// A profile that names its lights the old way: the factory profile
/// with custom preset 0 (field 10, `[1, 0]`). It reads as the preset's
/// colours with the preset's old effect, and writes the same bytes.
#[test]
fn profile_with_leds() {
    let p = Profile {
        led_effect: Some(EffectChoice::OfPreset(0)),
        led_colours: Some(LedColours::Custom(0)),
        ..factory_default(&S16)
    };
    check("profile-leds-s16.cbor", &p.to_record());
    // The hash covers the lights.
    assert_ne!(p.content_hash(), factory_default(&S16).content_hash());
}

/// The factory global section as written before the LED fields (11, 12):
/// it still decodes, and resolves to today's factory settings (the LED
/// setting "From profile", the fallback `Pressed`), but its Fn hold of
/// 5 s: the factory hold is 3 s since 2026-10-26, and a written hold is
/// a setting; and its brightness of 37: the factory brightness is 67
/// since 2026-10-28 (a perceived level). Its favourites (B3, B4, R1, L1 → slots 0–3) stay in the
/// quick table: the factory table has none since round 9, and the
/// firmware ignores them. It has the M1 boot keys in full, so its B1
/// stays the HORI mode over the factory Switch Pro (2026-10-30); the
/// keys it does not name (L2, R1) come from the factory set.
#[test]
fn the_global_section_before_the_led_fields() {
    use padii_boards::haute42_cosmox::keys;
    let bytes = std::fs::read(fixture("global-s16-before-leds.cbor")).unwrap();
    let rec: GlobalRecord = decode_section(&bytes).unwrap();
    assert_eq!(rec.leds, None);
    assert_eq!(rec.led_fallback, None);
    assert_eq!(rec.led_effect, None);
    let mut want = Global { fn_hold_ms: 5000, led_brightness: 37, ..padii_config::factory_global(&S16) };
    for (slot, k) in [keys::B3, keys::B4, keys::R1, keys::L1].into_iter().enumerate() {
        want.quick.set(k, QuickFn::Favorite(slot as u8)).unwrap();
    }
    want.boot_keys.set(keys::B1, Some(InputMode::Switch)).unwrap();
    assert_eq!(rec.resolve(&S16).unwrap(), want);
}

/// A profile with the system actions in its shift layer (M2 part C):
/// Fn + a direction key cycles SOCD and the D-pad mode, Fn + the shoulder
/// keys moves the brightness, Fn + B1/B2 the profile, Fn + B3 the LED
/// effect. Codes 4–10 of `KeyAction`.
#[test]
fn profile_with_system_shift_actions() {
    use padii_boards::haute42_cosmox::keys;
    let mut p = factory_default(&S16);
    for (k, a) in [
        (keys::LEFT, KeyAction::SocdCycle),
        (keys::DOWN, KeyAction::DpadCycle),
        (keys::L2, KeyAction::BrightnessDown),
        (keys::R2, KeyAction::BrightnessUp),
        (keys::B3, KeyAction::LedEffectCycle),
        (keys::B1, KeyAction::ProfilePrev),
        (keys::B2, KeyAction::ProfileNext),
    ] {
        p.shift.set(k, a).unwrap();
    }
    check("profile-shift-system-s16.cbor", &p.to_record());
    assert_eq!(p.to_record().resolve(Slot::Stored(0), &S16).unwrap(), p);
    // The host never sees them: the shift map gives nothing for them.
    let (base, _) = p.to_runtime(&S16);
    let shift = p.shift_map(&S16, &base);
    for k in [keys::LEFT, keys::DOWN, keys::L2, keys::R2, keys::B3, keys::B1, keys::B2] {
        assert_eq!(shift.0[S16.key(k).unwrap().gpio as usize], padii_core::Action::None);
    }
}

/// The macros section (2026-11-10): the bytes worked out by hand from
/// RFC 8949 (FIELDS.md, "A step"), not from the encoder. Macro 0 is a
/// quarter circle (Down, Down + Right, Right + West, 17 ms each); index 1
/// has no macro; macro 2 mashes South (2 ms hold, 30 ms wait) with
/// `repeat`; macro 3 is a 1 s pause with `again` `queue`.
#[test]
fn macros_by_hand() {
    use padii_core::{Buttons, Dpad};
    let s = |b: u32, d: u8, hold_ms, wait_ms| Step { buttons: Buttons(b), dpad: Dpad(d), hold_ms, wait_ms };
    let fireball = [s(0, 0b0010, 17, 0), s(0, 0b1010, 17, 0), s(0b100, 0b1000, 17, 0)];
    let mash = [s(1, 0, 2, 30)];
    let pause = [Step::pause(1000)];
    let mut r = MacrosRecord::new();
    r.push(Some(Macro::once(&fireball))).unwrap();
    r.push(None).unwrap();
    r.push(Some(Macro { repeat: true, ..Macro::once(&mash) })).unwrap();
    r.push(Some(Macro { again: Again::Queue.code(), ..Macro::once(&pause) })).unwrap();
    #[rustfmt::skip]
    let want = [
        0xA2,                               // map, 2 pairs
        0x00, 0x01,                         // 0: schema 1
        0x01, 0x84,                         // 1: array of 4
        0xA1, 0x00, 0x83,                   // {0: 3 steps
        0x83, 0x00, 0x02, 0x11,             //   [0, down, 17]
        0x83, 0x00, 0x0A, 0x11,             //   [0, down + right, 17]
        0x83, 0x04, 0x08, 0x11,             //   [west, right, 17]
        0xF6,                               // null
        0xA2, 0x00, 0x81,                   // {0: 1 step
        0x84, 0x01, 0x00, 0x02, 0x18, 0x1E, //   [south, 0, 2, 30]
        0x01, 0xF5,                         //  1: true}
        0xA2, 0x00, 0x81,                   // {0: 1 step
        0x83, 0x00, 0x00, 0x19, 0x03, 0xE8, //   [0, 0, 1000]
        0x02, 0x01,                         //  2: queue}
    ];
    let mut buf = [0u8; MAX_MACROS_LEN];
    let n = encode_macros(&r, &mut buf).unwrap();
    assert_eq!(&buf[..n], &want[..]);
    assert_eq!(decode_section::<MacrosRecord>(&want).unwrap(), r);
    assert_eq!(r.check(), Ok(()));
}

/// A variant (2026-11-11): the bytes worked out by hand from RFC 8949
/// (FIELDS.md, "Variant"), not from the encoder. "UMK3 Scorpion", short
/// "Scorp", macro 0 "Spear": Back, Back + Low Punch (west), 17 ms each.
#[test]
fn variant_by_hand() {
    use padii_core::{Buttons, Dpad};
    let s = |b: u32, d: u8| Step { buttons: Buttons(b), dpad: Dpad(d), hold_ms: 17, wait_ms: 0 };
    let spear = [s(0, 0b0100), s(0b100, 0b0100)];
    let mut v = VariantRecord {
        name: WireText::new("UMK3 Scorpion").unwrap(),
        short: WireText::new("Scorp"),
        ..VariantRecord::new()
    };
    v.macros.push(Some(Macro { name: "Spear", ..Macro::once(&spear) })).unwrap();
    let mut want = vec![0xA4, 0x00, 0x01, 0x01, 0x6D];
    want.extend_from_slice(b"UMK3 Scorpion");
    want.extend_from_slice(&[0x02, 0x65]);
    want.extend_from_slice(b"Scorp");
    #[rustfmt::skip]
    want.extend_from_slice(&[
        0x03, 0x81,                 // 3: array of 1
        0xA2, 0x00, 0x82,           // {0: 2 steps
        0x83, 0x00, 0x04, 0x11,     //   [0, left, 17]
        0x83, 0x04, 0x04, 0x11,     //   [west, left, 17]
        0x03, 0x65,                 //  3: name, 5 bytes}
    ]);
    want.extend_from_slice(b"Spear");
    let mut buf = [0u8; MAX_VARIANT_LEN];
    let n = encode_variant(&v, &mut buf).unwrap();
    assert_eq!(&buf[..n], &want[..]);
    assert_eq!(decode_section::<VariantRecord>(&want).unwrap(), v);
    assert_eq!(v.check(), Ok(()));
}

/// A profile with a variant list and favourites (2026-11-11): fields 18
/// and 19 as byte strings, over the factory profile.
#[test]
fn profile_with_variants() {
    let mut p = factory_default(&S16);
    p.variants = heapless::Vec::from_slice(&[7, 3, 200]).unwrap();
    p.favourites = heapless::Vec::from_slice(&[3]).unwrap();
    let rec = p.to_sparse_record(&S16);
    check("profile-variants-s16.cbor", &rec);
    let bytes = std::fs::read(fixture("profile-variants-s16.cbor")).unwrap();
    // {0: 1, 18: h'0703C8', 19: h'03'}
    assert_eq!(bytes, [0xA3, 0x00, 0x01, 0x12, 0x43, 0x07, 0x03, 0xC8, 0x13, 0x41, 0x03]);
    assert_eq!(rec.resolve(Slot::Stored(5), &S16).unwrap(), p);
    // The hash covers the list.
    assert_ne!(p.content_hash(), factory_default(&S16).content_hash());
}

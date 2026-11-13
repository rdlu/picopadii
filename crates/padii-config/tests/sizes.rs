//! The largest encoding of each section fits its maximum, so a buffer of
//! that length always holds it. `cargo test -p padii-config --test sizes
//! -- --nocapture` prints the sizes and the RAM of the resolved types.

use core::mem::size_of;
use padii_boards::KeyId;
use padii_config::*;

fn len<R: Record>(r: &R) -> usize {
    let mut buf = [0u8; 2048];
    encode_section(r, &mut buf).unwrap()
}

fn text<const N: usize>() -> Option<WireText<N>> {
    Some(WireText::Ok(core::iter::repeat_n('x', N).collect()))
}

/// Key IDs from 255 down: the longest CBOR keys (two bytes).
fn keys<V: Clone, const N: usize>(v: V) -> Option<KeyMap<V, N>> {
    Some(KeyMap((0..N).map(|i| (KeyId(255 - i as u8), v.clone())).collect()))
}

/// The longest action: a two-element array.
const ACTION: KeyAction = KeyAction::Button(Button::Misc1);

fn max_profile() -> ProfileRecord {
    ProfileRecord {
        schema: Some(u16::MAX),
        map: keys(ACTION),
        socd: Some(SocdCode::Off),
        dpad_mode: Some(DpadModeCode::RightStick),
        four_way: Some(true),
        invert_x: Some(true),
        invert_y: Some(true),
        fn_tap: Some(ACTION),
        shift: keys(ACTION),
        mode: Some(InputMode::Learn),
        // Not with field 13: a profile's record has the old field only in
        // place of the new one (`to_record`, `leds::old`). Field 13 is
        // longer.
        leds: None,
        turbo: Some(KeySet((0..MAX_MAP_KEYS).map(|i| KeyId(255 - i as u8)).collect())),
        // Read only: a record that the pad writes never has it
        // (2026-11-11: with the variants, the room is for what the pad
        // writes; a host's record is checked against the limit on its way
        // in).
        rumble_leds: None,
        led_effect: Some(EffectSpeed { effect: LedEffect::Ripple, speed: u8::MAX }),
        led_colours: Some(LedColours::Set(ColourSet::Jewels)),
        rumble_speed: Some(u8::MAX),
        // Every part at its widest; part 2 a colour of 32 bits.
        rumble: Some(RumbleRecord {
            effect: Some(u8::MAX),
            colour: Some(u8::MAX),
            rgb: Some(Rgb(u32::MAX)),
            blink_by: Some(BlinkBy::Depth),
        }),
        // Every key with all four parts, and the default entry, at the
        // widest values that validation passes (2026-11-11; before, colours
        // of 32 bits and steps of two bytes).
        key_colours: Some(KeyColours { default: Some(MAX_KEY_LED), keys: keys(MAX_KEY_LED) }),
        // Every ID: a byte each in the byte string.
        variants: Some(IdList((0..MAX_PROFILE_VARIANTS).map(|i| 255 - i as u8).collect())),
        favourites: Some(IdList((0..MAX_FAVOURITES).map(|i| 255 - i as u8).collect())),
        // The merge (2026-11-13): the widest values.
        added_buttons: Some(false),
        added_sticks: Some(AddedSticks::Swap),
        added_dead_zone: Some(u8::MAX),
        added_gyro: Some(false),
        added_rumble: Some(false),
    }
}

const MAX_KEY_LED: KeyLed = KeyLed::new(Some(Rgb(0xFF_FFFF)), Some(-3), Some(Rgb(0xFF_FFFF)), Some(-3));

fn max_global() -> GlobalRecord {
    GlobalRecord {
        schema: Some(u16::MAX),
        default_profile: Some(u8::MAX),
        theme: text(),
        inverted_bar: Some(true),
        sidebar: Some(Sidebar::Icons),
        led_brightness: Some(u8::MAX),
        fn_hold_ms: Some(u16::MAX),
        keep_layer_open: Some(true),
        quick: keys(QuickFn::Favorite(u8::MAX)),
        default_mode: Some(InputMode::Learn),
        boot_keys: keys(Some(InputMode::Learn)),
        leds: Some(OldLedSetting::Custom(u8::MAX)),
        led_fallback: Some(OldLedRef::Custom(u8::MAX)),
        turbo_rate: Some(u8::MAX),
        zen_tap: Some(false),
        led_effect: Some(EffectSpeed { effect: LedEffect::Ripple, speed: u8::MAX }),
        led_colours: Some(LedColours::Custom(u8::MAX)),
        effect_fallback: Some(EffectSpeed { effect: LedEffect::Ripple, speed: u8::MAX }),
        colours_fallback: Some(LedColours::Custom(u8::MAX)),
        name: text(),
        added: Some(Added::Relay),
    }
}

/// Colours of 32 bits: the longest CBOR number (five bytes).
fn max_preset() -> LedPresetRecord {
    LedPresetRecord {
        schema: Some(u16::MAX),
        name: text(),
        colours: keys(Rgb(u32::MAX)),
        effect: Some(LedEffect::Ripple),
        speed: Some(u8::MAX),
        pressed: Some(Rgb(u32::MAX)),
    }
}

#[test]
fn every_section_fits_its_maximum() {
    let sizes = [
        ("profile", len(&max_profile()), MAX_PROFILE_LEN),
        ("global", len(&max_global()), MAX_GLOBAL_LEN),
        ("meta", len(&ProfileMetaRecord { schema: Some(u16::MAX), name: text(), enabled: Some(true) }), MAX_META_LEN),
        ("model", len(&ModelRecord { schema: Some(u16::MAX), model_id: text() }), MAX_MODEL_LEN),
        ("LED preset", len(&max_preset()), MAX_LED_PRESET_LEN),
    ];
    for (name, n, max) in sizes {
        println!("{name}: at most {n} bytes (limit {max})");
        assert!(n <= max, "{name}: {n} > {max}");
    }
    // The limits: a profile is one value of the settings storage
    // (the storage's largest value, 1024 bytes).
    const { assert!(MAX_PROFILE_LEN <= 1024 && MAX_GLOBAL_LEN <= 512) };
    // A preset goes in one `Put` and one `SectionData` (padii-proto's
    // CHUNK_LEN, 448 bytes).
    const { assert!(MAX_LED_PRESET_LEN <= 448) };
    assert_eq!(
        MAX_SECTION_LEN,
        [MAX_PROFILE_LEN, MAX_GLOBAL_LEN, MAX_META_LEN, MAX_MODEL_LEN, MAX_LED_PRESET_LEN].into_iter().max().unwrap()
    );
}

#[test]
fn the_factory_sections_are_small() {
    let s16 = &padii_boards::haute42_cosmox::S16;
    println!("factory profile: {} bytes", len(&factory_default(s16).to_record()));
    println!("factory global: {} bytes", len(&factory_global(s16).to_record()));
    println!("factory meta: {} bytes", len(&factory_meta().to_record()));
    println!("model: {} bytes", len(&ModelRecord::for_model(s16)));
}

#[test]
fn ram() {
    let sizes = [
        ("Global", size_of::<Global>()),
        ("Profile", size_of::<Profile>()),
        ("ProfileMeta", size_of::<ProfileMeta>()),
        ("GlobalRecord", size_of::<GlobalRecord>()),
        ("ProfileRecord", size_of::<ProfileRecord>()),
        ("LedPreset", size_of::<LedPreset>()),
        ("LedPresetRecord", size_of::<LedPresetRecord>()),
        ("Section", size_of::<Section>()),
        ("MacrosRecord", size_of::<MacrosRecord>()),
        ("LabelsRecord", size_of::<LabelsRecord>()),
        ("ScreenRecord", size_of::<ScreenRecord>()),
        ("ModelRecord", size_of::<ModelRecord>()),
        ("ProfileMetaRecord", size_of::<ProfileMetaRecord>()),
        ("padii_core::PinMap", size_of::<padii_core::PinMap>()),
    ];
    for (name, n) in sizes {
        println!("{name}: {n} bytes");
    }
    // The plan's budget (m2-plan.md, risks): the active profile and the
    // globals in about 2 KB.
    assert!(size_of::<Global>() + size_of::<Profile>() + size_of::<ProfileMeta>() <= 2048);
}

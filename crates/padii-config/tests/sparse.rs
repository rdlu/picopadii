//! Sparse saves (round 9, 2026-10-26): a save writes only the fields that
//! differ from what `resolve` lays the record over, so a changed factory
//! default reaches a saved pad (the Fn hold stayed 5000 ms after the
//! default became 3000, because a save wrote every field).
//!
//! For each field: the factory value writes nothing, another value
//! writes that field alone, and the sparse record resolves to the same
//! value as the full one. Then many random configs (a fixed seed), with
//! the encoded bytes decoded again, as the flash gives them back.

use padii_boards::Model;
use padii_boards::haute42_cosmox::{S13, S16, keys};
use padii_config::*;
use padii_core::{DpadMode, SocdMode};

fn bytes<R: Record>(r: &R) -> Vec<u8> {
    let mut buf = [0u8; MAX_SECTION_LEN];
    let n = encode_section(r, &mut buf).unwrap();
    buf[..n].to_vec()
}

/// The record through the codec, as a save and a load give it.
fn stored<R: Record>(r: &R) -> R {
    decode_section(&bytes(r)).unwrap()
}

/// `{0: 1}`: the schema version alone.
const EMPTY: [u8; 3] = [0xA1, 0x00, 0x01];

fn global_round_trip(g: &Global, model: &Model) {
    let sparse = stored(&g.to_sparse_record(model));
    assert_eq!(sparse.resolve(model).unwrap(), *g, "{sparse:?}");
    assert_eq!(g.to_record().resolve(model).unwrap(), *g);
}

fn profile_round_trip(p: &Profile, model: &Model) {
    let sparse = stored(&p.to_sparse_record(model));
    assert_eq!(sparse.resolve(Slot::Stored(3), model).unwrap(), *p, "{sparse:?}");
    // The hash is the full record's: the same whatever the save wrote.
    assert_eq!(sparse.resolve(Slot::Stored(3), model).unwrap().content_hash(), p.content_hash());
}

#[test]
fn the_factory_config_writes_nothing_but_the_schema() {
    for model in [&S16, &S13] {
        assert_eq!(bytes(&factory_global(model).to_sparse_record(model)), EMPTY);
        assert_eq!(bytes(&factory_default(model).to_sparse_record(model)), EMPTY);
        global_round_trip(&factory_global(model), model);
        profile_round_trip(&factory_default(model), model);
    }
    // A meta record is laid over no name, in the cycle.
    assert_eq!(bytes(&ProfileMeta::default().to_sparse_record()), EMPTY);
    // Slot 0's "Default" is a name: written.
    let m = factory_meta().to_sparse_record();
    assert_eq!(m.enabled, None);
    assert_eq!(stored(&m).resolve(0).unwrap(), factory_meta());
}

/// Each global field changed alone: that field (or map entry) alone is
/// written.
#[test]
fn each_global_field_alone() {
    let f = || factory_global(&S16);
    let mut cases: Vec<(&str, Global)> = vec![
        ("default_profile", Global { default_profile: 5, ..f() }),
        ("theme", Global { theme: "tiny8".try_into().unwrap(), ..f() }),
        ("inverted_bar", Global { inverted_bar: Some(false), ..f() }),
        ("sidebar", Global { sidebar: Some(Sidebar::Icons), ..f() }),
        ("led_brightness", Global { led_brightness: 0, ..f() }),
        ("fn_hold_ms", Global { fn_hold_ms: 5000, ..f() }),
        ("keep_layer_open", Global { keep_layer_open: true, ..f() }),
        ("default_mode", Global { default_mode: InputMode::Hid, ..f() }),
        ("led_effect", Global { led_effect: Some(EffectChoice::Effect(EffectSpeed::STATIC)), ..f() }),
        ("led_colours", Global { led_colours: Some(LedColours::Custom(2)), ..f() }),
        ("effect_fallback", Global { effect_fallback: EffectChoice::Effect(EffectSpeed::STATIC), ..f() }),
        ("colours_fallback", Global { colours_fallback: LedColours::Set(ColourSet::Brick), ..f() }),
        (
            "leds (an old preset effect)",
            Global { led_effect: Some(EffectChoice::OfPreset(2)), led_colours: Some(LedColours::Custom(2)), ..f() },
        ),
        (
            "led_fallback (an old preset effect)",
            Global { effect_fallback: EffectChoice::OfPreset(3), colours_fallback: LedColours::Custom(3), ..f() },
        ),
        ("turbo_rate", Global { turbo_rate: 20, ..f() }),
    ];
    let mut q = f();
    q.quick.set(keys::LEFT, QuickFn::ThemeCycle).unwrap();
    cases.push(("quick", q));
    let mut q = f();
    q.quick.set(keys::RIGHT, QuickFn::None).unwrap();
    cases.push(("quick", q));
    let mut b = f();
    b.boot_keys.set(keys::B1, None).unwrap();
    cases.push(("boot_keys", b));
    let mut b = f();
    b.boot_keys.set(keys::L1, Some(InputMode::Hid)).unwrap();
    cases.push(("boot_keys", b));
    for (field, g) in &cases {
        global_round_trip(g, &S16);
        let r = g.to_sparse_record(&S16);
        // Exactly one field besides the schema.
        assert_eq!(bytes(&r)[0], 0xA2, "{field}: {r:?}");
        if let Some(m) = &r.quick {
            assert_eq!(m.len(), 1, "{field}");
        }
        if let Some(m) = &r.boot_keys {
            assert_eq!(m.len(), 1, "{field}");
        }
    }
}

/// Each profile field changed alone.
#[test]
fn each_profile_field_alone() {
    let f = || factory_default(&S16);
    let set = |s: padii_core::Settings| Profile { settings: s, ..f() };
    let s = f().settings;
    let mut cases: Vec<(&str, Profile)> = vec![
        ("socd", set(padii_core::Settings { socd: SocdMode::Neutral, ..s })),
        ("dpad_mode", set(padii_core::Settings { dpad_mode: DpadMode::LeftStick, ..s })),
        ("four_way", set(padii_core::Settings { four_way: true, ..s })),
        ("invert_x", set(padii_core::Settings { invert_x: true, ..s })),
        ("invert_y", set(padii_core::Settings { invert_y: true, ..s })),
        ("fn_tap", Profile { fn_tap: KeyAction::None, ..f() }),
        ("mode", Profile { mode: Some(InputMode::Switch), ..f() }),
        ("led_effect", Profile { led_effect: Some(EffectChoice::Effect(EffectSpeed::STATIC)), ..f() }),
        ("led_colours", Profile { led_colours: Some(LedColours::Custom(0)), ..f() }),
        (
            "an old preset effect",
            Profile { led_effect: Some(EffectChoice::OfPreset(0)), led_colours: Some(LedColours::Custom(0)), ..f() },
        ),
        ("rumble", Profile { rumble: Rumble::of(RumbleEffect::Dim), ..f() }),
        ("rumble", Profile { rumble: Rumble::of(RumbleEffect::FastChase), ..f() }),
        ("rumble", Profile { rumble: Rumble::of(RumbleEffect::Off), ..f() }),
        ("rumble", Profile { rumble: RumbleLeds::Colour(DEFAULT_RUMBLE_COLOUR).to_rumble(), ..f() }),
    ];
    let mut p = f();
    p.map.set(keys::B1, KeyAction::Button(Button::East)).unwrap();
    cases.push(("map", p));
    let mut p = f();
    p.map.set(keys::A2, KeyAction::None).unwrap();
    cases.push(("map", p));
    let mut p = f();
    p.shift.set(keys::LEFT, KeyAction::SocdCycle).unwrap();
    cases.push(("shift", p));
    let mut p = f();
    p.toggle_turbo(&S16, keys::B1).unwrap();
    p.toggle_turbo(&S16, keys::LEFT).unwrap();
    cases.push(("turbo", p));
    for (field, p) in &cases {
        profile_round_trip(p, &S16);
        let r = p.to_sparse_record(&S16);
        assert_eq!(bytes(&r)[0], 0xA2, "{field}: {r:?}");
        for m in [&r.map].into_iter().flatten() {
            assert_eq!(m.len(), 1, "{field}");
        }
    }
}

#[test]
fn each_meta_field_alone() {
    for m in [
        ProfileMeta { name: "Tekken".try_into().unwrap(), enabled: true },
        ProfileMeta { name: "".try_into().unwrap(), enabled: false },
    ] {
        let r = m.to_sparse_record();
        assert_eq!(bytes(&r)[0], 0xA2, "{r:?}");
        assert_eq!(stored(&r).resolve(4).unwrap(), m);
    }
}

/// The owner's S16 after round 8: a global section with every field
/// written, the Fn hold 5000. It stays 5000 (a stored value is a
/// setting: no migration); the next save from the pad keeps it, because
/// it differs from today's default; set to 3000 (or a factory reset),
/// the save then leaves it out.
#[test]
fn a_hold_saved_at_the_old_default_stays_until_changed() {
    let mut full = factory_global(&S16).to_record();
    full.fn_hold_ms = Some(5000);
    let g = stored(&full).resolve(&S16).unwrap();
    assert_eq!(g.fn_hold_ms, 5000);
    assert_eq!(g.to_sparse_record(&S16).fn_hold_ms, Some(5000));
    let reset = Global { fn_hold_ms: DEFAULT_FN_HOLD_MS, ..g };
    assert_eq!(reset.to_sparse_record(&S16).fn_hold_ms, None);
}

/// A small fixed-seed generator: the same cases on every run.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn coin(&mut self) -> bool {
        self.below(2) == 1
    }
}

fn random_key(r: &mut Rng, model: &Model) -> padii_boards::KeyId {
    model.keys[r.below(model.keys.len() as u64) as usize].id
}

fn random_global(r: &mut Rng, model: &Model) -> Global {
    let mut g = factory_global(model);
    if r.coin() {
        g.default_profile = r.below(MAX_PROFILES as u64) as u8;
    }
    if r.coin() {
        g.theme = ["modern-b", "tiny8", "dos", "x"][r.below(4) as usize].try_into().unwrap();
    }
    g.inverted_bar = [None, Some(false), Some(true)][r.below(3) as usize];
    g.sidebar = [None, Some(Sidebar::Text), Some(Sidebar::Icons)][r.below(3) as usize];
    if r.coin() {
        g.led_brightness = r.below(101) as u8;
    }
    if r.coin() {
        g.fn_hold_ms = [500, 3000, 5000, 10_000][r.below(4) as usize];
    }
    if r.coin() {
        g.keep_layer_open = r.coin();
    }
    for _ in 0..r.below(4) {
        let f = [QuickFn::None, QuickFn::ThemeCycle, QuickFn::SocdCycle, QuickFn::InputMode][r.below(4) as usize];
        g.quick.set(random_key(r, model), f).unwrap();
    }
    if r.coin() {
        g.default_mode = [InputMode::XInput, InputMode::Hid, InputMode::Switch][r.below(3) as usize];
    }
    for _ in 0..r.below(3) {
        let m = [None, Some(InputMode::Hid), Some(InputMode::Keyboard)][r.below(3) as usize];
        let k = random_key(r, model);
        if g.boot_keys.set(k, m).is_err() {
            break;
        }
    }
    if r.coin() {
        (g.led_effect, g.led_colours) = random_leds(r, 1);
    }
    if r.coin() {
        let (e, c) = random_leds(r, 3);
        g.effect_fallback = e.unwrap_or_default();
        g.colours_fallback = c.unwrap_or_default();
    }
    if r.coin() {
        g.turbo_rate = [MIN_TURBO_RATE, DEFAULT_TURBO_RATE, 15, MAX_TURBO_RATE][r.below(4) as usize];
    }
    g
}

fn random_profile(r: &mut Rng, model: &Model) -> Profile {
    let mut p = factory_default(model);
    let actions = [
        KeyAction::None,
        KeyAction::Turbo,
        KeyAction::Button(Button::South),
        KeyAction::Button(Button::Mode),
        KeyAction::Dpad(Direction::Left),
    ];
    for _ in 0..r.below(5) {
        let k = random_key(r, model);
        p.map.set(k, actions[r.below(5) as usize]).unwrap();
    }
    for _ in 0..r.below(4) {
        let k = random_key(r, model);
        p.shift.set(k, actions[r.below(5) as usize]).unwrap();
    }
    let s = &mut p.settings;
    if r.coin() {
        s.socd = [SocdMode::Neutral, SocdMode::LastWins, SocdMode::FirstWins, SocdMode::Off][r.below(4) as usize];
    }
    if r.coin() {
        s.dpad_mode = [DpadMode::Digital, DpadMode::LeftStick, DpadMode::RightStick][r.below(3) as usize];
    }
    s.four_way = r.coin() && r.coin();
    s.invert_x = r.coin() && r.coin();
    s.invert_y = r.coin() && r.coin();
    if r.coin() {
        p.fn_tap = actions[r.below(5) as usize];
    }
    p.mode = [None, Some(InputMode::XInput), Some(InputMode::Switch)][r.below(3) as usize];
    (p.led_effect, p.led_colours) = random_leds(r, 0);
    for _ in 0..r.below(4) {
        let k = random_key(r, model);
        let _ = p.toggle_turbo(model, k);
    }
    p.rumble = [
        Rumble::of(RumbleEffect::Dim),
        Rumble::of(RumbleEffect::Off),
        RumbleLeds::Colour(Rgb(0x12_3456)).to_rumble(),
        Rumble::DEFAULT,
        RumbleLeds::BlinkSet(BlinkBy::Rate, ColourSet::Glacier).to_rumble(),
    ][r.below(5) as usize];
    p
}

/// Many random configs on both models: the sparse record resolves to
/// the same value, and is never longer than the full one.
#[test]
fn random_configs_resolve_the_same() {
    let mut r = Rng(0x9E37_79B9_7F4A_7C15);
    for _ in 0..2000 {
        for model in [&S16, &S13] {
            let g = random_global(&mut r, model);
            global_round_trip(&g, model);
            assert!(bytes(&g.to_sparse_record(model)).len() <= bytes(&g.to_record()).len());
            let p = random_profile(&mut r, model);
            profile_round_trip(&p, model);
            assert!(bytes(&p.to_sparse_record(model)).len() <= bytes(&p.to_record()).len());
        }
    }
}

/// A level's effect and colours: not set, new values, or an old preset
/// value (its effect always with colours, as an old field gives them).
fn random_leds(r: &mut Rng, slot: u8) -> (Option<EffectChoice>, Option<LedColours>) {
    let chase = Some(EffectChoice::Effect(EffectSpeed { effect: LedEffect::Chase, speed: 80 }));
    let set = Some(LedColours::Set(ColourSet::Lavender));
    [
        (None, None),
        (chase, None),
        (None, set),
        (chase, Some(LedColours::Custom(slot))),
        (Some(EffectChoice::OfPreset(slot)), Some(LedColours::Custom(slot))),
        (Some(EffectChoice::OfPreset(slot)), set),
    ][r.below(6) as usize]
}

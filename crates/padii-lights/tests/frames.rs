//! Golden frames: each expected LED value comes from the effect's rule
//! (M3 plan, part B; the effect and colours split of round 18; the rules
//! in `padii-lights`' docs), worked out by hand in the comments, not from
//! the composer's output. Most frames are at brightness 100, where the
//! curve gives each value as it is.

use padii_boards::haute42_cosmox::{S16, keys};
use padii_boards::{Face, Key, KeyId, Labels, Model, ModelStatus, Shape, Size, Status};
use padii_config::{
    BlinkBy, ColourSet, DEFAULT_RUMBLE_SPEED, EffectSpeed, KeyMap, LedEffect, LedPreset, Rgb, Rumble, RumbleColour,
    RumbleEffect, SolidColour, factory_default,
};
use padii_core::{Action, Buttons, PinMap};
use padii_lights::sets::colour_set;
use padii_lights::{
    CAPS_MARK, Colours, Input, KeySet, Layout, Look, MAX_RINGS, Motion, Rgb8, SIGN_MARK, Theme, compose, rumble_ring_ms,
};

const NO_LABELS: Labels = Labels { xbox: None, ps: None, switch: None };

const fn key(id: u8, x: u16, leds: &'static [u8]) -> Key {
    Key {
        id: KeyId(id),
        gpio: id,
        face: Face::Top,
        x,
        y: 100,
        size: Size::Large,
        shape: Shape::Round,
        leds,
        labels: NO_LABELS,
    }
}

/// Four keys in a line, 10 mm apart, on a 30 mm plate. The LED chain
/// runs right to left: LED 3 is under the leftmost key. A key on GPIO
/// `n` has ID `n`.
const LINE: Model = Model {
    id: "test-line",
    name: "Line",
    status: ModelStatus {
        keys: Status::Unverified,
        leds: Status::Unverified,
        positions: Status::Unverified,
        labels: Status::Unverified,
    },
    plate_width: 300,
    plate_height: 200,
    large: 100,
    small: 50,
    jumbo: None,
    fn_key: None,
    keys: &[key(0, 0, &[3]), key(1, 100, &[2]), key(2, 200, &[1]), key(3, 300, &[0])],
};

fn rgb(c: u32) -> Rgb8 {
    let [_, r, g, b] = c.to_be_bytes();
    Rgb8::new(r, g, b)
}

fn s16_pins() -> PinMap {
    factory_default(&S16).to_runtime(&S16).0
}

/// LINE's pins: key 0 (GPIO 0) gives east; the others nothing.
fn line_pins() -> PinMap {
    PinMap::empty().with(0, Action::Button(Buttons::EAST))
}

fn s16_index(id: KeyId) -> usize {
    Layout::new(&S16).index(id).unwrap()
}

/// `effect` at 50 % with `colours`, rumble blink off (the default).
fn look(effect: LedEffect, colours: Colours<'_>) -> Look<'_> {
    Look { effect: EffectSpeed::new(effect), colours, rumble: Rumble::DEFAULT, rumble_speed: DEFAULT_RUMBLE_SPEED }
}

fn new_theme(layout: &Layout, effect: LedEffect, colours: Colours<'_>, pins: &PinMap) -> Theme {
    Theme::new(layout, look(effect, colours), pins)
}

fn frame<const N: usize>(layout: &Layout, theme: &Theme, motion: &Motion, input: Input) -> [Rgb8; N] {
    compose(layout, theme, motion, &input)
}

fn line_frame(theme: &Theme, motion: &Motion, now: u32) -> [Rgb8; 4] {
    frame(&Layout::new(&LINE), theme, motion, Input::new(now, KeySet::EMPTY, 100))
}

/// Updates `motion` for a frame of `input` on LINE, then composes it.
fn line_step(theme: &Theme, motion: &mut Motion, input: Input) -> [Rgb8; 4] {
    let l = Layout::new(&LINE);
    motion.update(&l, theme, &input);
    compose(&l, theme, motion, &input)
}

// --- The layout ----------------------------------------------------------

#[test]
fn distances_come_from_the_key_positions() {
    let l = Layout::new(&S16);
    let (b1, b2) = (s16_index(keys::B1), s16_index(keys::B2));
    // B1 (111.0, 96.0) to B2 (141.0, 90.0): √(300² + 60²) = √93600 = 305.9.
    assert_eq!(l.distance(b1, b2), 305);
    assert_eq!(l.distance(b2, b1), 305);
    assert_eq!(l.distance(b1, b1), 0);
    let line = Layout::new(&LINE);
    assert_eq!((line.distance(0, 3), line.distance(1, 2)), (300, 100));
}

#[test]
fn pins_give_key_indexes() {
    let l = Layout::new(&S16);
    // B1 is GPIO 6, Turbo GPIO 14.
    let set = l.keys_from_pins(1 << 6 | 1 << 14);
    assert_eq!(set, KeySet::EMPTY.with(s16_index(keys::B1)).with(s16_index(keys::TURBO)));
}

// --- Pressed and Static, the default colours --------------------------------

/// The M1 lights at the default 67 % (perceived, CIE L*): Y(67) =
/// ((67 + 16) / 116)³ = 0.3663; idle 0x41 × 0.3663 = 23.8, so 24; white
/// 255 × 0.3663 = 93.4, so 93 (M1 96, M2 94). B1 is LED 8. Pressed with
/// the default colours looks as before the split.
#[test]
fn pressed_is_the_m1_behaviour() {
    let l = Layout::new(&S16);
    let theme = new_theme(&l, LedEffect::Pressed, Colours::Default, &s16_pins());
    let pressed = KeySet::EMPTY.with(s16_index(keys::B1));
    let f: [Rgb8; 16] = frame(&l, &theme, &Motion::new(), Input::new(0, pressed, 67));
    let mut want = [Rgb8::new(0, 0, 24); 16];
    want[8] = Rgb8::new(93, 93, 93);
    assert_eq!(f, want);
    // Brightness 0: dark; over 100: as 100 (0x41 = 65).
    let f: [Rgb8; 16] = frame(&l, &theme, &Motion::new(), Input::new(0, pressed, 0));
    assert_eq!(f, [Rgb8::OFF; 16]);
    let f: [Rgb8; 16] = frame(&l, &theme, &Motion::new(), Input::new(0, KeySet::EMPTY, 200));
    assert_eq!(f, [Rgb8::new(0, 0, 65); 16]);
    // 10 %: Y(10) = (26 / 116)³ = 0.01126; white 2.87, so 3; idle 0.73,
    // so 1.
    let f: [Rgb8; 16] = frame(&l, &theme, &Motion::new(), Input::new(0, pressed, 10));
    let mut want = [Rgb8::new(0, 0, 1); 16];
    want[8] = Rgb8::new(3, 3, 3);
    assert_eq!(f, want);
    // 1 %: Y(1) = 1 / 903.3; white 0.28 and idle 0.07 round to 0, but a
    // lit key stays lit: its strongest channels show 1.
    let f: [Rgb8; 16] = frame(&l, &theme, &Motion::new(), Input::new(0, pressed, 1));
    let mut want = [Rgb8::new(0, 0, 1); 16];
    want[8] = Rgb8::new(1, 1, 1);
    assert_eq!(f, want);
}

/// Static with the default colours: every key the idle blue, and a press
/// changes nothing.
#[test]
fn static_is_the_idle_blue() {
    let l = Layout::new(&S16);
    let theme = new_theme(&l, LedEffect::Static, Colours::Default, &s16_pins());
    let pressed = KeySet::EMPTY.with(s16_index(keys::B1));
    let f: [Rgb8; 16] = frame(&l, &theme, &Motion::new(), Input::new(5000, pressed, 67));
    assert_eq!(f, [Rgb8::new(0, 0, 24); 16]);
}

/// More LEDs than the model has: the extra ones are dark.
#[test]
fn leds_with_no_key_are_dark() {
    let l = Layout::new(&LINE);
    let theme = new_theme(&l, LedEffect::Pressed, Colours::Default, &PinMap::empty());
    let f: [Rgb8; 6] = frame(&l, &theme, &Motion::new(), Input::new(0, KeySet::EMPTY, 100));
    let idle = Rgb8::new(0, 0, 0x41);
    assert_eq!(f, [idle, idle, idle, idle, Rgb8::OFF, Rgb8::OFF]);
}

// --- Rainbow --------------------------------------------------------------

/// LINE: `across` = x × 255 / 300 = 0, 85, 170, 255. Six palette colours
/// (the default colours: the wheel), so u = across × 6 = 0, 510, 1020,
/// 1530 (of 1536); colour u / 256, blended by (u % 256) / 256 into the
/// next.
#[test]
fn rainbow_follows_x_not_the_chain() {
    let theme = new_theme(&Layout::new(&LINE), LedEffect::Rainbow, Colours::Default, &PinMap::empty());
    let f = line_frame(&theme, &Motion::new(), 0);
    // Key 0: u 0, red. LED 3.
    assert_eq!(f[3], rgb(0xFF0000));
    // Key 1: u 510, yellow → green by 254: r = 255 × 2 / 256 = 1.
    assert_eq!(f[2], Rgb8::new(1, 255, 0));
    // Key 2: u 1020, cyan → blue by 252: g = 255 × 4 / 256 = 3.
    assert_eq!(f[1], Rgb8::new(0, 3, 255));
    // Key 3: u 1530, magenta → red by 250: b = 255 × 6 / 256 = 5.
    assert_eq!(f[0], Rgb8::new(255, 0, 5));
}

/// Speed 50: one palette each 200 000 / 50 = 4000 ms. At 1000 ms the
/// shift is 1000 × 1536 / 4000 = 384, so key 0 shows u = 1536 − 384 =
/// 1152: blue → magenta by 128: r = 255 × 128 / 256 = 127. The colour
/// of u 1152 was right of key 0 before: the rainbow moves right.
#[test]
fn rainbow_moves_right() {
    let theme = new_theme(&Layout::new(&LINE), LedEffect::Rainbow, Colours::Default, &PinMap::empty());
    let f = line_frame(&theme, &Motion::new(), 1000);
    assert_eq!(f[3], Rgb8::new(127, 0, 255));
    // One whole cycle later: as at 0.
    assert_eq!(line_frame(&theme, &Motion::new(), 4000), line_frame(&theme, &Motion::new(), 0));
}

/// Rainbow over Four Colours: the palette is the set's colours, the body
/// first: grey 606060, then east red FF0000, south yellow FFC000, north
/// blue 0000FF, west green 00C000 (the set's order). Five colours: u =
/// across × 5 = 0, 425, 850, 1275 (of 1280).
#[test]
fn rainbow_cycles_a_sets_colours() {
    let theme = new_theme(&Layout::new(&LINE), LedEffect::Rainbow, Colours::Set(ColourSet::FourColours), &line_pins());
    let f = line_frame(&theme, &Motion::new(), 0);
    // Key 0: u 0, the body.
    assert_eq!(f[3], rgb(0x606060));
    // Key 1: u 425, red → yellow by 169: g = 192 × 169 / 256 = 126.8, so
    // 126.
    assert_eq!(f[2], Rgb8::new(255, 126, 0));
    // Key 2: u 850, blue → green by 82: g = 192 × 82 / 256 = 61.5, so 61;
    // b = 255 × 174 / 256 = 173.3, so 173.
    assert_eq!(f[1], Rgb8::new(0, 61, 173));
    // Key 3: u 1275, green → grey by 251: r = 96 × 251 / 256 = 94.1; g =
    // (192 × 5 + 96 × 251) / 256 = 97.9; b = 94.1.
    assert_eq!(f[0], Rgb8::new(94, 97, 94));
    // A shell runs between its colour and a quarter of it: Grape 6A0DAD
    // and 1A032B; key 0 shows the first.
    let grape = theme_of(LedEffect::Rainbow, Colours::Set(ColourSet::Grape));
    assert_eq!(line_frame(&grape, &Motion::new(), 0)[3], rgb(0x6A0DAD));
    // u 255 (key 3, two colours: 255 × 2 = 510 − 256): quarter → grape
    // by 254: r = (26 × 2 + 106 × 254) / 256 = 105.4; g = (3 × 2 + 13 ×
    // 254) / 256 = 12.9; b = (43 × 2 + 173 × 254) / 256 = 171.98, so 171.
    assert_eq!(line_frame(&grape, &Motion::new(), 0)[0], Rgb8::new(105, 12, 171));
}

fn theme_of(effect: LedEffect, colours: Colours<'_>) -> Theme {
    new_theme(&Layout::new(&LINE), effect, colours, &line_pins())
}

// --- Chase ------------------------------------------------------------------

/// Speed 50: one key each 10 000 / 50 = 200 ms, in x order. With the
/// default colours the head is the idle blue at its brightest, 0x0000FF,
/// the others a quarter: 0x3F (as before the split).
#[test]
fn chase_runs_in_position_order() {
    let theme = new_theme(&Layout::new(&LINE), LedEffect::Chase, Colours::Default, &PinMap::empty());
    let (head, rest) = (Rgb8::new(0, 0, 255), Rgb8::new(0, 0, 63));
    // 0 ms: key 0 (LED 3). 450 ms: step 2, key 2 (LED 1). 800 ms: step
    // 4, back to key 0.
    assert_eq!(line_frame(&theme, &Motion::new(), 0), [rest, rest, rest, head]);
    assert_eq!(line_frame(&theme, &Motion::new(), 450), [rest, head, rest, rest]);
    assert_eq!(line_frame(&theme, &Motion::new(), 800), [rest, rest, rest, head]);
}

/// Chase over Four Colours: each key at its brightest as the head passes,
/// a quarter of that otherwise. Key 0 red FF0000 (quarter 3F0000); the
/// body 606060 at its brightest is white (quarter 3F3F3F).
#[test]
fn chase_lights_each_key_in_its_own_colour() {
    let theme = theme_of(LedEffect::Chase, Colours::Set(ColourSet::FourColours));
    let grey = rgb(0x3F3F3F);
    assert_eq!(line_frame(&theme, &Motion::new(), 0), [grey, grey, grey, rgb(0xFF0000)]);
    assert_eq!(line_frame(&theme, &Motion::new(), 250), [grey, grey, rgb(0xFFFFFF), rgb(0x3F0000)]);
}

/// The S16's keys with an LED, by x then y (the model file): left
/// (30, 66) L0, l3b (54, 120) L15, down (60, 66) L1, up2 (75, 42) L12,
/// right (84, 81) L2, up (93, 132) L3, b1 (111, 96) L8, b3 (114, 66) L4,
/// l3 (117, 36) L13, r3 (132, 120) L14, b4 (141, 60) L5, b2 (141, 90)
/// L9, r1 (171, 60) L6, r2 (171, 90) L10, l1 (201, 66) L7, l2 (201, 96)
/// L11. The small keys have no LED and are skipped.
#[test]
fn chase_on_the_s16() {
    let l = Layout::new(&S16);
    let theme = new_theme(&l, LedEffect::Chase, Colours::Default, &s16_pins());
    let order = [0, 15, 1, 12, 2, 3, 8, 4, 13, 14, 5, 9, 6, 10, 7, 11];
    for (step, led) in order.iter().enumerate() {
        let f: [Rgb8; 16] = frame(&l, &theme, &Motion::new(), Input::new(200 * step as u32, KeySet::EMPTY, 100));
        let lit: Vec<usize> = (0..16).filter(|i| f[*i] == Rgb8::new(0, 0, 255)).collect();
        assert_eq!(lit, [*led], "step {step}");
    }
}

// --- Ripple -----------------------------------------------------------------

/// Speed 50: the radius grows 50 × 2 / 25 = 4 tenths of a mm per ms. The
/// ring is 100 (the large diameter) wide on each side. Keys at 0, 100,
/// 200, 300 from key 0. The default colours: a white ring over the idle
/// blue (as before the split).
#[test]
fn ripple_rings_spread_from_the_press() {
    let l = Layout::new(&LINE);
    let theme = new_theme(&l, LedEffect::Ripple, Colours::Default, &PinMap::empty());
    let (idle, ring) = (Rgb8::new(0, 0, 0x41), Rgb8::new(255, 255, 255));
    let mut m = Motion::new();
    let at = |now, pins| Input::new(now, l.keys_from_pins(pins), 100);
    // r 0: keys within 100: keys 0 and 1 (LEDs 3, 2).
    assert_eq!(line_step(&theme, &mut m, at(1000, 1)), [idle, idle, ring, ring]);
    // r 200: 100 to 300: keys 1, 2, 3.
    assert_eq!(line_step(&theme, &mut m, at(1050, 1)), [ring, ring, ring, idle]);
    // r 400: 300 to 500: key 3.
    assert_eq!(line_step(&theme, &mut m, at(1100, 1)), [ring, idle, idle, idle]);
    assert_eq!(m.rings(), 1);
    // r 404: past key 0's reach (300) and the width (100): dropped.
    assert_eq!(line_step(&theme, &mut m, at(1101, 1)), [idle; 4]);
    assert_eq!(m.rings(), 0);
    // A held key starts no new ring; a new press does.
    assert_eq!(line_step(&theme, &mut m, at(1200, 1)), [idle; 4]);
    line_step(&theme, &mut m, at(1210, 0));
    // From key 3 at r 0: keys 3 and 2 (LEDs 0, 1).
    assert_eq!(line_step(&theme, &mut m, at(1220, 1 << 3)), [ring, ring, idle, idle]);
}

/// Ripple over Four Colours: each key its colour, and the ring lights a
/// key in its tint: key 0 red FF0000 → FF7F7F; the body 606060 → 96 +
/// 159 / 2 = 175, AFAFAF.
#[test]
fn ripple_rings_in_the_keys_colours() {
    let theme = theme_of(LedEffect::Ripple, Colours::Set(ColourSet::FourColours));
    let mut m = Motion::new();
    let grey = rgb(0x606060);
    let f = line_step(&theme, &mut m, Input::new(1000, KeySet::EMPTY.with(0), 100));
    assert_eq!(f, [grey, grey, rgb(0xAFAFAF), rgb(0xFF7F7F)]);
}

/// At most the newest eight rings (round 18 T1): a ninth press takes the
/// oldest one's place. A pad at rest has no ring once they leave the
/// plate: the ring work of a frame is then none.
#[test]
fn rings_are_capped_and_leave() {
    let l = Layout::new(&S16);
    let theme = new_theme(&l, LedEffect::Ripple, Colours::Default, &s16_pins());
    let mut m = Motion::new();
    for k in 0..12 {
        let input = Input::new(k * 10, KeySet::EMPTY.with(k as usize), 100);
        m.update(&l, &theme, &input);
        assert_eq!(m.rings(), (k as usize + 1).min(MAX_RINGS));
    }
    // The S16's farthest pair is about 180 mm apart: at 0.4 m/s every
    // ring is past it and its width within about 0.5 s.
    let rest = Input::new(1000, KeySet::EMPTY, 100);
    m.update(&l, &theme, &rest);
    assert_eq!(m.rings(), 0);
    let f: [Rgb8; 16] = compose(&l, &theme, &m, &rest);
    assert_eq!(f, [Rgb8::new(0, 0, 0x41); 16]);
}

// --- Colour sets ------------------------------------------------------------

/// Four Colours with Pressed on the S16's factory profile: B1 south (LED
/// 8) yellow, B2 east (LED 9) red, B3 west (LED 4) green, B4 north (LED
/// 5) blue; the other keys the body. A pressed key: each channel halfway
/// to 255. This is the old `[0, 16]` look.
#[test]
fn four_colours_follow_the_logical_button() {
    let l = Layout::new(&S16);
    let theme = new_theme(&l, LedEffect::Pressed, Colours::Set(ColourSet::FourColours), &s16_pins());
    let pressed = KeySet::EMPTY.with(s16_index(keys::B2));
    let f: [Rgb8; 16] = frame(&l, &theme, &Motion::new(), Input::new(0, pressed, 100));
    let mut want = [rgb(0x606060); 16];
    want[8] = rgb(0xFFC000);
    // Red pressed: (255, 0 + 255 / 2, 0 + 255 / 2).
    want[9] = rgb(0xFF7F7F);
    want[4] = rgb(0x00C000);
    want[5] = rgb(0x0000FF);
    assert_eq!(f, want);
    // Static: the same colours, and a press changes nothing.
    let theme = new_theme(&l, LedEffect::Static, Colours::Set(ColourSet::FourColours), &s16_pins());
    let f: [Rgb8; 16] = frame(&l, &theme, &Motion::new(), Input::new(0, pressed, 100));
    want[9] = rgb(0xFF0000);
    assert_eq!(f, want);
}

/// A remapped key keeps the colour of its button: B1's GPIO (6) gives
/// east, so LED 8 is red; B2 (GPIO 7) now gives nothing, the body.
#[test]
fn a_remapped_key_takes_its_buttons_colour() {
    let l = Layout::new(&S16);
    let pins = s16_pins().with(6, Action::Button(Buttons::EAST)).with(7, Action::None);
    let theme = new_theme(&l, LedEffect::Static, Colours::Set(ColourSet::FourColours), &pins);
    let f: [Rgb8; 16] = frame(&l, &theme, &Motion::new(), Input::new(0, KeySet::EMPTY, 100));
    assert_eq!((f[8], f[9]), (rgb(0xFF0000), rgb(0x606060)));
}

/// A shell: one colour on every key; with Pressed a pressed key in its
/// tint.
#[test]
fn a_shell_is_one_colour() {
    let l = Layout::new(&S16);
    let theme = new_theme(&l, LedEffect::Pressed, Colours::Set(ColourSet::Grape), &s16_pins());
    let pressed = KeySet::EMPTY.with(s16_index(keys::LEFT));
    let f: [Rgb8; 16] = frame(&l, &theme, &Motion::new(), Input::new(0, pressed, 100));
    let mut want = [rgb(0x6A0DAD); 16];
    // 0x6A + (0xFF − 0x6A) / 2 = 106 + 74 = 180 (0xB4); 0x0D + 121 = 0x86;
    // 0xAD + 41 = 0xD6.
    want[0] = rgb(0xB486D6);
    assert_eq!(f, want);
}

/// Every set: a shell has one colour and a tint under a press; a clear
/// shell a faint colour and a glow; a full set has button colours. The
/// kinds as the M3 plan's table says.
#[test]
fn every_colour_set_has_its_kind() {
    use ColourSet::*;
    let shells = [Grape, Indigo];
    let clears = [ClearPurple, Glacier, ClearPink];
    for s in ColourSet::ALL {
        let set = colour_set(s);
        assert_eq!(set.is_shell(), shells.contains(&s), "{s:?}");
        assert_eq!(set.is_clear(), clears.contains(&s), "{s:?}");
        let full = !set.buttons.is_empty();
        assert_eq!(full, !shells.contains(&s) && !clears.contains(&s), "{s:?}");
    }
}

/// A clear shell (owner, 2026-10-28): every key the faint colour; with
/// Pressed a pressed key in the glow, not a tint. Clear Purple: 584078,
/// glow E0C8FF.
#[test]
fn a_clear_shell_glows_under_a_press() {
    let l = Layout::new(&S16);
    let theme = new_theme(&l, LedEffect::Pressed, Colours::Set(ColourSet::ClearPurple), &s16_pins());
    let pressed = KeySet::EMPTY.with(s16_index(keys::LEFT));
    let f: [Rgb8; 16] = frame(&l, &theme, &Motion::new(), Input::new(0, pressed, 100));
    let mut want = [rgb(0x584078); 16];
    want[0] = rgb(0xE0C8FF);
    assert_eq!(f, want);
    // Ripple: the ring is the glow too (its pressed colour).
    let theme = new_theme(&l, LedEffect::Ripple, Colours::Set(ColourSet::Glacier), &s16_pins());
    let f: [Rgb8; 16] = frame(&l, &theme, &Motion::new(), Input::new(0, KeySet::EMPTY, 100));
    assert_eq!(f, [rgb(0x386078); 16]);
}

/// Grape and Clear Purple at the default 67 % (owner, 2026-10-28: as two
/// shells they looked the same). Y(67) = 0.3663, each channel `v ×
/// 0.3663`, rounded. Grape 6A0DAD: (38.8, 4.8, 63.4) = (39, 5, 63), a
/// saturated purple; its press tint B486D6: (65.9, 49.1, 78.4) = (66,
/// 49, 78). Clear Purple 584078: (32.2, 23.4, 43.9) = (32, 23, 44), a
/// grey-violet; its glow E0C8FF: (82.0, 73.3, 93.4) = (82, 73, 93).
/// Glacier 386078: (20.5, 35.2, 44.0) = (21, 35, 44); Clear Pink
/// 784058: (44.0, 23.4, 32.2) = (44, 23, 32): blue against pink.
#[test]
fn grape_and_the_clear_shells_differ_at_67() {
    let l = Layout::new(&S16);
    let at_67 = |set, pressed| {
        let theme = new_theme(&l, LedEffect::Pressed, Colours::Set(set), &s16_pins());
        let f: [Rgb8; 16] = frame(&l, &theme, &Motion::new(), Input::new(0, pressed, 67));
        (f[1], f[0])
    };
    let left = KeySet::EMPTY.with(s16_index(keys::LEFT));
    assert_eq!(at_67(ColourSet::Grape, left), (Rgb8::new(39, 5, 63), Rgb8::new(66, 49, 78)));
    assert_eq!(at_67(ColourSet::ClearPurple, left), (Rgb8::new(32, 23, 44), Rgb8::new(82, 73, 93)));
    assert_eq!(at_67(ColourSet::Glacier, KeySet::EMPTY).0, Rgb8::new(21, 35, 44));
    assert_eq!(at_67(ColourSet::ClearPink, KeySet::EMPTY).0, Rgb8::new(44, 23, 32));
}

/// Lavender (the North American SNES): south and east dark purple, north
/// and west lavender.
#[test]
fn lavender_faces() {
    let set = colour_set(ColourSet::Lavender);
    let c = |b| set.colour(Action::Button(b));
    assert_eq!((c(Buttons::SOUTH), c(Buttons::EAST)), (Rgb(0x501490), Rgb(0x501490)));
    assert_eq!((c(Buttons::NORTH), c(Buttons::WEST)), (Rgb(0xB48CFF), Rgb(0xB48CFF)));
    assert_eq!(set.colour(Action::None), set.body);
}

/// `set` with Static on the S16's factory profile, nothing pressed.
fn s16_static(set: ColourSet) -> [Rgb8; 16] {
    let l = Layout::new(&S16);
    let theme = new_theme(&l, LedEffect::Static, Colours::Set(set), &s16_pins());
    frame(&l, &theme, &Motion::new(), Input::new(0, KeySet::EMPTY, 100))
}

/// The S16's factory profile, by LED: B3 west (4), B4 north (5), R1 (6),
/// L1 (7) on top; B1 south (8), B2 east (9), R2 (10), L2 (11) below. The
/// D-pad keys, the stick keys and Start (no LED) give no set colour.
const B3: usize = 4;
const B4: usize = 5;
const R1: usize = 6;
const L1: usize = 7;
const B1: usize = 8;
const B2: usize = 9;
const R2: usize = 10;
const L2: usize = 11;

/// Arcade Four (the Neo Geo): A west red, B south yellow, C north green,
/// D east blue. On the factory map: B3 red, B4 green on top; B1 yellow,
/// B2 blue below; the rest the dim body.
#[test]
fn arcade_four_on_the_factory_map() {
    let mut want = [rgb(0x303030); 16];
    want[B3] = rgb(0xFF0000);
    want[B4] = rgb(0x00C000);
    want[B1] = rgb(0xFFC000);
    want[B2] = rgb(0x0030FF);
    assert_eq!(s16_static(ColourSet::ArcadeFour), want);
}

/// Red Trio (the three-button Mega Drive pad): A B C on B1 B2 R2 red;
/// Start blue has no LED on the S16.
#[test]
fn red_trio_on_the_factory_map() {
    let mut want = [rgb(0x303030); 16];
    for i in [B1, B2, R2] {
        want[i] = rgb(0xE00000);
    }
    assert_eq!(s16_static(ColourSet::RedTrio), want);
    let set = colour_set(ColourSet::RedTrio);
    assert_eq!(set.colour(Action::Button(Buttons::START)), Rgb(0x0030FF));
}

/// Violet Six: the six main keys violet, L1 and L2 the grey body. A
/// pressed key: each channel halfway to 255, (0x50 + 0xAF / 2, 0x28 +
/// 0xD7 / 2, 0xE0 + 0x1F / 2) = (0xA7, 0x93, 0xEF).
#[test]
fn violet_six_on_the_factory_map() {
    let mut want = [rgb(0x505050); 16];
    for i in [B1, B2, R2, B3, B4, R1] {
        want[i] = rgb(0x5028E0);
    }
    assert_eq!(s16_static(ColourSet::VioletSix), want);
    let l = Layout::new(&S16);
    let theme = new_theme(&l, LedEffect::Pressed, Colours::Set(ColourSet::VioletSix), &s16_pins());
    let pressed = KeySet::EMPTY.with(s16_index(keys::R2));
    let f: [Rgb8; 16] = frame(&l, &theme, &Motion::new(), Input::new(0, pressed, 100));
    want[R2] = rgb(0xA793EF);
    assert_eq!(f, want);
}

/// Pastels (the white Japanese Saturn pad): A B C green, yellow, blue;
/// X Y Z light grey; L and R (L1, L2) pink; the rest the white body.
#[test]
fn pastels_on_the_factory_map() {
    let mut want = [rgb(0x707070); 16];
    want[B1] = rgb(0x00C040);
    want[B2] = rgb(0xFFC000);
    want[R2] = rgb(0x0060FF);
    for i in [B3, B4, R1] {
        want[i] = rgb(0xB0B0B0);
    }
    for i in [L1, L2] {
        want[i] = rgb(0xFF60A0);
    }
    assert_eq!(s16_static(ColourSet::Pastels), want);
}

// --- Custom presets: colours only --------------------------------------------

fn preset(colours: &[(u8, u32)], pressed: Option<u32>) -> LedPreset {
    let mut map = KeyMap::new();
    for (k, c) in colours {
        map.set(KeyId(*k), Rgb(*c)).unwrap();
    }
    LedPreset { colours: map, pressed: pressed.map(Rgb), ..LedPreset::default() }
}

/// `Pressed` over the preset's colours: an unnamed key is dark; the
/// preset's pressed colour under a pressed key; with none, a tint of the
/// key's colour.
#[test]
fn custom_pressed_uses_its_colours() {
    let p = preset(&[(0, 0x112233), (2, 0x445566)], Some(0x102030));
    let l = Layout::new(&LINE);
    let theme = new_theme(&l, LedEffect::Pressed, Colours::Custom(&p), &PinMap::empty());
    let f: [Rgb8; 4] = frame(&l, &theme, &Motion::new(), Input::new(0, l.keys_from_pins(1 << 2 | 1 << 3), 100));
    // Key 3 (LED 0) unnamed but pressed: the pressed colour.
    assert_eq!(f, [rgb(0x102030), rgb(0x102030), Rgb8::OFF, rgb(0x112233)]);
    // No pressed colour: the tint, 0x11 + 0xEE / 2 = 0x88, 0x22 + 0x6E =
    // 0x90, 0x33 + 0x66 = 0x99; an unnamed key's tint is 7F7F7F.
    let p = preset(&[(0, 0x112233)], None);
    let theme = new_theme(&l, LedEffect::Pressed, Colours::Custom(&p), &PinMap::empty());
    let f: [Rgb8; 4] = frame(&l, &theme, &Motion::new(), Input::new(0, l.keys_from_pins(1 << 0 | 1 << 1), 100));
    assert_eq!((f[3], f[2]), (rgb(0x889099), rgb(0x7F7F7F)));
}

/// `Static`: a press changes nothing.
#[test]
fn custom_static_ignores_a_press() {
    let p = preset(&[(1, 0x00FF00)], None);
    let l = Layout::new(&LINE);
    let theme = new_theme(&l, LedEffect::Static, Colours::Custom(&p), &PinMap::empty());
    let f: [Rgb8; 4] = frame(&l, &theme, &Motion::new(), Input::new(0, l.keys_from_pins(0b1111), 100));
    assert_eq!(f, [Rgb8::OFF, Rgb8::OFF, rgb(0x00FF00), Rgb8::OFF]);
}

/// The rainbow over the preset's colours: the palette is the named
/// keys' colours by x, here red (key 1) then blue (key 3); 2 × 256 =
/// 512 steps. u = across × 2 = 0, 170, 340, 510.
#[test]
fn custom_rainbow_blends_its_colours() {
    let p = preset(&[(3, 0x0000FF), (1, 0xFF0000)], None);
    let theme = new_theme(&Layout::new(&LINE), LedEffect::Rainbow, Colours::Custom(&p), &PinMap::empty());
    let f = line_frame(&theme, &Motion::new(), 0);
    // u 0: red.
    assert_eq!(f[3], rgb(0xFF0000));
    // u 170: red → blue by 170: r = 255 × 86 / 256 = 85, b = 255 × 170 /
    // 256 = 169.
    assert_eq!(f[2], Rgb8::new(85, 0, 169));
    // u 340: blue → red by 84: r = 255 × 84 / 256 = 83, b = 255 × 172 /
    // 256 = 171.
    assert_eq!(f[1], Rgb8::new(83, 0, 171));
    // u 510: blue → red by 254: r = 253, b = 255 × 2 / 256 = 1.
    assert_eq!(f[0], Rgb8::new(253, 0, 1));
}

/// The chase over the preset's colours at the effect's speed (100: 100
/// ms a key); the ripple's ring in the preset's pressed colour.
#[test]
fn custom_chase_and_ripple() {
    let p = preset(&[(0, 0x0000FF), (1, 0x00FF00), (2, 0xFF0000)], None);
    let l = Layout::new(&LINE);
    let at = |speed| Look {
        effect: EffectSpeed { effect: LedEffect::Chase, speed },
        colours: Colours::Custom(&p),
        rumble: Rumble::DEFAULT,
        rumble_speed: DEFAULT_RUMBLE_SPEED,
    };
    let theme = Theme::new(&l, at(100), &PinMap::empty());
    // 150 ms: step 1, key 1 (LED 2) full; key 3 named nothing: dark.
    assert_eq!(line_frame(&theme, &Motion::new(), 150), [Rgb8::OFF, rgb(0x3F0000), rgb(0x00FF00), rgb(0x00003F)]);
    // Speed 0: still, the head stays on the first key.
    let theme = Theme::new(&l, at(0), &PinMap::empty());
    assert_eq!(line_frame(&theme, &Motion::new(), 150), [Rgb8::OFF, rgb(0x3F0000), rgb(0x003F00), rgb(0x0000FF)]);

    let p = preset(&[(0, 0x000010), (3, 0x000010)], Some(0xFF8000));
    let theme = new_theme(&l, LedEffect::Ripple, Colours::Custom(&p), &PinMap::empty());
    let mut m = Motion::new();
    line_step(&theme, &mut m, Input::new(0, KeySet::EMPTY.with(0), 100));
    // 50 ms at speed 50: r 200, keys 1, 2, 3 in the ring. Key 0 is
    // released: its own colour.
    let ring = rgb(0xFF8000);
    assert_eq!(line_step(&theme, &mut m, Input::new(50, KeySet::EMPTY, 100)), [ring, ring, ring, rgb(0x000010)]);
}

// --- Marks and forced-off keys ----------------------------------------------

/// The Caps Lock mark shows over any effect and a press; a key forced off
/// is dark over everything (the turbo blink's input).
#[test]
fn marks_and_forced_off_keys() {
    let l = Layout::new(&S16);
    let b1 = s16_index(keys::B1);
    for e in LedEffect::ALL {
        for c in [Colours::Default, Colours::Set(ColourSet::Jewels)] {
            let theme = new_theme(&l, e, c, &s16_pins());
            let mut input = Input::new(1234, KeySet::EMPTY.with(b1), 100);
            input.caps = KeySet::EMPTY.with(b1);
            let f: [Rgb8; 16] = frame(&l, &theme, &Motion::new(), input);
            assert_eq!(f[8], rgb(CAPS_MARK.0), "{e:?}");
            input.off = KeySet::EMPTY.with(b1);
            let f: [Rgb8; 16] = frame(&l, &theme, &Motion::new(), input);
            assert_eq!(f[8], Rgb8::OFF, "{e:?}");
            // The sign is over everything, a key forced off too.
            input.sign = KeySet::EMPTY.with(b1);
            let f: [Rgb8; 16] = frame(&l, &theme, &Motion::new(), input);
            assert_eq!(f[8], rgb(SIGN_MARK.0), "{e:?}");
        }
    }
}

// --- Rumble (part E; the blinks of round 18) --------------------------------

/// An effect with its own colour and `Both`.
fn rum(e: RumbleEffect) -> Rumble {
    Rumble::of(e)
}

/// An effect with `blink_by`.
fn rum_by(e: RumbleEffect, by: BlinkBy) -> Rumble {
    Rumble { blink_by: by, ..Rumble::of(e) }
}

/// An effect with an exact colour.
fn rum_rgb(e: RumbleEffect, c: Rgb) -> Rumble {
    Rumble { colour: RumbleColour::Exact(c), ..Rumble::of(e) }
}

/// `Pressed` with the default colours on the S16, B1 (LED 8) pressed: B1
/// white, every other key (B2 is LED 9) the idle blue `000041`. The
/// motion is updated for the frame at `now`. Rumble speed 0: the band
/// from before the speed setting (4 to 12 blinks a second, 8 for depth
/// only), so the numbers below are round 18's.
fn rumble_at(m: &mut Motion, rumble_leds: Rumble, rumble: u8, now: u32, brightness: u8) -> [Rgb8; 16] {
    rumble_at_speed(m, rumble_leds, 0, rumble, now, brightness)
}

/// As [`rumble_at`], at rumble speed `speed`.
fn rumble_at_speed(m: &mut Motion, r: Rumble, speed: u8, rumble: u8, now: u32, brightness: u8) -> [Rgb8; 16] {
    let l = Layout::new(&S16);
    let effect = EffectSpeed::new(LedEffect::Pressed);
    let look = Look { effect, colours: Colours::Default, rumble: r, rumble_speed: speed };
    let theme = Theme::new(&l, look, &s16_pins());
    let mut input = Input::new(now, KeySet::EMPTY.with(s16_index(keys::B1)), brightness);
    input.rumble = rumble;
    m.update(&l, &theme, &input);
    compose(&l, &theme, m, &input)
}

fn rumble_frame(rumble: u8, rumble_leds: Rumble, brightness: u8) -> [Rgb8; 16] {
    rumble_at(&mut Motion::new(), rumble_leds, rumble, 0, brightness)
}

const BOTH: BlinkBy = BlinkBy::Both;

/// No rumble: every mode leaves the frame as it is.
#[test]
fn no_rumble_changes_nothing() {
    let plain = rumble_frame(0, rum(RumbleEffect::Off), 100);
    for r in [
        rum(RumbleEffect::Dim),
        rum_rgb(RumbleEffect::Colour, Rgb(0x40C0B0)),
        rum_by(RumbleEffect::Blink, BOTH),
        rum_by(RumbleEffect::BlinkDim, BOTH),
        rum_rgb(RumbleEffect::Blink, Rgb(0x40C0B0)),
        rum(RumbleEffect::FastChase),
    ] {
        assert_eq!(rumble_frame(0, r, 100), plain, "{r:?}");
    }
    assert_eq!((plain[8], plain[9]), (rgb(0xFFFFFF), rgb(0x000041)));
}

/// `Off` ignores rumble at any level.
#[test]
fn rumble_off_ignores_it() {
    assert_eq!(rumble_frame(255, rum(RumbleEffect::Off), 100), rumble_frame(0, rum(RumbleEffect::Off), 100));
}

/// `Dim`: each channel × (255 − level) / 255; off at full rumble.
#[test]
fn rumble_dim_darkens_to_off() {
    // Level 128: white 255 × 127 / 255 = 127; idle blue 65 × 127 / 255
    // = 32.4, so 32.
    let f = rumble_frame(128, rum(RumbleEffect::Dim), 100);
    assert_eq!((f[8], f[9]), (Rgb8::new(127, 127, 127), Rgb8::new(0, 0, 32)));
    // Full rumble: every LED off.
    assert_eq!(rumble_frame(255, rum(RumbleEffect::Dim), 100), [Rgb8::OFF; 16]);
    // The brightness comes after, at 67 % (Y = 0.3663): 127 × 0.3663 =
    // 46.5, so 47; 32 × 0.3663 = 11.7, so 12.
    let f = rumble_frame(128, rum(RumbleEffect::Dim), 67);
    assert_eq!((f[8], f[9]), (Rgb8::new(47, 47, 47), Rgb8::new(0, 0, 12)));
}

/// `Colour`: each channel (v × (255 − level) + c × level) / 255; the
/// colour itself at full rumble, on every key with an LED.
#[test]
fn rumble_colour_blends_to_the_colour() {
    let teal = rum_rgb(RumbleEffect::Colour, Rgb(0x40C0B0));
    // Full rumble: 0x40C0B0 on all 16 LEDs.
    assert_eq!(rumble_frame(255, teal, 100), [rgb(0x40C0B0); 16]);
    // Level 128. White (255, 255, 255) toward (64, 192, 176):
    // r (255 × 127 + 64 × 128) / 255 = (32385 + 8192) / 255 = 159.1, so
    // 159; g (32385 + 24576) / 255 = 223.4, so 223; b (32385 + 22528) / 255 =
    // 215.3, so 215. The idle blue (0, 0, 65): r 64 × 128 / 255 = 32.1, so
    // 32; g 192 × 128 / 255 = 96.4, so 96; b (65 × 127 + 176 × 128) / 255
    // = 30783 / 255 = 120.7, so 120.
    let f = rumble_frame(128, teal, 100);
    assert_eq!((f[8], f[9]), (Rgb8::new(159, 223, 215), Rgb8::new(32, 96, 120)));
    // Full rumble at 67 % (Y = 0.3663): 64 × 0.3663 = 23.4, 192 × 0.3663
    // = 70.3, 176 × 0.3663 = 64.5.
    assert_eq!(rumble_frame(255, teal, 67)[0], Rgb8::new(23, 70, 64));
}

/// Blink off, rate and depth from the strength. Full rumble: depth 255,
/// rate 12 a second (12 000 thousandths). A rumble starts in the off
/// half (phase 500 000 of 1 000 000); the phase goes up 12 000 a ms, so
/// the on half comes after 500 000 / 12 000 = 41.7 ms: at 42 ms.
#[test]
fn blink_off_at_full_rumble() {
    let r = rum_by(RumbleEffect::Blink, BOTH);
    let mut m = Motion::new();
    assert_eq!(rumble_at(&mut m, r, 255, 1000, 100), [Rgb8::OFF; 16]);
    assert_eq!(rumble_at(&mut m, r, 255, 1041, 100), [Rgb8::OFF; 16]);
    let on = rumble_frame(0, rum(RumbleEffect::Off), 100);
    assert_eq!(rumble_at(&mut m, r, 255, 1042, 100), on);
    // Phase 4 000 + 41 × 12 000 = 496 000 at 1083: still on; 1084: off.
    assert_eq!(rumble_at(&mut m, r, 255, 1083, 100), on);
    assert_eq!(rumble_at(&mut m, r, 255, 1084, 100), [Rgb8::OFF; 16]);
    // The rumble stops: the lights are normal; the next one starts off.
    assert_eq!(rumble_at(&mut m, r, 0, 1100, 100), on);
    assert_eq!(rumble_at(&mut m, r, 255, 1110, 100), [Rgb8::OFF; 16]);
}

/// A weaker rumble blinks slower and less deep. Level 128 with both:
/// depth 96 + 159 × 128 / 255 = 96 + 79.8, so 175; rate 4 000 + 8 000 ×
/// 128 / 255 = 4 000 + 4 015.7, so 8 015: the on half after 500 000 /
/// 8 015 = 62.4 ms. In the off half white 255 × 80 / 255 = 80 and the
/// idle blue 65 × 80 / 255 = 20.4, so 20.
#[test]
fn blink_rate_and_depth_follow_the_strength() {
    let mut m = Motion::new();
    let f = rumble_at(&mut m, rum_by(RumbleEffect::Blink, BOTH), 128, 0, 100);
    assert_eq!((f[8], f[9]), (Rgb8::new(80, 80, 80), Rgb8::new(0, 0, 20)));
    assert_eq!(rumble_at(&mut m, rum_by(RumbleEffect::Blink, BOTH), 128, 62, 100)[8], Rgb8::new(80, 80, 80));
    assert_eq!(rumble_at(&mut m, rum_by(RumbleEffect::Blink, BOTH), 128, 63, 100)[8], rgb(0xFFFFFF));
    // Rate only: the full depth, the same rate.
    let mut m = Motion::new();
    assert_eq!(rumble_at(&mut m, rum_by(RumbleEffect::Blink, BlinkBy::Rate), 128, 0, 100), [Rgb8::OFF; 16]);
    assert_eq!(rumble_at(&mut m, rum_by(RumbleEffect::Blink, BlinkBy::Rate), 128, 63, 100)[8], rgb(0xFFFFFF));
    // Depth only: depth 175, the fixed 8 a second: on after 62.5 ms.
    let mut m = Motion::new();
    let r = rum_by(RumbleEffect::Blink, BlinkBy::Depth);
    assert_eq!(rumble_at(&mut m, r, 255, 0, 100), [Rgb8::OFF; 16]);
    assert_eq!(rumble_at(&mut m, r, 255, 62, 100), [Rgb8::OFF; 16]);
    assert_eq!(rumble_at(&mut m, r, 255, 63, 100)[8], rgb(0xFFFFFF));
}

/// Blink dim: three quarters of the depth, so a quarter stays at full
/// rumble: white 255 × 64 / 255 = 64, idle 65 × 64 / 255 = 16.3. Blink
/// colour: the colour in the other half; a solid colour by its code
/// (Purple 9000FF, FIELDS.md); a solid code this build does not know
/// plays Teal 40C0B0.
#[test]
fn blink_dim_colour_and_solid() {
    let f = rumble_frame(255, rum_by(RumbleEffect::BlinkDim, BOTH), 100);
    assert_eq!((f[8], f[9], f[0]), (Rgb8::new(64, 64, 64), Rgb8::new(0, 0, 16), Rgb8::new(0, 0, 16)));
    let f = rumble_frame(255, rum_rgb(RumbleEffect::Blink, Rgb(0x40C0B0)), 100);
    assert_eq!(f, [rgb(0x40C0B0); 16]);
    let purple = Rumble { colour: RumbleColour::Solid(SolidColour::Purple.code()), ..rum(RumbleEffect::Blink) };
    assert_eq!(rumble_frame(255, purple, 100), [rgb(0x9000FF); 16]);
    let unknown = Rumble { colour: RumbleColour::Solid(200), ..rum(RumbleEffect::Blink) };
    assert_eq!(rumble_frame(255, unknown, 100), [rgb(0x40C0B0); 16]);
}

/// A stored effect code this build does not know (a downgrade) plays
/// Blink, with the colour the profile has.
#[test]
fn an_unknown_effect_plays_blink() {
    let unknown = Rumble { effect: 200, ..rum_rgb(RumbleEffect::Blink, Rgb(0x40C0B0)) };
    assert_eq!(rumble_frame(255, unknown, 100), [rgb(0x40C0B0); 16]);
    let unknown = Rumble { effect: 200, ..rum(RumbleEffect::Blink) };
    assert_eq!(rumble_frame(255, unknown, 100), [Rgb8::OFF; 16]);
}

/// A fast effect while the rumble lasts: Chase at 100 % (rumble speed 0;
/// a key each 100 ms) over the lights' colours, no press shown; then the normal lights.
#[test]
fn a_fast_effect_while_the_rumble_lasts() {
    let l = Layout::new(&LINE);
    let look = Look {
        effect: EffectSpeed::new(LedEffect::Pressed),
        colours: Colours::Default,
        rumble: rum(RumbleEffect::FastChase),
        rumble_speed: 0,
    };
    let theme = Theme::new(&l, look, &PinMap::empty());
    let mut m = Motion::new();
    let (head, rest, idle, white) = (rgb(0x0000FF), rgb(0x00003F), rgb(0x000041), rgb(0xFFFFFF));
    let mut input = Input::new(150, KeySet::EMPTY.with(3), 100);
    input.rumble = 40;
    assert_eq!(line_step(&theme, &mut m, input), [rest, rest, head, rest]);
    input.rumble = 0;
    assert_eq!(line_step(&theme, &mut m, input), [white, idle, idle, idle]);
    assert!(!theme.fast_frames(0));
    assert!(theme.fast_frames(1));

    // Earthquake: the fast Ripple. At full rumble the rumble starts a
    // ring each 250 ms from the keys in the chase order; at 100 % the
    // radius grows 8 a ms. A white ring. The shake darkens the one row
    // of LINE the same on every key: the ring keys are the bright ones.
    let look = Look { rumble: rum(RumbleEffect::Earthquake), ..look };
    let theme = Theme::new(&l, look, &PinMap::empty());
    let mut m = Motion::new();
    let mut input = Input::new(1000, KeySet::EMPTY, 100);
    input.rumble = 255;
    // From key 0 at r 0: keys 0 and 1 (LEDs 3 and 2).
    let f = line_step(&theme, &mut m, input);
    assert!(f[0] == f[1] && f[2] == f[3] && f[0] != f[2] && f[2] != white, "{f:?}");
    // 1250: r 2000 from key 0 (gone: past 300 + 100); a new ring at key 1.
    input.now_ms = 1250;
    let f = line_step(&theme, &mut m, input);
    assert!(f[1] == f[2] && f[2] == f[3] && f[0] != f[1], "{f:?}");
    assert_eq!(m.rings(), 1);
    // No blink and no other colour under Dim or Off.
    let plain = Theme::new(&l, Look { rumble: rum(RumbleEffect::Dim), ..look }, &PinMap::empty());
    assert!(!plain.fast_frames(255));
}

/// Rumble changes the Caps Lock mark too; a key forced off stays dark.
#[test]
fn rumble_over_the_mark_under_forced_off() {
    let l = Layout::new(&S16);
    let (b1, b2) = (s16_index(keys::B1), s16_index(keys::B2));
    let with = |r| {
        let effect = EffectSpeed::new(LedEffect::Pressed);
        let look = Look { effect, colours: Colours::Default, rumble: r, rumble_speed: DEFAULT_RUMBLE_SPEED };
        Theme::new(&l, look, &s16_pins())
    };
    let mut input = Input::new(0, KeySet::EMPTY, 100);
    input.caps = KeySet::EMPTY.with(b1);
    input.off = KeySet::EMPTY.with(b2);
    input.rumble = 255;
    let f: [Rgb8; 16] = frame(&l, &with(rum_rgb(RumbleEffect::Colour, Rgb(0x40C0B0))), &Motion::new(), input);
    assert_eq!((f[8], f[9]), (rgb(0x40C0B0), Rgb8::OFF));
    // Dim at 128: the mark 00C000 gives 192 × 127 / 255 = 95.6, so 95.
    input.rumble = 128;
    let f: [Rgb8; 16] = frame(&l, &with(rum(RumbleEffect::Dim)), &Motion::new(), input);
    assert_eq!((f[8], f[9]), (Rgb8::new(0, 95, 0), Rgb8::OFF));
}

// --- The rumble speed (round 20) ---------------------------------------------

/// Speed 100, rate only, full rumble: 30 blinks a second (30 000
/// thousandths). The rumble starts in the off half (phase 500 000); the
/// on half comes after 500 000 / 30 000 = 16.7 ms: at 17 ms (phase
/// 1 010 000, so 10 000). The off half again at 10 000 + 17 × 30 000 =
/// 520 000: at 34 ms; at 33 ms the phase is 490 000, still on.
#[test]
fn speed_100_blinks_30_a_second() {
    let r = rum_by(RumbleEffect::Blink, BlinkBy::Rate);
    let on = rumble_frame(0, rum(RumbleEffect::Off), 100);
    let mut m = Motion::new();
    assert_eq!(rumble_at_speed(&mut m, r, 100, 255, 1000, 100), [Rgb8::OFF; 16]);
    assert_eq!(rumble_at_speed(&mut m, r, 100, 255, 1016, 100), [Rgb8::OFF; 16]);
    assert_eq!(rumble_at_speed(&mut m, r, 100, 255, 1017, 100), on);
    assert_eq!(rumble_at_speed(&mut m, r, 100, 255, 1033, 100), on);
    assert_eq!(rumble_at_speed(&mut m, r, 100, 255, 1034, 100), [Rgb8::OFF; 16]);
}

/// Speed 100, the weakest rumble (level 1): 10 000 + 20 000 × 1 / 255 =
/// 10 078 thousandths; on after 500 000 / 10 078 = 49.6 ms: at 50.
#[test]
fn speed_100_weak_rumble_blinks_10_a_second() {
    let r = rum_by(RumbleEffect::Blink, BlinkBy::Rate);
    let on = rumble_frame(0, rum(RumbleEffect::Off), 100);
    let mut m = Motion::new();
    assert_eq!(rumble_at_speed(&mut m, r, 100, 1, 0, 100), [Rgb8::OFF; 16]);
    assert_eq!(rumble_at_speed(&mut m, r, 100, 1, 49, 100), [Rgb8::OFF; 16]);
    assert_eq!(rumble_at_speed(&mut m, r, 100, 1, 50, 100), on);
}

/// The default speed 50, full rumble. Both: 21 a second; on after
/// 500 000 / 21 000 = 23.8 ms, at 24. Depth only: the band's middle,
/// (7 000 + 21 000) / 2 = 14 000; on after 35.7 ms, at 36. Full depth.
#[test]
fn the_default_speed_blinks_21_and_14_a_second() {
    let on = rumble_frame(0, rum(RumbleEffect::Off), 100);
    let r = rum_by(RumbleEffect::Blink, BOTH);
    let mut m = Motion::new();
    assert_eq!(rumble_at_speed(&mut m, r, DEFAULT_RUMBLE_SPEED, 255, 0, 100), [Rgb8::OFF; 16]);
    assert_eq!(rumble_at_speed(&mut m, r, DEFAULT_RUMBLE_SPEED, 255, 23, 100), [Rgb8::OFF; 16]);
    assert_eq!(rumble_at_speed(&mut m, r, DEFAULT_RUMBLE_SPEED, 255, 24, 100), on);
    let r = rum_by(RumbleEffect::Blink, BlinkBy::Depth);
    let mut m = Motion::new();
    assert_eq!(rumble_at_speed(&mut m, r, DEFAULT_RUMBLE_SPEED, 255, 0, 100), [Rgb8::OFF; 16]);
    assert_eq!(rumble_at_speed(&mut m, r, DEFAULT_RUMBLE_SPEED, 255, 35, 100), [Rgb8::OFF; 16]);
    assert_eq!(rumble_at_speed(&mut m, r, DEFAULT_RUMBLE_SPEED, 255, 36, 100), on);
}

/// A speed over 100 (validation refuses it) counts as 100: 30 a second.
#[test]
fn a_speed_over_100_counts_as_100() {
    let r = rum_by(RumbleEffect::Blink, BlinkBy::Rate);
    let mut m = Motion::new();
    rumble_at_speed(&mut m, r, 200, 255, 0, 100);
    assert_eq!(rumble_at_speed(&mut m, r, 200, 255, 17, 100), rumble_frame(0, rum(RumbleEffect::Off), 100));
}

/// The fast effect's speed is 100 + 1.5 × the rumble speed (owner,
/// round 20 R3). A fast Chase on LINE at 150 ms: speed 0 gives 100 (a
/// key each 100 ms): step 1, the head on key 1 (LED 2). The default 50
/// gives 175 (a key each 10 000 / 175 = 57 ms): step 2, key 2 (LED 1).
/// Speed 100 gives 250 (a key each 40 ms): step 3, key 3 (LED 0).
#[test]
fn the_fast_effect_follows_the_speed() {
    let l = Layout::new(&LINE);
    let (head, rest) = (rgb(0x0000FF), rgb(0x00003F));
    let at = |speed| {
        let look = Look {
            effect: EffectSpeed::new(LedEffect::Pressed),
            colours: Colours::Default,
            rumble: rum(RumbleEffect::FastChase),
            rumble_speed: speed,
        };
        Theme::new(&l, look, &PinMap::empty())
    };
    let mut input = Input::new(150, KeySet::EMPTY, 100);
    input.rumble = 255;
    assert_eq!(line_step(&at(0), &mut Motion::new(), input), [rest, rest, head, rest]);
    assert_eq!(line_step(&at(DEFAULT_RUMBLE_SPEED), &mut Motion::new(), input), [rest, head, rest, rest]);
    assert_eq!(line_step(&at(100), &mut Motion::new(), input), [head, rest, rest, rest]);
}

/// A fast Ripple starts its rings more often at a higher speed: 250 ms
/// at effect speed 100, 25 000 / 175 = 142.9, so 142 ms at 175, and
/// 100 ms at 250. Each ring grows 250 × 2 / 25 = 20 tenths of
/// a mm a ms at 250: 16 mm in a frame of 8 ms, below the S16's ring
/// width (2 × 24 mm), so a ring never jumps over a key.
#[test]
fn a_fast_ripple_rings_more_often() {
    assert_eq!([100, 175, 250].map(rumble_ring_ms), [250, 142, 100]);
}

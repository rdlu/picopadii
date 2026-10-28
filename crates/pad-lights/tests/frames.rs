//! Golden frames: each expected LED value comes from the effect's rule
//! (M3 plan, part B; the rules in `pad-lights`' docs), worked out by
//! hand in the comments, not from the composer's output.

use pad_boards::haute42_cosmox::{S16, keys};
use pad_boards::{Face, Key, KeyId, Labels, Model, ModelStatus, Size, Status};
use pad_config::{KeyMap, LedEffect, LedPreset, Rgb, RumbleLeds, factory_default};
use pad_core::{Action, Buttons, PinMap};
use pad_lights::sets::colour_set;
use pad_lights::{CAPS_MARK, Choice, Input, KeySet, Layout, Rgb8, Ripples, Theme, compose};

const NO_LABELS: Labels = Labels { xbox: None, ps: None, switch: None };

const fn key(id: u8, x: u16, leds: &'static [u8]) -> Key {
    Key { id: KeyId(id), gpio: id, face: Face::Top, x, y: 100, size: Size::Large, leds, labels: NO_LABELS }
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

fn s16_index(id: KeyId) -> usize {
    Layout::new(&S16).index(id).unwrap()
}

fn frame<const N: usize>(layout: &Layout, theme: &Theme, ripples: &Ripples, input: Input) -> [Rgb8; N] {
    compose(layout, theme, ripples, &input)
}

fn line_frame(theme: &Theme, ripples: &Ripples, now: u32) -> [Rgb8; 4] {
    frame(&Layout::new(&LINE), theme, ripples, Input::new(now, KeySet::EMPTY, 100))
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

// --- Pressed and Static ---------------------------------------------------

/// The M1 lights at the default 67 % (perceived, CIE L*): Y(67) =
/// ((67 + 16) / 116)³ = 0.3663; idle 0x41 × 0.3663 = 23.8, so 24; white
/// 255 × 0.3663 = 93.4, so 93 (M1 96, M2 94). B1 is LED 8.
#[test]
fn pressed_is_the_m1_behaviour() {
    let l = Layout::new(&S16);
    let theme = Theme::new(&l, Choice::Builtin(LedEffect::Pressed), &s16_pins());
    let pressed = KeySet::EMPTY.with(s16_index(keys::B1));
    let f: [Rgb8; 16] = frame(&l, &theme, &Ripples::new(), Input::new(0, pressed, 67));
    let mut want = [Rgb8::new(0, 0, 24); 16];
    want[8] = Rgb8::new(93, 93, 93);
    assert_eq!(f, want);
    // Brightness 0: dark; over 100: as 100 (0x41 = 65).
    let f: [Rgb8; 16] = frame(&l, &theme, &Ripples::new(), Input::new(0, pressed, 0));
    assert_eq!(f, [Rgb8::OFF; 16]);
    let f: [Rgb8; 16] = frame(&l, &theme, &Ripples::new(), Input::new(0, KeySet::EMPTY, 200));
    assert_eq!(f, [Rgb8::new(0, 0, 65); 16]);
    // 10 %: Y(10) = (26 / 116)³ = 0.01126; white 2.87, so 3; idle 0.73,
    // so 1.
    let f: [Rgb8; 16] = frame(&l, &theme, &Ripples::new(), Input::new(0, pressed, 10));
    let mut want = [Rgb8::new(0, 0, 1); 16];
    want[8] = Rgb8::new(3, 3, 3);
    assert_eq!(f, want);
    // 1 %: Y(1) = 1 / 903.3; white 0.28 and idle 0.07 round to 0, but a
    // lit key stays lit: its strongest channels show 1.
    let f: [Rgb8; 16] = frame(&l, &theme, &Ripples::new(), Input::new(0, pressed, 1));
    let mut want = [Rgb8::new(0, 0, 1); 16];
    want[8] = Rgb8::new(1, 1, 1);
    assert_eq!(f, want);
}

/// Proposal 2: every key the idle blue, and a press changes nothing.
#[test]
fn static_is_the_idle_blue() {
    let l = Layout::new(&S16);
    let theme = Theme::new(&l, Choice::Builtin(LedEffect::Static), &s16_pins());
    let pressed = KeySet::EMPTY.with(s16_index(keys::B1));
    let f: [Rgb8; 16] = frame(&l, &theme, &Ripples::new(), Input::new(5000, pressed, 67));
    assert_eq!(f, [Rgb8::new(0, 0, 24); 16]);
}

/// More LEDs than the model has: the extra ones are dark.
#[test]
fn leds_with_no_key_are_dark() {
    let l = Layout::new(&LINE);
    let theme = Theme::new(&l, Choice::Builtin(LedEffect::Pressed), &PinMap::empty());
    let f: [Rgb8; 6] = frame(&l, &theme, &Ripples::new(), Input::new(0, KeySet::EMPTY, 100));
    let idle = Rgb8::new(0, 0, 0x41);
    assert_eq!(f, [idle, idle, idle, idle, Rgb8::OFF, Rgb8::OFF]);
}

// --- Rainbow --------------------------------------------------------------

/// LINE: `across` = x × 255 / 300 = 0, 85, 170, 255. Six palette colours,
/// so u = across × 6 = 0, 510, 1020, 1530 (of 1536); colour u / 256,
/// blended by (u % 256) / 256 into the next.
#[test]
fn rainbow_follows_x_not_the_chain() {
    let theme = Theme::new(&Layout::new(&LINE), Choice::Builtin(LedEffect::Rainbow), &PinMap::empty());
    let f = line_frame(&theme, &Ripples::new(), 0);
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
    let theme = Theme::new(&Layout::new(&LINE), Choice::Builtin(LedEffect::Rainbow), &PinMap::empty());
    let f = line_frame(&theme, &Ripples::new(), 1000);
    assert_eq!(f[3], Rgb8::new(127, 0, 255));
    // One whole cycle later: as at 0.
    assert_eq!(line_frame(&theme, &Ripples::new(), 4000), line_frame(&theme, &Ripples::new(), 0));
}

// --- Chase ------------------------------------------------------------------

/// Speed 50: one key each 10 000 / 50 = 200 ms, in x order. The head is
/// 0x0000FF, the others a quarter: 0x3F.
#[test]
fn chase_runs_in_position_order() {
    let theme = Theme::new(&Layout::new(&LINE), Choice::Builtin(LedEffect::Chase), &PinMap::empty());
    let (head, rest) = (Rgb8::new(0, 0, 255), Rgb8::new(0, 0, 63));
    // 0 ms: key 0 (LED 3). 450 ms: step 2, key 2 (LED 1). 800 ms: step
    // 4, back to key 0.
    assert_eq!(line_frame(&theme, &Ripples::new(), 0), [rest, rest, rest, head]);
    assert_eq!(line_frame(&theme, &Ripples::new(), 450), [rest, head, rest, rest]);
    assert_eq!(line_frame(&theme, &Ripples::new(), 800), [rest, rest, rest, head]);
}

/// The S16's keys with an LED, by x then y (the model file): left
/// (30, 66) L0, l3b (54, 120) L15, down (60, 66) L1, up2 (75, 42) L12,
/// right (84, 81) L2, up (93, 132) L3, b3 (111, 66) L4, b1 (111, 96) L8,
/// l3 (126, 36) L13, r3 (132, 120) L14, b4 (141, 60) L5, b2 (141, 90)
/// L9, r1 (171, 60) L6, r2 (171, 90) L10, l1 (201, 66) L7, l2 (201, 96)
/// L11. The small keys have no LED and are skipped.
#[test]
fn chase_on_the_s16() {
    let l = Layout::new(&S16);
    let theme = Theme::new(&l, Choice::Builtin(LedEffect::Chase), &s16_pins());
    let order = [0, 15, 1, 12, 2, 3, 4, 8, 13, 14, 5, 9, 6, 10, 7, 11];
    for (step, led) in order.iter().enumerate() {
        let f: [Rgb8; 16] = frame(&l, &theme, &Ripples::new(), Input::new(200 * step as u32, KeySet::EMPTY, 100));
        let lit: Vec<usize> = (0..16).filter(|i| f[*i] == Rgb8::new(0, 0, 255)).collect();
        assert_eq!(lit, [*led], "step {step}");
    }
}

// --- Ripple -----------------------------------------------------------------

/// Speed 50: the radius grows 50 × 2 / 25 = 4 tenths of a mm per ms. The
/// ring is 100 (the large diameter) wide on each side. Keys at 0, 100,
/// 200, 300 from key 0.
#[test]
fn ripple_rings_spread_from_the_press() {
    let theme = Theme::new(&Layout::new(&LINE), Choice::Builtin(LedEffect::Ripple), &PinMap::empty());
    let (idle, ring) = (Rgb8::new(0, 0, 0x41), Rgb8::new(255, 255, 255));
    let l = Layout::new(&LINE);
    let mut ripples = Ripples::new();
    ripples.update(l.keys_from_pins(1 << 0), 1000);
    // r 0: keys within 100: keys 0 and 1 (LEDs 3, 2).
    assert_eq!(line_frame(&theme, &ripples, 1000), [idle, idle, ring, ring]);
    // r 200: 100 to 300: keys 1, 2, 3.
    assert_eq!(line_frame(&theme, &ripples, 1050), [ring, ring, ring, idle]);
    // r 400: 300 to 500: key 3.
    assert_eq!(line_frame(&theme, &ripples, 1100), [ring, idle, idle, idle]);
    // r 800: none.
    assert_eq!(line_frame(&theme, &ripples, 1200), [idle; 4]);
    // A held key starts no new ring; a new press does.
    ripples.update(l.keys_from_pins(1 << 0), 1200);
    assert_eq!(line_frame(&theme, &ripples, 1200), [idle; 4]);
    ripples.update(l.keys_from_pins(0), 1210);
    ripples.update(l.keys_from_pins(1 << 3), 1220);
    // From key 3 at r 0: keys 3 and 2 (LEDs 0, 1).
    assert_eq!(line_frame(&theme, &ripples, 1220), [ring, ring, idle, idle]);
}

// --- Colour sets ------------------------------------------------------------

/// Four Colours on the S16's factory profile: B1 south (LED 8) yellow, B2
/// east (LED 9) red, B3 west (LED 4) green, B4 north (LED 5) blue; the
/// other keys the body. A pressed key: each channel halfway to 255.
#[test]
fn four_colours_follow_the_logical_button() {
    let l = Layout::new(&S16);
    let theme = Theme::new(&l, Choice::Builtin(LedEffect::FourColours), &s16_pins());
    let pressed = KeySet::EMPTY.with(s16_index(keys::B2));
    let f: [Rgb8; 16] = frame(&l, &theme, &Ripples::new(), Input::new(0, pressed, 100));
    let mut want = [rgb(0x606060); 16];
    want[8] = rgb(0xFFC000);
    // Red pressed: (255, 0 + 255 / 2, 0 + 255 / 2).
    want[9] = rgb(0xFF7F7F);
    want[4] = rgb(0x00C000);
    want[5] = rgb(0x0000FF);
    assert_eq!(f, want);
}

/// A remapped key keeps the colour of its button: B1's GPIO (6) gives
/// east, so LED 8 is red; B2 (GPIO 7) now gives nothing, the body.
#[test]
fn a_remapped_key_takes_its_buttons_colour() {
    let l = Layout::new(&S16);
    let pins = s16_pins().with(6, Action::Button(Buttons::EAST)).with(7, Action::None);
    let theme = Theme::new(&l, Choice::Builtin(LedEffect::FourColours), &pins);
    let f: [Rgb8; 16] = frame(&l, &theme, &Ripples::new(), Input::new(0, KeySet::EMPTY, 100));
    assert_eq!((f[8], f[9]), (rgb(0xFF0000), rgb(0x606060)));
}

/// A shell: one colour on every key; a pressed key in its tint.
#[test]
fn a_shell_is_one_colour() {
    let l = Layout::new(&S16);
    let theme = Theme::new(&l, Choice::Builtin(LedEffect::Grape), &s16_pins());
    let pressed = KeySet::EMPTY.with(s16_index(keys::LEFT));
    let f: [Rgb8; 16] = frame(&l, &theme, &Ripples::new(), Input::new(0, pressed, 100));
    let mut want = [rgb(0x6A0DAD); 16];
    // 0x6A + (0xFF − 0x6A) / 2 = 106 + 74 = 180 (0xB4); 0x0D + 121 = 0x86;
    // 0xAD + 41 = 0xD6.
    want[0] = rgb(0xB486D6);
    assert_eq!(f, want);
}

/// Every set: a shell has no button colours, a full set has some; a
/// non-set code has none. The kinds as the M3 plan's table says.
#[test]
fn every_colour_set_has_its_kind() {
    use LedEffect::*;
    let shells = [Grape, ClearPurple, Glacier, ClearPink, Indigo];
    let full = [FourColours, Symbols, Lavender, DotMatrix, Brick, Primary, BigGreen, Jewels];
    for e in LedEffect::ALL {
        let set = colour_set(e);
        assert_eq!(set.is_some(), !e.is_animation(), "{e:?}");
        if let Some(set) = set {
            assert_eq!(set.is_shell(), shells.contains(&e), "{e:?}");
            assert!(shells.contains(&e) || full.contains(&e), "{e:?}");
        }
    }
}

/// Lavender (the North American SNES): south and east dark purple, north
/// and west lavender.
#[test]
fn lavender_faces() {
    let set = colour_set(LedEffect::Lavender).unwrap();
    let c = |b| set.colour(Action::Button(b));
    assert_eq!((c(Buttons::SOUTH), c(Buttons::EAST)), (Rgb(0x501490), Rgb(0x501490)));
    assert_eq!((c(Buttons::NORTH), c(Buttons::WEST)), (Rgb(0xB48CFF), Rgb(0xB48CFF)));
    assert_eq!(set.colour(Action::None), set.body);
}

// --- Custom presets ---------------------------------------------------------

fn preset(effect: LedEffect, colours: &[(u8, u32)], pressed: Option<u32>) -> LedPreset {
    let mut map = KeyMap::new();
    for (k, c) in colours {
        map.set(KeyId(*k), Rgb(*c)).unwrap();
    }
    LedPreset { colours: map, effect, pressed: pressed.map(Rgb), ..LedPreset::default() }
}

/// `Pressed` over the preset's colours: an unnamed key is dark; the
/// preset's pressed colour under a pressed key.
#[test]
fn custom_pressed_uses_its_colours() {
    let p = preset(LedEffect::Pressed, &[(0, 0x112233), (2, 0x445566)], Some(0x102030));
    let l = Layout::new(&LINE);
    let theme = Theme::new(&l, Choice::Custom(&p), &PinMap::empty());
    let f: [Rgb8; 4] = frame(&l, &theme, &Ripples::new(), Input::new(0, l.keys_from_pins(1 << 2 | 1 << 3), 100));
    // Key 3 (LED 0) unnamed but pressed: the pressed colour.
    assert_eq!(f, [rgb(0x102030), rgb(0x102030), Rgb8::OFF, rgb(0x112233)]);
    // No pressed colour: `Pressed`'s own white.
    let p = preset(LedEffect::Pressed, &[(0, 0x112233)], None);
    let theme = Theme::new(&l, Choice::Custom(&p), &PinMap::empty());
    let f: [Rgb8; 4] = frame(&l, &theme, &Ripples::new(), Input::new(0, l.keys_from_pins(1 << 0), 100));
    assert_eq!(f[3], rgb(0xFFFFFF));
}

/// `Static` with no pressed colour: a press changes nothing.
#[test]
fn custom_static_ignores_a_press() {
    let p = preset(LedEffect::Static, &[(1, 0x00FF00)], None);
    let l = Layout::new(&LINE);
    let theme = Theme::new(&l, Choice::Custom(&p), &PinMap::empty());
    let f: [Rgb8; 4] = frame(&l, &theme, &Ripples::new(), Input::new(0, l.keys_from_pins(0b1111), 100));
    assert_eq!(f, [Rgb8::OFF, Rgb8::OFF, rgb(0x00FF00), Rgb8::OFF]);
}

/// The rainbow over the preset's colours: the palette is the named
/// keys' colours by x, here red (key 1) then blue (key 3); 2 × 256 =
/// 512 steps. u = across × 2 = 0, 170, 340, 510.
#[test]
fn custom_rainbow_blends_its_colours() {
    let p = preset(LedEffect::Rainbow, &[(3, 0x0000FF), (1, 0xFF0000)], None);
    let theme = Theme::new(&Layout::new(&LINE), Choice::Custom(&p), &PinMap::empty());
    let f = line_frame(&theme, &Ripples::new(), 0);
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

/// The chase over the preset's colours at its own speed (100: 100 ms a
/// key); the ripple's ring in the preset's pressed colour.
#[test]
fn custom_chase_and_ripple() {
    let mut p = preset(LedEffect::Chase, &[(0, 0x0000FF), (1, 0x00FF00), (2, 0xFF0000)], None);
    p.speed = 100;
    let theme = Theme::new(&Layout::new(&LINE), Choice::Custom(&p), &PinMap::empty());
    // 150 ms: step 1, key 1 (LED 2) full; key 3 named nothing: dark.
    assert_eq!(line_frame(&theme, &Ripples::new(), 150), [Rgb8::OFF, rgb(0x3F0000), rgb(0x00FF00), rgb(0x00003F)]);
    // Speed 0: still, the head stays on the first key.
    p.speed = 0;
    let theme = Theme::new(&Layout::new(&LINE), Choice::Custom(&p), &PinMap::empty());
    assert_eq!(line_frame(&theme, &Ripples::new(), 150), [Rgb8::OFF, rgb(0x3F0000), rgb(0x003F00), rgb(0x0000FF)]);

    let p = preset(LedEffect::Ripple, &[(0, 0x000010), (3, 0x000010)], Some(0xFF8000));
    let l = Layout::new(&LINE);
    let theme = Theme::new(&l, Choice::Custom(&p), &PinMap::empty());
    let mut ripples = Ripples::new();
    ripples.update(l.keys_from_pins(1 << 0), 0);
    ripples.update(KeySet::EMPTY, 10);
    // 50 ms at speed 50: r 200, keys 1, 2, 3 in the ring. Key 0 is
    // released: its own colour.
    let ring = rgb(0xFF8000);
    assert_eq!(line_frame(&theme, &ripples, 50), [ring, ring, ring, rgb(0x000010)]);
}

// --- Marks and forced-off keys ----------------------------------------------

/// The Caps Lock mark shows over any effect and a press; a key forced off
/// is dark over everything (the turbo blink's input).
#[test]
fn marks_and_forced_off_keys() {
    let l = Layout::new(&S16);
    let b1 = s16_index(keys::B1);
    for e in LedEffect::ALL {
        let theme = Theme::new(&l, Choice::Builtin(e), &s16_pins());
        let mut input = Input::new(1234, KeySet::EMPTY.with(b1), 100);
        input.caps = KeySet::EMPTY.with(b1);
        let f: [Rgb8; 16] = frame(&l, &theme, &Ripples::new(), input);
        assert_eq!(f[8], rgb(CAPS_MARK.0), "{e:?}");
        input.off = KeySet::EMPTY.with(b1);
        let f: [Rgb8; 16] = frame(&l, &theme, &Ripples::new(), input);
        assert_eq!(f[8], Rgb8::OFF, "{e:?}");
    }
}

// --- Rumble (part E) ------------------------------------------------------------

/// `Pressed` on the S16 with B1 (LED 8) pressed: B1 white, every other
/// key (B2 is LED 9) the idle blue `000041`.
fn rumble_frame(rumble: u8, rumble_leds: RumbleLeds, brightness: u8) -> [Rgb8; 16] {
    let l = Layout::new(&S16);
    let theme = Theme::new(&l, Choice::Builtin(LedEffect::Pressed), &s16_pins());
    let mut input = Input::new(0, KeySet::EMPTY.with(s16_index(keys::B1)), brightness);
    input.rumble = rumble;
    input.rumble_leds = rumble_leds;
    frame(&l, &theme, &Ripples::new(), input)
}

/// No rumble: every mode leaves the frame as it is.
#[test]
fn no_rumble_changes_nothing() {
    let plain = rumble_frame(0, RumbleLeds::Off, 100);
    for r in [RumbleLeds::Dim, RumbleLeds::Colour(Rgb(0x40C0B0))] {
        assert_eq!(rumble_frame(0, r, 100), plain, "{r:?}");
    }
    assert_eq!((plain[8], plain[9]), (rgb(0xFFFFFF), rgb(0x000041)));
}

/// `Off` ignores rumble at any level.
#[test]
fn rumble_off_ignores_it() {
    assert_eq!(rumble_frame(255, RumbleLeds::Off, 100), rumble_frame(0, RumbleLeds::Off, 100));
}

/// `Dim`: each channel × (255 − level) / 255; off at full rumble.
#[test]
fn rumble_dim_darkens_to_off() {
    // Level 128: white 255 × 127 / 255 = 127; idle blue 65 × 127 / 255
    // = 32.4, so 32.
    let f = rumble_frame(128, RumbleLeds::Dim, 100);
    assert_eq!((f[8], f[9]), (Rgb8::new(127, 127, 127), Rgb8::new(0, 0, 32)));
    // Full rumble: every LED off.
    assert_eq!(rumble_frame(255, RumbleLeds::Dim, 100), [Rgb8::OFF; 16]);
    // The brightness comes after, at 67 % (Y = 0.3663): 127 × 0.3663 =
    // 46.5, so 47; 32 × 0.3663 = 11.7, so 12.
    let f = rumble_frame(128, RumbleLeds::Dim, 67);
    assert_eq!((f[8], f[9]), (Rgb8::new(47, 47, 47), Rgb8::new(0, 0, 12)));
}

/// `Colour`: each channel (v × (255 − level) + c × level) / 255; the
/// colour itself at full rumble, on every key with an LED.
#[test]
fn rumble_colour_blends_to_the_colour() {
    let teal = RumbleLeds::Colour(Rgb(0x40C0B0));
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

/// Rumble changes the Caps Lock mark too; a key forced off stays dark.
#[test]
fn rumble_over_the_mark_under_forced_off() {
    let l = Layout::new(&S16);
    let theme = Theme::new(&l, Choice::Builtin(LedEffect::Pressed), &s16_pins());
    let (b1, b2) = (s16_index(keys::B1), s16_index(keys::B2));
    let mut input = Input::new(0, KeySet::EMPTY, 100);
    input.caps = KeySet::EMPTY.with(b1);
    input.off = KeySet::EMPTY.with(b2);
    input.rumble = 255;
    input.rumble_leds = RumbleLeds::Colour(Rgb(0x40C0B0));
    let f: [Rgb8; 16] = frame(&l, &theme, &Ripples::new(), input);
    assert_eq!((f[8], f[9]), (rgb(0x40C0B0), Rgb8::OFF));
    // Dim at 128: the mark 00C000 gives 192 × 127 / 255 = 95.6, so 95.
    input.rumble = 128;
    input.rumble_leds = RumbleLeds::Dim;
    let f: [Rgb8; 16] = frame(&l, &theme, &Ripples::new(), input);
    assert_eq!((f[8], f[9]), (Rgb8::new(0, 95, 0), Rgb8::OFF));
}

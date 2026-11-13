//! Round 11: turbo and the zen mode through the firmware's pure parts.
//! Fn + key toggles the key's turbo in the active profile (RAM, the
//! unsaved icon) and the banner says so; the runtime carries the turbo
//! keys to the pipeline and the screen's marks; an explicit shift entry
//! keeps its meaning; the four special keys and Fn never take turbo; a
//! quick Fn tap cycles the zen mode (`zen.rs`).

use pad_rp_host_tests::board::{MODEL, keys};
use pad_rp_host_tests::channel::Actions;
use pad_rp_host_tests::config::{Config, Runtime};
use pad_rp_host_tests::layer::{self, Message};
use pad_rp_host_tests::mode::Mode;
use pad_rp_host_tests::zen::{self, Calm, ZEN_LED_LEVEL};
use padii_boards::KeyId;
use padii_config::*;
use padii_core::{Buttons, Frame, KeyPass, PinSample, Pipeline, SystemKeys};

const MS: u64 = 1000;

fn pin(k: KeyId) -> u64 {
    1 << MODEL.key(k).unwrap().gpio
}

fn p(keys: &[KeyId]) -> PinSample {
    PinSample(keys.iter().fold(0, |m, k| m | pin(*k)))
}

/// The input loop's passes: core 0's part of `main.rs`, with core 1's
/// turbo toggle run at once on `cfg` (as the config service does on a
/// shift press) and the new runtime applied before the next pass.
struct Loop {
    cfg: Config,
    pipeline: Pipeline,
    sys: SystemKeys,
    rt: Runtime,
    before: PinSample,
    messages: Vec<Message>,
    taps: u32,
}

impl Loop {
    fn new(cfg: Config) -> Self {
        let rt = cfg.runtime(&MODEL, Mode::XInput);
        let mut pipeline = Pipeline::new(rt.settings, 0);
        pipeline.turbo.set(rt.turbo_pins, rt.turbo_rate);
        Self { sys: SystemKeys::new(rt.fn_setup), cfg, pipeline, rt, before: PinSample(0), messages: vec![], taps: 0 }
    }

    fn run(&mut self, held: &[KeyId], t: u64) -> (KeyPass, Frame) {
        let s = self.pipeline.debounce(p(held), t);
        let pass = self.sys.update(s, t, false);
        let mut f = Frame::default();
        self.pipeline.map_keys(&pass, t, &self.rt.pin_map, &self.rt.shift_map, &mut f);
        if pass.tapped && self.rt.zen_tap {
            self.taps += 1;
        }
        let down = s.0 & !self.before.0;
        self.before = s;
        let mut toggles = pass.shifted.0 & down & self.rt.shift_turbo;
        while toggles != 0 {
            let gpio = toggles.trailing_zeros() as u8;
            toggles &= toggles - 1;
            let key = MODEL.keys.iter().find(|k| k.gpio == gpio).unwrap().id;
            assert!(self.cfg.profile.fn_toggles_turbo(&MODEL, key));
            let out = layer::toggle_turbo(&mut self.cfg, &MODEL, key);
            assert!(out.changed);
            self.messages.extend(out.message);
            self.rt = self.cfg.runtime(&MODEL, Mode::XInput);
            let (mut pm, mut sm) = (self.rt.pin_map, self.rt.shift_map);
            self.rt.apply(&mut self.pipeline, &mut pm, &mut sm, &mut self.sys);
        }
        (pass, f)
    }
}

#[test]
fn fn_plus_a_key_toggles_its_turbo() {
    let mut lp = Loop::new(Config::factory(&MODEL));
    assert!(!lp.cfg.unsaved());
    // Fn + B1: no button while it is the Fn + key; turbo on, unsaved, the
    // banner.
    lp.run(&[keys::TURBO], 0);
    let (_, f) = lp.run(&[keys::TURBO, keys::B1], MS);
    assert_eq!(f.buttons, Buttons::NONE);
    assert_eq!(lp.messages, [Message::Turbo(keys::B1, true)]);
    assert!(lp.cfg.profile.turbo.contains(keys::B1));
    assert!(lp.cfg.unsaved(), "the unsaved icon until the save key");
    assert_eq!(lp.rt.turbo_pins, pin(keys::B1));
    assert_eq!(lp.rt.turbo_rate, 10);
    let (_, f) = lp.run(&[keys::B1], 2 * MS);
    assert_eq!(f.buttons, Buttons::NONE, "still the Fn + key until released");
    lp.run(&[], 3 * MS);
    // B1 alone now: 10 presses a second, pressed first.
    let start = 10 * MS;
    let mut presses = 0;
    let mut was = false;
    for t in (start..start + 1_000_000).step_by(250) {
        let on = lp.run(&[keys::B1], t).1.buttons == Buttons::SOUTH;
        presses += u32::from(on && !was);
        was = on;
    }
    assert_eq!(presses, 10);
    // Released: off at once.
    assert_eq!(lp.run(&[], 2_000_000).1.buttons, Buttons::NONE);
    // Fn + B1 again: off; B1 is a plain key again.
    lp.run(&[keys::TURBO], 2_100_000);
    lp.run(&[keys::TURBO, keys::B1], 2_101_000);
    lp.run(&[], 2_102_000);
    assert_eq!(lp.messages.last(), Some(&Message::Turbo(keys::B1, false)));
    assert_eq!(lp.rt.turbo_pins, 0);
    for t in [2_200_000, 2_260_000, 2_320_000] {
        assert_eq!(lp.run(&[keys::B1], t).1.buttons, Buttons::SOUTH);
    }
    // Toggled back to what the flash has: nothing unsaved (round 11's
    // rule, through `Config::edit_profile`).
    assert!(!lp.cfg.unsaved());
}

#[test]
fn the_banner_names_the_key() {
    assert_eq!(Message::Turbo(keys::B1, true).text(), ("Turbo", "B1: on".try_into().unwrap()));
    assert_eq!(Message::Turbo(keys::L3B, false).text(), ("Turbo", "L3B: off".try_into().unwrap()));
}

/// A key with an explicit shift entry keeps it; `turbo` as the entry
/// toggles too.
#[test]
fn an_explicit_shift_entry_wins() {
    let mut cfg = Config::factory(&MODEL);
    cfg.profile.shift.set(keys::B1, KeyAction::Button(Button::North)).unwrap();
    cfg.profile.shift.set(keys::B2, KeyAction::Turbo).unwrap();
    cfg.profile.shift.set(keys::LEFT, KeyAction::SocdCycle).unwrap();
    cfg.profile.shift.set(keys::B3, KeyAction::None).unwrap();
    let rt = cfg.runtime(&MODEL, Mode::XInput);
    assert_eq!(rt.shift_turbo & (pin(keys::B1) | pin(keys::LEFT) | pin(keys::B3)), 0);
    assert_ne!(rt.shift_turbo & pin(keys::B2), 0);
    assert_ne!(rt.shift_system & pin(keys::LEFT), 0);
    let mut lp = Loop::new(cfg);
    lp.run(&[keys::TURBO], 0);
    assert_eq!(lp.run(&[keys::TURBO, keys::B1], MS).1.buttons, Buttons::NORTH);
    lp.run(&[keys::TURBO, keys::B1, keys::B2], 2 * MS);
    assert_eq!(lp.messages, [Message::Turbo(keys::B2, true)]);
}

/// The config service's take of a shift press (`layer::shift_press`): a
/// system action runs on the config, a key with no entry toggles its
/// turbo, a key with neither does nothing; profile next goes up the
/// cycle.
#[test]
fn a_shift_press_on_the_config() {
    let mut cfg = Config::factory(&MODEL);
    cfg.profile.shift.set(keys::LEFT, KeyAction::SocdCycle).unwrap();
    cfg.profile.shift.set(keys::R1, KeyAction::ProfileNext).unwrap();
    let no_cycle = |_: &Config, _: bool| None;
    let socd = cfg.profile.settings.socd;
    let out = layer::shift_press(keys::LEFT, &mut cfg, &MODEL, no_cycle).unwrap();
    assert_eq!(out.message, Some(Message::Socd(socd.next())));
    assert!(out.changed);
    assert_eq!(cfg.profile.settings.socd, socd.next());
    let out = layer::shift_press(keys::B1, &mut cfg, &MODEL, no_cycle).unwrap();
    assert_eq!(out.message, Some(Message::Turbo(keys::B1, true)));
    assert_eq!(layer::shift_press(keys::S2, &mut cfg, &MODEL, no_cycle), None);
    let mut asked = None;
    let out = layer::shift_press(keys::R1, &mut cfg, &MODEL, |_, up| {
        asked = Some(up);
        None
    });
    assert_eq!((out, asked), (Some(layer::Outcome::default()), Some(true)));
}

/// Start, Select, Home, Capture and the Fn key: never turbo, and Fn + one
/// of them opens its layer.
#[test]
fn the_special_keys_never_take_turbo() {
    let mut cfg = Config::factory(&MODEL);
    let rt = cfg.runtime(&MODEL, Mode::XInput);
    for k in [keys::S1, keys::S2, keys::A1, keys::A2, keys::TURBO] {
        assert_eq!(rt.shift_turbo & pin(k), 0, "{k:?}");
        let out = layer::toggle_turbo(&mut cfg, &MODEL, k);
        assert!(!out.changed && out.message.is_none(), "{k:?}");
    }
    assert!(!cfg.unsaved());
    // Every other key of the S16 toggles.
    let others = MODEL.keys.iter().filter(|k| !SPECIAL_KEYS.contains(&k.id) && k.id != keys::TURBO);
    assert_eq!(rt.shift_turbo, others.fold(0, |m, k| m | 1u64 << k.gpio));
    // A record with Start in the turbo list: Start runs plain.
    cfg.profile.turbo.insert(keys::S2).unwrap();
    assert_eq!(cfg.runtime(&MODEL, Mode::XInput).turbo_pins, 0);
}

/// Learn mode: no turbo, no toggles, no zen.
#[test]
fn learn_mode_has_none() {
    let mut cfg = Config::factory(&MODEL);
    cfg.profile.toggle_turbo(&MODEL, keys::B1).unwrap();
    let rt = cfg.runtime(&MODEL, Mode::Learn);
    assert_eq!((rt.turbo_pins, rt.shift_turbo, rt.zen_tap), (0, 0, false));
}

/// The screen's turbo marks: the runtime's pins as the key map's mask.
#[test]
fn the_marks_follow_the_runtime() {
    let mut cfg = Config::factory(&MODEL);
    cfg.profile.toggle_turbo(&MODEL, keys::B1).unwrap();
    cfg.profile.toggle_turbo(&MODEL, keys::UP).unwrap();
    let rt = cfg.runtime(&MODEL, Mode::XInput);
    let mask = padii_screen::key_mask(&MODEL, rt.turbo_pins);
    let at = |id| MODEL.keys.iter().position(|k| k.id == id).unwrap();
    assert_eq!(mask, 1 << at(keys::B1) | 1 << at(keys::UP));
}

/// The channel's input events: Fn + a turbo-toggle key reports no
/// action (it ran on the config), a key's normal action is unchanged.
#[test]
fn the_channel_sees_turbo_toggles_as_no_action() {
    let cfg = Config::factory(&MODEL);
    let a = Actions::of(&cfg.profile, &MODEL, Mode::XInput);
    let g = |k| MODEL.key(k).unwrap().gpio as usize;
    assert_eq!(a.shift[g(keys::B1)], Some(KeyAction::Turbo));
    assert_eq!(a.normal[g(keys::B1)], Some(KeyAction::Button(Button::South)));
    assert_eq!(a.shift[g(keys::S2)], a.normal[g(keys::S2)]);
}

#[test]
fn the_zen_cycle() {
    assert_eq!(Calm::Normal.next(), Calm::Zen);
    assert_eq!(Calm::Zen.next(), Calm::Off);
    assert_eq!(Calm::Off.next(), Calm::Normal);
    // The LEDs: all, a fixed 10 % (never more than the setting), none.
    assert_eq!(ZEN_LED_LEVEL, 10);
    assert_eq!(Calm::Normal.led_level(67), 67);
    assert_eq!(Calm::Zen.led_level(67), 10);
    assert_eq!(Calm::Zen.led_level(100), 10);
    assert_eq!(Calm::Zen.led_level(10), 10);
    assert_eq!(Calm::Zen.led_level(7), 7);
    assert_eq!(Calm::Zen.led_level(1), 1);
    assert_eq!(Calm::Zen.led_level(0), 0);
    assert_eq!(Calm::Off.led_level(100), 0);
    // A layer open shows normal.
    for z in [Calm::Normal, Calm::Zen, Calm::Off] {
        assert_eq!(z.shown(true), Calm::Normal);
        assert_eq!(z.shown(false), z);
    }
}

/// The shared state, as core 0 writes it and core 1 reads it (one test:
/// the state is a static).
#[test]
fn the_zen_state_through_taps_and_layers() {
    assert_eq!((zen::state(), zen::shown()), (Calm::Normal, Calm::Normal));
    zen::tap();
    assert_eq!(zen::shown(), Calm::Zen);
    // A layer opens from zen: normal while open, zen after.
    zen::set_layer_open(true);
    assert_eq!((zen::state(), zen::shown()), (Calm::Zen, Calm::Normal));
    zen::set_layer_open(false);
    assert_eq!(zen::shown(), Calm::Zen);
    zen::tap();
    assert_eq!(zen::shown(), Calm::Off);
    zen::set_layer_open(true);
    assert_eq!(zen::shown(), Calm::Normal);
    zen::set_layer_open(false);
    zen::tap();
    assert_eq!(zen::shown(), Calm::Normal);

    // Round 15: core 1 asks (the menu's Zen page, the ZEN key), core 0
    // applies it before its next pass. Asked while the menu is open: the
    // state changes, the screen stays normal until the close.
    zen::set_layer_open(true);
    zen::request(Calm::Off);
    assert_eq!((zen::state(), zen::wanted()), (Calm::Normal, Calm::Off), "not taken yet: wanted is the request");
    zen::take_request();
    assert_eq!((zen::state(), zen::shown(), zen::wanted()), (Calm::Off, Calm::Normal, Calm::Off));
    zen::take_request();
    assert_eq!(zen::state(), Calm::Off, "taken once");
    zen::set_layer_open(false);
    assert_eq!(zen::shown(), Calm::Off);
    // A tap after it cycles from there; wanted follows the state.
    zen::tap();
    assert_eq!((zen::state(), zen::wanted()), (Calm::Normal, Calm::Normal));
    // The same state asked again is a new request (the count).
    zen::request(Calm::Zen);
    zen::take_request();
    zen::tap();
    zen::tap();
    assert_eq!(zen::state(), Calm::Normal);
    zen::request(Calm::Zen);
    zen::take_request();
    assert_eq!(zen::state(), Calm::Zen);
    assert_ne!(zen::next_request(0, Calm::Zen), zen::next_request(zen::next_request(0, Calm::Zen), Calm::Zen));
    // Around the count: 64 requests later the byte is back, still fresh.
    let mut r = 0u8;
    for _ in 0..64 {
        r = zen::next_request(r, Calm::Normal);
    }
    assert_eq!(r, Calm::Normal as u8);
    zen::request(Calm::Normal);
    zen::take_request();
    assert_eq!(zen::state(), Calm::Normal);
}

/// Round 13: off turns the panel off with its own command (0xAE) and
/// sends no frames; normal, zen, a layer or the menu opened from off, or
/// a banner, turn it on again (0xAF) after the frame; a failed transfer
/// is planned again.
#[test]
fn off_uses_the_display_off_command() {
    use zen::{DISPLAY_OFF, DISPLAY_ON, Panel};
    assert_eq!((DISPLAY_OFF, DISPLAY_ON), (0xAE, 0xAF));
    let mut panel = Panel::new();
    assert!(panel.lit(), "the init ends with display-on");
    // One frame of the screen loop: what it flushes and sends.
    let frame = |panel: &mut Panel, shown: Calm, page: bool, banner: bool, ok: bool| {
        let (flush, cmd) = panel.plan(Panel::dark(shown, page, banner));
        if let (Some(c), true) = (cmd, ok) {
            panel.sent(c);
        }
        (flush, cmd)
    };
    // Normal and zen: frames, no command.
    assert_eq!(frame(&mut panel, Calm::Normal, false, false, true), (true, None));
    assert_eq!(frame(&mut panel, Calm::Zen, false, false, true), (true, None));
    // Off: display-off once, then nothing at all.
    assert_eq!(frame(&mut panel, Calm::Off, false, false, true), (false, Some(DISPLAY_OFF)));
    assert!(!panel.lit());
    assert_eq!(frame(&mut panel, Calm::Off, false, false, true), (false, None));
    // The menu opens from off (core 0 already shows normal; the layer
    // view may come a frame earlier or later): the frame, then on.
    assert_eq!(frame(&mut panel, Calm::Off, true, false, true), (true, Some(DISPLAY_ON)));
    assert_eq!(frame(&mut panel, Calm::Normal, true, false, true), (true, None));
    // Closed: off again.
    assert_eq!(frame(&mut panel, Calm::Off, false, false, true), (false, Some(DISPLAY_OFF)));
    // A banner (Fn + key's turbo toggle) lights it while it shows.
    assert_eq!(frame(&mut panel, Calm::Off, false, true, true), (true, Some(DISPLAY_ON)));
    assert_eq!(frame(&mut panel, Calm::Off, false, false, true), (false, Some(DISPLAY_OFF)));
    // A failed display-on is sent again next frame.
    assert_eq!(frame(&mut panel, Calm::Normal, false, false, false), (true, Some(DISPLAY_ON)));
    assert!(!panel.lit());
    assert_eq!(frame(&mut panel, Calm::Normal, false, false, true), (true, Some(DISPLAY_ON)));
    assert!(panel.lit());
    // The tap cycle: zen, off, normal.
    let mut state = Calm::Normal;
    let mut cmds = vec![];
    for _ in 0..3 {
        state = state.next();
        cmds.push(frame(&mut panel, state.shown(false), false, false, true).1);
    }
    assert_eq!(cmds, [None, Some(DISPLAY_OFF), Some(DISPLAY_ON)]);
}

/// A quick Fn tap alone is the zen tap with the factory profile; a slow
/// one, or one with another key, is not; a profile with a button tap has
/// no zen tap (the button's pulse instead).
#[test]
fn the_fn_tap_is_the_zen_tap() {
    let mut lp = Loop::new(Config::factory(&MODEL));
    assert!(lp.rt.zen_tap);
    lp.run(&[keys::TURBO], 0);
    lp.run(&[], 200 * MS);
    assert_eq!(lp.taps, 1);
    lp.run(&[keys::TURBO], 1_000 * MS);
    lp.run(&[], 1_400 * MS);
    assert_eq!(lp.taps, 1, "too slow: no tap");
    lp.run(&[keys::TURBO], 2_000 * MS);
    lp.run(&[keys::TURBO, keys::B1], 2_050 * MS);
    lp.run(&[], 2_100 * MS);
    assert_eq!(lp.taps, 1, "with another key: no tap");
    // The tap gives the host nothing.
    lp.run(&[keys::TURBO], 3_000 * MS);
    let (pass, f) = lp.run(&[], 3_100 * MS);
    assert!(pass.tapped);
    assert_eq!(f, Frame { counter: f.counter, ..Frame::default() });

    let mut cfg = Config::factory(&MODEL);
    cfg.profile.fn_tap = KeyAction::Button(Button::North);
    assert!(!cfg.runtime(&MODEL, Mode::XInput).zen_tap);
}

/// Round 15: the global `zen_tap` off: a Fn tap alone does nothing (no
/// zen cycle); a button tap still pulses its button.
#[test]
fn zen_tap_off_turns_the_tap_off() {
    let mut cfg = Config::factory(&MODEL);
    cfg.global.zen_tap = false;
    let mut lp = Loop::new(cfg.clone());
    assert!(!lp.rt.zen_tap);
    lp.run(&[keys::TURBO], 0);
    let (pass, f) = lp.run(&[], 200 * MS);
    assert!(pass.tapped, "core 0 still sees the tap");
    assert_eq!(lp.taps, 0, "but it cycles nothing");
    assert_eq!(f.buttons, Buttons::NONE);
    // A button tap: the button, zen_tap or not.
    cfg.profile.fn_tap = KeyAction::Button(Button::North);
    let mut lp = Loop::new(cfg);
    lp.run(&[keys::TURBO], 0);
    let (_, f) = lp.run(&[], 200 * MS);
    assert_eq!((f.buttons, lp.taps), (Buttons::NORTH, 0));
}

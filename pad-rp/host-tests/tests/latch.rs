//! A held key keeps its action over a profile change (owner
//! 2026-11-02, design §6.4): core 0's passes with the runtime swapped
//! in between (`config::Runtime::apply`), the `InputState` read that
//! gamepadii makes after `ProfileChanged`, and the input events of core
//! 1 with their `queued_us` (design §8.10).
mod pad;

use pad::*;
use padii_core::{Frame, PinSample, Pipeline, SystemKeys};

fn gpio(k: padii_boards::KeyId) -> u32 {
    u32::from(MODEL.key(k).unwrap().gpio)
}

/// The factory profile, and the same with B1 on the left trigger.
fn two_profiles() -> (Config, Config) {
    let a = Config::factory(&MODEL);
    let mut b = Config::factory(&MODEL);
    b.edit_profile(|p| {
        p.map.set(keys::B1, KeyAction::Button(Button::Tl2)).unwrap();
    });
    assert_ne!(a.profile.map.get(keys::B1), b.profile.map.get(keys::B1));
    (a, b)
}

/// The bit of `InputState.buttons` that a key action gives.
fn button_bit(a: Option<&KeyAction>) -> u64 {
    let Some(KeyAction::Button(b)) = a else { panic!("{a:?} is not a button") };
    1 << *b as u8
}

/// Core 0's input loop, cut to what the latch needs.
struct Loop {
    pipeline: Pipeline,
    sys: SystemKeys,
    pin_map: padii_core::PinMap,
    shift_map: padii_core::PinMap,
}

impl Loop {
    fn new(cfg: &Config) -> Self {
        let rt = cfg.runtime(&MODEL, Mode::XInput);
        let mut pipeline = Pipeline::new(rt.settings, 0);
        pipeline.turbo.set(rt.turbo_pins, rt.turbo_rate);
        Self { pipeline, sys: SystemKeys::new(rt.fn_setup), pin_map: rt.pin_map, shift_map: rt.shift_map }
    }

    /// A profile switch between two passes, as `main.rs` takes it.
    fn switch(&mut self, cfg: &Config) {
        let rt = cfg.runtime(&MODEL, Mode::XInput);
        rt.apply(&mut self.pipeline, &mut self.pin_map, &mut self.shift_map, &mut self.sys);
    }

    fn pass(&mut self, pins: u64, t: u64) -> (PinSample, Frame) {
        let s = self.pipeline.debounce(PinSample(pins), t);
        let pass = self.sys.update(s, t, false);
        let mut f = Frame::default();
        self.pipeline.map_keys(&pass, t, &self.pin_map, &self.shift_map, &mut f);
        (s, f)
    }
}

/// `InputState` as the EP0 handler answers it from the pass's snapshot.
fn input_state(pad: &Pad, s: PinSample, f: &Frame) -> InputStateReply {
    let now = Now { uptime_ms: 1, pins: s.0 as u32, buttons: f.buttons.0, dpad: f.dpad.0 };
    let mut b = [0u8; 512];
    let n = pad.front.with(|fr| fr.control_in(&Ep0Op::InputState.setup(512), &now, || 1, &mut b)).unwrap();
    let Reply::InputState(r) = reply(&b[..n]) else { panic!() };
    r
}

#[test]
fn a_held_key_keeps_its_action_in_the_report_and_in_input_state() {
    let (a, b) = two_profiles();
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    pad.hello();
    let b1 = 1u64 << gpio(keys::B1);
    let old = button_bit(a.profile.map.get(keys::B1));
    let new = button_bit(b.profile.map.get(keys::B1));
    let mut lp = Loop::new(&a);
    let (s, f) = lp.pass(b1, 0);
    assert_eq!(input_state(&pad, s, &f).buttons, old);
    // SetProfile (or the profiles layer, or a profile hotkey) while B1 is
    // held: the report and InputState keep the old button.
    lp.switch(&b);
    for t in [1000, 2000, 50_000] {
        let (s, f) = lp.pass(b1, t);
        let st = input_state(&pad, s, &f);
        assert_eq!((st.buttons, st.keys), (old, 1 << keys::B1.0), "{t}");
    }
    // Released: nothing. Pressed again: the new profile's button.
    let (s, f) = lp.pass(0, 60_000);
    assert_eq!(input_state(&pad, s, &f).buttons, 0);
    let (s, f) = lp.pass(b1, 70_000);
    assert_eq!(input_state(&pad, s, &f).buttons, new);
}

#[test]
fn a_key_pressed_after_the_switch_takes_the_new_profile() {
    let (a, mut b) = two_profiles();
    b.edit_profile(|p| {
        p.map.set(keys::B2, KeyAction::Button(Button::Tr2)).unwrap();
    });
    let (b1, b2) = (1u64 << gpio(keys::B1), 1u64 << gpio(keys::B2));
    let mut lp = Loop::new(&a);
    lp.pass(b1, 0);
    lp.switch(&b);
    let (_, f) = lp.pass(b1 | b2, 1000);
    let want = button_bit(a.profile.map.get(keys::B1)) | button_bit(b.profile.map.get(keys::B2));
    assert_eq!(u64::from(f.buttons.0), want);
}

#[test]
fn the_up_edge_of_a_latched_key_names_the_released_action() {
    let (a, b) = two_profiles();
    let b1 = gpio(keys::B1);
    let mut down = channel::DownActions::NONE;
    // Down in profile A.
    let actions = Actions::of(&a.profile, &MODEL, Mode::XInput);
    let e = RawEdge { time_us: 100, before: 0, after: 1 << b1, game: 1 << b1, shifted: 0 };
    let edge = actions.edges(&e, &mut down, 280).next().unwrap();
    assert_eq!((edge.down, edge.action), (true, a.profile.map.get(keys::B1).copied()));
    assert_eq!(edge.queued_us, Some(180));
    // The switch: core 1 names the edges with B's actions now. The up
    // edge still names A's action: the report released it.
    let actions = Actions::of(&b.profile, &MODEL, Mode::XInput);
    let e = RawEdge { time_us: 9000, before: 1 << b1, after: 0, game: 1 << b1, shifted: 0 };
    let edge = actions.edges(&e, &mut down, 9000).next().unwrap();
    assert_eq!((edge.down, edge.action, edge.queued_us), (false, a.profile.map.get(keys::B1).copied(), Some(0)));
    // The next press is B's, and so is its release.
    let e = RawEdge { time_us: 10_000, before: 0, after: 1 << b1, game: 1 << b1, shifted: 0 };
    assert_eq!(actions.edges(&e, &mut down, 10_000).next().unwrap().action, b.profile.map.get(keys::B1).copied());
    let e = RawEdge { time_us: 11_000, before: 1 << b1, after: 0, game: 1 << b1, shifted: 0 };
    assert_eq!(actions.edges(&e, &mut down, 11_000).next().unwrap().action, b.profile.map.get(keys::B1).copied());
    // A key the pass before did not map (the layer opened while it was
    // held): its up edge names nothing.
    let e = RawEdge { time_us: 12_000, before: 0, after: 1 << b1, game: 1 << b1, shifted: 0 };
    actions.edges(&e, &mut down, 12_000).for_each(drop);
    let e = RawEdge { time_us: 13_000, before: 1 << b1, after: 0, game: 0, shifted: 0 };
    assert_eq!(actions.edges(&e, &mut down, 13_000).next().unwrap().action, None);
}

#[test]
fn queued_us_wraps_with_the_clock_and_saturates() {
    let a = Config::factory(&MODEL);
    let actions = Actions::of(&a.profile, &MODEL, Mode::XInput);
    let b1 = gpio(keys::B1);
    let mut down = channel::DownActions::NONE;
    let e = RawEdge { time_us: u32::MAX - 9, before: 0, after: 1 << b1, game: 1 << b1, shifted: 0 };
    assert_eq!(actions.edges(&e, &mut down, 10).next().unwrap().queued_us, Some(20));
    let e = RawEdge { time_us: 0, before: 1 << b1, after: 0, game: 1 << b1, shifted: 0 };
    assert_eq!(actions.edges(&e, &mut down, 70_000).next().unwrap().queued_us, Some(u16::MAX));
    // The widest input event still fits the ring's slot.
    let edge = actions.edges(&e, &mut down, 70_000).next().unwrap();
    let ev = Event { seq: u16::MAX, time_us: u32::MAX, kind: Some(EventKind::Input(edge)) };
    let mut out = [0u8; EVENT_BYTES];
    assert!(channel::encode_event(&ev, &mut out).is_some());
}

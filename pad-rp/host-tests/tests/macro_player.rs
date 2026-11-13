//! The macros on core 0 (M7 phase 2, design §6.4): the macro keys in the
//! runtime, the running profile's macros from the channel's service, and
//! core 0's passes with them (`config::Runtime::apply`, as `main.rs`
//! takes a runtime). The timing rules are padii-core's golden tests; here
//! the route from the config to the player.
mod pad;

use pad::*;
use padii_config::crc::crc32;
use padii_core::{Buttons, Dpad, Frame, MacroSet, PinSample, Pipeline, SocdMode, SystemKeys};

fn fixture(name: &str) -> Vec<u8> {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/padii-proto/tests/fixtures").join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn ok(f: &[u8]) {
    assert!(matches!(reply(f), Reply::Done { .. }), "{:?}", reply(f));
}

fn gpio(k: padii_boards::KeyId) -> usize {
    usize::from(MODEL.key(k).unwrap().gpio)
}

/// The set that core 1 hands to core 0 for `bytes`.
fn set_of(bytes: &[u8]) -> MacroSet {
    let mut set = MacroSet::new();
    // The service's record, as core 1 decodes it (`running_record`).
    let mut svc = Box::new(Service::new(1));
    let own = channel::RunningMacros { slot: Some(0), variant: None, hash: None };
    match svc.running_record(own, bytes) {
        Some(r) => r.to_set(&mut set),
        None => set.clear(),
    }
    set
}

/// Core 0's input loop, cut to what the macros need.
struct Loop {
    pipeline: Pipeline,
    sys: SystemKeys,
    pin_map: padii_core::PinMap,
    shift_map: padii_core::PinMap,
}

impl Loop {
    fn new(cfg: &Config, macros: &MacroSet) -> Self {
        let rt = cfg.runtime(&MODEL, Mode::XInput);
        let mut pipeline = Pipeline::new(rt.settings, 0);
        pipeline.macros.set_keys(rt.macro_keys);
        pipeline.macros.load(macros);
        Self { pipeline, sys: SystemKeys::new(rt.fn_setup), pin_map: rt.pin_map, shift_map: rt.shift_map }
    }

    fn apply(&mut self, cfg: &Config) {
        let rt = cfg.runtime(&MODEL, Mode::XInput);
        rt.apply(&mut self.pipeline, &mut self.pin_map, &mut self.shift_map, &mut self.sys);
    }

    fn pass(&mut self, pins: u64, t_ms: u64) -> (Buttons, Dpad) {
        let t = t_ms * 1000;
        let s = self.pipeline.debounce(PinSample(pins), t);
        let pass = self.sys.update(s, t, false);
        let mut f = Frame::default();
        self.pipeline.map_keys(&pass, t, &self.pin_map, &self.shift_map, &mut f);
        (f.buttons, f.dpad)
    }
}

/// The fixture `macros-fireball.cbor`: Down, Down + Right, Right + West
/// (the input 2), 17 ms each, as macro 0.
fn fireball_cfg() -> Config {
    let mut cfg = Config::factory(&MODEL);
    cfg.edit_profile(|p| {
        p.map.set(keys::B1, KeyAction::Macro(0)).unwrap();
    });
    cfg
}

#[test]
fn the_macro_keys_of_the_map_and_the_shift_layer() {
    let mut cfg = Config::factory(&MODEL);
    cfg.edit_profile(|p| {
        p.map.set(keys::B1, KeyAction::Macro(2)).unwrap();
        p.map.set(keys::S1, KeyAction::Macro(1)).unwrap();
        p.map.set(keys::B3, KeyAction::Macro(4)).unwrap();
        p.shift.set(keys::B2, KeyAction::Macro(3)).unwrap();
        p.shift.set(keys::B3, KeyAction::Button(Button::North)).unwrap();
    });
    let k = cfg.runtime(&MODEL, Mode::XInput).macro_keys;
    // B1: the map's; Fn + B1 toggles its turbo: no macro there.
    assert_eq!((k.game(gpio(keys::B1)), k.shift(gpio(keys::B1))), (Some(2), None));
    // S1, a special key, keeps its action in the shift layer.
    assert_eq!((k.game(gpio(keys::S1)), k.shift(gpio(keys::S1))), (Some(1), Some(1)));
    // B2: a shift entry only.
    assert_eq!((k.game(gpio(keys::B2)), k.shift(gpio(keys::B2))), (None, Some(3)));
    // B3: a shift entry that is a button takes the macro away there.
    assert_eq!((k.game(gpio(keys::B3)), k.shift(gpio(keys::B3))), (Some(4), None));
    // Learn mode: no map, no macro keys.
    assert_eq!(cfg.runtime(&MODEL, Mode::Learn).macro_keys, padii_core::MacroKeys::NONE);
}

#[test]
fn the_running_profiles_macros_reach_the_player() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    let fireball = fixture("macros-fireball.cbor");
    let profile = ProfileRecord {
        map: Some(KeyMap([(keys::B1, KeyAction::Macro(0))].into_iter().collect())),
        ..ProfileRecord::default()
    };
    ok(&pad.transaction(
        t,
        &mut seq,
        &[(SectionRef::Profile(0), &record(&profile)), (SectionRef::Macros(0), &fireball)],
        false,
    ));
    let running = pad.svc.running_macros(&pad.cfg);
    assert_eq!(running, channel::RunningMacros { slot: Some(0), variant: None, hash: Some(crc32(&fireball)) });
    let mut buf = [0u8; MAX_SECTION_LEN];
    let n =
        block_on(pad.svc.running_macros_bytes(&pad.cfg, pad.svc.running_macros(&pad.cfg), &mut pad.flash, &mut buf));
    assert_eq!(&buf[..n], &fireball[..]);

    // Core 0 plays it from B1: the fixture's steps on the report.
    let mut lp = Loop::new(&pad.cfg, &set_of(&buf[..n]));
    let b1 = 1u64 << gpio(keys::B1);
    let none = Buttons::NONE;
    assert_eq!(lp.pass(b1, 100), (none, Dpad::DOWN));
    assert_eq!(lp.pass(0, 116), (none, Dpad::DOWN));
    assert_eq!(lp.pass(0, 117), (none, Dpad::DOWN | Dpad::RIGHT));
    assert_eq!(lp.pass(0, 134), (Buttons::WEST, Dpad::RIGHT));
    assert_eq!(lp.pass(0, 151), (none, Dpad::NONE));

    // A save keeps them; the storage's copy is the same.
    seq += 1;
    pad.done(t, seq, &Request::Save(Save { force: None }));
    assert_eq!(pad.svc.running_macros(&pad.cfg), running);
    let n =
        block_on(pad.svc.running_macros_bytes(&pad.cfg, pad.svc.running_macros(&pad.cfg), &mut pad.flash, &mut buf));
    assert_eq!(&buf[..n], &fireball[..]);

    // The game slot: its macros run in place of the slot's.
    let p = record(&profile_rec(SocdCode::FirstWins));
    ok(&pad.transaction(t, &mut seq, &[(SectionRef::GameSlot, &p)], false));
    assert_eq!(pad.svc.running_macros(&pad.cfg), channel::RunningMacros { slot: None, variant: None, hash: None });
    let n =
        block_on(pad.svc.running_macros_bytes(&pad.cfg, pad.svc.running_macros(&pad.cfg), &mut pad.flash, &mut buf));
    assert_eq!(n, 0);
    assert!(set_of(&buf[..n]).is_empty());
    ok(&pad.transaction(t, &mut seq, &[(SectionRef::GameMacros, &fireball)], false));
    assert_eq!(
        pad.svc.running_macros(&pad.cfg),
        channel::RunningMacros { slot: None, variant: None, hash: Some(crc32(&fireball)) }
    );

    // A switch to slot 1 (it has none): other running macros.
    let p1 = record(&profile_rec(SocdCode::FirstWins));
    ok(&pad.transaction(t, &mut seq, &[(SectionRef::Profile(1), &p1)], false));
    seq += 1;
    pad.done(t, seq, &Request::SetProfile(SetProfile { slot: 1, persist: false, confirm: None }));
    assert_eq!(pad.svc.running_macros(&pad.cfg), channel::RunningMacros { slot: Some(1), variant: None, hash: None });
}

/// `Runtime::apply` stops the macro when the maps change, not for
/// another change (SOCD here); new macros stop it when core 0 takes them.
#[test]
fn apply_stops_the_macro_on_a_map_change_only() {
    let cfg = fireball_cfg();
    let set = set_of(&fixture("macros-fireball.cbor"));
    let b1 = 1u64 << gpio(keys::B1);
    let mut lp = Loop::new(&cfg, &set);
    assert_eq!(lp.pass(b1, 0), (Buttons::NONE, Dpad::DOWN));
    let mut socd = cfg.clone();
    socd.edit_profile(|p| p.settings.socd = SocdMode::LastWins);
    lp.apply(&socd);
    assert_eq!(lp.pipeline.macros.playing(), Some(0));
    assert_eq!(lp.pass(0, 17), (Buttons::NONE, Dpad::DOWN | Dpad::RIGHT));
    let mut map = socd.clone();
    map.edit_profile(|p| {
        p.map.set(keys::B2, KeyAction::Button(Button::Tr2)).unwrap();
    });
    lp.apply(&map);
    assert_eq!(lp.pipeline.macros.playing(), None);
    assert_eq!(lp.pass(0, 18), (Buttons::NONE, Dpad::NONE));
    // Pressed again: it plays; new macros (the same bytes) stop it.
    assert_eq!(lp.pass(b1, 20), (Buttons::NONE, Dpad::DOWN));
    lp.pipeline.macros.load(&set);
    assert_eq!(lp.pass(b1, 21), (Buttons::NONE, Dpad::NONE));
}

/// A key held over a switch that is a macro key in the new profile is
/// latched: it starts nothing until it goes down again (the latch rule,
/// design §6.4: the trigger key gives no host input).
#[test]
fn a_key_held_over_a_switch_starts_no_macro() {
    let plain = Config::factory(&MODEL);
    let set = set_of(&fixture("macros-fireball.cbor"));
    let b1 = 1u64 << gpio(keys::B1);
    let mut lp = Loop::new(&plain, &set);
    let south = lp.pass(b1, 0).0;
    assert_ne!(south, Buttons::NONE);
    lp.apply(&fireball_cfg());
    // B1 keeps its button; no macro.
    assert_eq!(lp.pass(b1, 10), (south, Dpad::NONE));
    assert_eq!(lp.pipeline.macros.playing(), None);
    assert_eq!(lp.pass(0, 20), (Buttons::NONE, Dpad::NONE));
    assert_eq!(lp.pass(b1, 30), (Buttons::NONE, Dpad::DOWN));
}

/// The macro round's files (`tools/padctl/macros/make.py`) pass the
/// pad's check, and their fireball is the fixture's.
#[test]
fn the_round_files() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/padctl/macros");
    for name in ["round.cbor", "other.cbor"] {
        let b = std::fs::read(dir.join(name)).unwrap();
        let rec: MacrosRecord = decode_section(&b).unwrap();
        rec.check().unwrap();
        assert!(b.len() <= MAX_MACROS_LEN, "{name}");
    }
    let round: MacrosRecord = decode_section(&std::fs::read(dir.join("round.cbor")).unwrap()).unwrap();
    let fixture: MacrosRecord = decode_section(&fixture("macros-fireball.cbor")).unwrap();
    assert_eq!(round.get(3).unwrap().steps, fixture.get(0).unwrap().steps);
    let m = |i| round.get(i).unwrap();
    assert_eq!((m(0).steps.len(), m(1).repeat, m(2).again(), m(5).steps.len()), (4, true, Again::Queue, 8));
}

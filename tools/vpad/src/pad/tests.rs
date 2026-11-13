//! The pad's keys through the firmware's input pass and config service,
//! on a simulated clock: no kernel modules, no threads. The events are
//! read as a host reads them, with `Events` on EP0.

use super::*;
use crate::script::{Held, parse_held, parse_script};
use pad_rp_host_tests::board::keys;
use pad_rp_host_tests::front::Front;
use pad_rp_host_tests::menu;
use padii_core::{Buttons, Dpad, SocdMode};
use padii_proto::ep0::Ep0Op;
use padii_proto::msg::{Event, Events, Hello};
use padii_proto::{Incoming, Reply, decode_reply_frame};
use std::sync::{Arc, Mutex};

struct Run {
    pad: Pad,
    front: Arc<Mutex<Front>>,
    now_us: u64,
    /// The frame of each pass, with what was held.
    frames: Vec<(Held, Frame)>,
}

impl Run {
    fn boot() -> Self {
        let front = Arc::new(Mutex::new(Front::new()));
        let pad = Pad::boot(Lock(front.clone()), Mode::XInputPlus, true, *b"vpadtest");
        let mut run = Self { pad, front, now_us: 0, frames: Vec::new() };
        // The host's session: `Events` answers after a `Hello`.
        assert!(matches!(run.ep0(Ep0Op::Hello(Hello { nonce: 7 })), Reply::Hello(_)));
        run
    }

    /// Plays `script` a pass each millisecond.
    fn play(&mut self, script: &str) {
        for step in parse_script(script).unwrap() {
            for _ in 0..step.hold.as_millis() {
                self.now_us += 1000;
                let f = self.pad.step(self.now_us, step.held.pins(), step.held.frame());
                self.frames.push((step.held, f));
            }
        }
    }

    fn ep0(&mut self, op: Ep0Op) -> Reply<'static> {
        let now = Now { uptime_ms: self.now_us / 1000, pins: 0, buttons: 0, dpad: 0 };
        let mut buf = [0u8; 512];
        let n = self.front.lock().unwrap().control_in(&op.setup(512), &now, || 0x5EED, &mut buf).unwrap();
        let frame: &'static [u8] = Box::leak(buf[..n].to_vec().into_boxed_slice());
        match decode_reply_frame(frame).unwrap() {
            Incoming::Reply(_, r) => r,
            Incoming::Pending(h) => panic!("pending {h:?}"),
        }
    }

    /// Every event in the ring, in seq order.
    fn events(&mut self) -> Vec<EventKind> {
        let mut out: Vec<Event> = Vec::new();
        let mut since = 0;
        loop {
            let Reply::Events(b) = self.ep0(Ep0Op::Events(Events { since })) else { panic!("not events") };
            out.extend(b.events.iter().copied());
            since = b.next;
            if !b.more {
                break;
            }
        }
        for w in out.windows(2) {
            assert_eq!(w[1].seq, w[0].seq.wrapping_add(1), "no gap");
            assert!(w[1].time_us >= w[0].time_us, "times never go back");
        }
        out.into_iter().map(|e| e.kind.unwrap()).collect()
    }

    fn config_gen(&mut self) -> u32 {
        let Reply::Status(s) = self.ep0(Ep0Op::Status) else { panic!("not status") };
        s.config_gen
    }
}

fn key_id(name: &str) -> u8 {
    board::BOARD.input_by_name(name).unwrap().id.0
}

fn is_input(k: &EventKind) -> bool {
    matches!(k, EventKind::Input(_))
}

/// Fn + Start opens the quick settings layer; Left there is the factory
/// quick table's SOCD cycle: the profile's SOCD steps in RAM, the banner
/// names it, and the host gets `ConfigChanged` with the new generation,
/// between `SystemLayer(true)` and the close by Home (`SystemLayer(false)`).
/// The report stays neutral while the layer is open, and the Fn key never
/// reaches it.
#[test]
fn a_quick_function_changes_socd_and_the_host_hears_it() {
    let mut run = Run::boot();
    let gen_before = run.config_gen();
    let socd = run.pad.config().profile.settings.socd;
    assert_eq!(socd, SocdMode::LastWins, "the factory profile");
    run.play("key-fn+key-s2@100ms,none@100ms,key-left@100ms,none@100ms,key-a1@100ms,none@100ms");

    assert_eq!(run.pad.config().profile.settings.socd, socd.next());
    assert!(run.pad.config().unsaved(), "RAM only, until a save");
    assert_eq!(run.pad.banners, [Message::Socd(socd.next())]);
    let generation = run.config_gen();
    assert_ne!(generation, gen_before);
    assert_eq!(generation, run.pad.config().generation());

    let events = run.events();
    let config: Vec<EventKind> = events.iter().filter(|e| !is_input(e)).copied().collect();
    assert_eq!(
        config,
        [EventKind::SystemLayer(true), EventKind::ConfigChanged(generation), EventKind::SystemLayer(false)]
    );
    // The key edges come before the config events they caused: the Fn and
    // Start presses before the layer opens, Left's press before the change.
    let at = |want: EventKind| events.iter().position(|e| *e == want).unwrap();
    let edge = |name: &str, down: bool| {
        events.iter().position(|e| matches!(e, EventKind::Input(i) if i.key == key_id(name) && i.down == down)).unwrap()
    };
    assert!(edge("turbo", true) < at(EventKind::SystemLayer(true)));
    assert!(edge("s2", true) < at(EventKind::SystemLayer(true)));
    assert!(edge("left", true) < at(EventKind::ConfigChanged(generation)));
    assert!(edge("a1", true) < at(EventKind::SystemLayer(false)));
    // In the layer the keys run no action of the profile.
    for e in &events {
        if let EventKind::Input(i) = e {
            assert_eq!(i.action, None, "{i:?}");
        }
    }
    // Nothing reached the report.
    for (held, f) in &run.frames {
        assert_eq!((f.buttons, f.dpad), (Buttons::NONE, Dpad::NONE), "{held:?}");
    }
}

/// The same keys with no Fn: Left is the D-pad's left, Start is Start; the
/// config and the layer stay as they are, and the only events are the
/// keys'.
#[test]
fn a_plain_key_press_changes_nothing() {
    let mut run = Run::boot();
    let gen_before = run.config_gen();
    let before = run.pad.config().clone();
    run.play("key-left@100ms,none@100ms,key-s2@100ms,none@100ms");
    assert_eq!(run.config_gen(), gen_before);
    assert_eq!(run.pad.config().profile, before.profile);
    assert!(!run.pad.config().unsaved());
    assert!(run.pad.banners.is_empty());
    let events = run.events();
    assert_eq!(events.len(), 4, "{events:?}");
    assert!(events.iter().all(is_input), "{events:?}");
    let left = parse_held("key-left").unwrap();
    let start = parse_held("key-s2").unwrap();
    let seen = |h: Held| run.frames.iter().filter(|(x, _)| *x == h).map(|(_, f)| (f.buttons, f.dpad)).next_back();
    assert_eq!(seen(left), Some((Buttons::NONE, Dpad::LEFT)));
    assert_eq!(seen(start), Some((Buttons::START, Dpad::NONE)));
}

/// Fn + B1 (no shift entry) toggles B1's turbo through the shift layer,
/// with no layer open: `ConfigChanged`, no `SystemLayer`.
#[test]
fn fn_and_a_key_toggles_its_turbo() {
    let mut run = Run::boot();
    run.play("key-fn@50ms,key-fn+key-b1@100ms,none@100ms");
    assert!(run.pad.config().profile.turbo.contains(keys::B1));
    assert_eq!(run.pad.banners, [Message::Turbo(keys::B1, true)]);
    let generation = run.config_gen();
    let config: Vec<EventKind> = run.events().into_iter().filter(|e| !is_input(e)).collect();
    assert_eq!(config, [EventKind::ConfigChanged(generation)]);
}

/// A shift entry with a system action (Fn + Left: SOCD cycle) runs on the
/// config as on the pad; a profile written over the channel is not
/// needed for it here: the RAM config is set directly.
#[test]
fn a_shift_system_action_changes_socd() {
    let mut run = Run::boot();
    run.pad.cfg.edit_profile(|p| p.shift.set(keys::LEFT, padii_config::KeyAction::SocdCycle).unwrap());
    run.pad.post();
    let generation_set = run.pad.config().generation();
    run.play("none@10ms,key-fn@50ms,key-fn+key-left@100ms,none@100ms");
    assert_eq!(run.pad.config().profile.settings.socd, SocdMode::LastWins.next());
    assert_ne!(run.pad.config().generation(), generation_set);
    let generation = run.config_gen();
    let config: Vec<EventKind> = run.events().into_iter().filter(|e| !is_input(e)).collect();
    assert_eq!(config.last(), Some(&EventKind::ConfigChanged(generation)));
}

/// Fn held alone for the hold time (3 s, a new pad's `fn_hold_ms`) opens
/// the menu, and not before; the layer closes by itself 10 s after the
/// last key.
#[test]
fn a_long_fn_hold_opens_the_menu() {
    let mut run = Run::boot();
    run.play("key-fn@2900ms");
    assert!(run.events().iter().all(is_input));
    run.play("key-fn@200ms,none@100ms");
    assert_eq!(run.pad.layer.page, Some(layer::Page::Menu));
    let config: Vec<EventKind> = run.events().into_iter().filter(|e| !is_input(e)).collect();
    assert_eq!(config, [EventKind::SystemLayer(true)]);
    run.play(&format!("none@{}ms", layer::IDLE_CLOSE_MS));
    let config: Vec<EventKind> = run.events().into_iter().filter(|e| !is_input(e)).collect();
    assert_eq!(config, [EventKind::SystemLayer(true), EventKind::SystemLayer(false)]);
    assert_eq!(run.pad.config().generation(), run.config_gen(), "nothing changed");
}

/// The menu's factory reset (owner, 2026-11-05): a release before the
/// hold's end changes nothing; the full hold of Start erases the store
/// through the channel's path and boots the config again, once: a saved
/// setting is gone, and the layer is closed.
#[test]
fn the_menu_factory_reset_erases_the_store() {
    let mut run = Run::boot();
    let factory = run.pad.config().global.led_brightness;
    run.pad.cfg.edit_global(|g| g.led_brightness = 20);
    block_on(run.pad.svc.save_local(&mut run.pad.cfg, &run.pad.env, &mut run.pad.flash, false)).unwrap();
    assert!(!run.pad.config().unsaved());
    assert_ne!(factory, 20);
    // The menu (Fn held 3 s), Up once: Maintenance (owner, 2026-11-05);
    // Start opens its submenu on Stats (2026-11-10), Up: around the ends
    // to Factory reset; Start opens it.
    run.play("key-fn@3100ms,none@100ms");
    run.play("key-up@50ms,none@50ms,key-s2@50ms,none@50ms");
    assert_eq!(run.pad.layer.menu.page, menu::MenuPage::Maintenance { at: 0 });
    run.play("key-up@50ms,none@50ms,key-s2@50ms,none@100ms");
    assert_eq!(run.pad.layer.menu.page, menu::MenuPage::FactoryReset { hold: menu::Hold::Idle });
    // Start held 4.5 s, then let go: nothing.
    run.play("key-s2@4500ms,none@100ms");
    assert_eq!((run.pad.reboots, run.pad.config().global.led_brightness), (0, 20));
    assert!(run.pad.banners.is_empty());
    // Start held 5 s and more: the reset, once.
    run.play("key-s2@5200ms,none@100ms");
    assert_eq!(run.pad.reboots, 1);
    assert_eq!(run.pad.config().global.led_brightness, factory, "the store is empty");
    assert!(!run.pad.config().unsaved());
    assert_eq!(run.pad.banners, [Message::FactoryReset { failed: false }]);
    assert!(!run.pad.layer.is_open());
    // Nothing reached the report while the menu was open.
    for (held, f) in &run.frames[3100..] {
        assert_eq!((f.buttons, f.dpad), (Buttons::NONE, Dpad::NONE), "{held:?}");
    }
}

/// The README names every key of the S16.
#[test]
fn the_readme_names_the_keys() {
    let readme = include_str!("../../README.md");
    for name in crate::script::key_names().split(' ') {
        assert!(readme.contains(name), "{name}");
    }
}

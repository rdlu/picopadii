//! The events: the input edges with their actions, and the config
//! events that core 1 pushes into the ring.

use super::*;

/// The longest event fits [`crate::front::EVENT_BYTES`].
pub fn encode_event(e: &Event, out: &mut [u8; crate::front::EVENT_BYTES]) -> Option<usize> {
    encode_into(e, out)
}

/// Which of a pass's keys took which map, for the events: the pins that
/// went down or up, with the pass (down) or the pass before (up).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct RawEdge {
    pub time_us: u32,
    /// The debounced pins before and after.
    pub before: u32,
    pub after: u32,
    /// Of the changed pins: those that took the pin map, and those that
    /// took the shift layer (neither: the Fn key, the system layer, a key
    /// held back).
    pub game: u32,
    pub shifted: u32,
}

/// The actions of each GPIO in the pin map and in the shift layer, as
/// the events name them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Actions {
    pub key: [u8; 32],
    pub normal: [Option<pad_config::KeyAction>; 32],
    pub shift: [Option<pad_config::KeyAction>; 32],
}

impl Actions {
    pub const NONE: Self = Self { key: [255; 32], normal: [None; 32], shift: [None; 32] };

    /// The actions of `profile` on `model` (learn mode: none, the report
    /// is the pins).
    pub fn of(profile: &Profile, model: &Model, mode: Mode) -> Self {
        let mut a = Self::NONE;
        for k in model.keys {
            if let Some(i) = a.key.get_mut(k.gpio as usize) {
                *i = k.id.0;
            }
        }
        if mode == Mode::Learn {
            return a;
        }
        for (k, act) in profile.map.iter() {
            if let Some(key) = model.key(k)
                && let Some(x) = a.normal.get_mut(key.gpio as usize)
            {
                *x = Some(*act);
            }
        }
        a.shift = a.normal;
        // Fn + a key with no shift entry toggles its turbo (round 12).
        for k in model.keys {
            if profile.fn_toggles_turbo(model, k.id)
                && let Some(x) = a.shift.get_mut(k.gpio as usize)
            {
                *x = Some(pad_config::KeyAction::Turbo);
            }
        }
        for (k, act) in profile.shift.iter() {
            if let Some(key) = model.key(k)
                && let Some(x) = a.shift.get_mut(key.gpio as usize)
            {
                *x = Some(*act);
            }
        }
        a
    }

    /// The input edges of `e`, in GPIO order.
    pub fn edges(&self, e: &RawEdge) -> impl Iterator<Item = InputEdge> + '_ {
        let changed = e.before ^ e.after;
        let e = *e;
        (0..32u32).filter(move |g| changed & (1 << g) != 0 && self.key[*g as usize] != 255).map(move |g| {
            let bit = 1 << g;
            let action = if e.shifted & bit != 0 {
                // A turbo toggle ran on the config, not as a key.
                self.shift[g as usize].filter(|a| *a != pad_config::KeyAction::Turbo)
            } else if e.game & bit != 0 {
                self.normal[g as usize]
            } else {
                None
            };
            InputEdge {
                key: self.key[g as usize],
                down: e.after & bit != 0,
                // A system action ran on the config, not as a key.
                action: action.filter(|a| !a.is_system() && *a != pad_config::KeyAction::None),
                queued_us: None,
            }
        })
    }
}

/// Adds one event to the ring (core 1): its seq from the ring, encoded
/// outside the lock (core 1 is the only writer, and nothing awaits in
/// between).
pub fn push_event<L: FrontLock>(front: &L, time_us: u32, kind: EventKind) {
    let seq = front.with(|f| f.event_seq());
    let mut b = [0u8; crate::front::EVENT_BYTES];
    if let Some(n) = encode_event(&Event { seq, time_us, kind: Some(kind) }, &mut b) {
        front.with(|f| f.push_event(seq, &b[..n]));
    }
}

/// What the config events are made from: a change between two looks is
/// an event (`ProfileChanged`, `ModeChanged`, `SystemLayer`,
/// `ConfigChanged`, `GameSlotSet`/`Cleared`, `RestartPending`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Watch {
    slot: u8,
    mode: Mode,
    layer: bool,
    generation: u32,
    game: bool,
    restart: bool,
}

impl Watch {
    pub fn of(svc: &Service, cfg: &Config, layer: bool) -> Self {
        Self {
            slot: cfg.slot,
            mode: svc.next_mode(cfg),
            layer,
            generation: cfg.generation(),
            game: svc.game_active(),
            restart: svc.restart_pending(),
        }
    }

    /// The events from `self` to `now`.
    pub fn events(&self, now: &Watch) -> Vec<EventKind, 6> {
        let mut v = Vec::new();
        if now.slot != self.slot {
            let _ = v.push(EventKind::ProfileChanged(now.slot));
        }
        if now.mode != self.mode {
            let _ = v.push(EventKind::ModeChanged(config::input_mode_of(now.mode)));
        }
        if now.layer != self.layer {
            let _ = v.push(EventKind::SystemLayer(now.layer));
        }
        if now.generation != self.generation {
            let _ = v.push(EventKind::ConfigChanged(now.generation));
        }
        if now.game != self.game {
            let _ = v.push(if now.game { EventKind::GameSlotSet } else { EventKind::GameSlotCleared });
        }
        if now.restart && !self.restart {
            let _ = v.push(EventKind::RestartPending);
        }
        v
    }
}

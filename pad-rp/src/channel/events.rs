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
    /// The time of the pass that saw the edge (core 0's clock, read at
    /// the start of the pass, before the pins).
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
    pub normal: [Option<padii_config::KeyAction>; 32],
    pub shift: [Option<padii_config::KeyAction>; 32],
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
                *x = Some(padii_config::KeyAction::Turbo);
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

    /// The input edges of `e`, in GPIO order, named at `now_us` (core 1's
    /// clock as it takes the edge to encode it).
    ///
    /// A down edge takes its action from these actions and leaves it in
    /// `down`. An up edge reports the action that its down edge reported,
    /// so a key that was latched over a map change (design §6.4) reports
    /// the action that the report releases, not the new profile's; an up
    /// edge of a key that the pass before did not map (a layer opened, a
    /// key held back) reports none. `queued_us` is `now_us` minus the
    /// pass's time, at most `u16::MAX` (design §8.10).
    pub fn edges<'a>(
        &'a self,
        e: &RawEdge,
        down: &'a mut DownActions,
        now_us: u32,
    ) -> impl Iterator<Item = InputEdge> + 'a {
        let changed = e.before ^ e.after;
        let e = *e;
        let queued_us = Some(u16::try_from(now_us.wrapping_sub(e.time_us)).unwrap_or(u16::MAX));
        (0..32u32).filter(move |g| changed & (1 << g) != 0 && self.key[*g as usize] != 255).map(move |g| {
            let bit = 1 << g;
            let i = g as usize;
            let is_down = e.after & bit != 0;
            let action = if is_down {
                let action = if e.shifted & bit != 0 {
                    // A turbo toggle ran on the config, not as a key.
                    self.shift[i].filter(|a| *a != padii_config::KeyAction::Turbo)
                } else if e.game & bit != 0 {
                    self.normal[i]
                } else {
                    None
                };
                // A system action ran on the config, not as a key.
                let action = action.filter(|a| !a.is_system() && *a != padii_config::KeyAction::None);
                down.0[i] = action;
                action
            } else {
                let kept = down.0[i].take();
                if (e.game | e.shifted) & bit != 0 { kept } else { None }
            };
            InputEdge { key: self.key[i], down: is_down, action, queued_us }
        })
    }
}

/// The action that each GPIO's down edge reported, for its up edge
/// ([`Actions::edges`]). Core 1's events task keeps one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DownActions(pub [Option<padii_config::KeyAction>; 32]);

impl DownActions {
    pub const NONE: Self = Self([None; 32]);
}

/// Adds one event to the ring (core 1): its seq from the ring, encoded
/// outside the lock (core 1 is the only writer, and nothing awaits in
/// between).
pub fn push_event<L: FrontLock>(front: &L, time_us: u32, kind: EventKind) {
    let (seq, time_us) = front.with(|f| f.event_stamp(time_us));
    let mut b = [0u8; crate::front::EVENT_BYTES];
    if let Some(n) = encode_event(&Event { seq, time_us, kind: Some(kind) }, &mut b) {
        front.with(|f| f.push_event(seq, time_us, &b[..n]));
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

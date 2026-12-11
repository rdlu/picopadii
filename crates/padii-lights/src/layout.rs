//! The model, prepared once per model load: the keys, their LEDs, the
//! rainbow place of each key, the chase order and the key-to-key
//! distances (M3 proposals 3 and 4).

use padii_boards::{KeyId, Model};

/// The most keys a layout holds; a model key past it gets no light.
/// The same bound as a profile's key map.
pub const MAX_KEYS: usize = padii_config::MAX_MAP_KEYS;

/// A set of model keys, by key index (the model file's order): bit `i`
/// is key `i`.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct KeySet(pub u32);

impl KeySet {
    pub const EMPTY: Self = Self(0);

    pub const fn contains(self, index: usize) -> bool {
        index < MAX_KEYS && self.0 >> index & 1 == 1
    }

    /// The set with key `index` in it (no change past [`MAX_KEYS`]).
    #[must_use]
    pub const fn with(self, index: usize) -> Self {
        if index < MAX_KEYS { Self(self.0 | 1 << index) } else { self }
    }
}

/// One model, prepared for the composer. About 2.4 KB: keep it in a
/// static on the pad.
#[derive(Clone, Debug)]
pub struct Layout {
    pub(crate) count: usize,
    pub(crate) ids: [KeyId; MAX_KEYS],
    gpio: [u8; MAX_KEYS],
    pub(crate) leds: [&'static [u8]; MAX_KEYS],
    x: [u16; MAX_KEYS],
    y: [u16; MAX_KEYS],
    /// The key's x across the plate, 0 (left edge) to 255 (right edge):
    /// its place in the rainbow.
    pub(crate) across: [u8; MAX_KEYS],
    /// The key's height on the plate, 0 (the lowest key with an LED) to
    /// 255 (the highest): the rumble effects that run up or down (Fire,
    /// Glacier melt) and the rows of the Earthquake's shake.
    pub(crate) up: [u8; MAX_KEYS],
    /// The keys with an LED, in position order (by x, then y): the
    /// chase order.
    pub(crate) chase: [u8; MAX_KEYS],
    pub(crate) chase_len: usize,
    /// The distance between two key centres, in tenths of a mm.
    dist: [[u16; MAX_KEYS]; MAX_KEYS],
    /// The farthest key with an LED from each key, in tenths of a mm: a
    /// ring from the key past this and the ring width lights nothing.
    pub(crate) reach: [u16; MAX_KEYS],
    /// Half the width of a ripple ring, in tenths of a mm: the large key
    /// diameter. A key lights while its centre is this close to the ring.
    pub(crate) ring: u16,
}

impl Layout {
    pub fn new(model: &Model) -> Self {
        let mut l = Self {
            count: model.keys.len().min(MAX_KEYS),
            ids: [KeyId(0); MAX_KEYS],
            gpio: [0; MAX_KEYS],
            leds: [&[]; MAX_KEYS],
            x: [0; MAX_KEYS],
            y: [0; MAX_KEYS],
            across: [0; MAX_KEYS],
            up: [0; MAX_KEYS],
            chase: [0; MAX_KEYS],
            chase_len: 0,
            dist: [[0; MAX_KEYS]; MAX_KEYS],
            reach: [0; MAX_KEYS],
            ring: model.large,
        };
        let width = u32::from(model.plate_width).max(1);
        for (i, key) in model.keys.iter().take(MAX_KEYS).enumerate() {
            l.ids[i] = key.id;
            l.gpio[i] = key.gpio;
            l.leds[i] = key.leds;
            l.x[i] = key.x;
            l.y[i] = key.y;
            l.across[i] = u8::try_from(u32::from(key.x).min(width) * 255 / width).unwrap_or(u8::MAX);
        }
        for a in 0..l.count {
            for b in 0..l.count {
                let dx = u64::from(l.x[a].abs_diff(l.x[b]));
                let dy = u64::from(l.y[a].abs_diff(l.y[b]));
                l.dist[a][b] = u16::try_from((dx * dx + dy * dy).isqrt()).unwrap_or(u16::MAX);
            }
        }
        for a in 0..l.count {
            l.reach[a] = (0..l.count).filter(|b| !l.leds[*b].is_empty()).map(|b| l.dist[a][b]).max().unwrap_or(0);
        }
        l.set_heights();
        let leds = l.leds;
        let mut chase = [0; MAX_KEYS];
        l.chase_len = l.by_position(|i| !leds[i].is_empty(), &mut chase);
        l.chase = chase;
        l
    }

    /// Each key's height ([`Layout::up`]) from the y of the keys with an
    /// LED (y goes down the plate). All at one y: all 0.
    fn set_heights(&mut self) {
        let lit = || (0..self.count).filter(|k| !self.leds[*k].is_empty()).map(|k| self.y[k]);
        let (Some(top), Some(bottom)) = (lit().min(), lit().max()) else { return };
        let span = u32::from(bottom - top);
        if span == 0 {
            return;
        }
        for k in 0..self.count {
            let below_top = u32::from(self.y[k].clamp(top, bottom) - top);
            self.up[k] = u8::try_from(255 - below_top * 255 / span).unwrap_or(0);
        }
    }

    /// The number of keys.
    pub const fn len(&self) -> usize {
        self.count
    }

    pub const fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// The keys that have at least one LED. A key with none (the S16's
    /// small keys, Home among them) cannot show a sign of its own.
    pub fn lit(&self) -> KeySet {
        (0..self.count).filter(|&k| !self.leds[k].is_empty()).fold(KeySet::EMPTY, KeySet::with)
    }

    /// The key index of `id`.
    pub fn index(&self, id: KeyId) -> Option<usize> {
        self.ids[..self.count].iter().position(|k| *k == id)
    }

    /// The pressed keys of a GPIO mask (a pin sample, 1 = pressed).
    pub fn keys_from_pins(&self, pins: u64) -> KeySet {
        let mut set = KeySet::EMPTY;
        for (i, &gpio) in self.gpio[..self.count].iter().enumerate() {
            if pins >> gpio & 1 == 1 {
                set = set.with(i);
            }
        }
        set
    }

    /// The GPIO of key `index`.
    pub(crate) fn gpio(&self, index: usize) -> u8 {
        self.gpio[index]
    }

    /// The distance between the centres of keys `a` and `b`, in tenths
    /// of a mm.
    pub fn distance(&self, a: usize, b: usize) -> u16 {
        self.dist[a][b]
    }

    /// The keys for which `keep` is true, in position order (by x, then
    /// y, then index), into `out`; gives their number.
    pub(crate) fn by_position(&self, keep: impl Fn(usize) -> bool, out: &mut [u8; MAX_KEYS]) -> usize {
        let mut n = 0;
        for i in (0..self.count).filter(|i| keep(*i)) {
            let place = |k: usize| (self.x[k], self.y[k], k);
            // Insertion sort: at most 32 keys, once per model or theme.
            let mut at = n;
            while at > 0 && place(usize::from(out[at - 1])) > place(i) {
                out[at] = out[at - 1];
                at -= 1;
            }
            // `i` is below MAX_KEYS (32).
            out[at] = u8::try_from(i).unwrap_or(u8::MAX);
            n += 1;
        }
        n
    }
}

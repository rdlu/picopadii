//! Core 1: the game screen on the OLED (design §6.8.8, step 4).
//!
//! A profile with labels or an icon (a stored slot, or the game slot) is
//! a game profile: the screen draws padii-screen's [`GameScreen`] in place
//! of the main screen, with the same code as gamepadii's simulator. The
//! zen screen shows the profile's zen logo, and the splash shows at a
//! profile switch ([`game_view::Splash`]).
//!
//! **The data.** A stored slot's sections are in the image region
//! (`images.rs`): slices of the memory-mapped flash, read each frame,
//! never kept across an await. A draw checks
//! [`images::SlotImages::is_current`] after it, and draws again when a
//! sector changed meanwhile. The game slot's sections are in the config
//! service's RAM; [`publish`] copies them here when they change
//! ([`GAME`]: both tasks are on core 1, so the lock is short and needs
//! no critical section). The labels decode each frame (borrowed, no
//! copy); [`game_view::PlaceCache`] runs padii-screen's `place` once for
//! each change.
//!
//! **A fallback.** `Apply` checks the sections, so a decode or a
//! placement here does not fail. If one does, the screen shows the main
//! screen, logs it once for each change of the data and counts it
//! ([`FALLBACKS`]).
//!
//! **The time.** The frame is 20 ms (50 Hz), the scroll's step: a long
//! name moves 1 px each frame. Only the bar's pages change while it
//! scrolls: at most two page transfers of about 3 ms each. On the host
//! the game screen with 28 labels takes 2.7 times the main screen's draw
//! (3.2 µs and 1.2 µs), with 9 labels 1.6 times (`bench_game_screen` in
//! padii-screen). So the draw is in three parts ([`Part`]), with the other
//! tasks of core 1 between them (design §6.8.6).

use crate::channel::{GameImages, hash_of};
use crate::core1_lock::Core1RawMutex;
use crate::game_view::{self, Bad, GameParts, Key, PlaceCache, Source, Splash};
use crate::images;
use crate::mode::Mode;
use crate::snapshot::Name;
use crate::stall::{OLED, oled};
use core::cell::RefCell;
use core::sync::atomic::Ordering;
use defmt::warn;
use embassy_sync::blocking_mutex::Mutex;
use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::prelude::*;
use padii_config::ImagePart;
use padii_config::images::SPLASH_LEN;
use padii_screen::game::{GameData, GameFrame, GameIcon, GameScreen, InputSet};
use padii_screen::{FrameBuffer, History, Theme, View};
use portable_atomic::AtomicU32;

/// The game slot's name on the screen: the game slot has no name
/// (control channel §8.10).
pub const GAME_NAME: &str = "Game";

/// The times the screen showed the main screen for a game profile
/// whose data did not decode or place (one for each change of the data).
pub static FALLBACKS: AtomicU32 = AtomicU32::new(0);

/// The game slot as the screen sees it: a copy of the config service's.
struct GameCopy {
    active: bool,
    images: GameImages,
    /// The CRC-32 of the splash (`None`: none).
    splash: Option<u32>,
}

/// Core 1 only: the config service writes it ([`publish`]) and the
/// screen reads it, two tasks of core 1's thread-mode executor. A lock
/// is a plain call (no critical section, `core1_lock`), so a draw in it
/// does not hold up core 0, and no await is in a lock.
static GAME: Mutex<Core1RawMutex, RefCell<GameCopy>> =
    Mutex::new(RefCell::new(GameCopy { active: false, images: GameImages::new(), splash: None }));

/// The config service, after each pass: copies the game slot's state
/// when it changed (the slot set or cleared, a part put).
pub fn publish(active: bool, images: &GameImages) {
    GAME.lock(|g| {
        let mut g = g.borrow_mut();
        if g.active == active && g.images.generation() == images.generation() {
            return;
        }
        g.active = active;
        g.images.copy_from(images);
        g.splash = hash_of(images.part(ImagePart::Splash));
    });
}

/// What to draw from the game data.
pub enum Look<'a> {
    /// The splash, full screen.
    Splash,
    /// The zen screen with the logo.
    Zen(&'a View<'a>),
    /// The game screen, or a part of it.
    Screen { name: &'a str, mode: &'a str, pressed: &'a InputSet, history: &'a History, name_ms: u32, part: Part },
}

/// The parts of the game screen. The firmware draws it in three parts
/// with the other tasks of core 1 between them, as the main screen's two
/// (design §6.8.6): the labels of a full profile take about as long as
/// the whole main screen.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// The clear and the bar.
    Top,
    /// The labels, on the top part of the same data.
    Labels,
    /// The history band, on the top part of the same data.
    History,
    /// All at once: the data changed between the parts.
    Whole,
}

/// The screen's game state, kept between frames.
pub struct Game {
    /// padii-screen's game screen of the theme and the mode: made when it
    /// is first needed, again after a change of the style.
    screen: Option<GameScreen>,
    cache: PlaceCache,
    splash: Splash,
    /// A stored slot's splash hash: the slot, the region's generation.
    slot_splash: Option<(u8, u32, Option<u32>)>,
    /// The data whose failure was logged last.
    bad: Option<Key>,
    /// The data of the last top part ([`Part::Top`]).
    top: Option<Key>,
    /// The name's scroll: since when it shows, and which name.
    name_since: u64,
    name_key: Option<(Source, Name)>,
}

impl Game {
    pub fn new(source: Source) -> Self {
        let mut g = Self {
            screen: None,
            cache: PlaceCache::default(),
            splash: Splash::new(source, None),
            slot_splash: None,
            bad: None,
            top: None,
            name_since: 0,
            name_key: None,
        };
        // At boot: the active slot's splash is known, so it does not show.
        g.splash = Splash::new(source, g.splash_hash(source));
        g
    }

    /// The style or the mode changed: make the game screen again.
    pub fn restyle(&mut self) {
        self.screen = None;
    }

    /// The active profile's source: the game slot when it is set.
    pub fn source(slot: u8) -> Source {
        if GAME.lock(|g| g.borrow().active) { Source::Game } else { Source::Slot(slot) }
    }

    /// The CRC-32 of `source`'s splash; a stored slot's only when the
    /// image region changed.
    fn splash_hash(&mut self, source: Source) -> Option<u32> {
        let slot = match source {
            Source::Game => return GAME.lock(|g| g.borrow().splash),
            Source::Slot(n) => n,
        };
        let generation = images::generation();
        if let Some((s, g, h)) = self.slot_splash
            && (s, g) == (slot, generation)
        {
            return h;
        }
        let img = images::read(usize::from(slot));
        let hash = img.and_then(|i| i.splash()).map(padii_config::crc::crc32);
        if img.is_some_and(|i| !i.is_current()) {
            // A sector changed under the CRC: not readable now ("None"
            // does not start a splash), read again in the next frame.
            return None;
        }
        self.slot_splash = Some((slot, generation, hash));
        hash
    }

    /// One frame of the splash's timing (`keys`: the keys held or pressed
    /// during the frame). True: the splash shows.
    pub fn splash_frame(&mut self, now_ms: u64, source: Source, keys: u64) -> bool {
        let hash = self.splash_hash(source);
        self.splash.update(now_ms, source, hash, keys)
    }

    /// The time since `name` of `source` showed on the game screen, for
    /// its scroll.
    pub fn name_ms(&mut self, now_ms: u64, source: Source, name: &str) -> u32 {
        let same = self.name_key.as_ref().is_some_and(|(s, n)| *s == source && n.as_str() == name);
        if !same {
            self.name_key = Some((source, Name::new(name)));
            self.name_since = now_ms;
        }
        // A wrap after 49 days only restarts the scroll.
        now_ms.saturating_sub(self.name_since) as u32
    }

    /// The name shows again from its start at the next game screen.
    pub fn name_reset(&mut self) {
        self.name_key = None;
    }

    /// Draws `look` from `source`'s data into `fb`. False: nothing drawn
    /// (no such data, or a fallback): the caller draws its usual screen.
    pub fn draw(&mut self, fb: &mut FrameBuffer, source: Source, look: &Look, theme: &Theme, mode: Mode) -> bool {
        match source {
            Source::Game => GAME.lock(|g| {
                let g = g.borrow();
                if !g.active {
                    return false;
                }
                let i = &g.images;
                let key = (Source::Game, i.generation());
                let parts = (i.part(ImagePart::Labels), i.part(ImagePart::Screen), i.part(ImagePart::Splash));
                self.draw_parts(fb, key, parts, look, theme, mode)
            }),
            Source::Slot(n) => {
                // Two tries: a sector that changes during the first draw
                // is rare (an Apply to this slot), two in a row rarer.
                for _ in 0..2 {
                    let generation = images::generation();
                    let Some(img) = images::read(usize::from(n)) else { return false };
                    let parts = (img.labels(), img.screen(), img.splash().unwrap_or(&[]));
                    let drawn = self.draw_parts(fb, (source, generation), parts, look, theme, mode);
                    if img.is_current() {
                        return drawn;
                    }
                    // The flash changed under the draw: the placement too.
                    self.cache.forget();
                }
                false
            }
        }
    }

    fn draw_parts(
        &mut self,
        fb: &mut FrameBuffer,
        key: Key,
        (labels, screen, splash): (&[u8], &[u8], &[u8]),
        look: &Look,
        theme: &Theme,
        mode: Mode,
    ) -> bool {
        if let Look::Splash = look {
            let Ok(raw) = <&[u8; SPLASH_LEN]>::try_from(splash) else { return false };
            OLED.at(oled::GAME, 1);
            *fb = FrameBuffer::from_raw(raw);
            return true;
        }
        let parts = match game_view::decode(labels, screen) {
            Ok(p) => p,
            Err(e) => return self.fail(key, e),
        };
        match look {
            Look::Splash => false,
            Look::Zen(view) => {
                let Some(logo) = parts.zen_logo else { return false };
                OLED.at(oled::GAME, 2);
                let _ = padii_screen::draw_zen_logo(fb, theme, view, logo);
                true
            }
            Look::Screen { name, mode: mode_name, pressed, history, name_ms, part } => {
                // Learn mode names the keys, not the actions: no game screen.
                if !parts.is_game() || mode.platform().is_none() {
                    return false;
                }
                // The history goes on the top part of the same data only.
                if matches!(part, Part::Labels | Part::History) && self.top != Some(key) {
                    return false;
                }
                let placement = match self.cache.get(key, &parts) {
                    Ok(p) => p,
                    Err(e) => return self.fail(key, e),
                };
                OLED.at(oled::GAME, 0);
                let screen = self.screen.get_or_insert_with(|| {
                    GameScreen::new(&crate::board::BOARD, &crate::board::MODEL, *theme, super::names(mode))
                });
                let data = game_data(name, &parts);
                let frame = GameFrame { mode: mode_name, pressed, history, name_ms: *name_ms };
                // padii-screen's parts, as `GameScreen::draw` puts them together.
                let _ = match part {
                    Part::Whole => screen.draw(fb, &data, &placement, &frame),
                    Part::Top => {
                        let _ = fb.clear(BinaryColor::Off);
                        screen.draw_bar(fb, &data, &frame)
                    }
                    Part::Labels => screen.draw_labels(fb, data.actions, &placement, pressed),
                    Part::History => screen.draw_history(fb, history, data.actions),
                };
                match part {
                    Part::Top => self.top = Some(key),
                    Part::Labels => {}
                    Part::History | Part::Whole => self.top = None,
                }
                true
            }
        }
    }

    /// A game profile whose data fail: the main screen, logged and
    /// counted once for each change of the data.
    fn fail(&mut self, key: Key, e: Bad) -> bool {
        if self.bad != Some(key) {
            self.bad = Some(key);
            FALLBACKS.fetch_add(1, Ordering::Relaxed);
            warn!("screen: game data of {}: {}; the main screen", defmt::Debug2Format(&key.0), e.name());
        }
        false
    }
}

/// padii-screen's game data of `parts`.
fn game_data<'a>(name: &'a str, parts: &'a GameParts<'a>) -> GameData<'a> {
    GameData {
        name,
        icon: GameIcon { large: parts.icon_10, small: parts.icon_8 },
        font: parts.font,
        actions: &parts.actions,
    }
}

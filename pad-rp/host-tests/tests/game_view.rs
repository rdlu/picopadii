//! The game screen on the pad (`pad-rp/src/game_view.rs`, design
//! §6.8.8, step 4): the choice of the game screen, the pressed inputs
//! from the pipeline's output, the long labels in the history, the
//! splash's timing, and the fallback on bad data. The labels and the
//! screen part are padii-proto's golden fixtures.

use pad_rp_host_tests::game_view::*;
use padii_config::images::{ActionPlace, ActionRecord, LabelsRecord, ScreenRecord, encode_labels, encode_screen};
use padii_core::{Buttons, Dpad};
use padii_screen::game::{GameData, GameFrame, GameIcon, GameScreen, INPUT_DPAD, InputSet, LabelError};
use padii_screen::{FrameBuffer, History, Names};

fn fixture(name: &str) -> Vec<u8> {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/padii-proto/tests/fixtures").join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn labels(font: Option<u8>, actions: &[ActionRecord<'_>]) -> Vec<u8> {
    let r = LabelsRecord { schema: Some(1), font, actions: heapless::Vec::from_slice(actions).unwrap() };
    let mut buf = [0u8; 1024];
    let n = encode_labels(&r, &mut buf).unwrap();
    buf[..n].to_vec()
}

fn screen(r: &ScreenRecord<'_>) -> Vec<u8> {
    let mut buf = [0u8; 512];
    let n = encode_screen(r, &mut buf).unwrap();
    buf[..n].to_vec()
}

const LOGO: [u8; 256] = [0x5A; 256];

// --- the choice ---------------------------------------------------------------

/// A game profile has labels or an icon: the game screen. A zen logo or
/// nothing at all: the main screen.
#[test]
fn labels_or_an_icon_make_a_game_profile() {
    let silksong = fixture("labels-silksong.cbor");
    let images = fixture("screen-images.cbor");
    let p = decode(&silksong, &[]).unwrap();
    assert!(p.is_game(), "labels alone");
    assert_eq!(p.actions.len(), 9);
    assert_eq!((p.actions[0].short, p.actions[0].long), ("JUMP", "Jump"));
    let both = decode(&silksong, &images).unwrap();
    assert!(both.is_game() && both.icon_10.is_some() && both.icon_8.is_some() && both.zen_logo.is_some());

    let icon_only = screen(&ScreenRecord { icon_8: Some(&[0xFF; 8]), ..ScreenRecord::default() });
    assert!(decode(&[], &icon_only).unwrap().is_game(), "an icon alone");
    let logo_only = screen(&ScreenRecord { zen_logo: Some(&LOGO), ..ScreenRecord::default() });
    let p = decode(&[], &logo_only).unwrap();
    assert!(!p.is_game(), "a zen logo alone: the main screen");
    assert_eq!(p.zen_logo, Some(&LOGO), "the zen screen still shows it");
    assert!(!decode(&[], &[]).unwrap().is_game(), "no images");
}

/// The fallback: data that does not decode or place is no game screen,
/// with its reason (the screen counts it and shows the main screen).
#[test]
fn bad_data_is_refused_with_its_reason() {
    assert_eq!(decode(&[0xFF, 0x00], &[]).unwrap_err(), Bad::Labels);
    let font = labels(Some(9), &[ActionRecord::new(Some(0), ActionPlace::Flow, "A", "")]);
    assert_eq!(decode(&font, &[]).unwrap_err(), Bad::Font);
    let xy = labels(Some(1), &[ActionRecord { x: Some(3), ..ActionRecord::new(Some(0), ActionPlace::Flow, "A", "") }]);
    assert_eq!(decode(&xy, &[]).unwrap_err(), Bad::Place);
    let short = screen(&ScreenRecord { icon_10: Some(&[0; 19]), ..ScreenRecord::default() });
    assert_eq!(decode(&[], &short).unwrap_err(), Bad::Screen);
    assert_eq!(decode(&[], &[0xA1]).unwrap_err(), Bad::Screen);

    // Two boxes at one place: it decodes, the placement refuses it.
    let at = ActionPlace::At { x: 0, y: 0 };
    let overlap = labels(Some(1), &[ActionRecord::new(Some(0), at, "A", ""), ActionRecord::new(Some(1), at, "B", "")]);
    let parts = decode(&overlap, &[]).unwrap();
    let mut cache = PlaceCache::default();
    assert_eq!(cache.get((Source::Slot(0), 1), &parts), Err(Bad::Placement(LabelError::Overlap(0, 1))));
}

/// The placement runs once for each change of the data, not each frame.
#[test]
fn the_placement_runs_once_for_each_change() {
    let silksong = fixture("labels-silksong.cbor");
    let parts = decode(&silksong, &[]).unwrap();
    let mut cache = PlaceCache::default();
    let first = cache.get((Source::Slot(2), 7), &parts).unwrap();
    for _ in 0..50 {
        assert_eq!(cache.get((Source::Slot(2), 7), &parts), Ok(first));
    }
    assert_eq!(cache.runs, 1);
    cache.get((Source::Slot(2), 8), &parts).unwrap();
    cache.get((Source::Game, 8), &parts).unwrap();
    assert_eq!(cache.runs, 3, "a new generation, another source");
    cache.forget();
    cache.get((Source::Game, 8), &parts).unwrap();
    assert_eq!(cache.runs, 4);
}

// --- the pressed inputs -------------------------------------------------------

/// The buttons after the map are inputs 0 to 31; the directions after
/// SOCD are 32 + their bit. Two keys mapped to one button are one input,
/// so one action on two keys inverts one box.
#[test]
fn the_pressed_inputs_come_from_the_pipelines_output() {
    let dr = Dpad(Dpad::DOWN.0 | Dpad::RIGHT.0);
    let set = pressed(Buttons(Buttons::SOUTH.0 | Buttons::TL.0), dr);
    let on: Vec<u8> = (0..=255).filter(|&i| set.contains(i)).collect();
    assert_eq!(on, [0, 4, INPUT_DPAD + 1, INPUT_DPAD + 3]);
    assert_eq!(pressed(Buttons::NONE, Dpad::NONE), InputSet::EMPTY);

    // The Silksong labels' inputs: JUMP is the South button (0), Map
    // the Select button (8).
    let silksong = fixture("labels-silksong.cbor");
    let parts = decode(&silksong, &[]).unwrap();
    let jump = parts.actions.iter().find(|a| a.short == "JUMP").unwrap();
    assert!(pressed(Buttons::SOUTH, Dpad::NONE).contains(jump.input.unwrap()));
    let map = parts.actions.iter().find(|a| a.long == "Map").unwrap();
    assert!(pressed(Buttons::SELECT, Dpad::NONE).contains(map.input.unwrap()));
    // A direction's action.
    let up = labels(None, &[ActionRecord::new(Some(INPUT_DPAD), ActionPlace::Flow, "UP", "Look up")]);
    let parts = decode(&up, &[]).unwrap();
    assert!(pressed(Buttons::NONE, Dpad::UP).contains(parts.actions[0].input.unwrap()));
}

/// One frame of the game screen from the fixtures, as the pad draws it:
/// JUMP pressed inverts its box; the history shows "Jump" and "Map".
#[test]
fn a_frame_shows_the_long_labels_in_the_history() {
    use padii_boards::Platform;
    use padii_boards::haute42_cosmox::{BOARD, S16};
    let silksong = fixture("labels-silksong.cbor");
    let images = fixture("screen-images.cbor");
    let parts = decode(&silksong, &images).unwrap();
    let placement = PlaceCache::default().get((Source::Slot(0), 0), &parts).unwrap();
    let theme = **padii_screen::themes::by_id("modern-b").as_ref().unwrap();
    let names = Names::Platform(Platform::Xbox);
    let s = GameScreen::new(&BOARD, &S16, theme, names);
    let data = GameData {
        name: "Silksong",
        icon: GameIcon { large: parts.icon_10, small: parts.icon_8 },
        font: parts.font,
        actions: &parts.actions,
    };
    let mut h = History::default();
    h.update(0, Dpad::NONE, Buttons::SOUTH);
    h.update(100, Dpad::NONE, Buttons::NONE);
    h.update(200, Dpad::NONE, Buttons::SELECT);
    let draw = |pressed: &InputSet, data: &GameData| {
        let mut fb = FrameBuffer::new();
        let frame = GameFrame { mode: "Xbox", pressed, history: &h, name_ms: 0 };
        s.draw(&mut fb, data, &placement, &frame).unwrap();
        fb
    };
    let idle = draw(&InputSet::EMPTY, &data);
    let down = draw(&pressed(Buttons::SOUTH, Dpad::NONE), &data);
    assert!(idle != down, "JUMP inverts");
    // The band: the labels differ from the names of the same inputs.
    let band = |fb: &FrameBuffer| -> Vec<bool> {
        let top = s.main.layout.hist_top;
        (top..64).flat_map(|y| (0..128).map(move |x| (x, y))).map(|(x, y)| fb.get(x, y)).collect()
    };
    let named = draw(&InputSet::EMPTY, &GameData { actions: &[], ..data });
    assert!(band(&idle) != band(&named), "the history shows the labels");
    let mut want = FrameBuffer::new();
    s.draw_history(&mut want, &h, &parts.actions).unwrap();
    assert_eq!(band(&idle), band(&want), "the band is padii-screen's labelled history");
}

// --- the splash ---------------------------------------------------------------

const S1: Option<u32> = Some(0x1111);
const S2: Option<u32> = Some(0x2222);

/// No splash at boot; at a switch to a slot with a splash for 1.5 s;
/// none at a switch to a slot with none.
#[test]
fn the_splash_shows_at_a_switch() {
    let mut s = Splash::new(Source::Slot(0), S1);
    assert!(!s.update(0, Source::Slot(0), S1, 0), "boot: no splash");
    assert!(s.update(100, Source::Slot(1), S2, 0b1), "a switch");
    assert!(s.update(100 + SPLASH_MS - 1, Source::Slot(1), S2, 0b1), "the switch key is still held");
    assert!(!s.update(100 + SPLASH_MS, Source::Slot(1), S2, 0b1), "1.5 s");
    assert!(!s.update(2000, Source::Slot(1), S2, 0));
    assert!(!s.update(2100, Source::Slot(2), None, 0), "a slot with no splash");
    assert!(s.update(2200, Source::Slot(1), S2, 0), "back to slot 1");
}

/// A new key press ends it early; a key held from the switch does not.
#[test]
fn a_key_press_ends_the_splash() {
    let mut s = Splash::new(Source::Slot(0), None);
    assert!(s.update(0, Source::Slot(3), S1, 0b10), "switched with key 1 held");
    assert!(s.update(20, Source::Slot(3), S1, 0b10));
    assert!(s.update(40, Source::Slot(3), S1, 0), "released");
    assert!(!s.update(60, Source::Slot(3), S1, 0b1000), "a new press");
    assert!(!s.update(80, Source::Slot(3), S1, 0), "it stays off");
}

/// A new splash in the active stored slot shows; the same one again
/// (a write of the slot's labels: the slot reads as "no images" while
/// it is written) does not.
#[test]
fn a_new_splash_of_the_active_slot_shows() {
    let mut s = Splash::new(Source::Slot(0), S1);
    assert!(!s.update(0, Source::Slot(0), S1, 0));
    assert!(!s.update(20, Source::Slot(0), None, 0), "during a write");
    assert!(!s.update(40, Source::Slot(0), S1, 0), "the same splash after the write");
    assert!(s.update(60, Source::Slot(0), S2, 0), "a new splash");
    assert!(!s.update(60 + SPLASH_MS, Source::Slot(0), S2, 0));
    assert!(!s.update(5000, Source::Slot(0), None, 0), "cleared");
    assert!(s.update(5020, Source::Slot(0), S1, 0), "a splash again");
}

/// The game slot: its splash shows when it starts (a switch), never at
/// a later put, even with a new splash. Its end is a switch back.
#[test]
fn a_put_of_the_game_slot_shows_no_splash() {
    let mut s = Splash::new(Source::Slot(0), None);
    assert!(s.update(0, Source::Game, S1, 0), "the game slot starts with a splash");
    assert!(!s.update(SPLASH_MS, Source::Game, S1, 0));
    for (i, splash) in [S1, S2, None, S1, S2].into_iter().enumerate() {
        let t = 2000 + 250 * i as u64;
        assert!(!s.update(t, Source::Game, splash, 0), "re-put {i}: no splash");
    }
    // A game slot that starts with no splash, then gets one: a put.
    let mut s = Splash::new(Source::Slot(0), None);
    assert!(!s.update(0, Source::Game, None, 0));
    assert!(!s.update(20, Source::Game, S1, 0), "the splash came in a later put");
    // The game slot ends: a switch back to the stored slot's splash.
    let mut s = Splash::new(Source::Slot(4), S2);
    assert!(s.update(0, Source::Game, S1, 0));
    assert!(s.update(500, Source::Slot(4), S2, 0), "back to slot 4");
}

/// A re-put of the game slot keeps its splash running for its time, and
/// changes nothing when none shows: the screen redraws the next frame.
#[test]
fn a_re_put_during_the_splash_does_not_restart_it() {
    let mut s = Splash::new(Source::Slot(0), None);
    assert!(s.update(0, Source::Game, S1, 0));
    assert!(s.update(500, Source::Game, S2, 0), "still the first splash's time");
    assert!(!s.update(SPLASH_MS, Source::Game, S2, 0), "it ends at its time");
}

/// No banner over the splash (round 1): a message that comes during the
/// splash shows when it ends, for the message's time from then. With no
/// splash, the banner is the layer's.
#[test]
fn a_banner_during_the_splash_shows_after_it() {
    let mut h = BannerHold::new(1500);
    assert_eq!(h.frame(0, false, Some('a')), Some('a'), "no splash: the layer's banner");
    assert_eq!(h.frame(20, false, None), None);
    // `game clear`: the splash and the banner start in the same frame.
    assert_eq!(h.frame(40, true, Some('b')), None, "no banner over the splash");
    assert_eq!(h.frame(1500, true, None), None, "the banner's own time ends");
    assert_eq!(h.frame(1540, false, None), Some('b'), "the splash ended: the banner");
    assert_eq!(h.frame(1540 + 1499, false, None), Some('b'));
    assert_eq!(h.frame(1540 + 1500, false, None), None, "1.5 s after the splash");
    // A newer message after the splash replaces the held one.
    assert_eq!(h.frame(5000, true, Some('c')), None);
    assert_eq!(h.frame(6000, false, Some('c')), Some('c'));
    assert_eq!(h.frame(6020, false, Some('d')), Some('d'), "a newer message");
    assert_eq!(h.frame(6040, false, None), None, "the held one is gone");
}

/// Round 1, G8 and G11, frame by frame through the splash and the
/// banner: a new splash of the active slot (written while it is active)
/// and the end of the game slot both show the splash for 1.5 s, with the
/// "PC" banner after it.
#[test]
fn the_rounds_host_changes_show_the_splash_then_the_banner() {
    // G8: slot 0 active with splash S1; a write of S2 (the slot reads as
    // "no images" for three frames); the Apply's banner comes 60 ms
    // after the write ends.
    let mut s = Splash::new(Source::Slot(0), S1);
    let mut h = BannerHold::new(1500);
    let banner = |t: u64| (160..1660).contains(&t).then_some('p');
    let mut shown = Vec::new();
    for f in 0..200u64 {
        let t = f * 20;
        let hash = match t {
            0..40 => S1,
            40..100 => None,
            _ => S2,
        };
        let splash = s.update(t, Source::Slot(0), hash, 0);
        let msg = h.frame(t, splash, banner(t));
        shown.push((t, splash, msg));
    }
    let splash_ms: u64 = shown.iter().filter(|(_, sp, _)| *sp).count() as u64 * 20;
    assert_eq!(splash_ms, SPLASH_MS, "the splash for 1.5 s");
    assert!(shown.iter().all(|(_, sp, m)| !(*sp && m.is_some())), "no banner over it");
    let end = shown.iter().rev().find(|(_, sp, _)| *sp).unwrap().0 + 20;
    assert_eq!(shown.iter().filter(|(t, _, m)| *t >= end && m.is_some()).count() as u64 * 20, 1500, "then the banner");
    // G11: the game slot ends; slot 4 (splash S2) runs again, the banner
    // ("game slot off") in the same frame.
    let mut s = Splash::new(Source::Slot(4), S2);
    let mut h = BannerHold::new(1500);
    assert!(!s.update(0, Source::Game, None, 0));
    let mut frames = 0;
    for f in 1..100u64 {
        let t = f * 20;
        let banner = (20..1520).contains(&t).then_some('g');
        let splash = s.update(t, Source::Slot(4), S2, 0);
        assert!(h.frame(t, splash, banner).is_none() || !splash);
        frames += u64::from(splash);
    }
    assert_eq!(frames * 20, SPLASH_MS);
}

// --- the round's example files ------------------------------------------------

/// The example files of the hardware round (`tools/padctl/game-screen/`)
/// pass the pad's checks: they decode, place, and the splashes are 1024
/// bytes. The Silksong labels are the golden fixture's bytes.
#[test]
fn the_rounds_example_files_pass_the_checks() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/padctl/game-screen");
    let read = |name: &str| std::fs::read(dir.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
    let screen = read("needle-screen.cbor");
    for name in ["silksong-labels.cbor", "fighter-labels.cbor"] {
        let labels = read(name);
        let parts = decode(&labels, &screen).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        assert!(parts.is_game() && parts.zen_logo.is_some(), "{name}");
        PlaceCache::default().get((Source::Slot(0), 0), &parts).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    }
    assert_eq!(read("silksong-labels.cbor"), fixture("labels-silksong.cbor"));
    for name in ["needle-splash.bin", "thread-splash.bin"] {
        assert_eq!(read(name).len(), 1024, "{name}");
    }
    assert_ne!(read("needle-splash.bin"), read("thread-splash.bin"));
}

/// The bar's two names (2026-11-11, configuration §7.1.2): each one for
/// its turn, then the other one; a new variant at once; a new profile
/// first; no variant, the profile's name only.
#[test]
fn the_names_take_turns() {
    // A name's turn: 3 s, or 5 s for a long one.
    let turn = |n: &str| if n.len() > 10 { 5000 } else { 3000 };
    let mut t = NameTurns::new();
    assert_eq!(t.frame(0, "UMK3", "Scorpion", turn), ("UMK3", 0), "the profile first");
    assert_eq!(t.frame(2999, "UMK3", "Scorpion", turn), ("UMK3", 2999));
    assert_eq!(t.frame(3000, "UMK3", "Scorpion", turn), ("Scorpion", 0));
    assert_eq!(t.frame(6000, "UMK3", "Scorpion", turn), ("UMK3", 0));
    // A new variant: its name at once.
    assert_eq!(t.frame(7000, "UMK3", "Sub-Zero", turn), ("Sub-Zero", 0));
    assert_eq!(t.frame(9999, "UMK3", "Sub-Zero", turn), ("Sub-Zero", 2999));
    // A long name's turn lasts its scroll.
    assert_eq!(t.frame(10_000, "Ultimate Mortal Kombat 3", "Sub-Zero", turn), ("Ultimate Mortal Kombat 3", 0));
    assert_eq!(t.frame(14_999, "Ultimate Mortal Kombat 3", "Sub-Zero", turn).0, "Ultimate Mortal Kombat 3");
    assert_eq!(t.frame(15_000, "Ultimate Mortal Kombat 3", "Sub-Zero", turn), ("Sub-Zero", 0));
    // No variant: the profile's name stays, its time goes on (a scroll).
    assert_eq!(t.frame(16_000, "SF6", "", turn), ("SF6", 0));
    assert_eq!(t.frame(30_000, "SF6", "", turn), ("SF6", 14_000));
}

/// The owner's case (2026-11-11): a switch to a profile with variants
/// shows the profile's name first, also when both names change in one
/// frame or the variant's name comes a frame later.
#[test]
fn a_new_profile_shows_its_name_before_its_variant() {
    let turn = |_: &str| 3000;
    let mut t = NameTurns::new();
    assert_eq!(t.frame(0, "P1 game", "", turn), ("P1 game", 0));
    // Both names change in one frame.
    assert_eq!(t.frame(5000, "Variant test", "Scorpion", turn), ("Variant test", 0));
    assert_eq!(t.frame(8000, "Variant test", "Scorpion", turn), ("Scorpion", 0));
    // Back to a profile with no variant, then the variant's name a frame
    // after the profile's.
    assert_eq!(t.frame(9000, "P1 game", "", turn), ("P1 game", 0));
    assert_eq!(t.frame(20_000, "Variant test", "", turn), ("Variant test", 0));
    assert_eq!(t.frame(20_016, "Variant test", "Scorpion", turn), ("Variant test", 16));
    assert_eq!(t.frame(23_000, "Variant test", "Scorpion", turn), ("Scorpion", 0));
    // After the profile's turn, a new pick shows at once.
    assert_eq!(t.frame(24_000, "Variant test", "Sub-Zero", turn), ("Sub-Zero", 0));
    // A profile with no variant: its turn ends, then a pick shows at once.
    assert_eq!(t.frame(30_000, "Other", "", turn), ("Other", 0));
    assert_eq!(t.frame(33_000, "Other", "", turn), ("Other", 3000));
    assert_eq!(t.frame(33_016, "Other", "Kitana", turn), ("Kitana", 0));
}

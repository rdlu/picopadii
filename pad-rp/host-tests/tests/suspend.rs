//! The pad in a bus suspend (`suspend.rs`, 2026-11-04): dark after the
//! grace time, back at the resume, and the wake sign over the dark
//! state: once per event, for its time, then dark again.

use pad_rp_host_tests::layer::Message;
use pad_rp_host_tests::lights_input::{KeyActions, wake_sign};
use pad_rp_host_tests::suspend::{BLINK_HALF_MS, BLINKS, GRACE_MS, Marks, SIGN_MS, Shown, Sign, SuspendView};
use padii_boards::haute42_cosmox::S16;
use padii_core::{Action, Buttons, PinMap};
use padii_lights::KeySet;

const NONE: Marks = Marks { sent: 0, refused: 0, off: 0 };

/// Frames each 20 ms from `from` to `to` (ms); what each showed.
fn run(v: &mut SuspendView, from: u64, to: u64, suspended: bool, marks: Marks) -> Vec<(u64, Shown)> {
    (from..to).step_by(20).map(|t| (t, v.update(t, suspended, marks))).collect()
}

#[test]
fn dark_after_the_grace_time_and_back_at_the_resume() {
    let mut v = SuspendView::new();
    assert!(!v.update(0, false, NONE).dark);
    for (t, s) in run(&mut v, 1000, 1000 + GRACE_MS + 500, true, NONE) {
        assert_eq!(s.dark, t >= 1000 + GRACE_MS, "{t}");
        assert_eq!(s.sign, None);
    }
    // The resume: at once.
    assert!(!v.update(3100, false, NONE).dark);
    // A short suspend never goes dark.
    for (t, s) in run(&mut v, 4000, 4000 + GRACE_MS - 20, true, NONE) {
        assert!(!s.dark, "{t}");
    }
    assert!(!v.update(4000 + GRACE_MS, false, NONE).dark);
}

/// The counts from before the first frame are no event.
#[test]
fn the_first_frame_shows_no_sign() {
    let mut v = SuspendView::new();
    assert_eq!(v.update(0, false, Marks { sent: 3, refused: 1, off: 2 }).sign, None);
}

/// The sign over the dark state: once per event, for SIGN_MS, the
/// blinks in its first part, then dark again.
#[test]
fn the_sign_shows_over_the_dark_state_then_ends() {
    let mut v = SuspendView::new();
    v.update(0, true, NONE);
    assert!(v.update(GRACE_MS, true, NONE).dark);
    let at = 5000;
    let off = Marks { off: 1, ..NONE };
    let frames: Vec<_> = (at..at + SIGN_MS + 200).map(|t| (t, v.update(t, true, off))).collect();
    let mut starts = 0;
    let mut was = false;
    for (t, s) in &frames {
        let e = t - at;
        let showing = e < SIGN_MS;
        assert_eq!(s.sign, showing.then_some(Sign::Off), "{e}");
        assert_eq!(s.dark, !showing, "{e}");
        let on = e < BLINKS * 2 * BLINK_HALF_MS && (e / BLINK_HALF_MS).is_multiple_of(2);
        assert_eq!(s.blink, on, "{e}");
        if s.blink && !was {
            starts += 1;
        }
        was = s.blink;
        assert_eq!(s.first_blink, e < BLINK_HALF_MS, "{e}");
    }
    assert_eq!(starts, BLINKS);
    // The same count again: no new sign.
    assert_eq!(v.update(at + 10_000, true, off).sign, None);
    // A new event starts it again.
    assert_eq!(v.update(at + 10_020, true, Marks { off: 2, ..NONE }).sign, Some(Sign::Off));
}

/// The signal sent wins over the others in one frame; the sign shows
/// with the bus awake too (the resume follows a sent signal).
#[test]
fn which_sign() {
    let mut v = SuspendView::new();
    v.update(0, true, NONE);
    let s = v.update(20, false, Marks { sent: 1, refused: 0, off: 1 });
    assert_eq!((s.sign, s.dark), (Some(Sign::Sent), false));
    let mut v = SuspendView::new();
    v.update(0, true, NONE);
    assert_eq!(v.update(20, true, Marks { refused: 1, ..NONE }).sign, Some(Sign::Refused));
}

/// The banner of each sign fits in every theme.
#[test]
fn the_wake_banners_fit_in_every_theme() {
    for sign in [Sign::Sent, Sign::Refused, Sign::Off] {
        let (title, value) = Message::Wake(sign).text();
        assert_eq!(title, "Wake");
        for theme in padii_screen::themes::THEMES {
            let mut fb = padii_screen::FrameBuffer::new();
            assert!(padii_screen::draw_banner(&mut fb, theme, title, &value).unwrap(), "{} {sign:?}", theme.id);
        }
    }
}

fn shown(sign: Option<Sign>, blink: bool, first_blink: bool) -> Shown {
    Shown { dark: false, sign, blink, first_blink }
}

/// The LEDs: the Home keys blink white over the effect; when quiet (zen,
/// zen off, a suspend) the others are dark and the sign shows at the
/// setting; no lit Home key (the S16): every key blinks, 3 times.
#[test]
fn the_sign_on_the_leds() {
    let home = KeySet::EMPTY.with(3);
    let all = KeySet(0xFFFF);
    // No sign: nothing changes.
    assert_eq!(wake_sign(home, all, Shown::default(), true, 67, 0), (KeySet::EMPTY, KeySet::EMPTY, 0));
    // Awake, normal: over the effect at the level now.
    let on = shown(Some(Sign::Sent), true, true);
    assert_eq!(wake_sign(home, all, on, false, 67, 67), (home, KeySet::EMPTY, 67));
    let gap = shown(Some(Sign::Sent), false, false);
    assert_eq!(wake_sign(home, all, gap, false, 67, 67), (KeySet::EMPTY, KeySet::EMPTY, 67));
    // Quiet (zen off: level 0): the others dark, the sign at the setting.
    assert_eq!(wake_sign(home, all, on, true, 67, 0), (home, KeySet(0xFFFF & !0b1000), 67));
    assert_eq!(wake_sign(home, all, gap, true, 67, 0), (KeySet::EMPTY, all, 67));
    // No lit Home key: every key, at each blink.
    assert_eq!(wake_sign(KeySet::EMPTY, all, on, false, 67, 67).0, all);
    let second = shown(Some(Sign::Sent), true, false);
    assert_eq!(wake_sign(KeySet::EMPTY, all, second, false, 67, 67).0, all);
    assert_eq!(wake_sign(KeySet::EMPTY, all, gap, false, 67, 67).0, KeySet::EMPTY);
}

/// The keys that send Home: by the pin map's action.
#[test]
fn the_home_keys() {
    let k = KeyActions::new(&S16, &PinMap::empty());
    assert_eq!(k.with_button(Buttons::MODE), KeySet::EMPTY);
    let gpio = S16.keys[2].gpio;
    let map = PinMap::empty().with(usize::from(gpio), Action::Button(Buttons::MODE | Buttons::START));
    let k = KeyActions::new(&S16, &map);
    assert_eq!(k.with_button(Buttons::MODE), KeySet::EMPTY.with(2));
    assert_eq!(k.with_button(Buttons::SOUTH), KeySet::EMPTY);
    assert_eq!(k.all(), KeySet((1 << S16.keys.len()) - 1));
}

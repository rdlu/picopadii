//! The added controller for the user (M6 part 3 step 2b, owner
//! 2026-11-08; design §6.8.9): the sidebar mark from the host view, the
//! banners, the live view's mapping, the Test page's buzz and the menu's
//! Controller entry.

#![cfg(feature = "host-port")]

use pad_rp_host_tests::board::{MODEL, keys};
use pad_rp_host_tests::config::Config;
use pad_rp_host_tests::host_switch::{BUZZ_MS, SwitchHost};
use pad_rp_host_tests::host_view::*;
use pad_rp_host_tests::layer::*;
use pad_rp_host_tests::menu::*;
use pad_rp_host_tests::mode::Mode;
use pad_rp_host_tests::relay::HostState;
use pad_rp_host_tests::zen::Calm;
use padii_config::Added;
use padii_identity::switch_pro::button;
use padii_screen::{HostKind, HostMark, PadButton, PadShape};

fn view(state: HostState, added: Added, relay: bool, battery: Option<u8>) -> HostView {
    let mut v = HostView::NONE.with_product(b"Pro Controller");
    v.state = state;
    v.added = added;
    v.relay = relay;
    v.battery = battery;
    v
}

fn lit(kind: HostKind, battery: Option<u8>) -> Option<HostMark> {
    Some(HostMark { kind, battery, lit: true })
}

/// The owner's table (2026-11-08): each state and setting to its mark.
#[test]
fn the_mark_of_each_state() {
    let v = |s, a, r, b| mark(&view(s, a, r, b), 0);
    assert_eq!(v(HostState::None, Added::Relay, false, None), None, "no device: nothing");
    assert_eq!(v(HostState::Device, Added::Off, false, None), lit(HostKind::Usb, None));
    assert_eq!(v(HostState::Streaming, Added::Off, false, Some(8)), lit(HostKind::Ready, Some(4)));
    assert_eq!(v(HostState::Streaming, Added::Merge, false, Some(6)), lit(HostKind::Merge, Some(3)));
    assert_eq!(v(HostState::Streaming, Added::Relay, true, Some(3)), lit(HostKind::Relay, Some(1)), "charging");
    assert_eq!(
        v(HostState::Streaming, Added::Relay, false, None),
        lit(HostKind::Ready, None),
        "relay set, but this boot is not a Switch Pro boot"
    );
    assert_eq!(v(HostState::Stopped, Added::Merge, false, Some(8)), lit(HostKind::Stopped, None));
    // Linking blinks: lit, then dark, each BLINK_MS.
    let linking = view(HostState::Linking, Added::Merge, false, None);
    assert_eq!(mark(&linking, 0), lit(HostKind::Merge, None));
    assert_eq!(mark(&linking, BLINK_MS - 1).map(|m| m.lit), Some(true));
    assert_eq!(mark(&linking, BLINK_MS).map(|m| m.lit), Some(false));
    assert_eq!(mark(&linking, 2 * BLINK_MS).map(|m| m.lit), Some(true));
    // The default build's view: no mark.
    assert_eq!(mark(&HostView::NONE, 0), None);
}

/// A device that does not answer yet (2026-11-12): its mark blinks as a
/// controller that links; the Device page and the relay screen say what
/// to do.
#[test]
fn a_device_that_does_not_answer_yet() {
    for (state, text) in [(HostState::Waiting, "Wait for link"), (HostState::Asleep, "Press a button")] {
        let v = view(state, Added::Relay, true, None);
        assert_eq!(mark(&v, 0), lit(HostKind::Relay, None));
        assert_eq!(mark(&v, BLINK_MS).map(|m| m.lit), Some(false));
        assert_eq!(state_text(state), text);
        assert_eq!(relay_note(state), Some(text));
    }
    for s in [HostState::None, HostState::Device, HostState::Linking, HostState::Streaming, HostState::Stopped] {
        assert_eq!(relay_note(s), None, "{s:?}: the product shows");
    }
}

#[test]
fn the_battery_and_the_texts() {
    let cells: Vec<u8> = (0..=9).map(battery_cells).collect();
    assert_eq!(cells, [0, 0, 1, 1, 2, 2, 3, 3, 4, 4]);
    assert_eq!(battery_text(Some(8)), "Full");
    assert_eq!(battery_text(Some(6)), "Medium");
    assert_eq!(battery_text(Some(4)), "Low");
    assert_eq!(battery_text(Some(2)), "Critical");
    assert_eq!(battery_text(Some(0)), "Empty");
    assert_eq!(battery_text(Some(5)), "Charging");
    assert_eq!(battery_text(None), "-");
    assert_eq!(firmware_text(Some([3, 72])).as_str(), "3.72");
    assert_eq!(firmware_text(Some([4, 5])).as_str(), "4.05");
    assert_eq!(firmware_text(None).as_str(), "-");
    assert_eq!(report_rate_text(83).as_str(), "83/s");
    assert_eq!(report_rate_text(u16::MAX).as_str(), "65535/s");
}

/// The product string: printable ASCII, other bytes as `?`, cut at 32,
/// the trailing spaces off.
#[test]
fn the_product_string() {
    assert_eq!(HostView::NONE.product(), "");
    assert_eq!(HostView::NONE.with_product(b"Pro\x01Pad  ").product(), "Pro?Pad");
    let long = [b'x'; 40];
    assert_eq!(HostView::NONE.with_product(&long).product().len(), PRODUCT_LEN);
}

/// The banners: the relay first, then the link and the loss.
#[test]
fn the_banners() {
    let none = HostView::NONE;
    let linking = view(HostState::Linking, Added::Off, false, None);
    let streaming = view(HostState::Streaming, Added::Off, false, Some(8));
    let relay = view(HostState::Streaming, Added::Relay, true, Some(8));
    assert_eq!(banner(&none, &linking), None);
    assert_eq!(banner(&linking, &streaming), Some(HostBanner::Linked));
    assert_eq!(banner(&streaming, &streaming), None);
    assert_eq!(banner(&streaming, &none), Some(HostBanner::Lost));
    assert_eq!(banner(&streaming, &relay), Some(HostBanner::RelayOn));
    assert_eq!(banner(&relay, &streaming), Some(HostBanner::RelayOff));
    assert_eq!(banner(&none, &relay), Some(HostBanner::RelayOn), "a relay boot: the relay first");
    // The texts.
    assert_eq!(HostBanner::Linked.text("Pro Controller"), ("Pro Controller", "linked"));
    assert_eq!(HostBanner::Linked.text(""), ("Controller", "linked"));
    assert_eq!(HostBanner::Lost.text("x"), ("Controller", "lost"));
    assert_eq!(HostBanner::RelayOn.text("x"), ("Relay", "on"));
    assert_eq!(HostBanner::RelayOff.text("x"), ("Relay", "off"));
}

/// The screen's banner: it shows for its time from the change, and a new
/// change shows over it.
#[test]
fn a_banner_shows_for_its_time() {
    let mut b = Banners::new(1000);
    let linking = view(HostState::Linking, Added::Off, false, None);
    let streaming = view(HostState::Streaming, Added::Off, false, Some(8));
    assert_eq!(b.frame(&linking, 0), None);
    assert_eq!(b.frame(&streaming, 100), Some(HostBanner::Linked));
    assert_eq!(b.frame(&streaming, 1099), Some(HostBanner::Linked));
    assert_eq!(b.frame(&streaming, 1100), None);
    assert_eq!(b.frame(&streaming, 1200), None, "no change, no banner");
    assert_eq!(b.frame(&linking, 1300), Some(HostBanner::Lost));
    assert_eq!(b.frame(&streaming, 1400), Some(HostBanner::Linked), "the new one over it");
}

/// The live view: each Switch Pro button to its padii-screen button, the
/// sticks to i8, the gyro level passed through.
#[test]
fn the_live_view() {
    let l = live_of(button::ZL | button::A | button::ZR, [32767, -32767, 0, 255], 7);
    assert_eq!(l.buttons, PadButton::ZL.bit() | PadButton::A.bit() | PadButton::ZR.bit());
    assert_eq!(l.sticks, [127, -128, 0, 0]);
    assert_eq!(l.gyro, 7);
    // Every button once, each to a bit of its own.
    let all = BUTTONS.iter().fold(0, |a, (b, _)| a | b);
    assert_eq!(all.count_ones(), 18);
    assert_eq!(live_of(all, [0; 4], 0).buttons, (1 << 18) - 1);
    for (b, p) in BUTTONS {
        assert_eq!(live_of(b, [0; 4], 0).buttons, p.bit(), "{p:?}");
    }
    assert_eq!(SHAPE, PadShape::Symmetric, "the Pro 3's shape (owner, 2026-11-09)");
}

/// The gyro bar (2026-11-09): the vector's length, full at 360 dps
/// (hid-nintendo's 14.247 LSB/dps: 5128 LSB), linear under it.
#[test]
fn the_gyro_bar_scale() {
    assert_eq!(gyro_rate([0, 0, 0]), 0);
    assert_eq!(gyro_rate([3000, -4000, 0]), 5000, "the length, not the sum");
    assert_eq!(gyro_rate([i16::MIN; 3]), 56755, "no overflow");
    assert_eq!(gyro_level(0), 0);
    // The Pro 3 at rest: noise of a few LSB (the origin, -12, 0, -1).
    assert_eq!(gyro_level(gyro_rate([-12, 0, -1])), 0);
    // 90 dps: a quarter; 180 dps: a half; 360 dps and more: full.
    assert_eq!(gyro_level(1282), 63);
    assert_eq!(gyro_level(2564), 127);
    assert_eq!(gyro_level(5128), 255);
    assert_eq!(gyro_level(30000), 255);
    assert_eq!(GYRO_FULL_DPS, 360);
}

/// The bar holds a peak and falls in 0.5 s (ten views of 50 ms).
#[test]
fn the_gyro_bar_holds_a_peak() {
    let mut bar = GyroBar::new();
    assert_eq!(bar.step(5128), 255);
    let mut levels = Vec::new();
    for _ in 0..10 {
        levels.push(bar.step(0));
    }
    assert_eq!(levels[0], 255 - GYRO_FALL);
    assert!(levels.windows(2).all(|w| w[1] < w[0] || w[1] == 0), "{levels:?}");
    assert_eq!(levels[9], 0, "empty after 0.5 s");
    // A new peak shows at once; a smaller one under the fall waits.
    assert_eq!(bar.step(2564), 127);
    assert_eq!(bar.step(1282), 127 - GYRO_FALL);
}

/// The Test page's buzz (2026-11-08): it runs for `BUZZ_MS`, then ends
/// at the next step; the time wraps.
#[test]
fn the_buzz_ends() {
    let mut s = SwitchHost::new();
    s.enumerated(0x057E, 0x2009, 0);
    s.buzz(100);
    assert!(s.buzzing());
    s.next(100 + BUZZ_MS - 1);
    assert!(s.buzzing(), "not yet");
    s.next(100 + BUZZ_MS);
    assert!(!s.buzzing());
    let start = u32::MAX - 10;
    s.buzz(start);
    s.next(start.wrapping_add(BUZZ_MS - 1));
    assert!(s.buzzing(), "across the wrap");
    s.next(start.wrapping_add(BUZZ_MS));
    assert!(!s.buzzing());
}

const THEMES: [&str; 3] = ["modern-b", "tiny8", "dos"];

fn ctx() -> Ctx<'static> {
    Ctx { model: &MODEL, running: Mode::XInput, themes: &THEMES, present: 1, zen: Calm::Normal, about_last: u8::MAX }
}

fn press(l: &mut Layer, cfg: &mut Config, k: padii_boards::KeyId) -> Outcome {
    l.press(k, cfg, &ctx())
}

/// The menu on the Controller submenu (the factory config: `added` off).
fn controller() -> (Layer, Config) {
    let mut l = Layer::new();
    let mut cfg = Config::factory(&MODEL);
    l.open(Open::Menu, 0);
    while l.menu.entry(&MODEL) != Entry::Controller {
        press(&mut l, &mut cfg, keys::DOWN);
    }
    assert_eq!(press(&mut l, &mut cfg, OK), Outcome::default());
    assert_eq!(l.menu.page, MenuPage::Controller { at: 0 });
    (l, cfg)
}

/// After Rumble (owner, 2026-11-08), in a build with the host port.
#[test]
fn the_entry_is_after_rumble() {
    let list = entries(&MODEL);
    let at = list.iter().position(|e| *e == Entry::Controller).expect("the host-port build has it");
    assert_eq!(list[at - 1], Entry::Rumble);
}

/// Mode: one edit of `added`, the unsaved mark, back on the submenu; the
/// same value again changes nothing.
#[test]
fn the_mode_row_edits_added_once() {
    let (mut l, mut cfg) = controller();
    assert_eq!(press(&mut l, &mut cfg, OK), Outcome::default());
    assert_eq!(l.menu.page, MenuPage::ControllerMode { at: 0 }, "on the value now: off");
    // Down twice: Relay; confirm.
    press(&mut l, &mut cfg, keys::DOWN);
    press(&mut l, &mut cfg, keys::DOWN);
    let before = cfg.generation();
    assert_eq!(press(&mut l, &mut cfg, OK), Outcome { changed: true, ..Outcome::default() });
    assert_eq!(cfg.global.added, Added::Relay);
    assert_eq!(cfg.generation(), before.wrapping_add(1), "one edit");
    assert!(cfg.unsaved());
    assert_eq!(l.menu.page, MenuPage::Controller { at: 0 });
    // Again: the page opens on Relay; confirm changes nothing.
    press(&mut l, &mut cfg, OK);
    assert_eq!(l.menu.page, MenuPage::ControllerMode { at: 2 });
    assert_eq!(press(&mut l, &mut cfg, OK), Outcome::default());
    assert_eq!(cfg.generation(), before.wrapping_add(1));
    // Off from the menu: the relay stops; the setting is the flash's again.
    press(&mut l, &mut cfg, OK);
    press(&mut l, &mut cfg, keys::DOWN);
    assert!(press(&mut l, &mut cfg, OK).changed);
    assert_eq!(cfg.global.added, Added::Off);
    assert!(!cfg.unsaved());
    // Back on the page: no change.
    press(&mut l, &mut cfg, OK);
    press(&mut l, &mut cfg, keys::DOWN);
    assert_eq!(press(&mut l, &mut cfg, BACK), Outcome::default());
    assert_eq!(cfg.global.added, Added::Off);
}

/// Test: A (or Start) buzzes; the page stays open with no key. Device:
/// read-only, stays open too.
#[test]
fn the_test_page_buzzes() {
    let (mut l, mut cfg) = controller();
    press(&mut l, &mut cfg, keys::DOWN);
    press(&mut l, &mut cfg, keys::DOWN);
    press(&mut l, &mut cfg, OK);
    assert_eq!(l.menu.page, MenuPage::ControllerTest);
    for k in [OK, keys::B1] {
        assert_eq!(press(&mut l, &mut cfg, k), Outcome { buzz: true, ..Outcome::default() }, "{k:?}");
    }
    assert!(!cfg.unsaved());
    assert_eq!(l.deadline(), None, "a live page");
    assert_eq!(press(&mut l, &mut cfg, BACK), Outcome::default());
    assert_eq!(l.menu.page, MenuPage::Controller { at: 2 });
    assert!(l.deadline().is_some());
    press(&mut l, &mut cfg, keys::UP);
    press(&mut l, &mut cfg, OK);
    assert_eq!(l.menu.page, MenuPage::ControllerDevice);
    assert_eq!(l.deadline(), None);
    assert_eq!(press(&mut l, &mut cfg, OK), Outcome::default());
    press(&mut l, &mut cfg, BACK);
    assert_eq!(l.menu.page, MenuPage::Controller { at: 1 });
    // Back on the submenu: the list, on the entry.
    press(&mut l, &mut cfg, BACK);
    assert_eq!((l.menu.page, l.menu.entry(&MODEL)), (MenuPage::List, Entry::Controller));
}

/// L1/R1 do nothing on the submenu's pages.
#[test]
fn no_group_keys_in_the_submenu() {
    let (mut l, mut cfg) = controller();
    for k in [keys::L1, keys::R1] {
        assert_eq!(press(&mut l, &mut cfg, k), Outcome::default());
        assert_eq!(l.menu.page, MenuPage::Controller { at: 0 });
    }
}

/// The merge's lines (2026-11-13): the active profile's settings, each
/// changed in its line with one profile edit. Left goes back, Right and
/// confirm go forward; no line opens a page.
#[test]
fn the_merge_lines_edit_the_profile() {
    use padii_config::{AddedSettings, AddedSticks};
    fn at(l: &Layer) -> u8 {
        let MenuPage::Controller { at } = l.menu.page else { panic!("{:?}", l.menu.page) };
        at
    }
    fn to(l: &mut Layer, cfg: &mut Config, line: ControllerLine) {
        while pad_rp_host_tests::menu::CONTROLLER[usize::from(at(l))] != line {
            press(l, cfg, keys::DOWN);
        }
    }
    fn edit(l: &mut Layer, cfg: &mut Config, k: padii_boards::KeyId) {
        let before = cfg.generation();
        assert_eq!(press(l, cfg, k), Outcome { changed: true, ..Outcome::default() });
        assert_eq!(cfg.generation(), before.wrapping_add(1), "one edit");
        assert!(matches!(l.menu.page, MenuPage::Controller { .. }), "no page");
    }
    let (mut l, mut cfg) = controller();
    assert_eq!(cfg.profile.added, AddedSettings::DEFAULT);
    to(&mut l, &mut cfg, ControllerLine::Buttons);
    edit(&mut l, &mut cfg, OK);
    assert!(!cfg.profile.added.buttons);
    assert!(cfg.unsaved());
    edit(&mut l, &mut cfg, keys::RIGHT);
    assert!(cfg.profile.added.buttons);
    to(&mut l, &mut cfg, ControllerLine::Sticks);
    edit(&mut l, &mut cfg, keys::RIGHT);
    assert_eq!(cfg.profile.added.sticks, AddedSticks::Swap);
    edit(&mut l, &mut cfg, keys::RIGHT);
    assert_eq!(cfg.profile.added.sticks, AddedSticks::Off);
    edit(&mut l, &mut cfg, keys::LEFT);
    assert_eq!(cfg.profile.added.sticks, AddedSticks::Swap);
    to(&mut l, &mut cfg, ControllerLine::DeadZone);
    edit(&mut l, &mut cfg, keys::LEFT);
    assert_eq!(cfg.profile.added.dead_zone, 5);
    edit(&mut l, &mut cfg, keys::LEFT);
    assert_eq!(cfg.profile.added.dead_zone, 0);
    // At an end: no edit.
    assert_eq!(press(&mut l, &mut cfg, keys::LEFT), Outcome::default());
    for _ in 0..10 {
        edit(&mut l, &mut cfg, keys::RIGHT);
    }
    assert_eq!(cfg.profile.added.dead_zone, padii_config::MAX_ADDED_DEAD_ZONE);
    assert_eq!(press(&mut l, &mut cfg, keys::RIGHT), Outcome::default());
    to(&mut l, &mut cfg, ControllerLine::Gyro);
    edit(&mut l, &mut cfg, OK);
    to(&mut l, &mut cfg, ControllerLine::Rumble);
    edit(&mut l, &mut cfg, OK);
    let want = AddedSettings { buttons: true, sticks: AddedSticks::Swap, dead_zone: 50, gyro: false, rumble: false };
    assert_eq!(cfg.profile.added, want);
    // The global `added` did not change.
    assert_eq!(cfg.global.added, Added::Off);
    // Left on a line with a page does nothing.
    while at(&l) != 0 {
        press(&mut l, &mut cfg, keys::UP);
    }
    assert_eq!(press(&mut l, &mut cfg, keys::LEFT), Outcome::default());
    assert_eq!(l.menu.page, MenuPage::Controller { at: 0 });
}

/// The submenu scrolls: the cursor stays on the lines shown.
#[test]
fn the_submenu_scrolls_with_the_cursor() {
    for at in 0..u8::try_from(pad_rp_host_tests::menu::CONTROLLER.len()).unwrap() {
        let top = controller_top(at);
        assert!(top <= at && at < top + VISIBLE, "{at}");
        assert!(usize::from(top + VISIBLE) <= pad_rp_host_tests::menu::CONTROLLER.len(), "{at}");
    }
}

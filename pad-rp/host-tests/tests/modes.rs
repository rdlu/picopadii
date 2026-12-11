//! The input modes as the firmware builds them: every identity's EP0
//! replies fit the firmware's control buffer, its configuration fits the
//! configuration buffer, its reports go out on IN 1, and the encoder of
//! each mode is the identity's.

use pad_rp_host_tests::mode::{CONFIG_DESC_LEN, CONTROL_BUF_LEN, MAX_REPORT, Mode};
use padii_core::{Buttons, Dpad, Frame, PinSample};
use padii_identity::{Descriptors, hid_gamepad, hori, keyboard, learn, ps3, switch_pro, switch2_pro, xinput};

/// Every set of descriptors a build can serve: the eight modes, and the
/// two smaller XInput sets of the descriptor test features.
fn every_set() -> Vec<(&'static str, &'static Descriptors)> {
    let mut sets: Vec<_> = Mode::ALL.iter().map(|m| (m.name(), m.descriptors())).collect();
    sets.push(("XInput if0", &xinput::DESCRIPTORS_IF0));
    sets.push(("XInput if01", &xinput::DESCRIPTORS_IF01));
    sets.push(("HID, no channel", &hid_gamepad::DESCRIPTORS_NO_CHANNEL));
    sets.push(("keyboard, no channel", &keyboard::DESCRIPTORS_NO_CHANNEL));
    sets
}

/// The control channel (M2 part C): HID and keyboard have the vendor
/// interface (none with `no-channel-interface`), XInput++ always (M4);
/// XInput (Windows, Code 10
/// with it, 2026-10-27), the Switch, the Switch Pro (one interface, as a
/// real one) and learn mode have not; a channel
/// frame, the MS OS 2.0 set and the BOS fit the firmware's buffers
/// (`main.rs`: 64 bytes of BOS).
#[test]
fn the_channel_fits_and_is_where_it_should_be() {
    for mode in Mode::ALL {
        let d = mode.descriptors();
        let pc = matches!(mode, Mode::Hid | Mode::Keyboard);
        let want = (pc && !cfg!(feature = "no-channel-interface")) || mode == Mode::XInputPlus;
        assert_eq!(d.channel_interface().is_some(), want, "{mode:?}");
        assert_eq!(d.ms_os_20.is_some(), want, "{mode:?}");
        assert_eq!(mode.has_channel(), mode != Mode::Learn);
        if let Some(set) = d.ms_os_20 {
            assert!(set.len() <= CONTROL_BUF_LEN);
        }
        let mut bos = [0u8; 64];
        assert!(d.write_bos(&mut bos).is_some(), "{mode:?}");
    }
    const { assert!(padii_proto::MAX_FRAME_LEN <= CONTROL_BUF_LEN) };
}

/// The string descriptor length of `s`: bLength, bDescriptorType, UTF-16.
fn string_len(s: &str) -> usize {
    2 + 2 * s.encode_utf16().count()
}

/// embassy-usb builds each string descriptor in the control buffer and
/// asserts `pos + 2 < len` before each UTF-16 unit, so a descriptor of
/// `n` bytes needs a buffer of more than `n` (the M0 EP0 hang: the
/// 178-byte XInput security string in a 64-byte buffer).
#[test]
fn every_string_descriptor_fits_the_control_buffer() {
    let mut longest = 0;
    for (name, d) in every_set() {
        let dev = &d.device;
        let interface_strings = (4..=255).map_while(|i| d.interface_string(i));
        for s in [dev.manufacturer, dev.product, dev.serial].into_iter().chain(interface_strings) {
            let n = string_len(s);
            assert!(n <= 255, "{name}: {s:?} is too long for a descriptor");
            assert!(n < CONTROL_BUF_LEN, "{name}: {s:?} needs {n} bytes");
            longest = longest.max(n);
        }
    }
    // The XInput security string.
    assert_eq!(longest, 178);
}

/// The identity handler copies its replies into the control buffer: the
/// HID report and HID descriptors, the XInput capabilities. The crash
/// record (128 bytes) and the measure pages (64) go there too.
#[test]
fn every_handler_reply_fits_the_control_buffer() {
    for mode in Mode::ALL {
        if let Some(rd) = mode.report_descriptor() {
            assert!(rd.len() <= CONTROL_BUF_LEN, "{mode:?}: report descriptor");
        }
        for i in mode.descriptors().interfaces {
            for (_, body) in i.class_descriptors {
                assert!(body.len() + 2 <= CONTROL_BUF_LEN, "{mode:?}: class descriptor");
            }
        }
    }
    let caps = [xinput::capabilities(1, 0x0100, 0), xinput::capabilities(1, 0, 0)];
    assert!(caps.iter().all(|c| c.unwrap().len() <= CONTROL_BUF_LEN));
    const { assert!(padii_core::crash::RECORD_LEN <= CONTROL_BUF_LEN) };
    const { assert!(padii_core::latency::PAGE_LEN <= CONTROL_BUF_LEN) };
}

#[test]
fn every_configuration_fits_its_buffer() {
    for (name, d) in every_set() {
        let mut buf = [0u8; CONFIG_DESC_LEN];
        let len = d.write_config(&mut buf).unwrap_or_else(|| panic!("{name}: over {CONFIG_DESC_LEN} bytes"));
        assert!(len > 9, "{name}");
    }
}

/// The input loop and the glue's `in_enabled` and `report_in` watch IN 1:
/// every mode sends its reports there, on interface 0.
#[test]
fn the_reports_go_out_on_in_1() {
    for mode in Mode::ALL {
        let first = mode.descriptors().interfaces[0].endpoints.iter().find(|e| e.is_in()).unwrap();
        assert_eq!(first.address, 0x81, "{mode:?}");
        assert!(first.max_packet_size as usize >= mode.encode(&Frame::default(), PinSample(0), &mut [0; MAX_REPORT]));
    }
}

/// The capture log's stream reports (2026-11-11): each mode's are on its
/// report endpoint, and the report it sends at each poll is one of them.
/// The Switch Pro's replies (`0x21`, `0x81`) and XInput's LED report
/// (`0x01`) are not: they stay in full.
#[test]
fn each_mode_names_its_stream_reports() {
    for mode in Mode::ALL {
        let streams = mode.streams();
        assert_eq!(streams.len(), 1, "{mode:?}");
        let first = mode.descriptors().interfaces[0].endpoints.iter().find(|e| e.is_in()).unwrap();
        assert_eq!(streams[0].ep, first.address, "{mode:?}");
        assert_eq!(streams[0].ep, pad_rp_host_tests::mode::REPORT_EP);
        let mut out = [0; MAX_REPORT];
        let n = mode.encode(&Frame::default(), PinSample(0), &mut out);
        assert!(streams[0].matches(first.address, &out[..n]), "{mode:?}");
    }
    let pro = Mode::SwitchPro.streams()[0];
    assert!(pro.matches(0x81, &[0x30, 0x01]));
    assert!(!pro.matches(0x81, &[0x21, 0x01]));
    assert!(!pro.matches(0x81, &[0x81, 0x02]));
    let x = Mode::XInput.streams()[0];
    assert!(!x.matches(0x81, &[0x01, 0x03, 0x06]));
    assert_eq!(Mode::Switch2Pro.streams()[0].id, Some(0x09));
    assert_eq!(Mode::Ps3.streams()[0].id, Some(0x01));
    assert_eq!(Mode::Hid.streams()[0].id, None);
}

/// The mode's encoder is its identity's, and the report fits MAX_REPORT.
#[test]
fn each_mode_encodes_with_its_identity() {
    let frames = [
        Frame::default(),
        Frame { buttons: Buttons::SOUTH | Buttons::START | Buttons::MISC1, dpad: Dpad::LEFT, ..Frame::default() },
        Frame { buttons: Buttons(0x3FFF), dpad: Dpad::UP, left: (0, 0xFFFF), ..Frame::default() },
    ];
    let pins = PinSample(1 << 2 | 1 << 19 | 1 << 27);
    for f in &frames {
        let mut out = [0u8; MAX_REPORT];
        let check = |mode: Mode, want: &[u8]| {
            let mut out = [0u8; MAX_REPORT];
            let n = mode.encode(f, pins, &mut out);
            assert_eq!(&out[..n], want, "{mode:?}");
        };
        check(Mode::XInput, &xinput::encode(f));
        // XInput++ sends XInput's report.
        check(Mode::XInputPlus, &xinput::encode(f));
        check(Mode::Hid, &hid_gamepad::encode(f));
        check(Mode::Keyboard, &keyboard::encode(f));
        check(Mode::Switch, &hori::encode(f));
        check(Mode::Ps3, &ps3::encode(f));
        // Learn mode sends the pins, whatever the frame.
        check(Mode::Learn, &learn::encode(pins));
        // The Switch Pro without its state: the identity's first full
        // report after `80 04` (timer 0).
        let mut pro = switch_pro::SwitchPro::new([0x02, 0, 0, 0, 0, 0]);
        pro.output(&[0x80, 0x04]);
        let mut first = [0u8; switch_pro::REPORT_LEN];
        assert!(pro.next_report(f, &mut first));
        assert_eq!(first[0], switch_pro::input::FULL);
        check(Mode::SwitchPro, &first);
        // The Switch 2 Pro without its state: the identity's first report
        // after `03 0D` (counter 0).
        let mut pro2 = switch2_pro::Switch2Pro::new([0x02, 0, 0, 0, 0, 0]);
        pro2.command(&[0x03, 0x91, 0x00, 0x0D, 0x00, 0x00, 0x00, 0x00], &mut [0; switch2_pro::REPLY_MAX]);
        let mut first2 = [0u8; switch2_pro::REPORT_LEN];
        assert!(pro2.next_report(f, &mut first2));
        assert_eq!(first2[0], switch2_pro::INPUT_REPORT);
        check(Mode::Switch2Pro, &first2);
        assert_eq!(Mode::XInput.encode(f, pins, &mut out), xinput::REPORT_LEN);
    }
    let lens = [
        xinput::REPORT_LEN,
        hid_gamepad::REPORT_LEN,
        keyboard::REPORT_LEN,
        hori::REPORT_LEN,
        learn::REPORT_LEN,
        switch_pro::REPORT_LEN,
    ];
    assert_eq!(lens.into_iter().max(), Some(MAX_REPORT));
}

/// Only the Switch Pro and the Switch 2 Pro keep a state across reports.
#[test]
fn only_the_switch_pro_modes_are_stateful() {
    for mode in Mode::ALL {
        assert_eq!(mode.is_stateful(), matches!(mode, Mode::SwitchPro | Mode::Switch2Pro), "{mode:?}");
    }
}

/// The restart hand-off keeps a mode as its code: every mode comes back.
#[test]
fn every_mode_has_a_code() {
    for mode in Mode::ALL {
        assert_eq!(Mode::from_code(mode as u8), Some(mode));
    }
    assert_eq!(Mode::from_code(Mode::ALL.len() as u8), None);
}

/// The injected button of the `inject` builds (`measure::VIRTUAL`, the
/// top bit of `Buttons`) shows in no report, in any mode.
#[test]
fn the_inject_button_is_invisible() {
    let virtual_button = Buttons(1 << 31);
    for mode in Mode::ALL {
        let (mut a, mut b) = ([0u8; MAX_REPORT], [0u8; MAX_REPORT]);
        mode.encode(&Frame::default(), PinSample(0), &mut a);
        mode.encode(&Frame { buttons: virtual_button, ..Frame::default() }, PinSample(0), &mut b);
        assert_eq!(a, b, "{mode:?}");
    }
}

/// The OLED sidebar has room for six characters of mode name.
#[test]
fn mode_names_are_short_and_distinct() {
    let names: Vec<_> = Mode::ALL.iter().map(|m| m.name()).collect();
    for n in &names {
        assert!(!n.is_empty() && n.len() <= 6 && n.is_ascii(), "{n}");
    }
    let mut unique = names.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), names.len());
}

/// Only the HID modes have a report descriptor, and it is the one their
/// HID descriptor points at.
#[test]
fn report_descriptors_match_the_hid_descriptors() {
    for mode in Mode::ALL {
        let iface = &mode.descriptors().interfaces[0];
        let hid = iface.class_descriptors.iter().find(|(k, _)| *k == padii_identity::hid::DT_HID);
        match (mode.report_descriptor(), hid) {
            (None, _) => assert!(matches!(mode, Mode::XInput | Mode::XInputPlus), "{mode:?}"),
            (Some(rd), Some((_, body))) => {
                assert_eq!(usize::from(u16::from_le_bytes([body[5], body[6]])), rd.len(), "{mode:?}");
            }
            (Some(_), None) => panic!("{mode:?} has no HID descriptor"),
        }
    }
}

/// `mode::active` gives back what `set_active` stored.
#[test]
fn the_active_mode_round_trips() {
    use pad_rp_host_tests::mode::{active, set_active};
    for mode in Mode::ALL {
        set_active(mode);
        assert_eq!(active(), mode);
    }
    set_active(Mode::XInput);
}

/// The screen: the mode names are the sidebar's (design §6.8.1), and the
/// history names the Switch actions on the two Switch identities, the
/// Xbox ones on the PC modes, the DualShock 3 ones in the PS3 mode, and
/// the keys in learn mode (no platform).
#[test]
fn the_screen_names_and_labels_of_each_mode() {
    use padii_boards::Platform;
    let names: Vec<_> = Mode::ALL.iter().map(|m| m.name()).collect();
    assert_eq!(names, ["Xbox", "HID", "Kbd", "Switch", "Learn", "SwPro", "XIn++", "Sw2Pro", "PS3"]);
    for mode in Mode::ALL {
        let want = match mode {
            Mode::Switch | Mode::SwitchPro | Mode::Switch2Pro => Some(Platform::Switch),
            Mode::Ps3 => Some(Platform::Ps3),
            Mode::Learn => None,
            _ => Some(Platform::Xbox),
        };
        assert_eq!(mode.platform(), want, "{mode:?}");
    }
}

/// C, GL and GR (M4, after the first Switch 2 round): a profile map puts
/// GL on a key. The Switch 2 Pro report sets its bit (report byte 5, bit
/// 3: ndeadly's `hid_reports.md`, Linux's `NS2_BTN_PRO_GL`); every other
/// game mode sends the report of no key at all.
#[test]
fn a_mapped_grip_button_reaches_only_the_switch_2_pro() {
    use pad_rp_host_tests::board::{self, MODEL, keys};
    use pad_rp_host_tests::profile;
    use padii_config::{Button, KeyAction, factory_default};
    use padii_core::Pipeline;

    let mut p = factory_default(&MODEL);
    p.map.set(keys::A2, KeyAction::Button(Button::Gripl)).unwrap();
    let (pins, settings) = p.to_runtime(&MODEL);
    let mut pipeline = Pipeline::new(settings, profile::DEBOUNCE_US);
    let mut f = Frame::default();
    pipeline.run(PinSample(board::BOARD.mask(&[keys::A2])), 0, &pins, &mut f);
    assert_eq!(f.buttons, Buttons::GRIPL);

    let none = Frame::default();
    for mode in Mode::ALL {
        let (mut held, mut idle) = ([0u8; MAX_REPORT], [0u8; MAX_REPORT]);
        let n = mode.encode(&f, PinSample(0), &mut held);
        mode.encode(&none, PinSample(0), &mut idle);
        match mode {
            Mode::Switch2Pro => {
                assert_eq!(held[5], switch2_pro::button::GL.to_le_bytes()[2]);
                assert_eq!(held[5], 0x08);
                idle[5] = held[5];
                assert_eq!(held[..n], idle[..n]);
            }
            Mode::XInput
            | Mode::XInputPlus
            | Mode::Hid
            | Mode::Keyboard
            | Mode::Switch
            | Mode::SwitchPro
            | Mode::Learn
            | Mode::Ps3 => assert_eq!(held[..n], idle[..n], "{mode:?}"),
        }
    }
}

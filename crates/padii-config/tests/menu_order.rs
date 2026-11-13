//! The order of the input modes in a list (owner, 2026-10-30): from the
//! best supported and recommended to the least. The codes do not change.

use padii_config::InputMode;

#[test]
fn the_menu_order_is_the_owner_order() {
    // From the decision of 2026-10-30, not from the code.
    assert_eq!(
        InputMode::MENU_ORDER,
        [
            InputMode::XInputPlus,
            InputMode::SwitchPro,
            // Right after the Switch Pro (the same decision).
            InputMode::Switch2Pro,
            InputMode::XInput,
            InputMode::Hid,
            InputMode::Keyboard,
            InputMode::Switch,
            // The PS3 (M6, 2026-11-06) is last until a console test; the
            // owner can move it.
            InputMode::Ps3,
        ]
    );
}

#[test]
fn the_menu_order_has_every_mode_but_learn_once() {
    for m in InputMode::ALL {
        let n = InputMode::MENU_ORDER.iter().filter(|x| **x == m).count();
        let want = if m == InputMode::Learn { 0 } else { 1 };
        assert_eq!(n, want, "{m:?}");
    }
    assert_eq!(InputMode::MENU_ORDER.len(), InputMode::ALL.len() - 1);
}

#[test]
fn the_codes_do_not_change() {
    let code = |m: InputMode| {
        let mut buf = [0u8; 4];
        let mut e = minicbor::Encoder::new(&mut buf[..]);
        e.encode(m).unwrap();
        buf[0]
    };
    assert_eq!(InputMode::MENU_ORDER.map(code), [6, 5, 7, 0, 1, 2, 3, 8]);
}

//! The added controller (M6 part 3 step 2b, design §6.8.9): the sidebar
//! mark in each state, the banners, the relay screen and the menu's
//! Controller pages, in every theme. Three overviews:
//! `overview-host-mark.png`, `overview-relay.png` and
//! `overview-controller.png`.

use std::path::Path;

use padii_boards::haute42_cosmox::{BOARD, S16};
use padii_screen::icons::{DPAD, INFO, PAD_LINK, PAD_LINK_BAR};
use padii_screen::menu::controller::{
    BATTERY, BUTTONS, DEAD_ZONE, DEVICE, FIRMWARE, GYRO, MODE, OFF, ON, PRODUCT, RATE_LABEL, RUMBLE, STATE, STICKS,
    TEST,
};
use padii_screen::themes::{self, Theme};
use padii_screen::{
    HostKind, HostMark, InfoRow, Item, Live, MainScreen, PadButton, PadShape, Part, RelayView, Row, SidebarStyle,
    Title, draw_info_page, draw_test_page,
};

use crate::image::Rgb;
use crate::{XBOX, render, save_pair, screen};

/// A moment of play: the left stick up and right, the right stick left,
/// ZL, B, R and the D-pad's up held, the controller turned at about 130
/// dps (the bar is full at 360 dps).
const LIVE: Live = Live {
    sticks: [70, 90, -110, 0],
    buttons: PadButton::ZL.bit() | PadButton::B.bit() | PadButton::R.bit() | PadButton::Up.bit(),
    gyro: 90,
};
const PRODUCT_NAME: &str = "Pro Controller";
/// A long product string: the banner and the bar cut it.
const LONG_NAME: &str = "8BitDo Ultimate 2 Wireless";

fn mark(kind: HostKind, battery: Option<u8>) -> Option<HostMark> {
    Some(HostMark { kind, battery, lit: true })
}

type Tiles = Vec<(String, Rgb)>;

/// The three overviews' tiles, with their file names.
pub fn tiles(out: &Path) -> Result<[(Tiles, &'static str); 3], String> {
    let (mut marks, mut relay, mut pages) = (Vec::new(), Vec::new(), Vec::new());
    let history = screen::history();
    for theme in themes::THEMES {
        let theme = **theme;
        let id = theme.id;
        let icons = Theme { sidebar: SidebarStyle::Icons, ..theme };
        // The mark on the main screen: the sidebar's last row.
        for (name, t, m, label) in [
            ("mark-merge", theme, mark(HostKind::Merge, Some(3)), format!("{id}: Pad+, battery 3 of 4")),
            ("mark-relay", theme, mark(HostKind::Relay, Some(4)), "RLY, the relay runs".into()),
            ("mark-stopped", theme, mark(HostKind::Stopped, None), "Pad!, the handshake stopped".into()),
            ("mark-usb-icons", icons, mark(HostKind::Usb, None), "USB, not a controller; icons".into()),
            ("mark-ready-icons", icons, mark(HostKind::Ready, Some(1)), "Pad, ready; icons".into()),
        ] {
            let s = MainScreen::new(&BOARD, &S16, t, XBOX);
            let m = render(|f| s.draw(f, &padii_screen::View { host: m, ..screen::view(&s, &history) }).unwrap());
            marks.push((label, save_pair(out, &format!("{id}-{name}"), &m)?));
        }
        let s = MainScreen::new(&BOARD, &S16, theme, XBOX);
        let m = render(|f| {
            s.draw(f, &screen::view(&s, &history)).unwrap();
            let title = padii_screen::banner_title(&theme, LONG_NAME);
            padii_screen::draw_banner_marked(f, &theme, title, "linked", Some(&PAD_LINK_BAR)).unwrap();
        });
        marks.push(("a long product, linked: cut".into(), save_pair(out, &format!("{id}-banner-linked"), &m)?));

        // The relay screen: live (the Pro 3's shape, the default); the
        // other bar with the Pro Controller's shape and a long product;
        // before the first report.
        let other = Theme { inverted_bar: !theme.inverted_bar, ..theme };
        let sym = PadShape::Symmetric;
        for (name, t, product, live, shape, label) in [
            ("relay", theme, PRODUCT_NAME, Some(LIVE), sym, format!("{id}: the relay screen (Pro 3 shape)")),
            (
                "relay-otherbar",
                other,
                LONG_NAME,
                Some(LIVE),
                PadShape::Offset,
                "other bar, Pro Controller shape".into(),
            ),
            ("relay-wait", theme, "", None, sym, "no report yet".into()),
        ] {
            let s = MainScreen::new(&BOARD, &S16, t, XBOX);
            let view = RelayView {
                product,
                battery: live.map(|_| 3),
                rate: if live.is_some() { "83/s" } else { "0/s" },
                live,
                shape,
                unsaved: false,
                note: None,
            };
            let m = render(|f| assert!(s.draw_relay(f, &view).unwrap(), "{id}: the relay screen fits"));
            relay.push((label, save_pair(out, &format!("{id}-{name}"), &m)?));
        }

        // The Controller entry and its pages.
        let title = |text| Title::new(Some(&PAD_LINK_BAR), text, false);
        let mut drawn = Vec::new();
        drawn.push((
            "menu-controller-list",
            render(|f| screen::draw_menu_controller(f, theme).unwrap()),
            format!("{id}: the host-port build's list"),
        ));
        let items = [
            Item { icon: &PAD_LINK, label: MODE, value: "Relay" },
            Item { icon: &INFO, label: DEVICE, value: "Linked" },
            Item { icon: &DPAD, label: TEST, value: "" },
            Item { icon: &DPAD, label: BUTTONS, value: ON },
            Item { icon: &DPAD, label: STICKS, value: "Swap" },
            Item { icon: &DPAD, label: DEAD_ZONE, value: "10%" },
            Item { icon: &DPAD, label: GYRO, value: ON },
            Item { icon: &DPAD, label: RUMBLE, value: OFF },
        ];
        drawn.push((
            "menu-controller",
            render(|f| {
                assert!(padii_screen::draw_titled_menu_list(f, &theme, title("Controller"), &items, 0, 0).unwrap())
            }),
            "Controller: the submenu".into(),
        ));
        // The merge's lines (2026-11-13): the cursor on Dead zone scrolls.
        drawn.push((
            "menu-controller-merge",
            render(|f| {
                assert!(padii_screen::draw_titled_menu_list(f, &theme, title("Controller"), &items, 5, 1).unwrap())
            }),
            "Controller: the merge's lines".into(),
        ));
        let rows = ["Off", "Merge", "Relay"].map(|t| Row { text: t, font: None, tag: "", checked: t == "Relay" });
        let note = [Part::Text("Relay on or off restarts")];
        drawn.push((
            "menu-controller-mode",
            render(|f| assert!(padii_screen::draw_list_page(f, &theme, title(MODE), &rows, 0, 0, &note).unwrap())),
            "Mode: Relay".into(),
        ));
        let info = [
            InfoRow { label: PRODUCT, value: PRODUCT_NAME },
            InfoRow { label: STATE, value: "Linked" },
            InfoRow { label: BATTERY, value: "Medium" },
            InfoRow { label: FIRMWARE, value: "4.33" },
            InfoRow { label: RATE_LABEL, value: "83/s" },
        ];
        drawn.push((
            "menu-controller-device",
            render(|f| assert!(draw_info_page(f, &theme, title(DEVICE), &info, &[]).unwrap())),
            "Device".into(),
        ));
        let footer = [Part::Text("A rumble "), Part::Dot, Part::Text(" Back")];
        drawn.push((
            "menu-controller-test",
            render(|f| {
                assert!(draw_test_page(f, &theme, title(TEST), PadShape::Symmetric, Some(&LIVE), &footer).unwrap())
            }),
            "Test: the live view".into(),
        ));
        let s = MainScreen::new(&BOARD, &S16, theme, XBOX);
        drawn.push((
            "banner-relay-on",
            render(|f| {
                let view = RelayView {
                    product: PRODUCT_NAME,
                    battery: Some(4),
                    rate: "83/s",
                    live: Some(LIVE),
                    shape: PadShape::Symmetric,
                    unsaved: false,
                    note: None,
                };
                s.draw_relay(f, &view).unwrap();
                padii_screen::draw_banner_marked(f, &theme, "Relay", "on", Some(&PAD_LINK_BAR)).unwrap();
            }),
            "Relay on, after the restart".into(),
        ));
        for (name, m, label) in drawn {
            pages.push((label, save_pair(out, &format!("{id}-{name}"), &m)?));
        }
    }
    Ok([(marks, "overview-host-mark.png"), (relay, "overview-relay.png"), (pages, "overview-controller.png")])
}

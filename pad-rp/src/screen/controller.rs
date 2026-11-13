//! Core 1: the added controller on the OLED (M6 part 3 step 2b, owner
//! 2026-11-08; design §6.8.9): the relay screen and the menu's Controller
//! pages, from the snapshot's [`HostView`]. The sidebar mark and the
//! banners come from `host_view.rs` (pure); the drawing is padii-screen's.

use crate::host_view::{self, HostBanner, HostView, MODES, SHAPE};
use crate::layer::Message;
use crate::menu::{self, CONTROLLER, ControllerLine, MenuPage};
use crate::zen::Calm;
use core::convert::Infallible;
use core::fmt::Write as _;
use padii_config::{AddedSettings, AddedSticks};
use padii_screen::icons::{DPAD, INFO, PAD_LINK, PAD_LINK_BAR, WARN_BAR};
use padii_screen::menu::controller::{BATTERY, FIRMWARE, OFF, ON, PRODUCT, RATE_LABEL, STATE, STICKS_VALUES};
use padii_screen::{FrameBuffer, InfoRow, Item, MainScreen, Part, RelayView, Row, StrBuf, Theme, Title};

/// A banner on the screen: a layer's message, or the host port's. A
/// layer's message comes first: it answers a key the user just pressed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Shown {
    Layer(Message),
    Host(HostBanner),
}

impl Shown {
    /// Draws the banner; a host's banner names the product of `host`, cut
    /// to fit. A pick's banner names the variant: `variant` is the active
    /// variant's ID and name (2026-11-11).
    pub(super) fn draw(
        self,
        fb: &mut FrameBuffer,
        theme: &Theme,
        host: &HostView,
        calm: Calm,
        variant: (Option<u8>, &str),
    ) {
        match self {
            Shown::Layer(Message::Variant(Some(id))) if variant.0 == Some(id) && !variant.1.is_empty() => {
                let _ = padii_screen::draw_banner(fb, theme, "Variant", padii_screen::banner_cut(theme, variant.1));
            }
            Shown::Layer(m) => {
                let (title, value) = m.text();
                // The dim warning before a brightness below 20 % (owner,
                // 2026-10-29), not in zen.
                let mark = m.warns(calm).then_some(&WARN_BAR);
                let _ = padii_screen::draw_banner_marked(fb, theme, title, &value, mark);
            }
            Shown::Host(b) => {
                let (title, value) = b.text(host.product());
                let title = padii_screen::banner_title(theme, title);
                let _ = padii_screen::draw_banner_marked(fb, theme, title, value, Some(&PAD_LINK_BAR));
            }
        }
    }
}

/// The relay screen of `host` on `screen`'s layout. `capture`: the
/// capture's mark while a capture runs (2026-11-12, finding T8 of the
/// stage 2 round); it shows in the product's place, before the state of
/// a device that does not answer yet.
pub(super) fn draw_relay(
    screen: &MainScreen,
    fb: &mut FrameBuffer,
    host: &HostView,
    unsaved: bool,
    capture: Option<&str>,
) {
    let rate = host_view::report_rate_text(host.rate);
    let view = RelayView {
        product: host.product(),
        battery: host.battery.map(host_view::battery_cells),
        rate: &rate,
        live: host.live,
        shape: SHAPE,
        unsaved,
        note: capture.or(host_view::relay_note(host.state)),
    };
    // padii-screen's tests check that it fits in every theme.
    let _ = screen.draw_relay(fb, &view);
}

/// A page of the Controller submenu; `false` for another page.
pub(super) fn draw_page(
    fb: &mut FrameBuffer,
    theme: &Theme,
    page: MenuPage,
    host: &HostView,
    added: &AddedSettings,
    unsaved: bool,
) -> Result<bool, Infallible> {
    let title = |text: &'static str| Title::new(Some(&PAD_LINK_BAR), text, unsaved);
    match page {
        MenuPage::Controller { at } => {
            let mut dead_zone: StrBuf<4> = StrBuf::new();
            let _ = write!(dead_zone, "{}%", added.dead_zone);
            let on_off = |on: bool| if on { ON } else { OFF };
            let mut items = CONTROLLER.map(|l| {
                let (icon, value) = match l {
                    ControllerLine::Mode => (&PAD_LINK, host_view::mode_label(host.added)),
                    ControllerLine::Device => (&INFO, host_view::state_text(host.state)),
                    ControllerLine::Test => (&DPAD, ""),
                    ControllerLine::Buttons => (&DPAD, on_off(added.buttons)),
                    ControllerLine::Sticks => (&DPAD, sticks_label(added.sticks)),
                    ControllerLine::DeadZone => (&DPAD, dead_zone.as_str()),
                    ControllerLine::Gyro => (&DPAD, on_off(added.gyro)),
                    ControllerLine::Rumble => (&DPAD, on_off(added.rumble)),
                };
                Item { icon, label: l.label(), value }
            });
            // A long state hides every value in some themes: it goes, so
            // the merge's values show (padii-screen's tests).
            if !padii_screen::menu::list_layout(theme, &items).values {
                items[1].value = "";
            }
            let top = usize::from(menu::controller_top(at));
            padii_screen::draw_titled_menu_list(fb, theme, title("Controller"), &items, usize::from(at), top)
        }
        MenuPage::ControllerMode { at } => {
            let rows =
                MODES.map(|a| Row { text: host_view::mode_label(a), font: None, tag: "", checked: a == host.added });
            let note = [Part::Text(menu::MODE_NOTE)];
            padii_screen::draw_list_page(
                fb,
                theme,
                title(ControllerLine::Mode.label()),
                &rows,
                usize::from(at),
                0,
                &note,
            )
        }
        MenuPage::ControllerDevice => {
            let (firmware, rate) = (host_view::firmware_text(host.firmware), host_view::report_rate_text(host.rate));
            let product = if host.product().is_empty() { "-" } else { host.product() };
            let rows = [
                InfoRow { label: PRODUCT, value: product },
                InfoRow { label: STATE, value: host_view::state_text(host.state) },
                InfoRow { label: BATTERY, value: host_view::battery_text(host.battery) },
                InfoRow { label: FIRMWARE, value: &firmware },
                InfoRow { label: RATE_LABEL, value: &rate },
            ];
            padii_screen::draw_info_page(fb, theme, title(ControllerLine::Device.label()), &rows, &[])
        }
        MenuPage::ControllerTest => {
            let footer = [Part::Text("A rumble "), Part::Dot, Part::Text(" Back")];
            let t = title(ControllerLine::Test.label());
            padii_screen::draw_test_page(fb, theme, t, SHAPE, host.live.as_ref(), &footer)
        }
        MenuPage::List
        | MenuPage::Profiles { .. }
        | MenuPage::Variants { .. }
        | MenuPage::InputMode { .. }
        | MenuPage::Socd { .. }
        | MenuPage::Dpad { .. }
        | MenuPage::Turbo { .. }
        | MenuPage::Theme { .. }
        | MenuPage::Zen { .. }
        | MenuPage::DefaultMode { .. }
        | MenuPage::Leds { .. }
        | MenuPage::Rumble { .. }
        | MenuPage::Maintenance { .. }
        | MenuPage::FactoryReset { .. }
        | MenuPage::Bootsel { .. }
        | MenuPage::Capture
        | MenuPage::Stats { .. }
        | MenuPage::Credits { .. } => Ok(false),
    }
}

/// The Sticks line's value.
const fn sticks_label(s: AddedSticks) -> &'static str {
    match s {
        AddedSticks::Off => STICKS_VALUES[0],
        AddedSticks::On => STICKS_VALUES[1],
        AddedSticks::Swap => STICKS_VALUES[2],
    }
}

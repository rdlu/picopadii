//! The screen themes (design §6.8.2): a bar font, a small font for the
//! sidebar and the history, and small style choices. Each theme is a
//! cargo feature; the default build has all six.

use crate::font::Font;
#[allow(unused_imports, reason = "unused when every theme feature is off")]
use crate::fonts;

/// How the history marks an entry that is still held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeldMark {
    /// Inverted, the box tight on the ink (the first mockups).
    Tight,
    /// Inverted, with one lit pixel around the ink.
    Padded,
    /// Normal text in a one pixel frame, one pixel away from the ink: the
    /// choice of §6.8.1.
    Framed,
    /// Normal text with a line one pixel below the ink.
    Underlined,
}

impl HeldMark {
    pub const ALL: [HeldMark; 4] = [HeldMark::Tight, HeldMark::Padded, HeldMark::Framed, HeldMark::Underlined];

    pub fn name(self) -> &'static str {
        match self {
            HeldMark::Tight => "tight",
            HeldMark::Padded => "pad",
            HeldMark::Framed => "frame",
            HeldMark::Underlined => "line",
        }
    }

    /// The rows the mark needs above and below the ink.
    pub(crate) fn margins(self) -> (i32, i32) {
        match self {
            HeldMark::Tight => (0, 1),
            HeldMark::Padded => (1, 1),
            HeldMark::Framed => (2, 2),
            HeldMark::Underlined => (0, 2),
        }
    }
}

/// How the sidebar shows the mode, SOCD, the D-pad mode and the LEDs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidebarStyle {
    /// Words: `XInput`, `SOCD:L`, `DPAD`, `LED 60%`.
    Text,
    /// An icon before each line, for children who do not read yet
    /// (§6.8.2, the icon sidebar), with as much text as fits.
    Icons,
}

#[derive(Clone, Copy, Debug)]
pub struct Theme {
    /// The settings name (`modern-b`).
    pub id: &'static str,
    pub name: &'static str,
    /// The profile bar.
    pub bar: &'static Font,
    /// The sidebar and the history.
    pub small: &'static Font,
    /// The profile bar lit, its text dark.
    pub inverted_bar: bool,
    pub held: HeldMark,
    pub sidebar: SidebarStyle,
}

#[allow(dead_code, reason = "unused when every theme feature is off")]
const fn theme(id: &'static str, name: &'static str, bar: &'static Font, small: &'static Font) -> Theme {
    Theme { id, name, bar, small, inverted_bar: false, held: HeldMark::Framed, sidebar: SidebarStyle::Text }
}

#[cfg(feature = "mac")]
pub const MAC: Theme =
    theme("mac", "iPod / Mac: ChiKareGo2 + Pixel Operator 8", &fonts::chikarego2::FONT, &fonts::pixel_operator_8::FONT);
#[cfg(feature = "dos")]
pub const DOS: Theme =
    theme("dos", "DOS: IBM VGA 8x14 + IBM BIOS 8x8", &fonts::ibm_vga_8x14::FONT, &fonts::ibm_bios_8x8::FONT);
#[cfg(feature = "unix")]
pub const UNIX: Theme =
    theme("unix", "Unix: misc-fixed 6x13B + 5x8", &fonts::misc_fixed_6x13b::FONT, &fonts::misc_fixed_5x8::FONT);
/// Tiny5 is stored without its arrows: the theme draws the built-in
/// ones (owner feedback: Tiny5's look odd).
#[cfg(feature = "modern-a")]
pub const MODERN_A: Theme =
    theme("modern-a", "Modern A: Departure Mono + Tiny5", &fonts::departure_mono_11::FONT, &fonts::tiny5::FONT);
#[cfg(feature = "modern-b")]
pub const MODERN_B: Theme =
    theme("modern-b", "Modern B: Cozette + Spleen 5x8", &fonts::cozette::FONT, &fonts::spleen_5x8::FONT);
#[cfg(feature = "commodore")]
pub const COMMODORE: Theme =
    theme("commodore", "Commodore: BESCII Mono", &fonts::bescii_mono::FONT, &fonts::bescii_mono::FONT);

/// The themes in this build, in settings order.
pub const THEMES: &[&Theme] = &[
    #[cfg(feature = "mac")]
    &MAC,
    #[cfg(feature = "dos")]
    &DOS,
    #[cfg(feature = "unix")]
    &UNIX,
    #[cfg(feature = "modern-a")]
    &MODERN_A,
    #[cfg(feature = "modern-b")]
    &MODERN_B,
    #[cfg(feature = "commodore")]
    &COMMODORE,
];

/// The theme of this id, if this build has it.
pub fn by_id(id: &str) -> Option<&'static Theme> {
    THEMES.iter().copied().find(|t| t.id == id)
}

/// The default theme: Modern B (owner, 2026-10-25), or the first one
/// this build has. `None` only in a build with no theme feature.
pub fn default_theme() -> Option<&'static Theme> {
    by_id("modern-b").or_else(|| THEMES.first().copied())
}

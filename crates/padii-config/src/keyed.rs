//! The stable keys of the setting values (owner and the host tool,
//! 2026-10-29): one kebab-case string for each value of each settings
//! enum. A host's profile files, padctl and the pad's choice lists use
//! the same string.
//!
//! **A key never changes once it is out.** The display name (`name()`,
//! "Four Colours") can change; the key (`four-colours`) cannot. A new
//! value gets a new key. A retired value keeps its key unused: no other
//! value gets it.
//!
//! The key is the variant name in kebab case (`LastWins` is
//! `last-wins`). Exceptions, from the strings that padctl printed before
//! the keys: `InputMode::XInput` is `xinput`, and so `XInputPlus` is
//! `xinput-plus`. A value with an argument
//! puts the argument in the key: `KeyAction::Dpad(Up)` is `dpad-up`,
//! `KeyAction::Button(South)` is `south`, `QuickFn::Favorite(3)` is
//! `favorite-3`.
//!
//! Each enum has an inherent `const fn key` (for `const` code and for a
//! caller with no import) and implements [`Keyed`] (for generic code:
//! one test covers every enum).

use crate::codes::{
    Added, AddedSticks, Button, Direction, DpadModeCode, InputMode, KeyAction, QuickFn, Sidebar, SocdCode,
};
use crate::leds::{BlinkBy, ColourSet, LedEffect, RumbleEffect, SolidColour};
use crate::macros::Again;

/// A settings enum with a stable key for each value (see the module).
pub trait Keyed: Copy + PartialEq + 'static {
    /// Every value that has a key, in code order.
    const ALL: &'static [Self];

    /// The stable key (kebab-case). It never changes once it is out.
    fn key(self) -> &'static str;

    /// The value of a key; `None` for a string that is no key. Case
    /// counts: `Blink` is no key.
    fn from_key(key: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|v| v.key() == key)
    }
}

/// Implements [`Keyed`] with the type's inherent `ALL` and `key`.
macro_rules! keyed {
    ($($t:ty),* $(,)?) => {$(
        impl Keyed for $t {
            const ALL: &'static [Self] = &<$t>::ALL;

            fn key(self) -> &'static str {
                <$t>::key(self)
            }
        }
    )*};
}

keyed!(
    SocdCode,
    DpadModeCode,
    InputMode,
    Sidebar,
    Added,
    AddedSticks,
    Button,
    Direction,
    KeyAction,
    QuickFn,
    LedEffect,
    ColourSet,
    BlinkBy,
    RumbleEffect,
    SolidColour,
    Again,
);

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt::Debug;
    use std::format;
    use std::string::String;
    use std::vec::Vec;

    /// Lowercase ASCII letters and digits in words joined by one `-`.
    fn kebab(k: &str) -> bool {
        !k.is_empty()
            && k.split('-').all(|w| !w.is_empty() && w.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()))
    }

    /// `LastWins` as `last-wins`.
    fn kebab_of(name: &str) -> String {
        let mut out = String::new();
        for (i, c) in name.chars().enumerate() {
            if c.is_ascii_uppercase() && i > 0 {
                out.push('-');
            }
            out.push(c.to_ascii_lowercase());
        }
        out
    }

    /// Every key is kebab-case and unique in its enum, and `from_key`
    /// gives back each value.
    fn check<T: Keyed + Debug>() -> Vec<&'static str> {
        let keys: Vec<&str> = T::ALL.iter().map(|v| v.key()).collect();
        for v in T::ALL {
            let k = v.key();
            assert!(kebab(k), "{v:?}: {k:?} is not kebab-case");
            assert_eq!(keys.iter().filter(|x| **x == k).count(), 1, "{v:?}: {k:?} is not unique");
            assert_eq!(T::from_key(k), Some(*v), "{k:?}");
            assert_eq!(T::from_key(&k.to_uppercase()), None, "{k:?}: case counts");
        }
        assert_eq!(T::from_key(""), None);
        keys
    }

    /// A unit enum's keys are its variant names in kebab case, but for
    /// the exceptions of the module's notes.
    fn check_names<T: Keyed + Debug>(exceptions: &[(&str, &str)]) {
        for (v, k) in T::ALL.iter().zip(check::<T>()) {
            let name = format!("{v:?}");
            let want =
                exceptions.iter().find(|(n, _)| *n == name).map_or_else(|| kebab_of(&name), |(_, k)| (*k).into());
            assert_eq!(k, want, "{name}");
        }
    }

    #[test]
    fn the_unit_enums() {
        check_names::<SocdCode>(&[]);
        check_names::<DpadModeCode>(&[]);
        check_names::<InputMode>(&[("XInput", "xinput"), ("XInputPlus", "xinput-plus")]);
        check_names::<Sidebar>(&[]);
        check_names::<Added>(&[]);
        check_names::<AddedSticks>(&[]);
        check_names::<Button>(&[]);
        check_names::<Direction>(&[]);
        check_names::<LedEffect>(&[]);
        check_names::<ColourSet>(&[]);
        check_names::<BlinkBy>(&[]);
        check_names::<RumbleEffect>(&[]);
        check_names::<SolidColour>(&[]);
        check_names::<crate::Again>(&[]);
    }

    /// The enums with an argument: the argument's key in the key.
    #[test]
    fn the_enums_with_an_argument() {
        let keys = check::<KeyAction>();
        let macros = crate::MAX_MACROS;
        assert_eq!(keys.len(), 1 + Button::ALL.len() + Direction::ALL.len() + 1 + KeyAction::SYSTEM.len() + macros);
        for b in Button::ALL {
            assert_eq!(KeyAction::Button(b).key(), b.key());
        }
        for d in Direction::ALL {
            assert_eq!(KeyAction::Dpad(d).key(), format!("dpad-{}", d.key()));
        }
        for a in KeyAction::ALL {
            match a {
                KeyAction::Button(_) | KeyAction::Dpad(_) => {}
                KeyAction::Macro(n) => assert_eq!(a.key(), format!("macro-{n}")),
                KeyAction::None
                | KeyAction::Turbo
                | KeyAction::SocdCycle
                | KeyAction::DpadCycle
                | KeyAction::BrightnessDown
                | KeyAction::BrightnessUp
                | KeyAction::LedEffectCycle
                | KeyAction::ProfilePrev
                | KeyAction::ProfileNext => assert_eq!(a.key(), kebab_of(&format!("{a:?}"))),
            }
        }

        check::<QuickFn>();
        for f in QuickFn::ALL {
            match f {
                QuickFn::Favorite(n) => assert_eq!(f.key(), format!("favorite-{n}")),
                QuickFn::None
                | QuickFn::ColourPrev
                | QuickFn::ColourNext
                | QuickFn::BrightnessDown
                | QuickFn::BrightnessUp
                | QuickFn::InputMode
                | QuickFn::SocdCycle
                | QuickFn::DpadCycle
                | QuickFn::LedsToggle
                | QuickFn::LedEffectCycle
                | QuickFn::ThemeCycle
                | QuickFn::ZenCycle => assert_eq!(f.key(), kebab_of(&format!("{f:?}"))),
            }
        }
        // A macro index that a write refuses has no key of its own.
        assert_eq!(KeyAction::Macro(16).key(), "macro");
        assert_eq!(KeyAction::from_key("macro"), None);
        assert_eq!(KeyAction::from_key("macro-16"), None);
        assert_eq!(KeyAction::from_key("macro-15"), Some(KeyAction::Macro(15)));
        // A favorite slot that validation refuses has no key of its own.
        assert_eq!(QuickFn::Favorite(16).key(), "favorite");
        assert_eq!(QuickFn::from_key("favorite"), None);
        assert_eq!(QuickFn::from_key("favorite-16"), None);
    }

    /// The keys are on the page: a pinned list, so a changed key fails
    /// here (and in the page's test).
    #[test]
    fn the_keys_do_not_change() {
        let keys = |v: Vec<&str>| v.join(" ");
        assert_eq!(keys(check::<SocdCode>()), "neutral last-wins up-priority first-wins off");
        assert_eq!(keys(check::<DpadModeCode>()), "digital left-stick right-stick");
        assert_eq!(
            keys(check::<InputMode>()),
            "xinput hid keyboard switch learn switch-pro xinput-plus switch2-pro ps3"
        );
        assert_eq!(keys(check::<Sidebar>()), "text icons");
        assert_eq!(keys(check::<Added>()), "off merge relay");
        assert_eq!(keys(check::<AddedSticks>()), "off on swap");
        assert_eq!(
            keys(check::<Button>()),
            "south east west north tl tr tl2 tr2 select start thumbl thumbr mode misc1 c gripl gripr"
        );
        assert_eq!(keys(check::<Direction>()), "up down left right");
        assert_eq!(keys(check::<LedEffect>()), "pressed static rainbow chase ripple");
        assert_eq!(
            keys(check::<ColourSet>()),
            "four-colours symbols lavender grape clear-purple glacier clear-pink dot-matrix brick primary big-green \
             indigo jewels arcade-four red-trio violet-six pastels"
        );
        assert_eq!(keys(check::<BlinkBy>()), "both rate depth");
        assert_eq!(
            keys(check::<KeyAction>()),
            "none south east west north tl tr tl2 tr2 select start thumbl thumbr mode misc1 c gripl gripr dpad-up \
             dpad-down dpad-left dpad-right turbo socd-cycle dpad-cycle brightness-down brightness-up led-effect-cycle \
             profile-prev profile-next macro-0 macro-1 macro-2 macro-3 macro-4 macro-5 macro-6 macro-7 macro-8 \
             macro-9 macro-10 macro-11 macro-12 macro-13 macro-14 macro-15"
        );
        assert_eq!(keys(check::<crate::Again>()), "ignore queue");
        assert_eq!(
            keys(check::<QuickFn>()),
            "none favorite-0 favorite-1 favorite-2 favorite-3 favorite-4 favorite-5 favorite-6 favorite-7 \
             favorite-8 favorite-9 favorite-10 favorite-11 favorite-12 favorite-13 favorite-14 favorite-15 \
             colour-prev colour-next brightness-down brightness-up input-mode socd-cycle dpad-cycle leds-toggle \
             led-effect-cycle theme-cycle zen-cycle"
        );
    }
}

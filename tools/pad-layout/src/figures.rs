//! The drawings of the player guide. Each label comes from the model file
//! or from the firmware's own tables (`pad-rp/src`, through
//! `pad-rp-host-tests`), on the factory config: nothing here names a key
//! for a function by hand.

use crate::svg::{Figure, Mark, Tint, key_name, unverified_fields};
use pad_rp_host_tests::board::MODEL;
use pad_rp_host_tests::config::{self, Config};
use pad_rp_host_tests::layer::{self, Ctx, Layer, Open, Which};
use pad_rp_host_tests::menu;
use pad_rp_host_tests::mode::Mode;
use pad_rp_host_tests::zen::Calm;
use padii_boards::{BOARDS, KeyId, Model};
use padii_config::{Direction, KeyAction, QuickFn};

/// One file of the guide.
pub struct Output {
    pub file: String,
    pub figure: Figure,
}

/// The short name of a model for a file name: its ID without the maker
/// (`haute42-s16` → `s16`).
pub fn short_id(model: &Model) -> &'static str {
    model.id.strip_prefix("haute42-").unwrap_or(model.id)
}

/// Every model of every board.
pub fn models() -> impl Iterator<Item = &'static Model> {
    BOARDS.iter().flat_map(|b| b.models.iter().copied())
}

/// The note on the fields that no real pad checked yet; none when all
/// are checked.
fn status_note(model: &Model) -> Option<String> {
    let fields = unverified_fields(model);
    (!fields.is_empty()).then(|| format!("Unverified (not checked on a real pad): {}.", fields.join(", ")))
}

fn fn_name(model: &Model) -> Option<String> {
    model.fn_key.map(key_name)
}

/// The plain layout of `model`: each key with its name.
pub fn plain(model: &'static Model) -> Figure {
    let mut notes = vec![
        "Each key shows its name as the OLED shows it. The second line is the Xbox button of the model file."
            .to_string(),
    ];
    if let Some(f) = fn_name(model) {
        notes.push(format!("Fn: the {f} key is also the Fn key."));
    }
    notes.extend(status_note(model));
    Figure { model, title: model.name.to_string(), notes, marks: Vec::new(), prints: true }
}

fn held(text: &str) -> Mark {
    Mark { tint: Tint::Held, text: text.to_string() }
}

/// The factory config of the S16, as the firmware makes it from an empty
/// store.
fn factory() -> Config {
    Config::factory(&MODEL)
}

/// The keys held at plug-in: the boot keys of the factory global
/// settings, and the board's BOOTSEL keys.
pub fn boot_keys() -> Figure {
    let cfg = factory();
    let mut marks: Vec<(KeyId, Mark)> = cfg
        .global
        .boot_keys
        .iter()
        .filter_map(|(k, m)| m.map(|m| (k, held(m.name()))))
        .filter(|(k, _)| MODEL.key(*k).is_some())
        .collect();
    let bootsel = pad_rp_host_tests::board::BOARD.bootsel.at_boot;
    for k in bootsel {
        marks.push((*k, Mark { tint: Tint::Combo, text: "BOOTSEL".to_string() }));
    }
    let names: Vec<String> = bootsel.iter().map(|k| key_name(*k)).collect();
    let notes = vec![
        "Hold one yellow key while you connect the pad. The pad starts in the mode on that key, for this connection only."
            .to_string(),
        format!(
            "No mode key, or two or more mode keys: the pad starts in the default mode ({}).",
            cfg.global.default_mode.name()
        ),
        format!(
            "Hold {} together while you connect the pad: the pad starts in BOOTSEL, for a firmware update.",
            names.join(" + ")
        ),
    ];
    Figure { model: &MODEL, title: format!("{}: keys at plug-in", MODEL.name), notes, marks, prints: false }
}

/// The text of a key on the menu's pages, from the menu's own tests of a
/// key (`menu::confirms`, `menu::goes_back`, ...). The directions are the
/// keys that the factory profile maps to the D-pad: the menu reads the
/// same keys as its directions.
fn menu_text(key: KeyId, cfg: &Config) -> Option<&'static str> {
    if menu::confirms(key) {
        return Some("OK");
    }
    if menu::goes_back(key) {
        return Some("Back");
    }
    if key == layer::EXIT {
        return Some("Exit");
    }
    if let Some(next) = menu::group_key(key) {
        return Some(if next { "Next entry" } else { "Prev entry" });
    }
    if let Some(down) = menu::page_key(key) {
        return Some(if down { "Page down" } else { "Page up" });
    }
    match cfg.profile.map.get(key) {
        Some(KeyAction::Dpad(d)) => Some(match d {
            Direction::Up => "Up",
            Direction::Down => "Down",
            Direction::Left => "Left",
            Direction::Right => "Right",
        }),
        _ => None,
    }
}

/// The time in seconds, without a zero fraction.
fn seconds(ms: u16) -> String {
    let s = format!("{:.1}", f64::from(ms) / 1000.0);
    s.strip_suffix(".0").map_or(s.clone(), str::to_string)
}

/// The Fn key, and the keys of the menu.
pub fn menu_keys() -> Figure {
    let cfg = factory();
    let hold = seconds(cfg.global.fn_hold_ms);
    let mut marks = Vec::new();
    if let Some(f) = MODEL.fn_key {
        marks.push((f, Mark { tint: Tint::Accent, text: format!("Fn {hold} s") }));
    }
    for k in MODEL.keys {
        if Some(k.id) == MODEL.fn_key {
            continue;
        }
        if let Some(t) = menu_text(k.id, &cfg) {
            marks.push((k.id, held(t)));
        }
    }
    let f = fn_name(&MODEL).unwrap_or_default();
    let notes = vec![
        format!("Hold Fn (the {f} key) for {hold} s, with no other key: the menu opens on the OLED."),
        "In the menu: the directions move, OK opens or keeps a choice, Back goes back one level, Exit closes the menu."
            .to_string(),
        "Prev entry and Next entry go to the page of the previous or next menu entry. Page up and Page down move a full page in a list."
            .to_string(),
    ];
    Figure { model: &MODEL, title: format!("{}: menu keys", MODEL.name), notes, marks, prints: false }
}

/// What each key does with Fn held (the factory profile).
pub fn fn_layer() -> Figure {
    let cfg = factory();
    let setup = config::fn_setup(&cfg.global, &cfg.profile, &MODEL);
    let entries = [
        (setup.start_pin, Which::Quick.title()),
        (setup.home_pin, "Menu"),
        (setup.select_pin, Which::Variants.title()),
        (setup.capture_pin, Which::Profiles.title()),
    ];
    let mut marks = Vec::new();
    for k in MODEL.keys {
        let pin = 1u64 << k.gpio;
        if Some(k.id) == MODEL.fn_key {
            marks.push((k.id, Mark { tint: Tint::Accent, text: "Fn".to_string() }));
        } else if let Some((_, t)) = entries.iter().find(|(p, _)| *p == pin) {
            marks.push((k.id, Mark { tint: Tint::Combo, text: (*t).to_string() }));
        } else if cfg.profile.fn_toggles_turbo(&MODEL, k.id) {
            marks.push((k.id, held("Turbo")));
        }
    }
    let f = fn_name(&MODEL).unwrap_or_default();
    let notes = vec![
        format!("Hold Fn (the {f} key), then press a key."),
        "Blue keys open a page on the OLED: the menu or a layer.".to_string(),
        "Yellow keys turn turbo on or off for that key, in the active profile.".to_string(),
    ];
    Figure { model: &MODEL, title: format!("{}: Fn + key", MODEL.name), notes, marks, prints: false }
}

/// What a quick function does, for the note under the quick settings
/// layer.
fn quick_help(f: QuickFn) -> Option<&'static str> {
    Some(match f {
        QuickFn::None | QuickFn::Favorite(_) => return None,
        QuickFn::ColourPrev => "previous LED colours",
        QuickFn::ColourNext => "next LED colours",
        QuickFn::BrightnessDown => "LED brightness down",
        QuickFn::BrightnessUp => "LED brightness up",
        QuickFn::InputMode => "the input mode picker",
        QuickFn::SocdCycle => "the next SOCD mode",
        QuickFn::DpadCycle => "the D-pad as D-pad, left stick or right stick",
        QuickFn::LedsToggle => "LEDs on or off",
        QuickFn::LedEffectCycle => "the next LED effect",
        QuickFn::ThemeCycle => "the next OLED theme",
        QuickFn::ZenCycle => "the next zen state (zen, off, normal)",
    })
}

/// The quick settings layer (Fn + Start): the labels that the OLED's
/// which-key page shows, on the factory config.
pub fn quick_layer() -> Figure {
    let cfg = factory();
    let ctx = Ctx { model: &MODEL, running: Mode::XInput, themes: &[], present: 1, zen: Calm::Normal, about_last: 0 };
    let mut l = Layer::new();
    l.open(Open::Layer(Which::Quick), 0);
    let labels = l.labels(&cfg, &ctx);
    let fixed = [layer::EXIT, layer::BACK, layer::OK, layer::SAVE];
    let mut marks = Vec::new();
    if let Some(f) = MODEL.fn_key {
        marks.push((f, Mark { tint: Tint::Accent, text: "Fn".to_string() }));
    }
    let mut help = Vec::new();
    for (i, k) in MODEL.keys.iter().enumerate() {
        let text = labels.text.get(i).copied().unwrap_or("");
        if text.is_empty() || Some(k.id) == MODEL.fn_key {
            continue;
        }
        let tint = if fixed.contains(&k.id) { Tint::Combo } else { Tint::Held };
        marks.push((k.id, Mark { tint, text: text.to_string() }));
        if let Some(h) = cfg.global.quick.get(k.id).copied().and_then(quick_help) {
            help.push(format!("{text}: {h}"));
        }
    }
    help.sort();
    help.dedup();
    let start = key_name(layer::OK);
    let notes = vec![
        format!("Hold Fn, then press {start}: the quick settings layer opens. Its labels show on the OLED."),
        format!("Yellow keys: {}.", help.join("; ")),
        "Blue keys: Exit closes the layer, Back goes back, Menu opens the menu, Save writes the settings to the pad."
            .to_string(),
    ];
    Figure {
        model: &MODEL,
        title: format!("{}: quick settings (Fn + {start})", MODEL.name),
        notes,
        marks,
        prints: false,
    }
}

/// Every file of the guide: the S16's drawings, then the plain layout
/// of each model.
pub fn guide() -> Vec<Output> {
    let s16 = short_id(&MODEL);
    let mut out = vec![
        Output { file: format!("{s16}-boot-keys.svg"), figure: boot_keys() },
        Output { file: format!("{s16}-menu-keys.svg"), figure: menu_keys() },
        Output { file: format!("{s16}-fn-layer.svg"), figure: fn_layer() },
        Output { file: format!("{s16}-quick-layer.svg"), figure: quick_layer() },
    ];
    for m in models() {
        out.push(Output { file: format!("{}-layout.svg", short_id(m)), figure: plain(m) });
    }
    out
}

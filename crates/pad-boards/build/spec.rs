//! The board and model file format: parsing and validation (design §6.7).
//!
//! Used by `build.rs`, which turns the checked files into Rust consts,
//! by the host tests, which feed it broken files, and by host tools as
//! `pad_boards::spec` (feature `spec`). std only: it never reaches the
//! firmware.

#![allow(dead_code, reason = "the tests use the checks but not every field")]

use serde::Deserialize;
// The std prelude: as `pad_boards::spec` this file is in a no_std crate.
use std::collections::{BTreeMap, BTreeSet};
#[allow(unused_imports, reason = "unused where std's prelude is already in scope")]
use std::prelude::rust_2024::*;

#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    // The order is from the strongest to the weakest.
    Measured,
    Verified,
    Unverified,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct BoardFile {
    pub id: String,
    pub name: String,
    pub chip: String,
    pub flash_mb: u32,
    pub status: BoardStatus,
    pub input: Vec<InputFile>,
    #[serde(default)]
    pub reserved: Reserved,
    pub leds: Leds,
    pub screen: Screen,
    pub bootsel: Bootsel,
    pub common_keys: Vec<String>,
    pub models: Vec<String>,
    pub default_model: String,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct BoardStatus {
    pub inputs: Status,
    pub leds: Status,
    pub screen: Status,
    pub bootsel: Status,
    pub reserved: Status,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct InputFile {
    pub id: u8,
    pub name: String,
    pub gpio: u8,
}

#[derive(Deserialize, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct Reserved {
    pub pins: Vec<u8>,
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ColorOrder {
    Grb,
    Rgb,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Leds {
    pub pin: u8,
    pub count: u8,
    pub order: ColorOrder,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Screen {
    pub i2c: u8,
    pub sda: u8,
    pub scl: u8,
    pub addresses: Vec<u8>,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Bootsel {
    pub at_boot: Vec<String>,
    pub hotkey: Vec<String>,
    pub hold_ms: u32,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct ModelFile {
    pub id: String,
    pub name: String,
    pub status: ModelStatus,
    /// The key that is the Fn key (configuration §7.4), if the model
    /// has one: the name of one of its keys. None: the menu opens
    /// with the fallback combo.
    #[serde(default)]
    pub fn_key: Option<String>,
    pub plate: Plate,
    pub sizes: Sizes,
    pub key: Vec<KeyFile>,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct ModelStatus {
    pub keys: Status,
    pub leds: Status,
    pub positions: Status,
    pub labels: Status,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Plate {
    pub width: f64,
    pub height: f64,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Sizes {
    pub large: f64,
    pub small: f64,
    /// Only for a model with a jumbo key.
    pub jumbo: Option<f64>,
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Size {
    Large,
    Small,
    /// Bigger than large: the S16's thumb Up key.
    Jumbo,
}

impl Size {
    /// The name in the file.
    pub fn name(self) -> &'static str {
        match self {
            Size::Large => "large",
            Size::Small => "small",
            Size::Jumbo => "jumbo",
        }
    }
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Face {
    #[default]
    Top,
    Front,
    Side,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct KeyFile {
    pub name: String,
    #[serde(default)]
    pub face: Face,
    pub x: f64,
    pub y: f64,
    pub size: Size,
    #[serde(default)]
    pub leds: Vec<u8>,
    #[serde(default)]
    pub labels: Labels,
}

/// The labels printed on the plate, per platform. Missing: no print.
#[derive(Deserialize, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct Labels {
    pub xbox: Option<String>,
    pub ps: Option<String>,
    pub switch: Option<String>,
}

/// A board and its models, checked.
#[derive(Debug)]
pub struct Checked {
    pub board: BoardFile,
    /// (file name without `.toml`, model)
    pub models: Vec<(String, ModelFile)>,
}

/// The GPIO count of a chip, or `None` for a chip we do not know.
pub fn gpio_count(chip: &str) -> Option<u8> {
    match chip {
        "rp2040" | "rp2350a" => Some(30),
        "rp2350b" => Some(48),
        _ => None,
    }
}

pub fn parse_board(path: &str, src: &str) -> Result<BoardFile, Vec<String>> {
    toml::from_str(src).map_err(|e| vec![format!("{path}: {}", e.to_string().trim_end())])
}

pub fn parse_model(path: &str, src: &str) -> Result<ModelFile, Vec<String>> {
    toml::from_str(src).map_err(|e| vec![format!("{path}: {}", e.to_string().trim_end())])
}

/// Parses a board file and its model files (`(file name, path, source)`)
/// and checks them. On failure, every problem found, one line each,
/// starting with the file path.
pub fn check(board_path: &str, board_src: &str, models: &[(&str, &str, &str)]) -> Result<Checked, Vec<String>> {
    let board = parse_board(board_path, board_src)?;
    let mut errors = check_board(board_path, &board);
    let mut parsed = Vec::new();
    for (stem, path, src) in models {
        match parse_model(path, src) {
            Ok(model) => {
                errors.extend(check_model(path, &board, &model));
                parsed.push((stem.to_string(), model));
            }
            Err(e) => errors.extend(e),
        }
    }
    let listed: Vec<&str> = models.iter().map(|(stem, _, _)| *stem).collect();
    for stem in &board.models {
        if !listed.contains(&stem.as_str()) {
            errors.push(format!("{board_path}: model `{stem}` is listed but has no file"));
        }
    }
    let mut ids = BTreeSet::new();
    for (_, model) in &parsed {
        if !ids.insert(model.id.as_str()) {
            errors.push(format!("{board_path}: two models have the id `{}`", model.id));
        }
    }
    if errors.is_empty() { Ok(Checked { board, models: parsed }) } else { Err(errors) }
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
}

/// The checks on a board file alone.
pub fn check_board(path: &str, b: &BoardFile) -> Vec<String> {
    let mut errors = Vec::new();
    let mut err = |msg: String| errors.push(format!("{path}: {msg}"));

    if !valid_name(&b.id) {
        err(format!("board id `{}`: use lowercase letters, digits, `-` and `_`", b.id));
    }
    let Some(gpios) = gpio_count(&b.chip) else {
        err(format!("unknown chip `{}` (rp2040, rp2350a, rp2350b)", b.chip));
        return errors;
    };
    if b.flash_mb == 0 {
        err("flash_mb is 0".into());
    }

    // Every pin use, to find a pin used twice.
    let mut uses: BTreeMap<u8, Vec<String>> = BTreeMap::new();
    let mut names = BTreeSet::new();
    let mut ids = BTreeSet::new();
    for input in &b.input {
        if !valid_name(&input.name) {
            err(format!("input name `{}`: use lowercase letters, digits, `-` and `_`", input.name));
        }
        if !names.insert(input.name.as_str()) {
            err(format!("two inputs are named `{}`", input.name));
        }
        if !ids.insert(input.id) {
            err(format!("two inputs have the key id {}", input.id));
        }
        uses.entry(input.gpio).or_default().push(format!("input `{}`", input.name));
    }
    for pin in &b.reserved.pins {
        uses.entry(*pin).or_default().push("reserved".into());
    }
    uses.entry(b.leds.pin).or_default().push("leds.pin".into());
    uses.entry(b.screen.sda).or_default().push("screen.sda".into());
    uses.entry(b.screen.scl).or_default().push("screen.scl".into());
    for (pin, users) in &uses {
        if *pin >= gpios {
            err(format!(
                "GPIO {pin} ({}) does not exist on the {} (GPIO 0 to {})",
                users.join(", "),
                b.chip,
                gpios - 1
            ));
        }
        if users.len() > 1 {
            err(format!("GPIO {pin} is used twice: {}", users.join(", ")));
        }
    }
    if b.input.len() > 64 {
        err(format!("{} inputs: at most 64 fit a pin sample", b.input.len()));
    }

    if b.leds.count == 0 {
        err("leds.count is 0".into());
    }

    // The I2C pin banks of the RP2040 and the RP2350: on I2Cn, SDA is a
    // GPIO with gpio % 4 == 2n and SCL one with gpio % 4 == 2n + 1.
    match b.screen.i2c {
        0 | 1 => {
            let n = b.screen.i2c;
            if b.screen.sda % 4 != 2 * n {
                err(format!("screen.sda: GPIO {} is not an SDA pin of I2C{n}", b.screen.sda));
            }
            if b.screen.scl % 4 != 2 * n + 1 {
                err(format!("screen.scl: GPIO {} is not an SCL pin of I2C{n}", b.screen.scl));
            }
        }
        n => err(format!("screen.i2c: there is no I2C{n} (0 or 1)")),
    }
    if b.screen.addresses.is_empty() {
        err("screen.addresses is empty".into());
    }
    for a in &b.screen.addresses {
        if !(0x08..=0x77).contains(a) {
            err(format!("screen.addresses: {a:#04x} is not a 7-bit I2C device address"));
        }
    }

    let mut common = BTreeSet::new();
    for key in &b.common_keys {
        if !names.contains(key.as_str()) {
            err(format!("common_keys: `{key}` is not an input"));
        }
        if !common.insert(key.as_str()) {
            err(format!("common_keys: `{key}` is listed twice"));
        }
    }
    for (what, keys) in [("bootsel.at_boot", &b.bootsel.at_boot), ("bootsel.hotkey", &b.bootsel.hotkey)] {
        if keys.is_empty() {
            err(format!("{what} is empty"));
        }
        for key in keys {
            if !names.contains(key.as_str()) {
                err(format!("{what}: `{key}` is not an input"));
            } else if !common.contains(key.as_str()) {
                err(format!("{what}: `{key}` is not a common key, so a model without it would lock the user out"));
            }
        }
    }
    if b.bootsel.hold_ms == 0 {
        err("bootsel.hold_ms is 0".into());
    }

    if b.models.is_empty() {
        err("models is empty".into());
    }
    let mut stems = BTreeSet::new();
    for stem in &b.models {
        if !valid_name(stem) {
            err(format!("model file name `{stem}`: use lowercase letters, digits, `-` and `_`"));
        }
        if !stems.insert(stem.as_str()) {
            err(format!("models: `{stem}` is listed twice"));
        }
    }
    if !stems.contains(b.default_model.as_str()) {
        err(format!("default_model `{}` is not in models", b.default_model));
    }
    errors
}

/// Tenths of a millimetre, if the value has at most one decimal.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the check before the cast keeps `t` a whole number in 0..=u16::MAX"
)]
pub fn tenths(mm: f64) -> Option<u16> {
    let t = (mm * 10.0).round();
    ((mm * 10.0 - t).abs() < 1e-6 && (0.0..=f64::from(u16::MAX)).contains(&t)).then_some(t as u16)
}

/// The checks on a model file, against its board.
pub fn check_model(path: &str, b: &BoardFile, m: &ModelFile) -> Vec<String> {
    let mut errors = Vec::new();
    let mut err = |msg: String| errors.push(format!("{path}: {msg}"));

    if !valid_name(&m.id) {
        err(format!("model id `{}`: use lowercase letters, digits, `-` and `_`", m.id));
    }
    let mm = |what: &str, v: f64, err: &mut dyn FnMut(String)| {
        if tenths(v).is_none() {
            err(format!("{what} = {v}: use mm from 0 to 6553.5, with at most one decimal"));
        }
    };
    mm("plate.width", m.plate.width, &mut err);
    mm("plate.height", m.plate.height, &mut err);
    mm("sizes.large", m.sizes.large, &mut err);
    mm("sizes.small", m.sizes.small, &mut err);
    if let Some(jumbo) = m.sizes.jumbo {
        mm("sizes.jumbo", jumbo, &mut err);
        if jumbo <= m.sizes.large {
            err(format!("sizes.jumbo = {jumbo} must be more than sizes.large ({})", m.sizes.large));
        }
    }
    if m.sizes.large <= 0.0 || m.sizes.small <= 0.0 {
        err("sizes must be more than 0".into());
    }

    let inputs: BTreeSet<&str> = b.input.iter().map(|i| i.name.as_str()).collect();
    let mut keys = BTreeSet::new();
    let mut leds: BTreeMap<u8, &str> = BTreeMap::new();
    for k in &m.key {
        let name = k.name.as_str();
        if !inputs.contains(name) {
            err(format!("key `{name}` is not an input of the board"));
        }
        if !keys.insert(name) {
            err(format!("key `{name}` is listed twice"));
        }
        for led in &k.leds {
            if *led >= b.leds.count {
                err(format!(
                    "key `{name}`: LED {led} is outside the chain (LEDs 0 to {})",
                    b.leds.count.saturating_sub(1)
                ));
            }
            if let Some(other) = leds.insert(*led, name) {
                err(format!("LED {led} is under two keys: `{other}` and `{name}`"));
            }
        }
        mm(&format!("key `{name}`: x"), k.x, &mut err);
        mm(&format!("key `{name}`: y"), k.y, &mut err);
        let r = match k.size {
            Size::Large => m.sizes.large,
            Size::Small => m.sizes.small,
            Size::Jumbo => m.sizes.jumbo.unwrap_or_else(|| {
                err(format!("key `{name}` is jumbo, but [sizes] has no jumbo"));
                m.sizes.large
            }),
        } / 2.0;
        if k.x - r < 0.0 || k.x + r > m.plate.width || k.y - r < 0.0 || k.y + r > m.plate.height {
            err(format!(
                "key `{name}` at ({}, {}) with diameter {} is not inside the plate ({} x {} mm)",
                k.x,
                k.y,
                2.0 * r,
                m.plate.width,
                m.plate.height
            ));
        }
        for (platform, label) in [("xbox", &k.labels.xbox), ("ps", &k.labels.ps), ("switch", &k.labels.switch)] {
            if let Some(label) = label
                && (label.is_empty() || !label.chars().all(|c| c.is_ascii_graphic() || c == ' '))
            {
                err(format!("key `{name}`: the {platform} label `{label}` must be printable ASCII and not empty"));
            }
        }
    }
    for key in &b.common_keys {
        if !keys.contains(key.as_str()) {
            err(format!("common key `{key}` is missing (the board says every model has it)"));
        }
    }
    if let Some(f) = &m.fn_key
        && !keys.contains(f.as_str())
    {
        err(format!("fn_key `{f}` is not a key of this model"));
    }
    errors
}

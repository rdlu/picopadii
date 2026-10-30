//! The build-time checks (`build/spec.rs`) on broken files. `build.rs`
//! fails the build with these messages.

#[path = "../build/spec.rs"]
mod spec;

const BOARD: &str = r#"
id = "test"
name = "Test"
chip = "rp2040"
flash_mb = 2
models = ["m"]
default_model = "m"
common_keys = ["a", "b"]

[status]
inputs = "verified"
leds = "verified"
screen = "verified"
bootsel = "verified"
reserved = "unverified"

[[input]]
id = 0
name = "a"
gpio = 2

[[input]]
id = 1
name = "b"
gpio = 3

[[input]]
id = 2
name = "c"
gpio = 4

[reserved]
pins = [23]

[leds]
pin = 28
count = 2
order = "grb"

[screen]
i2c = 0
sda = 0
scl = 1
addresses = [0x3C]

[bootsel]
at_boot = ["a"]
hotkey = ["a", "b"]
hold_ms = 2000
"#;

const MODEL: &str = r#"
id = "test-m"
name = "M"

[status]
keys = "measured"
leds = "verified"
positions = "unverified"
labels = "unverified"

[plate]
width = 100.0
height = 50.0

[sizes]
large = 24.0
small = 12.0

[[key]]
name = "a"
x = 20.0
y = 20.0
size = "large"
leds = [0]
labels = { xbox = "A" }

[[key]]
name = "b"
x = 50.0
y = 20.0
size = "small"
leds = [1]
"#;

fn check(board: &str, model: &str) -> Result<spec::Checked, Vec<String>> {
    spec::check("board.toml", board, &[("m", "models/m.toml", model)])
}

/// Checks with one replacement in the board or the model, and expects an
/// error that contains `expected`.
fn fails(board: (&str, &str), model: (&str, &str), expected: &str) {
    for (src, (from, _)) in [(BOARD, board), (MODEL, model)] {
        assert!(from.is_empty() || src.contains(from), "the test base lacks `{from}`");
    }
    let b = if board.0.is_empty() { BOARD.to_string() } else { BOARD.replacen(board.0, board.1, 1) };
    let m = if model.0.is_empty() { MODEL.to_string() } else { MODEL.replacen(model.0, model.1, 1) };
    match check(&b, &m) {
        Ok(_) => panic!("passed, expected an error with `{expected}`"),
        Err(errors) => {
            assert!(errors.iter().any(|e| e.contains(expected)), "expected `{expected}`, got:\n{}", errors.join("\n"))
        }
    }
}

fn board_fails(from: &str, to: &str, expected: &str) {
    fails((from, to), ("", ""), expected);
}

fn model_fails(from: &str, to: &str, expected: &str) {
    fails(("", ""), (from, to), expected);
}

#[test]
fn the_base_passes() {
    let c = check(BOARD, MODEL).unwrap();
    assert_eq!(c.models.len(), 1);
}

/// Every board directory and its listed models pass the checks.
#[test]
fn the_real_files_pass() {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/boards"));
    let mut boards = 0;
    for dir in std::fs::read_dir(root).unwrap() {
        let dir = dir.unwrap().path();
        let board = std::fs::read_to_string(dir.join("board.toml")).unwrap();
        let stems = spec::parse_board("board.toml", &board).unwrap().models;
        let models: Vec<(String, String, String)> = stems
            .iter()
            .map(|s| {
                let path = dir.join("models").join(format!("{s}.toml"));
                (s.clone(), path.display().to_string(), std::fs::read_to_string(&path).unwrap())
            })
            .collect();
        let refs: Vec<_> = models.iter().map(|(s, p, src)| (s.as_str(), p.as_str(), src.as_str())).collect();
        let c = spec::check("board.toml", &board, &refs).unwrap_or_else(|e| panic!("{}: {e:?}", dir.display()));
        assert_eq!(c.models.len(), stems.len());
        boards += 1;
    }
    assert_eq!(boards, 6);
}

#[test]
fn errors_name_the_file() {
    let errors = check(&BOARD.replace("gpio = 3", "gpio = 2"), MODEL).unwrap_err();
    assert!(errors[0].starts_with("board.toml: "), "{errors:?}");
    let errors = check(BOARD, &MODEL.replace("leds = [1]", "leds = [9]")).unwrap_err();
    assert!(errors[0].starts_with("models/m.toml: "), "{errors:?}");
}

#[test]
fn duplicate_pins() {
    board_fails("gpio = 3", "gpio = 2", "GPIO 2 is used twice: input `a`, input `b`");
    board_fails("gpio = 4", "gpio = 28", "GPIO 28 is used twice: input `c`, leds.pin");
    board_fails("gpio = 4", "gpio = 23", "GPIO 23 is used twice");
    board_fails("gpio = 4", "gpio = 1", "GPIO 1 is used twice: input `c`, screen.scl");
}

#[test]
fn pins_on_the_chip() {
    board_fails("gpio = 4", "gpio = 30", "GPIO 30 (input `c`) does not exist on the rp2040");
    board_fails("chip = \"rp2040\"", "chip = \"esp32\"", "unknown chip `esp32`");
}

#[test]
fn duplicate_inputs() {
    board_fails("name = \"b\"", "name = \"a\"", "two inputs are named `a`");
    board_fails("id = 1", "id = 0", "two inputs have the key id 0");
}

#[test]
fn i2c_banks() {
    board_fails("sda = 0", "sda = 2", "screen.sda: GPIO 2 is not an SDA pin of I2C0");
    board_fails("scl = 1", "scl = 7", "screen.scl: GPIO 7 is not an SCL pin of I2C0");
    board_fails("i2c = 0", "i2c = 1", "is not an SDA pin of I2C1");
    board_fails("i2c = 0", "i2c = 2", "there is no I2C2");
    board_fails("addresses = [0x3C]", "addresses = [0x80]", "0x80 is not a 7-bit I2C device address");
}

#[test]
fn bootsel_needs_common_keys() {
    board_fails("at_boot = [\"a\"]", "at_boot = [\"c\"]", "bootsel.at_boot: `c` is not a common key");
    board_fails("hotkey = [\"a\", \"b\"]", "hotkey = [\"a\", \"z\"]", "bootsel.hotkey: `z` is not an input");
    board_fails("at_boot = [\"a\"]", "at_boot = []", "bootsel.at_boot is empty");
    board_fails("common_keys = [\"a\", \"b\"]", "common_keys = [\"a\", \"q\"]", "common_keys: `q` is not an input");
}

#[test]
fn model_list() {
    board_fails("default_model = \"m\"", "default_model = \"x\"", "default_model `x` is not in models");
    board_fails("models = [\"m\"]", "models = [\"m\", \"n\"]", "model `n` is listed but has no file");
}

#[test]
fn unknown_fields_and_values() {
    board_fails("flash_mb = 2", "flash_mb = 2\nflash_kb = 3", "unknown field `flash_kb`");
    board_fails("order = \"grb\"", "order = \"bgr\"", "unknown variant `bgr`");
    model_fails("keys = \"measured\"", "keys = \"guessed\"", "unknown variant `guessed`");
    model_fails("size = \"small\"", "size = \"medium\"", "unknown variant `medium`");
    model_fails("labels = { xbox = \"A\" }", "labels = { sega = \"A\" }", "unknown field `sega`");
}

#[test]
fn keys_reference_inputs() {
    model_fails("name = \"b\"", "name = \"z\"", "key `z` is not an input of the board");
    model_fails("name = \"b\"", "name = \"a\"", "key `a` is listed twice");
}

#[test]
fn common_keys_in_every_model() {
    // Renaming `b` to `c` keeps the model valid but loses a common key.
    model_fails("name = \"b\"", "name = \"c\"", "common key `b` is missing");
}

#[test]
fn led_indexes() {
    model_fails("leds = [1]", "leds = [2]", "key `b`: LED 2 is outside the chain (LEDs 0 to 1)");
    model_fails("leds = [1]", "leds = [0]", "LED 0 is under two keys: `a` and `b`");
}

#[test]
fn positions_inside_the_plate() {
    model_fails("x = 20.0", "x = 5.0", "key `a` at (5, 20) with diameter 24 is not inside the plate (100 x 50 mm)");
    model_fails("x = 50.0", "x = 95.0", "key `b` at (95, 20)");
    model_fails("y = 20.0", "y = 45.0", "key `a` at (20, 45)");
    model_fails("x = 20.0", "x = 20.05", "use mm from 0 to 6553.5, with at most one decimal");
}

#[test]
fn jumbo_keys_need_a_jumbo_size() {
    model_fails("size = \"large\"", "size = \"jumbo\"", "key `a` is jumbo, but [sizes] has no jumbo");
    // With the size, it passes, and the plate check uses it.
    let jumbo =
        MODEL.replacen("size = \"large\"", "size = \"jumbo\"", 1).replace("small = 12.0", "small = 12.0\njumbo = 30.0");
    let c = check(BOARD, &jumbo).unwrap();
    assert_eq!(c.models[0].1.sizes.jumbo, Some(30.0));
    let jumbo = jumbo.replace("x = 20.0", "x = 14.0");
    let errors = check(BOARD, &jumbo).unwrap_err();
    assert!(errors.iter().any(|e| e.contains("key `a` at (14, 20) with diameter 30 is not inside")), "{errors:?}");
    // A jumbo size no key uses is fine; one not above large is not.
    check(BOARD, &MODEL.replace("small = 12.0", "small = 12.0\njumbo = 30.0")).unwrap();
    model_fails("small = 12.0", "small = 12.0\njumbo = 24.0", "sizes.jumbo = 24 must be more than sizes.large (24)");
    model_fails("small = 12.0", "small = 12.0\njumbo = 30.05", "sizes.jumbo = 30.05: use mm");
}

#[test]
fn the_fn_key_is_a_key_of_the_model() {
    // Optional: the base has none.
    assert_eq!(check(BOARD, MODEL).unwrap().models[0].1.fn_key, None);
    let with = |key: &str| MODEL.replacen("name = \"M\"", &format!("name = \"M\"\nfn_key = \"{key}\""), 1);
    assert_eq!(check(BOARD, &with("b")).unwrap().models[0].1.fn_key.as_deref(), Some("b"));
    // `c` is an input of the board but not a key of the model.
    model_fails("name = \"M\"", "name = \"M\"\nfn_key = \"c\"", "fn_key `c` is not a key of this model");
    model_fails("name = \"M\"", "name = \"M\"\nfn_key = \"zz\"", "fn_key `zz` is not a key of this model");
}

#[test]
fn labels_are_printable() {
    model_fails("xbox = \"A\"", "xbox = \"\"", "the xbox label `` must be printable ASCII");
    model_fails("xbox = \"A\"", "xbox = \"✕\"", "must be printable ASCII");
}

/// Key `a` of the base model as a pill.
fn pill(length: &str, angle: &str) -> String {
    MODEL.replacen(
        "size = \"large\"",
        &format!("size = \"large\"\nshape = {{ pill = {{ length = {length}, angle = {angle} }} }}"),
        1,
    )
}

#[test]
fn keys_are_round_by_default() {
    let c = check(BOARD, MODEL).unwrap();
    assert!(c.models[0].1.key.iter().all(|k| k.shape == spec::Shape::Round));
    // `round` by name is the same.
    let c = check(BOARD, &MODEL.replacen("size = \"large\"", "size = \"large\"\nshape = \"round\"", 1)).unwrap();
    assert_eq!(c.models[0].1.key[0].shape, spec::Shape::Round);
}

#[test]
fn pill_keys_parse() {
    let c = check(BOARD, &pill("30.0", "0")).unwrap();
    assert_eq!(c.models[0].1.key[0].shape, spec::Shape::Pill { length: 30.0, angle: 0 });
    assert_eq!(c.models[0].1.key[1].shape, spec::Shape::Round);
    let c = check(BOARD, &pill("39.0", "120")).unwrap();
    assert_eq!(c.models[0].1.key[0].shape, spec::Shape::Pill { length: 39.0, angle: 120 });
}

#[test]
fn pill_checks() {
    let errors = check(BOARD, &pill("24.0", "0")).unwrap_err();
    assert!(errors.iter().any(|e| e.contains("key `a`: the pill length 24 must be more than its diameter (24)")));
    let errors = check(BOARD, &pill("30.0", "180")).unwrap_err();
    assert!(errors.iter().any(|e| e.contains("key `a`: the pill angle 180 must be 0 to 179 degrees")), "{errors:?}");
    let errors = check(BOARD, &pill("30.05", "0")).unwrap_err();
    assert!(errors.iter().any(|e| e.contains("key `a`: length = 30.05: use mm")), "{errors:?}");
    // The shape names and fields are checked.
    let errors =
        check(BOARD, &MODEL.replacen("size = \"large\"", "size = \"large\"\nshape = \"oval\"", 1)).unwrap_err();
    assert!(errors.iter().any(|e| e.contains("unknown variant `oval`")), "{errors:?}");
    let errors = check(BOARD, &pill("30.0", "0").replace("angle = 0", "angle = 0, turn = 1")).unwrap_err();
    assert!(errors.iter().any(|e| e.contains("unexpected keys in table: turn")), "{errors:?}");
}

#[test]
fn pills_inside_the_plate() {
    // Key `a` is at (20, 20) on a 100 x 50 plate. A 40 mm pill along x
    // reaches x = 0; along y it reaches y = 0 too, and at 90 degrees it
    // is 40 mm high, from y = 0 to 40.
    check(BOARD, &pill("40.0", "0")).unwrap();
    check(BOARD, &pill("40.0", "90")).unwrap();
    let errors = check(BOARD, &pill("40.2", "0")).unwrap_err();
    assert!(
        errors.iter().any(|e| e.contains("key `a` at (20, 20) with a pill 24 x 40.2 at 0 degrees is not inside")),
        "{errors:?}"
    );
    let errors = check(BOARD, &pill("40.2", "90")).unwrap_err();
    assert!(errors.iter().any(|e| e.contains("at 90 degrees is not inside")), "{errors:?}");
    // At 45 degrees the half extent is 8 * cos 45 + 12 = 17.7 on each
    // axis: inside.
    check(BOARD, &pill("40.0", "45")).unwrap();
}

/// The base board with analog sticks on the RP2040's ADC pins (the LEDs
/// move to GPIO 22, off GPIO 28).
fn with_sticks(sticks: &str) -> String {
    BOARD
        .replacen("[reserved]", &format!("{sticks}\n[reserved]"), 1)
        .replacen("reserved = \"unverified\"", "reserved = \"unverified\"\nsticks = \"unverified\"", 1)
        .replacen("pin = 28", "pin = 22", 1)
}

const STICKS: &str = r#"
[[stick]]
side = "left"
x = { gpio = 26, invert = true }
y = { gpio = 27 }

[[stick]]
side = "right"
x = { gpio = 28 }
y = { gpio = 29, invert = true }
"#;

#[test]
fn sticks_parse() {
    // The base board has none.
    let c = check(BOARD, MODEL).unwrap();
    assert!(c.board.stick.is_empty() && c.board.status.sticks.is_none());
    let c = check(&with_sticks(STICKS), MODEL).unwrap();
    let s = &c.board.stick;
    assert_eq!(
        (s[0].side, s[0].x.gpio, s[0].x.invert, s[0].y.gpio, s[0].y.invert),
        (spec::Side::Left, 26, true, 27, false)
    );
    assert_eq!((s[1].side, s[1].x.gpio, s[1].y.invert), (spec::Side::Right, 28, true));
    assert_eq!(spec::adc_channel("rp2040", 26), Some(0));
    assert_eq!(spec::adc_channel("rp2040", 29), Some(3));
    assert_eq!(spec::adc_channel("rp2350b", 40), Some(0));
    assert_eq!(spec::adc_channel("rp2350b", 29), None);
}

#[test]
fn stick_checks() {
    let b = |from: &str, to: &str| with_sticks(&STICKS.replacen(from, to, 1));
    let fails = |board: String, expected: &str| {
        let errors = check(&board, MODEL).unwrap_err();
        assert!(errors.iter().any(|e| e.contains(expected)), "expected `{expected}`, got:\n{}", errors.join("\n"));
    };
    fails(b("gpio = 26", "gpio = 25"), "stick `left` x: GPIO 25 is not an ADC pin of the rp2040");
    fails(b("gpio = 29", "gpio = 26"), "GPIO 26 is used twice: stick `left` x, stick `right` y");
    fails(b("side = \"right\"", "side = \"left\""), "two sticks are on the left side");
    fails(b("side = \"right\"", "side = \"up\""), "unknown variant `up`");
    fails(b("x = { gpio = 28 }", "x = { gpio = 28, flip = true }"), "unknown field `flip`");
    fails(with_sticks(STICKS).replace("gpio = 4", "gpio = 27"), "GPIO 27 is used twice: input `c`, stick `left` y");
    fails(with_sticks(STICKS).replace("sticks = \"unverified\"\n", ""), "status.sticks is missing");
    fails(
        BOARD.replacen("reserved = \"unverified\"", "reserved = \"unverified\"\nsticks = \"verified\"", 1),
        "status.sticks is set, but the board has no stick",
    );
}

#[test]
fn tenths() {
    assert_eq!(spec::tenths(25.7), Some(257));
    assert_eq!(spec::tenths(0.0), Some(0));
    assert_eq!(spec::tenths(1.25), None);
    assert_eq!(spec::tenths(-1.0), None);
}

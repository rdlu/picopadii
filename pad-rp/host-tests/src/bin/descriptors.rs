//! Writes the descriptors that the firmware serves in each input mode, as
//! Linux shows them in sysfs (`/sys/bus/usb/devices/<dev>/descriptors`:
//! the device descriptor, then the configuration), one file per mode:
//! `<dir>/<mode>.bin`. The hardware round compares the pad with them
//! (`hwtest --fixture`), so the wire is checked against the identity
//! data byte for byte in every mode.
//!
//! Usage: `mise run descriptors`, or `cargo run -p pad-rp-host-tests
//! --bin descriptors -- [dir]` (default `target/descriptors`). The files
//! are `xinput.bin` (the default four-interface set), `hid.bin`,
//! `keyboard.bin`, `switch.bin`, `learn.bin`, `switch-pro.bin`, `switch2-pro.bin`,
//! `xinput-plus.bin` and `ps3.bin`.

use pad_rp_host_tests::mode::{CONFIG_DESC_LEN, Mode};
use std::path::PathBuf;

fn main() -> std::io::Result<()> {
    let dir = PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "target/descriptors".into()));
    std::fs::create_dir_all(&dir)?;
    for mode in Mode::ALL {
        let d = mode.descriptors();
        let mut config = [0u8; CONFIG_DESC_LEN];
        let len = d.write_config(&mut config).expect("the configuration fits its buffer");
        let mut bytes = d.device_descriptor().to_vec();
        bytes.extend_from_slice(&config[..len]);
        let name = match mode {
            Mode::XInput => "xinput",
            Mode::Hid => "hid",
            Mode::Keyboard => "keyboard",
            Mode::Switch => "switch",
            Mode::Learn => "learn",
            Mode::SwitchPro => "switch-pro",
            Mode::XInputPlus => "xinput-plus",
            Mode::Switch2Pro => "switch2-pro",
            Mode::Ps3 => "ps3",
        };
        let path = dir.join(format!("{name}.bin"));
        std::fs::write(&path, &bytes)?;
        println!("{}  {:04x}:{:04x}  {} bytes", path.display(), d.device.vendor_id, d.device.product_id, bytes.len());
    }
    Ok(())
}

//! Puts the memory layout of the chosen chip where the linker finds it,
//! and hands the layout's settings storage region to `src/storage.rs`,
//! which checks it against `pad-store` at build time.

use std::{env, fs, path::PathBuf};

fn main() {
    let memory = if env::var_os("CARGO_FEATURE_RP235X").is_some() { "memory-rp235x.x" } else { "memory-rp2040.x" };
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::copy(memory, out.join("memory.x")).unwrap();
    println!("cargo:rustc-link-search={}", out.display());

    let (origin, length) = storage_region(&fs::read_to_string(memory).unwrap())
        .unwrap_or_else(|| panic!("{memory}: no `STORAGE : ORIGIN = 0x…, LENGTH = …K` line"));
    fs::write(
        out.join("storage_region.rs"),
        format!("/// The STORAGE region of {memory}: its address and length.\nconst LINKER_STORAGE: (u32, u32) = ({origin:#x}, {length:#x});\n"),
    )
    .unwrap();

    println!("cargo:rerun-if-changed=memory-rp2040.x");
    println!("cargo:rerun-if-changed=memory-rp235x.x");
    println!("cargo:rerun-if-changed=build.rs");
}

/// `STORAGE : ORIGIN = 0x101F0000, LENGTH = 64K` → (origin, length).
fn storage_region(memory: &str) -> Option<(u32, u32)> {
    let line = memory.lines().map(str::trim).find(|l| l.starts_with("STORAGE"))?;
    let (_, rest) = line.split_once("ORIGIN")?;
    let (origin, length) = rest.split_once(',')?;
    let origin = u32::from_str_radix(origin.trim().trim_start_matches('=').trim().strip_prefix("0x")?, 16).ok()?;
    let length = length.trim().strip_prefix("LENGTH")?.trim().trim_start_matches('=').trim();
    let length = match length.strip_suffix('K') {
        Some(k) => k.trim().parse::<u32>().ok()? * 1024,
        None => u32::from_str_radix(length.strip_prefix("0x")?, 16).ok()?,
    };
    Some((origin, length))
}

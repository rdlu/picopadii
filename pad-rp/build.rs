//! Puts the memory layout of the chosen chip where the linker finds it,
//! and hands the layout's settings storage region to `src/storage.rs`,
//! its image region to `src/images.rs`, its capture log to
//! `src/capture/mod.rs` and its variants area to `src/storage.rs`, which
//! check them against `padii-store`,
//! `src/image_sector.rs` and the capture's size at build time.

use std::{env, fs, path::PathBuf};

fn main() {
    let memory = if env::var_os("CARGO_FEATURE_RP235X").is_some() { "memory-rp235x.x" } else { "memory-rp2040.x" };
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::copy(memory, out.join("memory.x")).unwrap();
    println!("cargo:rustc-link-search={}", out.display());

    let layout = fs::read_to_string(memory).unwrap();
    for (name, file, constant) in [
        ("STORAGE", "storage_region.rs", "LINKER_STORAGE"),
        ("IMAGES", "images_region.rs", "LINKER_IMAGES"),
        ("CAPTURE", "capture_region.rs", "LINKER_CAPTURE"),
        ("VARIANTS", "variants_region.rs", "LINKER_VARIANTS"),
    ] {
        let (origin, length) =
            region(&layout, name).unwrap_or_else(|| panic!("{memory}: no `{name} : ORIGIN = 0x…, LENGTH = …K` line"));
        fs::write(
            out.join(file),
            format!("/// The {name} region of {memory}: its address and length.\nconst {constant}: (u32, u32) = ({origin:#x}, {length:#x});\n"),
        )
        .unwrap();
    }

    // The channel's `Hello.build_id`: the git hash, `+` when the tree
    // has changes (`059fcae+`); `unknown` without git.
    println!("cargo:rustc-env=PAD_BUILD_ID={}", build_id());
    // The binary info's build date (src/build_info.rs): the commit's
    // date, so two builds of one commit give the same bytes.
    let date = git(&["log", "-1", "--format=%cs"]).unwrap_or_else(|| "unknown".into());
    println!("cargo:rustc-env=PAD_COMMIT_DATE={date}");
    if let Some(head) = git(&["rev-parse", "--git-path", "HEAD"]) {
        println!("cargo:rerun-if-changed={head}");
    }
    if let Some(index) = git(&["rev-parse", "--git-path", "index"]) {
        println!("cargo:rerun-if-changed={index}");
    }

    // A code change makes the tree dirty: run again, so the `+` of the
    // build ID is not stale (tools/check-binary-info.py compares it).
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=../crates");
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=memory-rp2040.x");
    println!("cargo:rerun-if-changed=memory-rp235x.x");
    println!("cargo:rerun-if-changed=build.rs");
}

/// `STORAGE : ORIGIN = 0x101F0000, LENGTH = 64K` → (origin, length), for
/// the region `name`.
fn region(memory: &str, name: &str) -> Option<(u32, u32)> {
    let line = memory
        .lines()
        .map(str::trim)
        .find(|l| l.strip_prefix(name).is_some_and(|rest| rest.trim_start().starts_with(':')))?;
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

fn git(args: &[&str]) -> Option<String> {
    let out = std::process::Command::new("git").args(args).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// At most 32 bytes (`padii_proto::BUILD_ID_LEN`).
fn build_id() -> String {
    let Some(hash) = git(&["rev-parse", "--short=12", "HEAD"]) else { return "unknown".into() };
    let dirty = git(&["status", "--porcelain", "--untracked-files=no"]).is_some_and(|s| !s.is_empty());
    format!("{hash}{}", if dirty { "+" } else { "" })
}

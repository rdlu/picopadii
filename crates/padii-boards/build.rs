//! Checks the board and model files under `boards/` and turns them into
//! Rust consts (`$OUT_DIR/boards.rs`, included by `src/lib.rs`). A
//! broken file fails the build, with one `error:` line per problem.

#[path = "build/generate.rs"]
mod generate;
#[path = "build/spec.rs"]
mod spec;

use std::{fs, path::Path};

fn main() {
    // Read when the script runs, not when it is compiled (`env!`): a
    // shared target folder can keep a script compiled in another checkout.
    let manifest = std::env::var_os("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR for a build script");
    let root = Path::new(&manifest);
    let boards_dir = root.join("boards");
    println!("cargo::rerun-if-changed=boards");
    println!("cargo::rerun-if-changed=build");

    let mut dirs: Vec<_> = fs::read_dir(&boards_dir)
        .expect("boards/ is missing")
        .map(|e| e.expect("boards/: read error").path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();

    let mut boards = Vec::new();
    let mut errors = Vec::new();
    for dir in dirs {
        let name = dir.file_name().unwrap().to_string_lossy().into_owned();
        let board_path = format!("boards/{name}/board.toml");
        let Ok(board_src) = fs::read_to_string(root.join(&board_path)) else {
            errors.push(format!("{board_path}: missing"));
            continue;
        };
        // The model files come from the board's list; read the list first.
        let stems = match spec::parse_board(&board_path, &board_src) {
            Ok(b) => b.models,
            Err(e) => {
                errors.extend(e);
                continue;
            }
        };
        let mut models = Vec::new();
        for stem in &stems {
            let path = format!("boards/{name}/models/{stem}.toml");
            match fs::read_to_string(root.join(&path)) {
                Ok(src) => models.push((stem.clone(), path, src)),
                Err(_) => errors.push(format!("{path}: missing (listed in {board_path})")),
            }
        }
        let refs: Vec<_> = models.iter().map(|(s, p, src)| (s.as_str(), p.as_str(), src.as_str())).collect();
        match spec::check(&board_path, &board_src, &refs) {
            Ok(checked) => boards.push((name, checked)),
            Err(e) => errors.extend(e),
        }
    }

    if !errors.is_empty() {
        // A TOML parse error spans several lines; cargo wants one per line.
        for line in errors.iter().flat_map(|e| e.lines()) {
            println!("cargo::error=padii-boards: {line}");
        }
        return;
    }
    let out = Path::new(&std::env::var("OUT_DIR").unwrap()).join("boards.rs");
    fs::write(out, generate::generate(&boards)).unwrap();
}

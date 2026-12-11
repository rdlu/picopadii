#!/usr/bin/env python3
"""The commit gates for the changed crates only (owner, 2026-10-28).

    check-changed.py [--base REF] [--dry-run]

The full gates (`mise run check`, `mise run firmware`, `mise run uf2`)
run at each milestone. Between milestones this script checks only what a
change can break:

- the changed files, from `git diff BASE` (the working tree too) and the
  untracked files. BASE: the merge base with main on a branch; on main,
  `HEAD` (the changes not committed yet). Give `--base` to check commits
  already on main (e.g. `--base HEAD~3`);
- the root workspace's packages that hold a changed file, and every
  package that depends on them (`cargo metadata`): rustfmt, clippy and
  the tests on those;
- the no_std crates in that set, built for the RP2040;
- every package and the firmware when a workspace file (`Cargo.toml`,
  `Cargo.lock`) or a patched copy in `vendor/` changed;
- the firmware (`pad-rp`) when a file in it, or in a crate it uses,
  changed: clippy and the build for the RP2040, and the stack frames
  and core 1's deepest chain of the default build and the host port's.
  The RP2350 build and the feature builds wait for the full gates.
  With the firmware, `tools/credits.py --check` (docs/credits.md and the
  About page's libraries match the build);
- the hwtest unit tests when `tools/hwtest` changed;
- the docs site and its links (`mise run docs:check`) when a file in
  `docs/` or `site/`, or a file that the site reads, changed;
- the shared-crate check, `tools/crash.py --ids` (it reads the USB
  identities from padii-proto) and `tools/udev/check-rule.py` (the udev
  rule lists them), always (they are fast).

vpad's test files (the virtual pad on the dummy UDC) wait for `mise run
vpad-test`: only its unit tests run here.
"""

import argparse
import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
FIRMWARE = ROOT / "pad-rp"
# Files outside docs/ and site/ that the docs site reads.
DOCS_INPUTS = {
    "crates/padii-proto/PROTOCOL.md",
    "crates/padii-config/FIELDS.md",
    "pad-rp/Cargo.toml",
    "tools/docs-check.py",
}
# Built for the RP2040 by the full `check` too: they stay no_std, no alloc.
THUMB_CRATES = {"padii-config", "padii-proto", "padii-lights"}


def git(*args: str) -> str:
    return subprocess.run(["git", *args], cwd=ROOT, check=True, capture_output=True, text=True).stdout


def changed_files(base: str | None) -> list[str]:
    if base is None:
        branch = git("rev-parse", "--abbrev-ref", "HEAD").strip()
        base = "HEAD" if branch == "main" else git("merge-base", "HEAD", "main").strip()
    files = git("diff", "--name-only", base).split()
    files += git("ls-files", "--others", "--exclude-standard").split()
    return sorted(set(files))


def metadata(manifest: Path) -> dict:
    out = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--manifest-path", str(manifest)],
        cwd=ROOT,
        check=True,
        capture_output=True,
        text=True,
    ).stdout
    return json.loads(out)


def owner(path: Path, dirs: dict[Path, str]) -> str | None:
    """The package whose directory holds `path` (the deepest one)."""
    best = None
    for d, name in dirs.items():
        if path.is_relative_to(d) and (best is None or len(d.parts) > len(best[0].parts)):
            best = (d, name)
    return best[1] if best else None


def plan(files: list[str]) -> list[tuple[str, list[str], Path]]:
    meta = metadata(ROOT / "Cargo.toml")
    ids = {p["id"]: p["name"] for p in meta["packages"]}
    members = {ids[i] for i in meta["workspace_members"]}
    dirs = {Path(p["manifest_path"]).parent: p["name"] for p in meta["packages"] if p["name"] in members}
    users: dict[str, set[str]] = {m: set() for m in members}
    for node in meta["resolve"]["nodes"]:
        name = ids[node["id"]]
        if name not in members:
            continue
        for dep in node["deps"]:
            if ids[dep["pkg"]] in members:
                users[ids[dep["pkg"]]].add(name)

    fw_meta = metadata(FIRMWARE / "Cargo.toml")
    fw_uses = {p["name"] for p in fw_meta["packages"] if p["name"] in members}

    changed: set[str] = set()
    firmware = False
    hwtest = False
    docs = False
    for f in files:
        path = ROOT / f
        # The docs site reads these files (site/hugo.toml, "Mounts").
        if path.is_relative_to(ROOT / "docs") or path.is_relative_to(ROOT / "site") or f in DOCS_INPUTS:
            docs = True
        if path.is_relative_to(FIRMWARE) and not path.is_relative_to(FIRMWARE / "host-tests"):
            firmware = True
            # The host tests build the firmware's pure modules from src/.
            changed.add("pad-rp-host-tests")
            continue
        if path.is_relative_to(ROOT / "tools/hwtest"):
            hwtest = True
            continue
        name = owner(path, dirs)
        if name is not None:
            changed.add(name)
        elif f in ("Cargo.toml", "Cargo.lock", "rustfmt.toml", "clippy.toml", "rust-toolchain.toml"):
            changed |= members  # A workspace file: every package.
            firmware = True
        elif path.is_relative_to(ROOT / "vendor"):
            # A patched crates.io copy that both workspaces use (the
            # [patch] in Cargo.toml and pad-rp/Cargo.toml): every package.
            changed |= members
            firmware = True

    affected = set(changed)
    todo = list(changed)
    while todo:
        for user in users[todo.pop()]:
            if user not in affected:
                affected.add(user)
                todo.append(user)
    firmware = firmware or bool(affected & fw_uses)

    steps: list[tuple[str, list[str], Path]] = []
    if changed:
        steps.append(("rustfmt", ["cargo", "fmt", "--check", *(f"-p{p}" for p in sorted(changed))], ROOT))
    if affected:
        ps = [f"-p{p}" for p in sorted(affected)]
        steps.append(("clippy", ["cargo", "clippy", *ps, "--all-targets", "--", "-D", "warnings"], ROOT))
        # vpad's test files put a virtual pad on the dummy UDC: they belong to
        # `mise run vpad-test` (milestones), and gamepadii may hold the UDC.
        steps.append(("tests", ["cargo", "test", "-q", *(p for p in ps if p != "-pvpad")], ROOT))
        if "vpad" in affected:
            steps.append(("vpad unit tests", ["cargo", "test", "-q", "-pvpad", "--lib", "--bins"], ROOT))
        thumb = sorted(affected & THUMB_CRATES)
        if thumb:
            cmd = ["cargo", "build", "-q", *(f"-p{p}" for p in thumb), "--target", "thumbv6m-none-eabi"]
            steps.append(("no_std build", cmd, ROOT))
        if "padii-client" in affected:
            # gamepadii's web page runs padii-client in a browser (M8).
            cmd = ["cargo", "clippy", "-q", "-ppadii-client", "--target", "wasm32-unknown-unknown", "--", "-D", "warnings"]
            steps.append(("wasm32 build", cmd, ROOT))
        if "padii-screen" in affected:
            # gamepadii's web page draws the game screen's preview with padii-screen.
            cmd = ["cargo", "clippy", "-q", "-ppadii-screen", "--target", "wasm32-unknown-unknown", "--", "-D", "warnings"]
            steps.append(("wasm32 build (padii-screen)", cmd, ROOT))
    if firmware:
        steps.append(("firmware rustfmt", ["cargo", "fmt", "--check"], FIRMWARE))
        steps.append(("firmware clippy", ["cargo", "clippy", "--release", "--", "-D", "warnings"], FIRMWARE))
        elf = "target/thumbv6m-none-eabi/release/pad-rp"
        frames = ["python3", "-I", "../tools/stack-frames.py", elf, "--main", "src/main.rs"]
        # Core 1's stack (round M): the host port's build adds a task and
        # the relay on core 1, and it is the build of the rounds.
        steps.append(("firmware build (host port)", ["cargo", "build", "--release", "--features", "host-port"], FIRMWARE))
        steps.append(("stack frames (host port)", [*frames, "--top", "3"], FIRMWARE))
        steps.append(("firmware build", ["cargo", "build", "--release"], FIRMWARE))
        steps.append(("stack frames", frames, FIRMWARE))
        # docs/credits.md and the About page's libraries match the build.
        steps.append(("credits", ["python3", "-I", "tools/credits.py", "--check"], ROOT))
    if docs:
        steps.append(("docs site", ["hugo", "--source", "site", "--gc", "--minify", "--cleanDestinationDir", "--quiet"], ROOT))
        steps.append(("docs links", ["python3", "-I", "tools/docs-check.py", "site/public"], ROOT))
    if hwtest:
        steps.append(("hwtest", ["python3", "-I", "-m", "unittest", "-q"], ROOT / "tools/hwtest"))
    steps.append(("shared crates", ["bash", "tools/check-shared-crates.sh"], ROOT))
    # crash.py reads the USB identities from padii-proto: the parse holds.
    steps.append(("crash.py ids", ["python3", "-I", "tools/crash.py", "--ids"], ROOT))
    # The udev rule lists each of those identities and the boot ROMs.
    steps.append(("udev rule", ["python3", "-I", "tools/udev/check-rule.py"], ROOT))
    return steps


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--base", help="the git ref to compare with (default: the merge base with main, or HEAD on main)")
    ap.add_argument("--dry-run", action="store_true", help="print the steps, run nothing")
    args = ap.parse_args()

    files = changed_files(args.base)
    print(f"check-changed: {len(files)} changed file(s)")
    steps = plan(files)
    for label, cmd, cwd in steps:
        where = cwd.relative_to(ROOT) if cwd != ROOT else "."
        print(f"== {label} ({where}): {' '.join(cmd)}", flush=True)
        if args.dry_run:
            continue
        if subprocess.run(cmd, cwd=cwd).returncode != 0:
            print(f"check-changed: {label} failed", file=sys.stderr)
            return 1
    if not args.dry_run:
        print("check-changed: all steps pass")
    return 0


if __name__ == "__main__":
    sys.exit(main())

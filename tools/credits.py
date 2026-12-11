#!/usr/bin/env python3
"""Writes the generated parts of docs/credits.md, or checks that they are current.

    python3 tools/credits.py           # write docs/credits.md
    python3 tools/credits.py --check   # exit 1 if it is not current

The parts (between the `<!-- credits:NAME -->` and `<!-- /credits:NAME -->`
marks):

- `fonts`: each font of padii-screen (crates/padii-screen/src/fonts/*.rs): its
  credit, licence, source and licence file.
- `main`: the main libraries of the About page (pad-rp/src/about.rs, `CODE`).
- `crates`: every crate that the firmware links, for the RP2040 and the
  RP2350 builds, from `cargo metadata` (the normal dependencies of pad-rp;
  not the build scripts' and proc macros' own dependencies, which run on the
  PC only).

The check also compares each library of the About page with `cargo
metadata`: the version and the licence must be the same.
"""

import argparse
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DOC = ROOT / "docs" / "credits.md"
FONTS = ROOT / "crates" / "padii-screen" / "src" / "fonts"
ABOUT = ROOT / "pad-rp" / "src" / "about.rs"
FIRMWARE = ROOT / "pad-rp" / "Cargo.toml"

# The two firmware builds: (name, target, cargo features).
BUILDS = [
    ("RP2040", "thumbv6m-none-eabi", []),
    ("RP2350", "thumbv8m.main-none-eabihf", ["--no-default-features", "--features", "rp235x,core1-watch"]),
]


def rust_str(text: str, field: str) -> str:
    m = re.search(field + r':\s*"((?:[^"\\]|\\.)*)"', text)
    if not m:
        raise SystemExit(f"credits: no {field} in the font file")
    return m.group(1).replace('\\"', '"').replace("\\\\", "\\")


def cell(s: str) -> str:
    return s.replace("|", "\\|")


def fonts() -> str:
    rows = ["| Font file | Credit | Licence | Source | Licence text |", "|---|---|---|---|---|"]
    for f in sorted(FONTS.glob("*.rs")):
        if f.name == "mod.rs":
            continue
        t = f.read_text()
        credit, licence = rust_str(t, "credit"), rust_str(t, "licence")
        source, text = rust_str(t, "source"), rust_str(t, "licence_file")
        rows.append(
            f"| `{f.stem}` | {cell(credit)} | `{licence}` | <{source}> | "
            f"`crates/padii-screen/fonts-licences/{text}` |"
        )
    return "\n".join(rows)


def about_libs() -> list[tuple[str, str, str, str]]:
    libs = re.findall(r'lib\("([^"]*)",\s*"([^"]*)",\s*"([^"]*)",\s*"([^"]*)"\)', ABOUT.read_text())
    if not libs:
        raise SystemExit(f"credits: no lib(...) in {ABOUT}")
    return libs


def main_libs() -> str:
    rows = ["| Crate | Version | Licence | Note |", "|---|---|---|---|"]
    for name, version, licence, note in about_libs():
        rows.append(f"| {name} | {version} | `{licence}` | {note} |")
    return "\n".join(rows)


def linked(target: str, features: list[str]) -> dict[tuple[str, str], dict]:
    """The packages that the firmware links for `target`."""
    out = subprocess.run(
        ["cargo", "metadata", "--manifest-path", str(FIRMWARE), "--format-version", "1", "--locked",
         "--filter-platform", target, *features],
        check=True, capture_output=True, text=True,
    ).stdout
    meta = json.loads(out)
    packages = {p["id"]: p for p in meta["packages"]}
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    seen, todo = set(), [meta["resolve"]["root"]]
    while todo:
        pid = todo.pop()
        # A procedural macro runs on the PC: neither it nor its own
        # dependencies are in the firmware.
        macro = any("proc-macro" in t["kind"] for t in packages[pid]["targets"])
        if pid in seen or macro:
            continue
        seen.add(pid)
        for dep in nodes[pid]["deps"]:
            if any(k["kind"] is None for k in dep["dep_kinds"]):
                todo.append(dep["pkg"])
    return {(packages[i]["name"], packages[i]["version"]): packages[i] for i in seen}


def origin(p: dict) -> str:
    if p["source"] is None:
        path = Path(p["manifest_path"]).parent
        for vendor in (ROOT / "pad-rp" / "vendor", ROOT / "vendor"):
            if path.is_relative_to(vendor):
                return f"vendored, patched (`{vendor.relative_to(ROOT)}`)"
        return "this project"
    if p["source"].startswith("registry+"):
        return "crates.io"
    # git+https://github.com/OWNER/REPO?rev=REV#REV: the repository and
    # the commit (the embassy crates since 2026-12-11).
    kind, _, url = p["source"].partition("+")
    repo = url.split("?")[0].split("#")[0].removeprefix("https://github.com/")
    rev = url.rpartition("#")[2][:8]
    return f"{kind}, `{repo}` {rev}" if kind == "git" else kind


def crates(builds: dict[str, dict]) -> str:
    keys = sorted(set().union(*builds.values()), key=lambda k: (k[0].lower(), k[1]))
    rows = ["| Crate | Version | Licence | Builds | From |", "|---|---|---|---|---|"]
    for key in keys:
        p = next(b[key] for b in builds.values() if key in b)
        where = [name for name, b in builds.items() if key in b]
        licence = p["license"] or (f"see `{p['license_file']}`" if p.get("license_file") else "not given")
        rows.append(f"| {p['name']} | {p['version']} | `{cell(licence)}` | {', '.join(where)} | {origin(p)} |")
    return "\n".join(rows)


def check_about(builds: dict[str, dict]) -> list[str]:
    errors = []
    every = {k: v for b in builds.values() for k, v in b.items()}
    for name, version, licence, _ in about_libs():
        p = every.get((name, version))
        if p is None:
            errors.append(f"{name} {version}: not linked in the firmware (pad-rp/src/about.rs)")
        elif p["license"] != licence:
            errors.append(f"{name} {version}: licence {licence!r}, cargo metadata says {p['license']!r}")
    return errors


def replace(doc: str, name: str, body: str) -> str:
    begin, end = f"<!-- credits:{name} -->", f"<!-- /credits:{name} -->"
    pattern = re.compile(re.escape(begin) + r".*?" + re.escape(end), re.S)
    if not pattern.search(doc):
        raise SystemExit(f"credits: no {begin} … {end} in {DOC}")
    return pattern.sub(lambda _: f"{begin}\n{body}\n{end}", doc)


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--check", action="store_true", help="exit 1 if docs/credits.md is not current")
    args = ap.parse_args()
    builds = {name: linked(target, features) for name, target, features in BUILDS}
    errors = check_about(builds)
    old = DOC.read_text()
    new = replace(old, "fonts", fonts())
    new = replace(new, "main", main_libs())
    new = replace(new, "crates", crates(builds))
    if args.check:
        if new != old:
            errors.append("docs/credits.md is not current: run `mise run credits`")
    elif new != old:
        DOC.write_text(new)
        print(f"wrote {DOC.relative_to(ROOT)}")
    for e in errors:
        print(f"credits: {e}", file=sys.stderr)
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())

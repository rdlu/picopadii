#!/usr/bin/env python3
"""Check the RP binary info of a firmware file (design §10.11).

    check-binary-info.py FILE --chip rp2040|rp2350 [--elf] [--any-version]

Reads FILE with `picotool info -a` (a file only: no pad). Checks:

- the name is `picopadii`;
- the version is the build ID of this tree, as `pad-rp/build.rs` makes
  it (`git rev-parse --short=12 HEAD`, `+` for changes). Run the check
  right after the build: a commit between the two fails it;
- the build date is the date of the commit;
- the target entry (the one program feature) is
  `board=<id> model=<id> chip=<chip>`, with the chip of --chip;
- `pico_board` is the board of the target entry.

--elf: FILE is an ELF file with no extension (picotool `-t elf`).
--any-version: check only the form of the version and the date, not
that they are this tree's (`mise run firmware`: a change to the docs
after the build makes the tree dirty, but not the image).
"""

import argparse
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TARGET = re.compile(r"^board=([a-z0-9-]+) model=([a-z0-9-]+) chip=(rp2040|rp2350)$")


def git(*args: str) -> str | None:
    out = subprocess.run(["git", *args], cwd=ROOT, capture_output=True, text=True)
    return out.stdout.strip() if out.returncode == 0 else None


def build_id() -> str:
    """The same text as `build_id()` in pad-rp/build.rs."""
    hash_ = git("rev-parse", "--short=12", "HEAD")
    if hash_ is None:
        return "unknown"
    dirty = bool(git("status", "--porcelain", "--untracked-files=no"))
    return hash_ + ("+" if dirty else "")


def info(path: str, elf: bool) -> dict[str, list[str]]:
    """Each `key: value` of `picotool info -a`. picotool breaks a long
    value at a space onto more lines; the parts are joined with a space.
    A key that is repeated (more features) gives more values."""
    cmd = ["picotool", "info", "-a", *(["-t", "elf"] if elf else []), path]
    out = subprocess.run(cmd, capture_output=True, text=True, check=True).stdout
    fields: dict[str, list[str]] = {}
    last: str | None = None
    for line in out.splitlines():
        if not line.startswith(" "):
            last = None
            continue
        m = re.match(r"^ (\S[^:]*):\s+(.*)$", line)
        if m:
            last = m.group(1)
            fields.setdefault(last, []).append(m.group(2).strip())
        elif last is not None and line.strip():
            fields[last][-1] += " " + line.strip()
    return fields


def main() -> int:
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("file")
    p.add_argument("--chip", required=True, choices=["rp2040", "rp2350"])
    p.add_argument("--elf", action="store_true")
    p.add_argument("--any-version", action="store_true")
    args = p.parse_args()

    f = info(args.file, args.elf)
    errors = []

    def one(key: str) -> str | None:
        values = f.get(key, [])
        if len(values) != 1:
            errors.append(f"{key}: {len(values)} entries, not 1")
            return None
        return values[0]

    if (name := one("name")) is not None and name != "picopadii":
        errors.append(f"name: {name!r}, not 'picopadii'")
    version = one("version")
    built = one("build date")
    if args.any_version:
        if version is not None and not re.match(r"^([0-9a-f]{12}\+?|unknown)$", version):
            errors.append(f"version: {version!r} is not a build ID")
        if built is not None and not re.match(r"^(\d{4}-\d{2}-\d{2}|unknown)$", built):
            errors.append(f"build date: {built!r} is not a date")
    else:
        want = build_id()
        if version is not None and version != want:
            errors.append(f"version: {version!r}, but the tree's build ID is {want!r}")
        date = git("log", "-1", "--format=%cs") or "unknown"
        if built is not None and built != date:
            errors.append(f"build date: {built!r}, not the commit date {date!r}")
    target = one("features")
    board = one("pico_board")
    if target is not None:
        m = TARGET.match(target)
        if m is None:
            errors.append(f"features: {target!r} is not 'board=… model=… chip=…'")
        else:
            if m.group(3) != args.chip:
                errors.append(f"features: chip={m.group(3)}, not {args.chip}")
            if board is not None and board != m.group(1):
                errors.append(f"pico_board: {board!r}, but the target entry has board={m.group(1)}")

    if errors:
        for e in errors:
            print(f"{args.file}: {e}", file=sys.stderr)
        return 1
    print(f"{args.file}: binary info OK ({version}, {target})")
    return 0


if __name__ == "__main__":
    sys.exit(main())

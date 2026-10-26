#!/usr/bin/env python3
"""The largest stack frames of a Thumb ELF, and a limit on them.

    stack-frames.py ELF [--main pad-rp/src/main.rs] [--top 10]

Fails (exit 1) if any one function's frame is larger than half of core
1's stack (`CORE1_STACK` in pad-rp/src/main.rs: `Stack<N>`), so a new
large local on core 1 shows at build time and not as a crash on the pad
(round 9: the boot fault was a frame too large for core 1).

A frame is what the function's prologue takes from sp, read from
`arm-none-eabi-objdump -d`:

- `sub sp, #N`: N bytes (the M0+ takes up to 508 at once; several add up);
- `ldr rX, [pc, #..] @ (ADDR ...)` then `add sp, rX`: the literal at ADDR
  (a negative word: -literal bytes), for frames past 508 bytes.

Only the frame of each function, not the call depth: the deepest chain
adds the frames of its callers. Half the stack leaves room for those.
"""

import argparse
import re
import subprocess
import sys

FUNC = re.compile(r"^([0-9a-f]+) <(.+)>:$")
INSN = re.compile(r"^\s*([0-9a-f]+):\s+(\S+)\s*(.*)$")
SUB_SP = re.compile(r"^sp,\s*#(\d+)")
LDR_PC = re.compile(r"^(r\d+),\s*\[pc,.*@\s*\(([0-9a-f]+)")
ADD_SP_REG = re.compile(r"^sp,\s*(r\d+)$")


def frames(disassembly: str) -> dict[str, int]:
    """Bytes taken from sp by each function's own code."""
    words: dict[int, int] = {}
    funcs: list[tuple[str, list[tuple[str, str]]]] = []
    for line in disassembly.splitlines():
        m = FUNC.match(line)
        if m:
            funcs.append((m.group(2), []))
            continue
        m = INSN.match(line)
        if not m:
            continue
        addr, op, args = int(m.group(1), 16), m.group(2), m.group(3)
        if op == ".word":
            words[addr] = int(args.split()[0], 16)
        elif funcs:
            funcs[-1][1].append((op, args))
    out: dict[str, int] = {}
    for name, insns in funcs:
        total, regs = 0, {}
        for op, args in insns:
            if op == "sub" and (m := SUB_SP.match(args)):
                total += int(m.group(1))
            elif op == "ldr" and (m := LDR_PC.match(args)):
                regs[m.group(1)] = int(m.group(2), 16)
            elif op == "add" and (m := ADD_SP_REG.match(args)) and m.group(1) in regs:
                w = words.get(regs[m.group(1)])
                if w is not None and w & 0x8000_0000:
                    total += (1 << 32) - w
        if total:
            out[name] = max(out.get(name, 0), total)
    return out


def core1_stack(main_rs: str) -> int:
    with open(main_rs) as f:
        m = re.search(r"CORE1_STACK:\s*StaticCell<Stack<(\d+)>>", f.read())
    if not m:
        sys.exit(f"{main_rs}: no CORE1_STACK")
    return int(m.group(1))


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("elf")
    ap.add_argument("--main", default="pad-rp/src/main.rs")
    ap.add_argument("--top", type=int, default=8)
    a = ap.parse_args()
    dis = subprocess.run(
        ["arm-none-eabi-objdump", "-d", "--no-show-raw-insn", "-C", a.elf],
        check=True, capture_output=True, text=True,
    ).stdout
    limit = core1_stack(a.main) // 2
    f = sorted(frames(dis).items(), key=lambda kv: -kv[1])
    print(f"stack frames (limit {limit} bytes, half of core 1's stack):")
    for name, n in f[: a.top]:
        print(f"  {n:6}  {name[:110]}")
    over = [(n, s) for n, s in f if s > limit]
    for name, n in over:
        print(f"error: {name}: a frame of {n} bytes, more than {limit}", file=sys.stderr)
    return 1 if over else 0


if __name__ == "__main__":
    sys.exit(main())

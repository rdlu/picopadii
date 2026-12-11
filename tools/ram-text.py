#!/usr/bin/env python3
"""The code in RAM of an RP2040 ELF (pad-rp/src/ram_text.rs, design
§10.3.5): checks that the hot functions are in RAM, and that core 0's
stack still fits, and shows the size.

    ram-text.py ELF [--main pad-rp/src/main.rs] [--calls]

Fails (exit 1):

1. when a function of `MUST` is not in RAM: a renamed function or a
   changed symbol name moves it back to the flash without an error from
   the linker;
2. when core 0's stack does not fit: the code in RAM takes RAM from
   it. Core 0's stack is the RAM from the end of `.uninit` to the top
   (`_stack_end` to `_stack_start`). Its deepest chain: the deepest task
   of core 0 (every task that main.rs does not spawn on core 1), the
   executor, an interrupt, and the margin of tools/stack-frames.py.

`--calls` lists the calls from the code in RAM
into the flash (through the linker's long-branch thunks), each with the
RAM functions that make it: the place to look when a hot path still
reads the flash.

The RAM is at 0x20000000 and the flash at 0x10000000. lld names a thunk
`__Thumbv6MABSLongThunk_<symbol>`; its target is the literal word in it.
"""

import argparse
import importlib.util
import pathlib
import re
import subprocess
import sys

# tools/stack-frames.py: the frames, the call graph and core 1's tasks.
_spec = importlib.util.spec_from_file_location("stack_frames", pathlib.Path(__file__).with_name("stack-frames.py"))
assert _spec and _spec.loader
frames = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(frames)

# Functions that must run from RAM (demangled name patterns). Each one
# is on core 0's input pass or a 1 ms path of either core.
MUST = [
    r"^<embassy_executor::raw::TaskStorage<pad_rp::__input_task_task::",
    r"^<pad_rp::mode::Mode>::encode$",
    r"^<embassy_executor::raw::Executor>::poll$",
    r"^_embassy_time_schedule_wake$",
    r"^TIMER_IRQ_0$",
    r"^USBCTRL_IRQ$",
    # embassy-rp git main (2026-12-11): USBCTRL_IRQ moves an IN transfer
    # on, and every embassy-sync blocking mutex calls this lock.
    r"^<embassy_rp::usb::device::InXfer>::service::<embassy_rp::peripherals::USB>$",
    r"^<embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex>::lock$",
    r"^<embassy_rp::critical_section_impl::RpSpinlockCs as critical_section::Impl>::acquire$",
    r"^_critical_section_1_0_release$",
    r"^compiler_builtins::mem::memcpy$",
    r"^__aeabi_memcpy4$",
    r"^__aeabi_memclr4$",
    # Core 1's LED frame (2026-11-12, host-port gate 2).
    r"^<pad_rp::lights::State>::frame$",
]
# Only in the host-port build.
MUST_HOST_PORT = [
    r"^TIMER_IRQ_1$",
    r"^<rp_pio_usb_host::bus::Bus<embassy_rp::peripherals::PIO0>>::frame_due$",
    r"^<embassy_executor::raw::TaskStorage<pad_rp::host_port::__run_task::",
    # The merge (2026-11-13): core 1's decode of each report, and the
    # stick stage of core 0's pass.
    r"^padii_identity::switch_pro::decode::logical$",
    r"^padii_core::merge::position$",
]

FUNC = re.compile(r"^([0-9a-f]+) <(.+)>:$")
INSN = re.compile(r"^\s*([0-9a-f]+):\s+(\S+)\s*(.*)$")
TARGET = re.compile(r"^([0-9a-f]+) <")
THUNK = "__Thumbv6MABSLongThunk_"


def in_ram(addr: int) -> bool:
    return 0x2000_0000 <= addr < 0x2004_2000


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("elf")
    ap.add_argument("--main", default="pad-rp/src/main.rs")
    ap.add_argument("--calls", action="store_true")
    a = ap.parse_args()
    dis = subprocess.run(
        ["arm-none-eabi-objdump", "-d", "--no-show-raw-insn", "-C", a.elf], check=True, capture_output=True, text=True
    ).stdout
    sections = subprocess.run(
        ["arm-none-eabi-objdump", "-h", a.elf], check=True, capture_output=True, text=True
    ).stdout
    m = re.search(r"\.ram_text\s+([0-9a-f]+)", sections)
    if not m:
        print(f"{a.elf}: no .ram_text section (an RP2350 build?)")
        return 0
    size = int(m.group(1), 16)

    funcs: dict[int, str] = {}
    calls: list[tuple[str, int]] = []
    words: dict[int, int] = {}
    cur: tuple[int, str] | None = None
    for line in dis.splitlines():
        if fm := FUNC.match(line):
            cur = (int(fm.group(1), 16), fm.group(2))
            funcs[cur[0]] = cur[1]
            continue
        im = INSN.match(line)
        if not im or cur is None:
            continue
        addr, op, args = int(im.group(1), 16), im.group(2), im.group(3)
        if op == ".word":
            words[addr] = int(args.split()[0], 16)
        elif op == "bl" and in_ram(cur[0]) and (t := TARGET.match(args)):
            calls.append((cur[1], int(t.group(1), 16)))

    names = set(funcs.values())
    host_port = any(n.startswith("<embassy_executor::raw::TaskStorage<pad_rp::host_port::") for n in names)
    failed = False
    for pattern in MUST + (MUST_HOST_PORT if host_port else []):
        hits = [(addr, n) for addr, n in funcs.items() if re.search(pattern, n)]
        if not hits:
            print(f"error: no function matches {pattern}", file=sys.stderr)
            failed = True
        for addr, n in hits:
            if not in_ram(addr):
                print(f"error: {n[:120]} is in the flash at {addr:#x}, not in RAM", file=sys.stderr)
                failed = True
    print(f"code in RAM: {size} bytes (.ram_text)")

    # 2. Core 0's stack.
    syms = subprocess.run(["arm-none-eabi-nm", a.elf], check=True, capture_output=True, text=True).stdout
    addr_of = {p[2]: int(p[0], 16) for p in (line.split() for line in syms.splitlines()) if len(p) == 3}
    room = addr_of["_stack_start"] - addr_of["_stack_end"]
    g = frames.Graph(dis)
    core1 = frames.core1_tasks(a.main)
    polls = [
        n for n in g.calls
        if n.startswith("<embassy_executor::raw::TaskStorage<pad_rp::") and n.endswith(">>::poll")
        and not any(n.startswith(f"<embassy_executor::raw::TaskStorage<{t}::") for t in core1)
    ]
    deepest, task = max((g.deepest(p)[0], p) for p in polls)
    base = g.deepest(frames.EXECUTOR_POLL)[0] if frames.EXECUTOR_POLL in g.calls else 0
    irq = max(g.deepest(h)[0] for h in g.calls if frames.HANDLER.match(h)) + frames.EXCEPTION_FRAME
    need = deepest + base + irq + frames.INDIRECT_MARGIN
    print(f"core 0's stack: {room} bytes; its deepest chain {need} bytes ({task[:90]}), {room - need} free")
    if need > room:
        print(f"error: core 0's deepest chain is {need} bytes, more than its stack of {room}", file=sys.stderr)
        failed = True

    if a.calls:
        # A thunk's target: the first literal word after its address.
        thunk_target: dict[int, int] = {}
        addrs = sorted(funcs)
        for i, addr in enumerate(addrs):
            if funcs[addr].startswith(THUNK):
                end = addrs[i + 1] if i + 1 < len(addrs) else addr + 16
                for w in range(addr, end, 2):
                    if w in words:
                        thunk_target[addr] = words[w] & ~1
                        break
        out: dict[str, set[str]] = {}
        for caller, target in calls:
            if target in thunk_target:
                target = thunk_target[target]
            if in_ram(target):
                continue
            out.setdefault(funcs.get(target, hex(target)), set()).add(caller)
        print("calls from RAM into the flash:")
        for callee, callers in sorted(out.items()):
            print(f"  {callee[:110]}")
            for c in sorted(callers):
                print(f"      from {c[:100]}")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())

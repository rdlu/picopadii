#!/usr/bin/env python3
"""The stack frames of a Thumb ELF, and two limits on core 1's stack.

    stack-frames.py ELF [--main pad-rp/src/main.rs] [--top 10]

Fails (exit 1) on either check, so a large local or a deep call chain
on core 1 shows at build time and not as a crash on the pad. The size of
core 1's stack is `CORE1_STACK` in pad-rp/src/main.rs (`Stack<N>`).

1. **One frame** (round 9: the boot fault was a frame too large for core
   1): no one function's frame is larger than half of core 1's stack.
2. **The deepest chain** (round M: a macros `Put` overflowed core 1's
   stack, design §10.9.1): the frames that can be on core 1's stack at
   one time fit it. That is the sum of:
   - the base: core 1's entry (`core1_startup`) down to the executor's
     `run`, and the executor's `poll`;
   - the deepest chain of direct calls from the poll function of each
     task that `main.rs` spawns on core 1 (the largest one counts);
   - an interrupt: the deepest handler, and its exception frame;
   - the stack guard at the bottom (up to 63 bytes), and a margin
     for the calls through a pointer, which the graph does not see.

A frame is what the function's code takes from sp, read from
`arm-none-eabi-objdump -d`:

- `push {...}`: 4 bytes for each register;
- `sub sp, #N`: N bytes (the M0+ takes up to 508 at once; several add up);
- `ldr rX, [pc, #..] @ (ADDR ...)` then `add sp, rX`: the literal at ADDR
  (a negative word: -literal bytes), for frames past 508 bytes.

The call graph has the `bl` calls only, and a call through the
linker's long-branch thunk (flash to RAM and back) counts as a call of
its target. A `blx` (a call through a
pointer: a `dyn`, a function pointer) is not in it: the margin is for
those. A cycle (recursion) counts one time.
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
PUSH_REGS = re.compile(r"\b(r\d+|lr)\b")
BL = re.compile(r"^([0-9a-f]+)\b")

# The margin for the calls through a pointer (a `dyn`, `core::fmt`).
INDIRECT_MARGIN = 1024
# The stack guard of embassy-rp at the bottom of core 1's stack: 32 bytes
# on a 32-byte boundary, so up to 63 bytes of the stack.
GUARD = 63
# The exception frame of the M0+: eight words.
EXCEPTION_FRAME = 32
# Core 1's entry, its executor's run loop, and the executor's poll.
CORE1_ENTRY = "embassy_rp::multicore::spawn_core1::core1_startup"
EXECUTOR_RUN = "<embassy_executor::platform::thread::Executor>::run"
EXECUTOR_POLL = "<embassy_executor::raw::Executor>::poll"
# The task of core 1 that every build has: if the check does not find
# it, a name changed.
ALWAYS_TASK = "pad_rp::config_service::__run_task"
# The linker's long-branch thunk between the flash and the RAM.
THUNK = "__Thumbv6MABSLongThunk_"
# An interrupt handler: a vector name (`PIO0_IRQ_0`, `TIMER_IRQ_1`).
HANDLER = re.compile(r"^[A-Z][A-Z0-9_]*$")


class Graph:
    """The frames and the direct calls of each function."""

    def __init__(self, disassembly: str):
        words: dict[int, int] = {}
        funcs: list[tuple[int, str, list[tuple[str, str]]]] = []
        for line in disassembly.splitlines():
            m = FUNC.match(line)
            if m:
                funcs.append((int(m.group(1), 16), m.group(2), []))
                continue
            m = INSN.match(line)
            if not m:
                continue
            addr, op, args = int(m.group(1), 16), m.group(2), m.group(3)
            if op == ".word":
                words[addr] = int(args.split()[0], 16)
            elif funcs:
                funcs[-1][2].append((op, args))
        names = {addr: name for addr, name, _ in funcs}
        # A long-branch thunk of the linker (a call between the flash and
        # the code in RAM, src/ram_text.rs): a `bl` to it is a call of
        # its target, the literal word in it.
        starts = sorted(names)
        for i, addr in enumerate(starts):
            if not names[addr].startswith(THUNK):
                continue
            end = starts[i + 1] if i + 1 < len(starts) else addr + 16
            target = next((words[w] & ~1 for w in range(addr, end, 2) if w in words), None)
            if target in names:
                names[addr] = names[target]
        self.frame: dict[str, int] = {}
        self.pushed: dict[str, int] = {}
        self.calls: dict[str, set[str]] = {}
        for _, name, insns in funcs:
            local, pushed, regs, calls = 0, 0, {}, set()
            for op, args in insns:
                if op == "push":
                    pushed += 4 * len(PUSH_REGS.findall(args))
                elif op == "sub" and (m := SUB_SP.match(args)):
                    local += int(m.group(1))
                elif op == "ldr" and (m := LDR_PC.match(args)):
                    regs[m.group(1)] = int(m.group(2), 16)
                elif op == "add" and (m := ADD_SP_REG.match(args)) and m.group(1) in regs:
                    w = words.get(regs[m.group(1)])
                    if w is not None and w & 0x8000_0000:
                        local += (1 << 32) - w
                elif op == "bl" and (m := BL.match(args)):
                    target = names.get(int(m.group(1), 16))
                    if target is not None and target != name:
                        calls.add(target)
            # A name can occur twice (two copies): keep the larger.
            self.frame[name] = max(self.frame.get(name, 0), local)
            self.pushed[name] = max(self.pushed.get(name, 0), pushed + local)
            self.calls.setdefault(name, set()).update(calls)
        self._deep: dict[str, tuple[int, list[str]]] = {}

    def names(self, pattern: str) -> list[str]:
        return [n for n in self.calls if re.search(pattern, n)]

    def deepest(self, name: str) -> tuple[int, list[str]]:
        """The bytes and the functions of the deepest chain from `name`."""
        # Iterative depth-first search: chains are deep for Python's stack.
        on_path: set[str] = set()
        stack: list[tuple[str, iter]] = [(name, iter(sorted(self.calls.get(name, ()))))]
        on_path.add(name)
        best_child: dict[str, tuple[int, list[str]]] = {name: (0, [])}
        while stack:
            node, it = stack[-1]
            child = next(it, None)
            if child is None:
                stack.pop()
                on_path.discard(node)
                d, chain = best_child.pop(node)
                self._deep[node] = (self.pushed.get(node, 0) + d, [node, *chain])
                if stack:
                    parent = stack[-1][0]
                    pd, _ = best_child[parent]
                    if self._deep[node][0] > pd:
                        best_child[parent] = self._deep[node]
                continue
            if child in self._deep:
                pd, _ = best_child[node]
                if self._deep[child][0] > pd:
                    best_child[node] = self._deep[child]
                continue
            if child in on_path:
                continue  # A cycle: counted one time.
            on_path.add(child)
            best_child[child] = (0, [])
            stack.append((child, iter(sorted(self.calls.get(child, ())))))
        return self._deep[name]

    def path_to(self, start: str, goal: str) -> list[str] | None:
        """The largest chain from `start` to a function that starts with
        `goal` (the executor's `run` that `start` reaches)."""
        best: list[str] | None = None
        best_n = -1
        todo: list[list[str]] = [[start]]
        while todo:
            path = todo.pop()
            if len(path) > 8:
                continue
            last = path[-1]
            if last.startswith(goal):
                n = sum(self.pushed.get(f, 0) for f in path)
                if n > best_n:
                    best, best_n = path, n
                continue
            for c in self.calls.get(last, ()):
                if c not in path:
                    todo.append([*path, c])
        return best


def core1_stack(main_rs: str) -> int:
    with open(main_rs) as f:
        m = re.search(r"CORE1_STACK:\s*StaticCell<Stack<(\d+)>>", f.read())
    if not m:
        sys.exit(f"{main_rs}: no CORE1_STACK")
    return int(m.group(1))


def core1_tasks(main_rs: str) -> list[str]:
    """The tasks that main.rs spawns in core 1's closure, as the names of
    their poll functions (`link::events` -> `pad_rp::link::__events_task`)."""
    with open(main_rs) as f:
        text = f.read()
    start = text.find("spawn_core1(")
    end = text.find("\n    });", start)
    if start < 0 or end < 0:
        sys.exit(f"{main_rs}: no spawn_core1 closure")
    out = []
    for path in re.findall(r"spawner\.spawn\(\s*([\w:]+)\(", text[start:end]):
        *module, func = path.split("::")
        out.append("::".join(["pad_rp", *module, f"__{func}_task"]))
    if not out:
        sys.exit(f"{main_rs}: no task spawned on core 1")
    return out


def show(g: Graph, chain: list[str], indent: str = "    ") -> None:
    total = 0
    for f in chain:
        total += g.pushed.get(f, 0)
        print(f"{indent}{g.pushed.get(f, 0):6} {total:6}  {f[:110]}")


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
    g = Graph(dis)
    stack = core1_stack(a.main)
    failed = False

    # 1. One frame.
    limit = stack // 2
    f = sorted(((n, s) for n, s in g.frame.items() if s), key=lambda kv: -kv[1])
    print(f"stack frames (limit {limit} bytes, half of core 1's stack):")
    for name, n in f[: a.top]:
        print(f"  {n:6}  {name[:110]}")
    for name, n in f:
        if n > limit:
            print(f"error: {name}: a frame of {n} bytes, more than {limit}", file=sys.stderr)
            failed = True

    # 2. The deepest chain on core 1.
    entry = g.names("^" + re.escape(CORE1_ENTRY))
    if len(entry) != 1:
        sys.exit(f"{a.elf}: {len(entry)} functions {CORE1_ENTRY}, not one")
    base = g.path_to(entry[0], EXECUTOR_RUN)
    if base is None:
        sys.exit(f"{a.elf}: no call from {CORE1_ENTRY} to {EXECUTOR_RUN}")
    base = [*base, EXECUTOR_POLL]
    base_n = sum(g.pushed.get(fn, 0) for fn in base)
    tasks, absent = [], []
    for t in core1_tasks(a.main):
        polls = g.names(r"^<embassy_executor::raw::TaskStorage<" + re.escape(t) + r"::")
        polls = [p for p in polls if p.endswith(">>::poll")]
        if len(polls) > 1:
            sys.exit(f"{a.elf}: {len(polls)} poll functions of the task {t}, not one")
        if polls:
            tasks.append((t, *g.deepest(polls[0])))
        else:
            absent.append(t)  # A task of a feature that this build does not have.
    if not any(t == ALWAYS_TASK for t, _, _ in tasks):
        sys.exit(f"{a.elf}: no poll function of the task {ALWAYS_TASK}")
    tasks.sort(key=lambda t: -t[1])
    irq = max(((h, *g.deepest(h)) for h in g.calls if HANDLER.match(h)), key=lambda h: h[1])
    irq_n = irq[1] + EXCEPTION_FRAME
    # The direct calls from core 1's entry: the spawn of the tasks (a
    # task's future is built on the stack before it goes into its pool).
    spawn_n, spawn = g.deepest(entry[0])
    deepest = max(base_n + tasks[0][1], spawn_n)
    worst = deepest + irq_n + GUARD + INDIRECT_MARGIN
    print(f"core 1's deepest chain (limit {stack} bytes, core 1's stack):")
    print(f"  {base_n:6}  the base: core 1's entry, the executor")
    for t, n, _ in tasks:
        print(f"  {n:6}  the task {t}")
    for t in absent:
        print(f"       -  the task {t}: not in this build")
    print(f"  ({spawn_n:4})  the spawn: the direct calls from core 1's entry")
    print(f"  {irq_n:6}  an interrupt: {irq[0]} and its exception frame")
    print(f"  {GUARD + INDIRECT_MARGIN:6}  the stack guard and the margin for calls through a pointer")
    print(f"  {worst:6}  in all (the base and the deepest task, or the spawn), {stack - worst} bytes free")
    if worst > stack:
        print(f"error: core 1's deepest chain is {worst} bytes, more than its stack of {stack}", file=sys.stderr)
        if spawn_n > base_n + tasks[0][1]:
            print("the spawn:")
            show(g, spawn)
        else:
            print("the base:")
            show(g, base)
            print(f"the task {tasks[0][0]}:")
            show(g, tasks[0][2])
        failed = True
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())

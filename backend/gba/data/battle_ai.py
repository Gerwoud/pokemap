"""The trainers' battle AI, as the game stores it: small scripts that raise or lower the score of
each move. A table of 32 scripts (one per AI flag of a trainer) comes right before the first one."""
from __future__ import annotations

import struct

ROM_BASE = 0x8000000
FLAGS = 32

# Arguments per command: b, h, w = number of 1, 2 or 4 bytes; B, H = pointer to a list of bytes or
# halfwords; p = where to go on; v = pointer to a number, never used by the scripts themselves.
ARGS = {
    **dict.fromkeys(range(0x00, 0x04), "bp"), 0x04: "b", **dict.fromkeys(range(0x05, 0x09), "bbp"),
    **dict.fromkeys(range(0x09, 0x11), "bwp"), **dict.fromkeys(range(0x11, 0x15), "bp"),
    **dict.fromkeys(range(0x15, 0x19), "vp"), 0x19: "hp", 0x1A: "hp", 0x1B: "Bp", 0x1C: "Bp", 0x1D: "Hp",
    0x1E: "Hp", 0x1F: "p", 0x20: "p", 0x22: "b", 0x25: "b", **dict.fromkeys(range(0x26, 0x2A), "bp"),
    0x2C: "b", 0x2F: "b", 0x31: "bp", 0x34: "bwp", 0x35: "bwp", 0x37: "bp", 0x38: "bp",
    **dict.fromkeys(range(0x39, 0x3D), "bbbp"), 0x3D: "p", 0x3E: "p", 0x3F: "bhp", 0x40: "bhp",
    **dict.fromkeys(range(0x41, 0x44), "bbp"), 0x44: "bp", 0x46: "p", 0x48: "b", 0x49: "b", 0x4A: "b",
    0x4B: "b", 0x4D: "b", 0x51: "b", 0x58: "p", 0x59: "p", 0x5B: "bp", 0x5C: "p", 0x5D: "p", 0x5E: "p",
    0x5F: "bb", 0x60: "bb", 0x61: "bp", 0x62: "bhp",
}
SIZE = {"b": 1, "h": 2}  # everything else is 4 bytes
GOTO, END, LAST = 0x59, 0x5A, 0x62


def find_scripts(d: bytes) -> list[int] | None:
    """Where the script of each flag starts: 32 pointers directly followed by the first script."""
    for at in range(0, len(d) - FLAGS * 4, 4):
        first = ROM_BASE + at + FLAGS * 4
        if d[at + 3] != 8 or struct.unpack_from("<I", d, at)[0] != first:
            continue
        starts = struct.unpack_from(f"<{FLAGS}I", d, at)
        # The flags nobody uses all share one empty script.
        if all(first <= x < first + 0x4000 for x in starts) and len(set(starts[10:29])) == 1:
            return [x - ROM_BASE for x in starts]
    return None


def _list(d: bytes, at: int, size: int) -> list[int]:
    out, stop = [], (1 << (8 * size)) - 1
    while (n := int.from_bytes(d[at:at + size], "little")) != stop:
        out.append(n)
        at += size
    return out


def read_ai(d: bytes) -> dict | None:
    """{"start": index into code per flag, "code": [[command, arguments...]]}. A command goes on with
    the next one; where to go on is an index too, or -1 for "stop"."""
    starts = find_scripts(d)
    if not starts:
        return None
    seen: dict[int, list] = {}
    todo = list(starts)
    while todo:
        at = todo.pop()
        while at not in seen:
            op = d[at]
            if op > LAST:
                return None
            args, i = [], at + 1
            for kind in ARGS.get(op, ""):
                size = SIZE.get(kind, 4)
                n = int.from_bytes(d[i:i + size], "little")
                i += size
                if kind == "p":
                    n = ("to", n - ROM_BASE if n else -1)
                    if n[1] >= 0:
                        todo.append(n[1])
                elif kind in "BH":
                    n = _list(d, n - ROM_BASE, 1 if kind == "B" else 2)
                args.append(n)
            seen[at] = [op, *args]
            if op in (GOTO, END):
                break
            at = i
    index = {at: k for k, at in enumerate(sorted(seen))}
    index[-1] = -1
    code = [[index[a[1]] if isinstance(a, tuple) else a for a in seen[at]] for at in sorted(seen)]
    return {"start": [index[s] for s in starts], "code": code}

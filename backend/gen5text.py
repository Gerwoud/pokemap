"""Gen 5 (Black/White) message files: UTF-16 text, each string XOR-ed with a rolling key
that starts from its last character."""
from __future__ import annotations

import struct


def decode_msgs5(d: bytes) -> list[str]:
    n_sections, n_entries, _sec_size, _unk, sec_off = struct.unpack_from("<HHIII", d, 0)
    if n_sections == 0:
        return []
    out = []
    base = sec_off
    for i in range(n_entries):
        off, ln = struct.unpack_from("<IH", d, base + 4 + i * 8)
        p = base + off
        if ln == 0 or p + ln * 2 > len(d):
            out.append("")
            continue
        enc = struct.unpack_from(f"<{ln}H", d, p)
        key = enc[-1] ^ 0xFFFF
        dec = [0] * ln
        for j in range(ln - 1, -1, -1):
            dec[j] = enc[j] ^ key
            key = ((key >> 3) | (key << 13)) & 0xFFFF
        s, j = [], 0
        while j < ln:
            c = dec[j]
            if c == 0xFFFF:
                break
            if c == 0xFFFE:
                s.append("\n")
            elif c == 0xF000 and j + 2 < ln:  # control code: command, arg count, args
                j += 3 + dec[j + 2]
                continue
            elif c < 0xD800 or c >= 0xE000:
                s.append({0x2467: "×", 0x2469: "é"}.get(c, chr(c)))
            j += 1
        out.append("".join(s))
    return out

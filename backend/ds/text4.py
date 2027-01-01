"""The text of Platinum, HeartGold and SoulSilver: message files and their character codes."""
from __future__ import annotations

import struct

# Gen 4 character codes (the common part of the table).
_CHARS = {0x1DE: " ", 0x188: "é", 0x1AB: "!", 0x1AC: "?", 0x1AD: ",", 0x1AE: ".", 0x1AF: "…", 0x1B1: "/",
          0x1B2: "‘", 0x1B3: "’", 0x1B4: "“", 0x1B5: "”", 0x1B9: "(", 0x1BA: ")", 0x1BB: "♂", 0x1BC: "♀",
          0x1BD: "+", 0x1BE: "-", 0x1BF: "*", 0x1C0: "#", 0x1C1: "=", 0x1C2: "&", 0x1C3: "~", 0x1C4: ":",
          0x1C5: ";", 0xE000: "\n", 0x25BC: "\n", 0x25BD: "\n"}
for _i in range(10):
    _CHARS[0x121 + _i] = chr(48 + _i)
for _i in range(26):
    _CHARS[0x12B + _i] = chr(65 + _i)
    _CHARS[0x145 + _i] = chr(97 + _i)


def decode_msgs(d: bytes) -> list[str]:
    """A Gen 4 message file: entry table and text are both XOR-encrypted."""
    count, seed = struct.unpack_from("<HH", d, 0)
    out = []
    for i in range(count):
        k = (seed * 0x2FD * (i + 1)) & 0xFFFF
        k2 = k | (k << 16)
        off, ln = struct.unpack_from("<II", d, 4 + i * 8)
        off, ln = off ^ k2, ln ^ k2
        key, s, j = (0x91BD3 * (i + 1)) & 0xFFFF, [], 0
        codes = []
        for j in range(ln):
            if off + j * 2 + 2 > len(d):
                break
            codes.append(struct.unpack_from("<H", d, off + j * 2)[0] ^ key)
            key = (key + 0x493D) & 0xFFFF
        j = 0
        while j < len(codes):
            c = codes[j]
            if c == 0xFFFF:
                break
            if c == 0xFFFE and j + 2 < len(codes):  # variable: command, arg count, args
                j += 3 + codes[j + 2]
                continue
            s.append(_CHARS.get(c, ""))
            j += 1
        out.append("".join(s))
    return out

"""Red, Blue and Yellow's text: names, and dialogue with its control codes and far text followed."""
from __future__ import annotations

from gb1.rom import Gb1Rom


CHARS = {0x7F: " ", 0x9A: "(", 0x9B: ")", 0x9C: ":", 0x9D: ";", 0x9E: "[", 0x9F: "]", 0xBA: "é", 0xBB: "'d",
         0xBC: "'l", 0xBD: "'s", 0xBE: "'t", 0xBF: "'v", 0xE0: "'", 0xE1: "Pk", 0xE2: "Mn", 0xE3: "-", 0xE4: "'r",
         0xE5: "'m", 0xE6: "?", 0xE7: "!", 0xE8: ".", 0xEF: "♂", 0xF0: "¥", 0xF1: "×", 0xF2: ".", 0xF3: "/",
         0xF4: ",", 0xF5: "♀", 0x70: "‘", 0x71: "’", 0x72: "“", 0x73: "”", 0x75: "…",
         0x4A: "POKéMON", 0x52: "PLAYER", 0x53: "RIVAL", 0x54: "POKé", 0x56: "……", 0x5B: "PC", 0x5C: "TM",
         0x5D: "TRAINER", 0x5E: "ROCKET", 0x5F: ".", 0x4F: "\n", 0x51: "\n\n", 0x55: "\n", 0x49: "\n\n", 0x4E: "\n"}
# Text commands and how many bytes follow them (macros/scripts/text.asm)
TX_ARGS = {0x01: 2, 0x02: 3, 0x03: 2, 0x04: 4, 0x05: 0, 0x06: 0, 0x07: 0, 0x09: 3, 0x0A: 0, 0x0C: 1, 0x0D: 0,
           **{k: 0 for k in range(0x0B, 0x17) if k not in (0x0C, 0x0D)}}
CHARS.update({0x80 + i: chr(65 + i) for i in range(26)})
CHARS.update({0xA0 + i: chr(97 + i) for i in range(26)})
CHARS.update({0xF6 + i: str(i) for i in range(10)})


def chars(rom: Gb1Rom, o: int, limit: int = 20) -> str:
    out = []
    for b in rom.data[o:o + limit]:
        if b == 0x50:
            break
        out.append(CHARS.get(b, ""))
    return "".join(out)


def text_at(rom: Gb1Rom, o: int, depth: int = 0, ram: dict[int, str] | None = None) -> str:
    """A text script as plain text, following text_far, up to its end or the first bit of code.
    ram: what the game would have put at the addresses text_ram prints (names)."""
    d, out = rom.data, []
    for _ in range(64):
        if not 0 <= o < len(d) - 8:
            break
        c = d[o]
        if c == 0x00:  # text: characters up to "@"
            o += 1
            while o < len(d) and d[o] != 0x50:
                if d[o] in (0x57, 0x58):  # done, prompt: the end
                    return _tidy(out)
                if d[o] == 0x5F:  # the end of a Pokédex entry, shown as a full stop
                    return _tidy(out + ["."])
                if d[o] in (0x4E, 0x4F, 0x55, 0x49) and len(out) > 1 and out[-1] == "-" and out[-2].isalpha():
                    out.pop()  # a word broken over two lines
                else:
                    out.append(CHARS.get(d[o], ""))
                o += 1
            o += 1
        elif c == 0x17 and depth < 4:  # text_far
            out.append(text_at(rom, rom.offset(d[o + 3], rom.u16(o + 1)), depth + 1, ram))
            o += 4
        elif c in TX_ARGS:
            if c == 0x01 and ram and rom.u16(o + 1) in ram:
                out.append(ram[rom.u16(o + 1)])
            elif c in (0x01, 0x02, 0x09):
                out.append("…")  # a number or name the game fills in
            o += 1 + TX_ARGS[c]
        else:  # end, or code
            break
    return _tidy(out)


def _tidy(out: list[str]) -> str:
    return " ".join("".join(out).replace("\n\n", "\x00").replace("\n", " ").split()).replace("\x00", "\n").replace(" \n", "\n").replace("\n ", "\n")


def names(rom: Gb1Rom, at: int, count: int) -> list[str]:
    """Names ended by "@", one after the other."""
    out, o = [], at
    for _ in range(count):
        end = rom.data.index(0x50, o)
        out.append(chars(rom, o, end - o + 1))
        o = end + 1
    return out

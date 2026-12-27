"""Gold, Silver and Crystal's text: name lists, and dialogue with its control codes as plain text."""
from __future__ import annotations

from gbc.rom import GbcRom


# Text control codes, as plain text
TEXT = {0x4F: "\n", 0x51: "\n\n", 0x55: "\n", 0x52: "PLAYER", 0x53: "RIVAL", 0x54: "POKé", 0x56: "……", 0x5B: "PC",
        0x5C: "TM", 0x5D: "TRAINER", 0x5E: "ROCKET", 0x5F: ".", 0x4A: "Pk Mn", 0x49: "POKéMON"}


def names_list(rom: GbcRom, at: int, count: int) -> list[str]:
    """A list of names, each ended by "@", one after the other."""
    out, o = [], at
    for _ in range(count):
        end = rom.data.index(0x50, o)
        out.append(rom.text(o, end - o + 1))
        o = end + 1
    return out


def text_at(rom: GbcRom, o: int, limit: int = 600) -> str:
    """A text script as plain text: its first text command, up to its end. A word broken over
    two lines ("ex-" / "pecting") is joined again."""
    d = rom.data
    if d[o] == 0x00:  # text_start
        o += 1
    out = []
    for b in d[o:o + limit]:
        if b in (0x50, 0x57, 0x58):  # end, done, prompt
            break
        if b in (0x4F, 0x55) and out and out[-1] == "-" and len(out) > 1 and out[-2].isalpha():
            out.pop()  # a hyphenated line break
            continue
        out.append(TEXT[b] if b in TEXT else _char(b))
    return " ".join("".join(out).replace("\n\n", "\x00").replace("\n", " ").split()).replace("\x00", "\n")


def description_at(rom: GbcRom, o: int) -> str:
    """A move's description: lines ended by "next", the whole by "@". A word broken over two lines
    ("fore-" / "legs") is joined again."""
    lines = []
    while len(lines) < 8 and o < len(rom.data):
        end = o
        while end < len(rom.data) and rom.data[end] not in (0x4E, 0x50):
            end += 1
        lines.append(rom.text(o, end - o))
        if end >= len(rom.data) or rom.data[end] == 0x50:
            break
        o = end + 1
    out = ""
    for line in lines:
        if out.endswith("-") and len(out) > 1 and out[-2].isalpha():
            out = out[:-1] + line
        else:
            out = f"{out} {line}" if out else line
    return " ".join(out.split()).replace("POKéMON", "Pokémon")


def _char(b: int) -> str:
    from gbc.rom import CHARS
    return CHARS.get(b, "")

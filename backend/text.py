"""Decoding of in-game dialogue (signs, NPCs, trainers): the full Gen 3 English charset plus
line breaks, placeholders like {PLAYER} and the formatting control codes."""
from __future__ import annotations

CHARS = {
    0x00: " ", 0x01: "À", 0x02: "Á", 0x03: "Â", 0x04: "Ç", 0x05: "È", 0x06: "É", 0x07: "Ê", 0x08: "Ë",
    0x09: "Ì", 0x0B: "Î", 0x0C: "Ï", 0x0D: "Ò", 0x0E: "Ó", 0x0F: "Ô", 0x10: "Œ", 0x11: "Ù", 0x12: "Ú",
    0x13: "Û", 0x14: "Ñ", 0x15: "ß", 0x16: "à", 0x17: "á", 0x19: "ç", 0x1A: "è", 0x1B: "é", 0x1C: "ê",
    0x1D: "ë", 0x1E: "ì", 0x20: "î", 0x21: "ï", 0x22: "ò", 0x23: "ó", 0x24: "ô", 0x25: "œ", 0x26: "ù",
    0x27: "ú", 0x28: "û", 0x29: "ñ", 0x2A: "º", 0x2B: "ª", 0x2D: "&", 0x2E: "+", 0x34: "Lv", 0x35: "=",
    0x36: ";", 0x51: "¿", 0x52: "¡", 0x53: "PK", 0x54: "MN", 0x5A: "Í", 0x5B: "%", 0x5C: "(", 0x5D: ")",
    0x68: "â", 0x6F: "í", 0x79: "↑", 0x7A: "↓", 0x7B: "←", 0x7C: "→", 0x85: "<", 0x86: ">",
    0xAB: "!", 0xAC: "?", 0xAD: ".", 0xAE: "-", 0xAF: "·", 0xB0: "…", 0xB1: "“", 0xB2: "”", 0xB3: "‘",
    0xB4: "’", 0xB5: "♂", 0xB6: "♀", 0xB7: "₽", 0xB8: ",", 0xB9: "×", 0xBA: "/", 0xEF: "▶", 0xF0: ":",
    0xF1: "Ä", 0xF2: "Ö", 0xF3: "Ü", 0xF4: "ä", 0xF5: "ö", 0xF6: "ü",
}
for _i in range(10):
    CHARS[0xA1 + _i] = str(_i)
for _i in range(26):
    CHARS[0xBB + _i] = chr(ord("A") + _i)
    CHARS[0xD5 + _i] = chr(ord("a") + _i)

PLACEHOLDERS = {1: "{PLAYER}", 2: "…", 3: "…", 4: "…", 5: "", 6: "{RIVAL}", 7: "{VERSION}",
                8: "AQUA", 9: "MAGMA", 10: "ARCHIE", 11: "MAXIE", 12: "KYOGRE", 13: "GROUDON"}
# Control codes after 0xFC: number of argument bytes to skip.
CONTROL_ARGS = {0x01: 1, 0x02: 1, 0x03: 1, 0x04: 3, 0x05: 1, 0x06: 1, 0x07: 0, 0x08: 1, 0x09: 0,
                0x0A: 0, 0x0B: 2, 0x0C: 1, 0x0D: 1, 0x0E: 1, 0x0F: 0, 0x10: 2, 0x11: 1, 0x12: 1,
                0x13: 1, 0x14: 1, 0x15: 0, 0x16: 0, 0x17: 0, 0x18: 0}
KEYS = {0: "A", 1: "B", 2: "L", 3: "R", 4: "START", 5: "SELECT", 6: "+", 7: "+", 8: "+", 9: "+"}


def decode_dialogue(data: bytes, start: int, limit: int = 1200, version: str = "",
                    strvars: dict[int, str] | None = None) -> str | None:
    """Decode a text box string. Paragraph breaks become blank lines, other line breaks
    become newlines. `strvars` fills STR_VAR_1-3 (placeholders 2-4) when they're known.
    Returns None when the bytes don't look like text."""
    out: list[str] = []
    i, end = start, min(start + limit, len(data))
    unknown = 0
    while i < end:
        b = data[i]
        i += 1
        if b == 0xFF:
            text = "".join(out).strip()
            return text if text and unknown <= 2 else None
        if b == 0xFE or b == 0xFA:
            out.append("\n")
        elif b == 0xFB:
            out.append("\n\n")
        elif b == 0xFD:
            ph = data[i] if i < end else 0
            i += 1
            if strvars and ph in strvars:
                out.append(strvars[ph])
            else:
                out.append(version if ph == 7 and version else PLACEHOLDERS.get(ph, ""))
        elif b == 0xFC:
            code = data[i] if i < end else 0
            i += 1 + CONTROL_ARGS.get(code, 0)
        elif b == 0xF8:  # button icon
            out.append(KEYS.get(data[i] if i < end else 0, ""))
            i += 1
        elif b == 0xF9:  # extra symbol
            i += 1
        else:
            ch = CHARS.get(b)
            if ch is None:
                unknown += 1
                continue
            out.append(ch)
    return None


def version_name(code: str) -> str:
    return {"BPR": "FIRE RED", "BPG": "LEAF GREEN", "AXV": "RUBY", "AXP": "SAPPHIRE", "BPE": "EMERALD"}.get(code[:3], "")


def tidy(text: str) -> str:
    """Paragraphs separated by blank lines; lines within a paragraph joined, as players read them."""
    paras = [" ".join(line.strip() for line in p.split("\n") if line.strip()) for p in text.split("\n\n")]
    return "\n\n".join(p.replace("POKéMON", "Pokémon").replace("PKMN", "Pokémon") for p in paras if p)

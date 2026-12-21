"""In-game trades: the table of Pokémon NPCs trade you, found by structure.

Each entry (60 bytes) is {nickname[11], species, IVs[6], ability, OT id, contest stats,
personality, held item, mail, OT name[11], OT gender, sheen, requested species}. The table
is the longest run of entries whose names decode and whose species and IVs are valid.
The NPC doing a trade passes the entry's index in a special variable (see npcs.py).
"""
from __future__ import annotations

import struct

import numpy as np

from gba.rom import Rom, decode_text

TRADE_SIZE = 60
MAX_SPECIES = 411
STAT_NAMES = ["HP", "Atk", "Def", "Spe", "SpA", "SpD"]


def _entry(d: bytes, o: int) -> dict | None:
    if o + TRADE_SIZE > len(d):
        return None
    nick, ot = decode_text(d, o, 11), decode_text(d, o + 43, 11)
    if not nick or not ot or not nick.strip():
        return None
    species, request = struct.unpack_from("<H", d, o + 12)[0], struct.unpack_from("<H", d, o + 56)[0]
    ivs = d[o + 14:o + 20]
    if not (1 <= species <= MAX_SPECIES and 1 <= request <= MAX_SPECIES) or max(ivs) > 31 or d[o + 54] > 1:
        return None
    return {"nickname": nick, "species": species, "request": request,
            "ivs": dict(zip(STAT_NAMES, ivs)), "otId": struct.unpack_from("<I", d, o + 24)[0] & 0xFFFF,
            "item": struct.unpack_from("<H", d, o + 40)[0], "ot": ot, "otGender": "female" if d[o + 54] else "male"}


def find_trades(rom: Rom, species_names: dict[int, str], item_names: dict[int, str]) -> list[dict]:
    d = bytes(rom.data)
    # Candidates: 4-byte aligned starts whose nickname begins with a letter and whose
    # species (+12) and requested species (+56) are valid.
    n = (len(d) - TRADE_SIZE) // 4
    arr = np.frombuffer(d[: len(d) // 2 * 2], dtype="<u2")
    first = np.frombuffer(d, dtype=np.uint8)[0:n * 4:4]
    sp, req = arr[6:6 + n * 2:2], arr[28:28 + n * 2:2]
    ok = (first >= 0xBB) & (first <= 0xEE) & (sp >= 1) & (sp <= MAX_SPECIES) & (req >= 1) & (req <= MAX_SPECIES)
    best: list[dict] = []
    best_end = 0
    for k in np.flatnonzero(ok):
        o = int(k) * 4
        if o < best_end:
            continue
        run, p = [], o
        while (e := _entry(d, p)) is not None:
            run.append(e)
            p += TRADE_SIZE
        if len(run) >= 3 and len(run) > len(best):
            best, best_end = run, p
    if not best:
        return []
    for e in best:
        e["name"] = species_names.get(e["species"], f"#{e['species']}")
        e["requestName"] = species_names.get(e["request"], f"#{e['request']}")
        e["itemName"] = item_names.get(e["item"], "") if e["item"] else ""
    return best

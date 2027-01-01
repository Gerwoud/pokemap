"""What the team simulator needs from a Gen 3 ROM: move effects, the type chart, base stats and
learnsets, and every trainer's team exactly as the game builds it.

The battles themselves run in the browser (frontend/js/sim/battle.js).
"""
from __future__ import annotations

import struct

from gba.data.battle_ai import read_ai
from gba.data.dex import MAX_MOVE, MOVE_SIZE, NUM_TMS, STATS_SIZE
from gba.rom import Rom, decode_text, encode_text
from gba.data.trainers import TRAINER_SIZE

CHART_START = bytes([0, 5, 5, 0, 8, 5, 10, 10, 5])  # Normal on Rock and Steel, Fire on Fire: half
NAME_END = 0xFF
SPECIES_NAME_LEN = 11


class BattleData:
    def __init__(self, rom: Rom, dex, trainers, species_names: dict[int, str], items: dict[int, dict]):
        if dex is None or dex.stats is None or dex.moves is None or trainers is None or trainers.table is None:
            raise ValueError("no battle data")
        self.rom, self.dex, self.trainers = rom, dex, trainers
        self.d = bytes(rom.data)
        self.names_base = self._species_names(species_names)
        self.holds = {i: v["hold"] for i, v in items.items() if v["hold"]}  # held item -> what it does
        self.ai = read_ai(self.d)
        if self.ai:
            # Every game but Emerald has a bug: the scripts always hear "yes" to "does the player have a move like...?"
            self.ai["kanto"] = rom.code[:3] != "BPE"  # the AI with the bugs only Emerald fixed: Kanto's games, and Ruby and Sapphire too
            # When you couldn't move, the last move is number 65535, and the game reads whatever is there.
            at = dex.moves + 0xFFFF * MOVE_SIZE
            self.ai["noMove"] = list(self.d[at:at + 3]) if at + 3 <= len(self.d) else [0, 0, 0]  # effect, power, type
        self._json = None

    def _species_names(self, names: dict[int, str]) -> int:
        """The species name table: the raw letters decide each trainer Pokémon's nature."""
        at = self.d.find(encode_text("BULBASAUR"))
        while at >= 0:
            if decode_text(self.d, at + SPECIES_NAME_LEN, SPECIES_NAME_LEN) == "IVYSAUR":
                return at - SPECIES_NAME_LEN
            at = self.d.find(encode_text("BULBASAUR"), at + 1)
        raise ValueError("no species names")

    def chart(self) -> list[list[int]]:
        """[attacking type, defending type, multiplier x10] in the ROM's order. The game applies
        them one by one and rounds down each time, so the order matters."""
        at, out = self.d.find(CHART_START), []
        if at < 0:
            raise ValueError("no type chart")
        while self.d[at] != 0xFF:
            if self.d[at] != 0xFE:  # marks the entries Foresight cancels, which follow it
                out.append(list(self.d[at:at + 3]))
            at += 3
        return out

    def _raw_sum(self, at: int, most: int) -> int:
        """Sum of a name's letters as stored."""
        end = self.d.find(NAME_END, at, at + most)
        return sum(self.d[at:end if end >= 0 else at + most])

    def _level_moves(self, species: int) -> list[list[int]]:
        return [[m["level"], m["id"]] for m in self.dex._learnset(species)]

    def _moves_at(self, species: int, level: int) -> list[int]:
        """What a Pokémon created at a level knows: the last four moves it learned."""
        moves: list[int] = []
        for lv, mv in self._level_moves(species):
            if lv > level:
                break
            if mv not in moves:
                moves = (moves + [mv])[-4:]
        return moves

    def trainer(self, tid: int) -> dict:
        d, o = self.d, self.trainers.table + tid * TRAINER_SIZE
        flags, gender_music, size, party = d[o], d[o + 2], d[o + 32], self.rom.ptr(o + 36)
        stride = 16 if flags & 1 else 8
        double = bool(d[o + 24])
        # The game makes the personality value from the letters of the names, adding up through
        # the team. Its low byte is always even, so everyone has their first ability.
        low = 0x80 if double else 0x78 if gender_music & 0x80 else 0x88
        name_sum, mons = 0, []
        for k in range(size):
            p = party + k * stride
            iv, level, species = struct.unpack_from("<HHH", d, p)
            level &= 0xFF
            name_sum += self._raw_sum(o + 4, 12) + self._raw_sum(self.names_base + species * SPECIES_NAME_LEN, SPECIES_NAME_LEN)
            personality = (low + (name_sum << 8)) & 0xFFFFFFFF
            item = struct.unpack_from("<H", d, p + 6)[0] if flags & 2 else 0
            moves = [m for m in struct.unpack_from("<4H", d, p + (8 if flags & 2 else 6)) if m] if flags & 1 else \
                self._moves_at(species, level)
            mons.append({"species": species, "level": level, "iv": (iv & 0xFF) * 31 // 255, "nature": personality % 25,
                         "item": item, "moves": moves})
        about = self.trainers.trainer(tid)
        return {"class": about["class"], "name": about["name"], "pic": about["pic"], "ai": struct.unpack_from("<I", d, o + 28)[0], "double": double,
                "items": [i for i in struct.unpack_from("<4H", d, o + 16) if i], "mons": mons}

    def to_json(self) -> dict:
        if self._json is None:
            d, dex = self.d, self.dex
            moves = {}
            for m in range(1, MAX_MOVE + 1):
                eff, power, kind, acc, pp, chance, target, prio, flags = struct.unpack_from("<7BbB", d, dex.moves + m * MOVE_SIZE)
                moves[m] = {"name": dex.move_name(m), "effect": eff, "power": power, "type": kind, "acc": acc, "pp": pp,
                            "chance": chance, "target": target, "prio": prio, "flags": flags}
            species = {}
            for sp in range(1, dex.count):
                if not dex.valid(sp):
                    continue
                o = dex.stats + sp * STATS_SIZE
                entry = dex.entries + dex.national_no(sp) * dex.entry_size if dex.entries is not None else None
                species[sp] = {"name": dex.species_names.get(sp, f"#{sp}"), "stats": list(d[o:o + 6]),
                               "types": list(d[o + 6:o + 8]), "abilities": [a for a in d[o + 22:o + 24] if a],
                               "gender": d[o + 16], "growth": d[o + 19], "expYield": d[o + 9], "weight": struct.unpack_from("<H", d, entry + 14)[0] if entry else 0,
                               "learn": self._level_moves(sp),
                               "other": sorted({m["id"] for m in dex._tmhm(sp)} |
                                               {m["id"] for m in dex.detail(sp)["eggMoves"]}),
                               "tms": [int(m["tm"][2:]) for m in dex._tmhm(sp) if m["tm"].startswith("TM")],
                               "evolves": [e["species"] for e in dex._evo_list(sp)],
                               "evolvesAt": dex.evolves_at(sp), "evolvesBy": dex.evolves_by(sp)}
            self._json = {
                "types": [dex.type_name(t) for t in range(18)], "chart": self.chart(), "moves": moves, "species": species,
                "abilities": [dex.ability_name(a) for a in range(78)], "holds": self.holds, "ai": self.ai,
                "tmMoves": dex.tmhm_moves[:NUM_TMS],  # the move of TM01 to TM50
                "trainers": {t: self.trainer(t) for t in range(1, self.trainers.count)
                             if self.trainers._entry_ok(self.trainers.table + t * TRAINER_SIZE)}}
        return self._json

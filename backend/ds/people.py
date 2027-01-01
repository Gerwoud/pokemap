"""Trainers and items standing on the Gen 4 maps (Platinum, HeartGold, SoulSilver), with the
sprites, portraits and item icons to draw them.

Gives the same JSON as the GBA readers in gba/data/, so the frontend shows them
the same way. A map's event file lists its people; the script number of each says what it is:
3000 and up is an ordinary trainer, 7000 and up an item ball, and anything lower is a script of
the map itself, which is searched for the battles it starts (gym leaders, the rival, Rockets).
"""
from __future__ import annotations

import re
import struct
from collections import Counter

import numpy as np

from ds.maps import CHUNK, HEADER_SIZE, Gen4
from ds.text4 import _CHARS, decode_msgs
from ds.nds import blz_decompress
from ds.nsbmd import load_texset

# Text files, archives, and the header field and commands of the script language.
_HGSS = {"text": "a/0/2/7", "names": 729, "classes": 730, "items": 222, "item_text": 221, "moves": 750, "talk": 728,
         "trainers": "a/0/5/5", "parties": "a/0/5/6", "talk_table": "a/0/5/7", "pics": "a/0/5/8",
         "sprites": "a/0/8/1", "scripts": "a/0/1/2", "item_icons": "a/0/1/8", "ball_scripts": 141,
         "script_field": 6, "battle": 0xD5, "setvar": 0x29, "wild": (0x24D,), "get_version": 0x1EF}
_PT = {"text": "msgdata/pl_msg.narc", "names": 618, "classes": 619, "items": 392, "item_text": 391, "moves": 647,
       "talk": 613, "trainers": "poketool/trainer/trdata.narc", "parties": "poketool/trainer/trpoke.narc",
       "talk_table": "poketool/trmsg/trtbl.narc", "pics": "poketool/trgra/trfgra.narc",
       "sprites": "data/mmodel/mmodel.narc", "scripts": "fielddata/script/scr_seq.narc",
       "item_icons": "itemtool/itemdata/item_icon.narc", "ball_scripts": 404,
       "script_field": 4, "battle": 0xE5, "setvar": 0x28, "wild": (0x2BD, 0x124)}
PROFILES = {"IPKE": _HGSS, "IPGE": _HGSS, "CPUE": _PT}
VERSION = {"IPKE": 7, "IPGE": 8, "CPUE": 12}  # what the scripts' version check gives
COMPARE, JUMP_IF, GOTO = 0x11, 0x1C, 0x16  # compare a variable with a number; jump on the result; jump
CONDITIONS = {0: lambda a, b: a < b, 1: lambda a, b: a == b, 2: lambda a, b: a > b,
              3: lambda a, b: a <= b, 4: lambda a, b: a >= b, 5: lambda a, b: a != b}

TRAINER_SCRIPT, TRAINER_SCRIPT_2, BALL_SCRIPT, HIDDEN_SCRIPT = 3000, 5000, 7000, 8000
FLAG_COMMANDS = (0x1E, 0x1F, 0x20)  # set, clear, check a flag: one number after them
HIDDEN_ITEM = 2  # kind of a sign event
VAR_ITEM, VAR_COUNT = 0x8008, 0x8009  # what an item ball's script fills in
VAR_GIVE, VAR_GIVE_COUNT = 0x8004, 0x8005  # what a person's script fills in to hand something over
DIRS = ["up", "down", "left", "right"]
_U, _D, _L, _R = DIRS
LOOKS = {2: [_D, _U, _L, _R], 6: [_U, _L], 7: [_U, _R], 8: [_D, _L], 9: [_D, _R], 10: [_U, _D, _L], 11: [_U, _D, _R],
         12: [_U, _L, _R], 13: [_D, _L, _R], 14: [_U], 15: [_D], 16: [_L], 17: [_R], 18: [_D, _R, _U, _L],
         19: [_D, _L, _U, _R]}
# The rival picks the starter strong against yours: a member of its family -> your choice.
RIVAL_STARTERS = {152: "Totodile", 155: "Chikorita", 158: "Cyndaquil", 387: "Piplup", 390: "Turtwig", 393: "Chimchar"}


def decode_names(d: bytes) -> list[str]:
    """Trainer names: like other text, but each packs 9-bit characters into 15 bits per word."""
    count, seed = struct.unpack_from("<HH", d, 0)
    out = []
    for i in range(count):
        k = (seed * 0x2FD * (i + 1)) & 0xFFFF
        off, ln = struct.unpack_from("<II", d, 4 + i * 8)
        off, ln = off ^ (k | k << 16), ln ^ (k | k << 16)
        key, codes = (0x91BD3 * (i + 1)) & 0xFFFF, []
        for w in struct.unpack_from(f"<{ln}H", d, off):
            codes.append(w ^ key)
            key = (key + 0x493D) & 0xFFFF
        bits = n = 0
        name = ""
        if codes and codes[0] == 0xF100:
            for w in codes[1:]:
                bits |= (w & 0x7FFF) << n
                n += 15
                while n >= 9 and bits & 0x1FF != 0x1FF:
                    name += _CHARS.get(bits & 0x1FF, "")
                    bits, n = bits >> 9, n - 9
                if n >= 9:
                    break
        out.append(name.strip(" -"))
    return out


def one_line(text: str) -> str:
    return re.sub(r"\s+", " ", text).strip()


def _palette(d: bytes) -> np.ndarray:
    raw = np.frombuffer(d, "<u2", 16, 0x28).astype(np.uint32)
    rgb = np.stack([raw & 31, raw >> 5 & 31, raw >> 10 & 31], -1)
    return ((rgb * 255 + 15) // 31).astype(np.uint8)


def _rgba(pix: np.ndarray, pal: np.ndarray) -> np.ndarray:
    return np.dstack([pal[pix], np.where(pix == 0, 0, 255).astype(np.uint8)])


def _nibbles(b: np.ndarray) -> np.ndarray:
    pix = np.empty(len(b) * 2, np.uint8)
    pix[0::2], pix[1::2] = b & 15, b >> 4
    return pix


class DsSprites:
    """Overworld sprites: a table in the field code links sprite ids to texture files."""

    def __init__(self, rom, archive: str):
        self.files = rom.narc(archive)
        self.table = self._find_table(rom)
        self._cache: dict[tuple[int, str], np.ndarray | None] = {}

    def _find_table(self, rom) -> dict[int, int]:
        """Rows of (id, file, flags), or (id, file) as longer numbers in Platinum: the longest
        run with different ids in the code overlays, up to id 0xFFFF. A single odd row doesn't end it."""
        ot, size = struct.unpack_from("<II", rom.data, 0x50)
        best: dict[int, int] = {}
        for i in range(min(size // 32, 12)):  # the field code is among the first overlays
            e = struct.unpack_from("<8I", rom.data, ot + i * 32)
            d = rom.file(e[6])
            if e[7] >> 24 & 1:
                d = blz_decompress(d, e[7] & 0xFFFFFF)
            for kind, width in (("<u2", 3), ("<u4", 2)):
                w = np.frombuffer(d[:len(d) // 4 * 4], kind).astype(np.int64)
                for ph in range(width):
                    rows = w[ph:ph + (len(w) - ph) // width * width].reshape(-1, width)
                    ok = (rows[:, 1] < len(self.files)) & (rows[:, 0] < 0x2000)
                    bad = np.flatnonzero(~ok)
                    ends = bad[(rows[bad, 0] == 0xFFFF) | (np.diff(bad, append=len(rows)) == 1)].tolist()
                    start = 0
                    for end in [*ends, len(rows)]:
                        run = rows[start:end][ok[start:end]]
                        start = end + 1
                        if len(run) > 200 and (n := len(np.unique(run[:, 0]))) > 0.9 * len(run) and n > len(best):
                            best = {int(row[0]): int(row[1]) for row in run[::-1]}
        return best

    def render(self, gfx: int, facing: str = "down") -> np.ndarray | None:
        key = (gfx, facing)
        if key not in self._cache:
            self._cache[key] = self._render(gfx, facing)
        return self._cache[key]

    def _render(self, gfx: int, facing: str) -> np.ndarray | None:
        ts = load_texset(self.files[self.table[gfx]]) if gfx in self.table else None
        if ts is None or not ts.textures or not ts.palettes:
            return None
        num = lambda s: int(m[1]) if (m := re.search(r"\.(\d+)", s)) else 0
        names = sorted(ts.textures, key=num)
        per = len(names) // 4  # frames per direction; sprites that never turn have fewer than four
        img = ts.rgba(names[DIRS.index(facing) * per if per else 0], next(iter(ts.palettes)))
        if img is None or not img[..., 3].any():
            return None
        rows = np.flatnonzero(img[..., 3].any(1))
        return img[rows[0]:rows[-1] + 1]  # the marker stands on the sprite's bottom edge


class DsItems:
    def __init__(self, maps: Gen4, pf: dict, texts):
        rom = maps.rom
        names, descs = decode_msgs(texts[pf["items"]]), decode_msgs(texts[pf["item_text"]])
        moves = decode_msgs(texts[pf["moves"]])
        self.items = {}
        for i, name in enumerate(names):
            if i and name.strip("? "):
                desc = one_line(descs[i]) if i < len(descs) else ""
                self.items[i] = {"name": name, "desc": desc}
        self._name_tms(rom, moves)
        self.icons = rom.narc(pf["item_icons"])
        self.arm9 = rom.arm9()
        self.icon_table = self._find_icons(self.arm9, len(names))
        self.ball_gfx_id = None
        self.by_map: dict[str, list[dict]] = {}

    def name(self, item: int) -> str:
        return self.items[item]["name"] if item in self.items else f"Item {item}"

    def _name_tms(self, rom, moves: list[str]):
        """TM51 -> "TM51 Roost": the table of machine moves starts with Focus Punch, Dragon Claw."""
        first = next((i for i, it in self.items.items() if it["name"] == "TM01"), None)
        at = rom.arm9().find(struct.pack("<4H", 264, 337, 352, 347))
        if first is None or at < 0:
            return
        for k, move in enumerate(struct.unpack_from("<100H", rom.arm9(), at)):
            it = self.items.get(first + k)
            if it and move < len(moves) and re.fullmatch(r"[TH]M\d\d", it["name"]):
                it["name"] += f" {moves[move]}"

    def _find_icons(self, a9: bytes, count: int) -> int | None:
        """One 8-byte row per item, holding its picture and palette file numbers."""
        kinds = np.array([1 if self.icons[i][:4] == b"RGCN" else 2 if self.icons[i][:4] == b"RLCN" else 0
                          for i in range(len(self.icons))] + [0])
        w = np.frombuffer(a9[:len(a9) // 2 * 2], "<u2").astype(np.int64)
        k = kinds[np.minimum(w, len(self.icons))]
        ok = (k[:-1] == 1) & (k[1:] == 2)
        for ph in range(4):
            col, start = ok[ph::4], 0
            for end in [*np.flatnonzero(~col).tolist(), len(col)]:
                if end - start >= count:
                    return (ph + start * 4) * 2
                start = end + 1
        return None

    def icon_rgba(self, item: int) -> np.ndarray | None:
        if self.icon_table is None or item not in self.items:
            return None
        row = self.icon_table + item * 8
        pic, pal = struct.unpack_from("<HH", self.arm9, row)
        pix = _nibbles(np.frombuffer(self.icons[pic], np.uint8, 512, 0x30))
        return _rgba(pix.reshape(4, 4, 8, 8).transpose(0, 2, 1, 3).reshape(32, 32), _palette(self.icons[pal]))


class DsTrainers:
    def __init__(self, maps: Gen4, pf: dict, texts, species: dict[int, str], items: DsItems):
        rom = maps.rom
        self.species, self.items = species, items
        self.data, self.parties, self.pics = rom.narc(pf["trainers"]), rom.narc(pf["parties"]), rom.narc(pf["pics"])
        self.pics_forward = pf is _PT
        self.names, self.classes = decode_names(texts[pf["names"]]), decode_msgs(texts[pf["classes"]])
        self.moves = decode_msgs(texts[pf["moves"]])
        # What they say: message k belongs to (trainer, moment); 0 is before the fight, 1 when beaten.
        table, self.talk = rom.narc(pf["talk_table"])[0], {}
        for k, text in enumerate(decode_msgs(texts[pf["talk"]])):
            if k * 4 + 4 <= len(table) and text.strip():
                self.talk.setdefault(struct.unpack_from("<HH", table, k * 4), one_line(text))
        self.by_map: dict[str, list[dict]] = {}

    def trainer(self, tid: int) -> dict:
        d, p = self.data[tid], self.parties[tid]
        flags, cls, _, size = d[:4]
        party, o = [], 0
        for _ in range(size):
            _iv, level, species = struct.unpack_from("<HHH", p, o)
            o += 6
            mon = {"species": species & 0x3FF, "name": self.species.get(species & 0x3FF, f"#{species & 0x3FF}"),
                   "level": level}
            if flags & 2:
                if item := struct.unpack_from("<H", p, o)[0]:
                    mon["item"] = self.items.name(item)
                o += 2
            if flags & 1:
                mon["moves"] = [self.moves[m] for m in struct.unpack_from("<4H", p, o) if 0 < m < len(self.moves)]
                o += 8
            o += 2  # ball seals
            party.append(mon)
        cls_name = self.classes[cls].strip()
        return {"trainerId": tid, "class": cls_name, "name": self.names[tid] or cls_name, "pic": cls,
                "double": bool(struct.unpack_from("<I", d, 16)[0]),
                "items": [self.items.name(i) for i in struct.unpack_from("<4H", d, 4) if i], "party": party,
                "intro": self.talk.get((tid, 0), ""), "defeat": self.talk.get((tid, 1), "")}

    def entry(self, tids: list[int]) -> dict:
        """One marker for the battles a script can start: the rival's team per starter, or a
        first battle and later ones."""
        teams = [self.trainer(t) for t in sorted(tids)]
        out = dict(teams[0])
        if len(teams) > 1:
            labels = [next((RIVAL_STARTERS[s] for m in t["party"] for s in RIVAL_STARTERS if s <= m["species"] < s + 3),
                           None) for t in teams]
            if all(labels) and len(set(labels)) == len(labels):
                labels = [f"If you chose {x}" for x in labels]
            elif len({(t["class"], t["name"]) for t in teams}) > 1:
                labels = [f"{t['class']} {t['name']}" for t in teams]
            else:
                labels = [f"Battle {k + 1}" for k in range(len(teams))]
            out["variants"] = [{**t, "label": lab} for t, lab in zip(teams, labels)]
        return out

    def pic_rgba(self, cls: int) -> np.ndarray | None:
        """A class's portrait: five files each, the last an encrypted 160x80 picture (two poses)."""
        if cls * 5 + 4 >= len(self.pics):
            return None
        words = np.frombuffer(self.pics[cls * 5 + 4], "<u2", 3200, 0x30)
        # The key is the first pixel word in Platinum and the last in HeartGold/SoulSilver.
        order = range(3200) if self.pics_forward else range(3199, -1, -1)
        key, stream = int(words[order[0]]), np.empty(3200, np.uint16)
        for i in order:
            stream[i] = key & 0xFFFF
            key = (key * 0x41C64E6D + 0x6073) & 0xFFFFFFFF
        pix = _nibbles(np.frombuffer((words ^ stream).tobytes(), np.uint8)).reshape(80, 160)
        return _rgba(pix[:, :80], _palette(self.pics[cls * 5 + 1]))


class DsEvents:
    """The one-time wild battles (legendaries, Snorlax, Sudowoodo...) by map."""

    def __init__(self):
        self.by_map: dict[str, list[dict]] = {}


class DsPeople:
    """Reads the people on every map and sorts them into trainers, items and one-time battles."""

    def __init__(self, maps: Gen4, species: dict[int, str]):
        pf = PROFILES.get(maps.rom.code)
        if pf is None:
            raise ValueError(f"no trainers for {maps.rom.code} yet")
        self.maps, rom = maps, maps.rom
        texts = rom.narc(pf["text"])
        self.sprites = DsSprites(rom, pf["sprites"])
        self.items = DsItems(maps, pf, texts)
        self.trainers = DsTrainers(maps, pf, texts, species, self.items)
        self.scripts = rom.narc(pf["scripts"])
        self.battle = re.compile(struct.pack("<H", pf["battle"]) + b"(..)(..)", re.S)
        # A one-time wild battle: species, level (each a value, or a variable the script set before).
        self.wild = re.compile(b"(?:" + b"|".join(re.escape(struct.pack("<H", c)) for c in pf["wild"]) + b")(..)(..)", re.S)
        self.setvar = pf["setvar"]
        self.version = (pf.get("get_version"), VERSION[rom.code])
        self.species = species
        self.events = DsEvents()
        var = lambda v: re.escape(struct.pack("<HH", pf["setvar"], v)) + b"(..)"
        self.ball = re.compile(var(VAR_ITEM) + var(VAR_COUNT), re.S)
        self.give = re.compile(var(VAR_GIVE) + var(VAR_GIVE_COUNT), re.S)
        a9 = rom.arm9()
        at = maps.profile["headers"] + pf["script_field"]
        self.script_file = [struct.unpack_from("<H", a9, at + h * HEADER_SIZE)[0] for h in range(len(maps.headers))]
        self._regions: dict[int, list[bytes]] = {}
        self.balls = self._ball_items(pf["ball_scripts"])
        self.hidden = self._find_hidden(a9)
        self._load()

    # ---------- scripts ----------
    def _script(self, file: int, number: int) -> bytes:
        """The code of a map script (from 1): up to where the next script starts."""
        if file not in self._regions:
            d = self.scripts[file] if file < len(self.scripts) else b""
            starts, o = [], 0
            while o + 4 <= len(d) and struct.unpack_from("<H", d, o)[0] != 0xFD13:
                starts.append(struct.unpack_from("<I", d, o)[0] + o + 4)
                o += 4
            ends = {s: e for s, e in zip(sorted(set(starts)), [*sorted(set(starts))[1:], len(d)])}
            self._regions[file] = [d[s:ends[s]] for s in starts]
        regions = self._regions[file]
        return regions[number - 1] if 0 < number <= len(regions) else b""

    def _battles(self, code: bytes) -> list[int]:
        out = []
        for m in self.battle.finditer(code):
            a, b = struct.unpack("<HH", m[1] + m[2])
            if 0 < a < len(self.trainers.data) and b < len(self.trainers.data):
                out += [t for t in (a, b) if t and t not in out]
        return out

    def _this_version(self, code: bytes) -> bytes:
        """The script with its version checks taken as this game takes them: "get the version
        into a variable, compare, jump if" drops the branch this version skips (HeartGold and
        SoulSilver set Lugia's and Ho-Oh's levels this way)."""
        cmd, version = self.version
        if cmd is None:
            return code
        o = 0
        while (o := code.find(struct.pack("<H", cmd), o)) >= 0 and o + 24 <= len(code):
            var = code[o + 2:o + 4]
            c, cvar, value, j, cond, off = struct.unpack_from("<H2sHHBi", code, o + 4)
            after = o + 4 + 13  # past the compare (6 bytes) and the jump (7)
            target = after + off
            if c != COMPARE or cvar != var or j != JUMP_IF or cond not in CONDITIONS or not after < target <= len(code):
                o += 2
                continue
            if CONDITIONS[cond](version, value):
                code = code[:o] + code[target:]  # the jump is taken
            elif struct.unpack_from("<H", code, target - 6)[0] == GOTO:  # the other branch ends in a jump past it
                end = target + struct.unpack_from("<i", code, target - 4)[0]
                code = code[:o] + code[after:target - 6] + code[end:] if target <= end <= len(code) else code
            o += 2
        return code

    def _wild(self, code: bytes) -> list[tuple[int, int]]:
        """(species, level) of the one-time wild battles a script starts. A variable (0x4000 on)
        stands for the value the script last set it to (Lugia, Ho-Oh)."""
        code = self._this_version(code)
        out = []
        for m in self.wild.finditer(code):
            if m.start() >= 2 and struct.unpack_from("<H", code, m.start() - 2)[0] in FLAG_COMMANDS:
                continue  # the number of a flag (set, clear, check), not a battle
            vals = []
            for raw in (m[1], m[2]):
                v = struct.unpack("<H", raw)[0]
                if v >= 0x4000:
                    at = code.rfind(struct.pack("<HH", self.setvar, v), 0, m.start())
                    v = struct.unpack_from("<H", code, at + 4)[0] if at >= 0 else 0
                vals.append(v)
            sp, lv = vals
            if sp in self.species and 0 < lv <= 100 and (sp, lv) not in out:
                out.append((sp, lv))
        return out

    def _ball_items(self, file: int) -> list[tuple[int, int] | None]:
        out, k = [], 1
        while code := self._script(file, k):
            m = self.ball.search(code)
            out.append(struct.unpack("<HH", m[1] + m[2]) if m else None)
            k += 1
        return out

    def _find_hidden(self, a9: bytes) -> dict[int, tuple[int, int]]:
        """Hidden items: 8-byte rows (item, u8 count, ..., number). The numbers are all different."""
        w = np.frombuffer(a9[:len(a9) // 2 * 2], "<u2").astype(np.int64)
        best = (0, 0)
        for ph in range(4):
            rows = w[ph:ph + (len(w) - ph) // 4 * 4].reshape(-1, 4)
            ok = (rows[:, 0] > 0) & (rows[:, 0] <= max(self.items.items)) & (rows[:, 1] & 0xFF > 0) & (rows[:, 3] < 400)
            last, start = {}, 0
            for i, (good, n) in enumerate(zip(ok.tolist(), rows[:, 3].tolist())):
                if not good:
                    last, start = {}, i + 1
                    continue
                if n in last:
                    start = max(start, last[n] + 1)
                last[n] = i
                if i - start + 1 > best[0]:
                    best = (i - start + 1, (ph + start * 4) * 2)
        n, at = best
        if n < 100:
            return {}
        rows = [struct.unpack_from("<HBBHH", a9, at + k * 8) for k in range(n)]
        return {num: (item, qty) for item, qty, _, _, num in rows}

    # ---------- maps ----------
    def _events(self, hid: int):
        """(signs, people, triggers) of a map header."""
        d = self.maps._event_file(hid)
        out = []
        try:
            o = 0
            for size, fmt in ((20, "<HHiiiHH"), (32, "<16H"), (12, "<6H"), (16, "<8H")):
                n = struct.unpack_from("<I", d, o)[0]
                out.append([struct.unpack_from(fmt, d, o + 4 + k * size) for k in range(n)])
                o += 4 + n * size
        except (struct.error, TypeError):  # no or a cut-off event file
            pass
        out += [[]] * (4 - len(out))
        return out[0], out[1], out[3]

    def _load(self):
        g, used, balls = self.maps, set(), Counter()
        for w in g.worlds:
            for p in w.placed:
                hids = [p.map.header]
                if len(w.placed) == 1:  # with what unused copies of the room hold (ds/maps.py: _rooms)
                    hids = [h for h, hd in enumerate(g.headers) if hd["matrix"] == w.matrix.id and g.world_of_header(h) == w.id]
                items, trainers, events, seen = [], [], [], set()
                for hid in hids:
                    self._map(w, p, hid, items, trainers, events, seen, balls)
                if events:
                    self.events.by_map[p.map.key] = events
                if items:
                    self.items.by_map[p.map.key] = items
                if trainers:
                    self.trainers.by_map[p.map.key] = trainers
                    used |= {t["trainerId"] for tr in trainers for t in (tr, *tr.get("variants", []))}
        if balls:
            self.items.ball_gfx_id = balls.most_common(1)[0][0]
        self._rematches(used)

    def _map(self, w, p, hid, items, trainers, events, seen, balls):
        g, mx = self.maps, w.matrix
        signs, people, triggers = self._events(hid)

        def place(x: int, y: int) -> dict | None:
            """Marker position on the placed map, or None for a neighbour's copy across the border."""
            if not (p.x <= x < p.x + p.map.width and p.y <= y < p.y + p.map.height):
                return None
            if len(w.placed) > 1 and mx.headers is not None and mx.headers[y // CHUNK, x // CHUNK] != hid:
                return None
            lift = g.lift(w, x, y)
            # A platform so high that the picture doesn't reach it: stay on the floor.
            return {"x": x - p.x, "y": y - p.y, "lift": lift if y - lift >= -g.top(w) / 16 else 0}

        def add(out: list, what, x: int, y: int, entry: dict):
            at = place(x, y)
            if at and (what, x, y) not in seen:
                seen.add((what, x, y))
                out.append({**entry, **at})

        def item(num: tuple[int, int], hidden: bool) -> dict:
            info = self.items.items.get(num[0], {"desc": ""})
            return {"item": num[0], "name": self.items.name(num[0]), "desc": info["desc"], "qty": num[1],
                    "hidden": hidden, "flag": 0}

        file, battles = self.script_file[hid], set()

        def wild(code: bytes, x: int, y: int, gfx, facing: str, trigger: bool):
            for sp, lv in self._wild(code):
                entry = {"gfx": gfx, "facing": facing, "kind": "wild",
                         "mons": [{"species": sp, "name": self.species[sp], "level": lv}]}
                if ("wild", sp, lv) not in seen:  # one per map: a battle can have several spots or story steps
                    seen.add(("wild", sp, lv))
                    add(events, ("wild", sp), x, y, {**entry, "trigger": True} if trigger else entry)
        for ob in people:
            gfx, move, kind, script, facing, sight, x, y = ob[1], ob[2], ob[3], ob[5], ob[6], ob[7], ob[12], ob[13]
            if BALL_SCRIPT <= script < BALL_SCRIPT + len(self.balls):
                if got := self.balls[script - BALL_SCRIPT]:
                    balls[gfx] += 1
                    add(items, "item", x, y, item(got, False))
                continue
            tid = next((script - base + 1 for base in (TRAINER_SCRIPT, TRAINER_SCRIPT_2)
                        if 0 <= script - base < len(self.trainers.data) - 1), None)
            code = b"" if tid else self._script(file, script) if script < 1000 else b""
            tids = [tid] if tid else self._battles(code)
            if not tids:
                wild(code, x, y, gfx if gfx in self.sprites.table else None, DIRS[facing] if facing < 4 else "down", False)
                continue
            battles.add(tuple(sorted(tids)))
            looks = LOOKS.get(move) or [DIRS[facing] if facing < 4 else "down"]
            face = DIRS[facing] if facing < 4 and DIRS[facing] in looks else looks[0]
            entry = {**self.trainers.entry(tids), "gfx": gfx if gfx in self.sprites.table else None, "facing": face,
                     "looks": looks, "sight": sight if kind else 0}
            if entry["sight"]:
                entry["reach"] = {d: self._reach(w, x, y, d, sight) for d in looks}
            gives = [struct.unpack("<HH", m[1] + m[2]) for m in self.give.finditer(code)]
            gives = [{"item": i, "name": self.items.name(i), "qty": n} for i, n in gives
                     if i in self.items.items and 0 < n < 100]
            gives = [x for k, x in enumerate(gives) if x not in gives[:k]]
            if gives:
                entry["gives"] = gives
            add(trainers, tids[0], x, y, entry)
        # Battles that start when you step on a tile, once each, on the middle of the trigger.
        for script, x, y, width, height, *_ in triggers:
            code = self._script(file, script) if script < 1000 else b""
            wild(code, x + max(width - 1, 0) // 2, y + max(height - 1, 0) // 2, None, "down", True)
            tids = self._battles(code)
            if tids and tuple(sorted(tids)) not in battles:
                battles.add(tuple(sorted(tids)))
                x, y = x + max(width - 1, 0) // 2, y + max(height - 1, 0) // 2
                add(trainers, tids[0], x, y, {**self.trainers.entry(tids), "gfx": None, "facing": "down",
                                              "looks": ["down"], "sight": 0, "trigger": [x - p.x, y - p.y]})
        for script, kind, x, y, *_ in signs:
            if kind != HIDDEN_ITEM and script < 1000:  # a sign you read can start one too (Rotom's TV)
                wild(self._script(file, script), x, y, None, "down", True)
            if kind == HIDDEN_ITEM and script - HIDDEN_SCRIPT in self.hidden:
                add(items, "item", x, y, item(self.hidden[script - HIDDEN_SCRIPT], True))

    def _reach(self, w, x: int, y: int, look: str, sight: int) -> int:
        """How many tiles a trainer really sees before something is in the way."""
        dx, dy = {"down": (0, 1), "up": (0, -1), "left": (-1, 0), "right": (1, 0)}[look]
        mx = w.matrix
        for k in range(1, sight + 1):
            tx, ty = x + dx * k, y + dy * k
            cx, cy = tx // CHUNK, ty // CHUNK
            if not (0 <= cx < mx.width and 0 <= cy < mx.height) or mx.chunks[cy, cx] < 0:
                return k - 1
            if self.maps.perm(int(mx.chunks[cy, cx]))[ty % CHUNK, tx % CHUNK] & 0x8000:
                return k - 1
        return sight

    def _rematches(self, used: set[int]):
        """Stronger teams of the same person that no map script starts: phone or VS Seeker rematches."""
        t = self.trainers
        spare: dict[tuple, list[int]] = {}
        for i in range(1, len(t.data)):
            if i not in used and t.data[i][3] and t.names[i] and t.names[i] != "Grunt":
                spare.setdefault((t.data[i][1], t.names[i]), []).append(i)
        for entry in [e for es in t.by_map.values() for e in es]:
            later = spare.get((entry["pic"], entry["name"]), [])
            top = max(m["level"] for m in entry["party"])
            teams = [x for x in map(t.trainer, later) if max(m["level"] for m in x["party"]) >= top]
            if teams and "variants" not in entry:
                entry["rematches"] = sorted(teams, key=lambda x: max(m["level"] for m in x["party"]))


def open_people(maps, species: dict[int, str]) -> DsPeople | None:
    return DsPeople(maps, species) if maps.rom.code in PROFILES else None

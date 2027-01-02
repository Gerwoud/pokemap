"""A small Gen 3 event-script walker.

It steps through a script command by command, follows every goto/call branch, and reports
the commands we care about: wild battles, gift Pokémon and eggs, shops and trainer battles.
Unknown commands stop that branch (we can't know their length), so results are a safe
subset rather than guesses.
"""
from __future__ import annotations

import struct

from gba.rom import Rom

# Command lengths in bytes, opcode included (pokefirered's asm macros). Commands with
# variable length or that end/branch the script are handled separately in walk().
CMD_LEN = {
    0x00: 1, 0x01: 1, 0x08: 2, 0x09: 2, 0x0A: 3, 0x0B: 3, 0x0C: 1, 0x0E: 2, 0x0F: 6, 0x10: 3,
    0x11: 6, 0x12: 6, 0x13: 6, 0x14: 3, 0x15: 9, 0x16: 5, 0x17: 5, 0x18: 5, 0x19: 5, 0x1A: 5,
    0x1B: 3, 0x1C: 3, 0x1D: 6, 0x1E: 6, 0x1F: 6, 0x20: 9, 0x21: 5, 0x22: 5, 0x23: 5, 0x25: 3,
    0x26: 5, 0x27: 1, 0x28: 3, 0x29: 3, 0x2A: 3, 0x2B: 3, 0x2C: 5, 0x2D: 1, 0x2E: 1, 0x2F: 3,
    0x30: 1, 0x31: 3, 0x32: 1, 0x33: 4, 0x34: 3, 0x35: 1, 0x36: 3, 0x37: 2, 0x38: 2, 0x42: 5,
    0x43: 1, 0x44: 5, 0x45: 5, 0x46: 5, 0x47: 5, 0x48: 3, 0x49: 5, 0x4A: 5, 0x4F: 7, 0x50: 9,
    0x51: 3, 0x52: 5, 0x53: 3, 0x54: 5, 0x55: 3, 0x56: 5, 0x57: 7, 0x58: 5, 0x59: 5, 0x5A: 1,
    0x5B: 4, 0x5D: 1, 0x5E: 1, 0x5F: 1, 0x60: 3, 0x61: 3, 0x62: 3, 0x63: 7, 0x64: 3, 0x65: 4,
    0x66: 1, 0x67: 5, 0x68: 1, 0x69: 1, 0x6A: 1, 0x6B: 1, 0x6C: 1, 0x6D: 1, 0x6E: 3, 0x6F: 5,
    0x70: 6, 0x71: 6, 0x75: 5, 0x76: 1, 0x7B: 5, 0x7C: 3, 0x7D: 4, 0x7E: 2, 0x7F: 4, 0x80: 4,
    0x82: 4, 0x83: 4, 0x84: 4, 0x85: 6, 0x8F: 3, 0x90: 6, 0x91: 6, 0x92: 6, 0x93: 4, 0x96: 3,
    0x97: 2, 0x98: 3, 0x99: 3, 0x9A: 2, 0x9B: 5, 0x9C: 3, 0x9D: 4, 0x9E: 3, 0x9F: 3, 0xA0: 1,
    0xA1: 5, 0xA2: 9, 0xA3: 1, 0xA4: 3, 0xA5: 1, 0xA6: 2, 0xA7: 3, 0xAC: 5, 0xAD: 5, 0xAE: 1,
    0xAF: 5, 0xB0: 5, 0xB3: 3, 0xB4: 3, 0xB5: 3, 0xB7: 1, 0xC7: 2, 0xC8: 5, 0xC9: 1, 0xCA: 1,
    0xC5: 1, 0xCB: 1, 0xCD: 3, 0xCE: 3, 0xD0: 3,
    # warps: map group, map num, warp id, x, y (warphole has no position)
    0x39: 8, 0x3A: 8, 0x3B: 8, 0x3C: 3, 0x3D: 8, 0x3E: 8, 0x3F: 8, 0x40: 8, 0x41: 8,
    0x94: 1, 0x95: 4,  # hidemoneybox, updatemoneybox
    0xC0: 3, 0xC1: 3, 0xC2: 3, 0xC3: 2, 0xC4: 8, 0xC6: 4,  # coins box, gamestat, escape warp, box name
    0xCC: 6, 0xCF: 1, 0xD1: 8, 0xD2: 4, 0xD3: 5, 0xD4: 6,  # FRLG-only commands
}
OP_END, OP_RETURN, OP_CALL, OP_GOTO, OP_GOTO_IF, OP_CALL_IF = 0x02, 0x03, 0x04, 0x05, 0x06, 0x07
OP_TRAINERBATTLE = 0x5C
OP_SETVAR, OP_ADDVAR, OP_SUBVAR, OP_COPYVAR, OP_SETORCOPYVAR = 0x16, 0x17, 0x18, 0x19, 0x1A
OP_COMPARE, OP_COMPARE_VARS, OP_CHECKCOINS = 0x21, 0x22, 0xB3
OP_REMOVEMONEY, OP_CHECKMONEY = 0x91, 0x92
OP_SETWEATHER = 0xA4
OP_LOADWORD, OP_MESSAGE, OP_ADDOBJECT, OP_APPLYMOVEMENT = 0x0F, 0x67, 0x55, 0x4F
OP_GIVEMON, OP_GIVEEGG, OP_POKEMART, OP_SETWILDBATTLE = 0x79, 0x7A, 0x86, 0xB6
OP_SETFLAG, OP_CHECKFLAG, OP_CHECKPARTYMOVE = 0x29, 0x2B, 0x7C
OP_CALLSTD, OP_GOTOSTD = 0x09, 0x08
GIVE_STDS = (0, 9)  # STD_OBTAIN_ITEM, STD_RECEIVED_ITEM: the item is in VAR_0x8000
VAR_ITEM, VAR_QTY = 0x8000, 0x8001
SPECIAL_VARS = (0x8000, 0x800F)  # VAR_0x8000-VAR_0x800F
OP_ADDITEM = 0x44
VAR_START = 0x4000  # arguments at or above this are variables, not constants


class ScriptWalker:
    def __init__(self, rom: Rom, max_species: int = 411, max_item: int = 400):
        self.rom = rom
        self.max_species = max_species
        self.max_item = max_item

    def walk(self, start: int, max_steps: int = 3000) -> list[dict]:
        """_walk, remembered: people, trainers, events and obstacles all read the same scripts."""
        key = (start, max_steps, self.max_species, self.max_item)
        found = self.rom.walk_cache.get(key)
        if found is None:
            found = self.rom.walk_cache[key] = self._walk(start, max_steps)
        return [dict(f) for f in found]

    def _walk(self, start: int, max_steps: int) -> list[dict]:
        """Every interesting command reachable from `start`, in the order found:
        {"kind": "wild" | "gift", species, level, item}, {"kind": "egg", species},
        {"kind": "mart", items}, {"kind": "trainer", trainer, battle, intro, defeat, after},
        {"kind": "setflag" | "checkflag", flag}, {"kind": "fieldmove", move} (checkpartymove),
        {"kind": "giveitem", item, qty}, {"kind": "setvar", var, value} (VAR_0x8000-0x800F only).

        Constants put in variables with setvar/copyvar are followed along each path, so a
        `givemon VAR_TEMP_1` resolves, and a compare on a known variable only takes the
        branch the game would take. A gift paid for with Game Corner coins gets "coins", and an
        item bought with money (a vending machine) gets "price".
        """
        rom, d = self.rom, self.rom.data
        found: list[dict] = []
        seen: set[tuple] = set()
        stack: list[tuple[int, dict]] = [(start, {})]
        steps = 0
        while stack and steps < max_steps:
            pc, state = stack.pop()
            vars_ = dict(state)  # var -> constant on this path; "cmp" is the last comparison
            while steps < max_steps:
                steps += 1
                key = (pc, tuple(sorted((k, v) for k, v in vars_.items() if isinstance(k, int))))
                if key in seen or not 0 <= pc < rom.size:
                    break
                seen.add(key)
                op = d[pc]
                if op in (OP_END, OP_RETURN, 0x0D):
                    break
                if op == OP_GOTO:
                    target = rom.ptr(pc + 1)
                    if target is None:
                        break
                    pc = target
                    continue
                if op == OP_CALL:
                    target = rom.ptr(pc + 1)
                    if target is not None:
                        stack.append((target, dict(vars_)))
                        vars_["money"] = self._price_at(target) or vars_.get("money")
                    pc += 5
                    continue
                if op in (OP_GOTO_IF, OP_CALL_IF):
                    target = rom.ptr(pc + 2)
                    taken = self._condition(d[pc + 1], vars_)
                    if target is not None and taken is not False:
                        if op == OP_GOTO_IF and taken:
                            pc = target  # the game always jumps here
                            continue
                        cmp, there = vars_.get("cmp"), dict(vars_)
                        # A menu's answer: what it is on this path, followed through its copies, to know which price is asked
                        equal = (vars_.get(("from", cmp[0]), cmp[0]), cmp[1]) if cmp and d[pc + 1] == 1 else None
                        if op == OP_GOTO_IF and taken is None and equal:
                            there["picked"] = equal
                        stack.append((target, there))
                        if op == OP_CALL_IF and (taken or (equal and equal == vars_.get("picked"))):
                            vars_["money"] = self._price_at(target) or vars_.get("money")
                    pc += 6
                    continue
                if op == OP_TRAINERBATTLE:
                    kind, tid = d[pc + 1], rom.u16(pc + 2)
                    if kind <= 9:
                        entry = {"kind": "trainer", "trainer": tid, "battle": kind}
                        if kind == 3:  # no intro speech, only the defeat line
                            entry["defeat"] = rom.ptr(pc + 6)
                        elif kind != 9:
                            entry["intro"], entry["defeat"] = rom.ptr(pc + 6), rom.ptr(pc + 10)
                        if kind in (1, 2):  # a script that runs after winning (gym badges etc.)
                            entry["after"] = rom.ptr(pc + 14)
                        elif kind in (6, 8):  # double battles: after the "not enough Pokémon" text
                            entry["after"] = rom.ptr(pc + 18)
                        elif kind == 3:  # the script carries on after a win (Emerald's Norman)
                            entry["after"] = pc + 10
                        same = next((f for f in found if f.get("kind") == "trainer" and f["trainer"] == tid), None)
                        if same is None:
                            found.append(entry)
                        elif entry.get("after") and not same.get("after"):
                            same["after"] = entry["after"]  # the rematch came first (Emerald leaders)
                    break  # its length depends on the battle kind; the battle is what we wanted
                if op == OP_LOADWORD and d[pc + 1] == 0:  # msgbox: the text goes to script register 0
                    self._add_text(found, rom.ptr(pc + 2))
                    pc += 6
                    continue
                if op == OP_MESSAGE:
                    self._add_text(found, rom.ptr(pc + 1))
                    pc += 5
                    continue
                if op == OP_APPLYMOVEMENT:
                    obj = rom.u16(pc + 1)
                    if obj < 0x7F:  # 0x7F is the camera, 0xFF the player
                        found.append({"kind": "move", "id": obj})
                    pc += 7
                    continue
                if op == OP_ADDOBJECT:
                    found.append({"kind": "addobject", "id": rom.u16(pc + 1)})
                    pc += 3
                    continue
                if op in (OP_SETVAR, OP_COPYVAR, OP_SETORCOPYVAR):
                    var, arg = struct.unpack_from("<HH", d, pc + 1)
                    if op == OP_SETVAR or (op == OP_SETORCOPYVAR and arg < VAR_START):
                        vars_[var] = arg
                        vars_.pop(("from", var), None)
                        if SPECIAL_VARS[0] <= var <= SPECIAL_VARS[1]:  # arguments for specials (trades...)
                            entry = {"kind": "setvar", "var": var, "value": arg}
                            if entry not in found:
                                found.append(entry)
                    else:
                        if op == OP_COPYVAR and SPECIAL_VARS[0] <= var <= SPECIAL_VARS[1]:
                            entry = {"kind": "copyvar", "var": var, "from": arg}  # e.g. the trade index
                            if entry not in found:
                                found.append(entry)
                        vars_[("from", var)] = vars_.get(("from", arg), arg)
                        if arg in vars_:
                            vars_[var] = vars_[arg]
                        else:
                            vars_.pop(var, None)
                    pc += 5
                    continue
                if op in (OP_ADDVAR, OP_SUBVAR):
                    vars_.pop(rom.u16(pc + 1), None)
                    pc += 5
                    continue
                if op == OP_COMPARE:
                    vars_["cmp"] = struct.unpack_from("<HH", d, pc + 1)
                    pc += 5
                    continue
                if op == OP_COMPARE_VARS:
                    a, b = struct.unpack_from("<HH", d, pc + 1)
                    vars_.pop("cmp", None)
                    if vars_.get("checkcoins") == a and b in vars_:
                        vars_["coins"] = vars_[b]  # price the player's coins are checked against
                    pc += 5
                    continue
                if op in (OP_CALLSTD, OP_GOTOSTD) and d[pc + 1] in GIVE_STDS and VAR_ITEM in vars_:
                    self._add_item(found, vars_[VAR_ITEM], vars_.get(VAR_QTY, 1), vars_)
                    if op == OP_GOTOSTD:
                        break
                    pc += 2
                    continue
                if op == OP_ADDITEM:
                    item, qty = struct.unpack_from("<HH", d, pc + 1)
                    self._add_item(found, vars_.get(item, item), vars_.get(qty, qty), vars_)
                    pc += 5
                    continue
                if op in (OP_SETFLAG, OP_CHECKFLAG):
                    entry = {"kind": "setflag" if op == OP_SETFLAG else "checkflag", "flag": rom.u16(pc + 1)}
                    if entry not in found:
                        found.append(entry)
                    pc += 3
                    continue
                if op == OP_CHECKPARTYMOVE:
                    entry = {"kind": "fieldmove", "move": rom.u16(pc + 1)}
                    if entry not in found:
                        found.append(entry)
                    pc += 3
                    continue
                if op == OP_SETWEATHER:
                    entry = {"kind": "weather", "weather": rom.u16(pc + 1)}
                    if entry not in found:
                        found.append(entry)
                    pc += 3
                    continue
                if op in (OP_REMOVEMONEY, OP_CHECKMONEY):
                    vars_["money"] = self._price_at(pc) or vars_.get("money")
                    pc += 6
                    continue
                if op == OP_CHECKCOINS:
                    vars_["checkcoins"] = rom.u16(pc + 1)
                    pc += 3
                    continue
                if op in (OP_SETWILDBATTLE, OP_GIVEMON):
                    species, level, item = struct.unpack_from("<HBH", d, pc + 1)
                    species = vars_.get(species, species)
                    if self._species_ok(species) and 1 <= level <= 100:
                        entry = {"kind": "wild" if op == OP_SETWILDBATTLE else "gift", "species": species,
                                 "level": level, "item": item if 0 < item <= self.max_item else 0}
                        if op == OP_GIVEMON and "coins" in vars_:
                            entry["coins"] = vars_["coins"]
                        if entry not in found:
                            found.append(entry)
                    pc += 6 if op == OP_SETWILDBATTLE else 15
                    continue
                if op == OP_GIVEEGG:
                    species = vars_.get(rom.u16(pc + 1), rom.u16(pc + 1))
                    if self._species_ok(species) and {"kind": "egg", "species": species} not in found:
                        found.append({"kind": "egg", "species": species})
                    pc += 3
                    continue
                if op == OP_POKEMART:
                    items = self._mart_items(rom.ptr(pc + 1))
                    if items:
                        found.append({"kind": "mart", "items": items})
                    pc += 5
                    continue
                length = CMD_LEN.get(op)
                if length is None:
                    break
                pc += length
        return found

    def _price_at(self, at: int) -> int | None:
        """The money a script checks for or takes right at `at` (Hoenn's vending machines call a script for it)."""
        if at + 5 > len(self.rom.data) or self.rom.data[at] not in (OP_REMOVEMONEY, OP_CHECKMONEY):
            return None
        amount = self.rom.u32(at + 1)
        return amount if 0 < amount <= 999999 else None

    def _add_item(self, found: list[dict], item: int, qty: int, vars_: dict):
        if 0 < item <= self.max_item and not any(f.get("kind") == "giveitem" and f["item"] == item for f in found):
            entry = {"kind": "giveitem", "item": item, "qty": qty if 0 < qty < 100 else 1}
            if "coins" in vars_:
                entry["coins"] = vars_["coins"]
            elif vars_.get("money"):
                entry["price"] = vars_["money"]
            found.append(entry)

    @staticmethod
    def _add_text(found: list[dict], ptr: int | None):
        if ptr is not None and not any(f.get("kind") == "text" and f["ptr"] == ptr for f in found):
            found.append({"kind": "text", "ptr": ptr})

    @staticmethod
    def _condition(cond: int, vars_: dict) -> bool | None:
        """Outcome of goto_if/call_if when the last compare was on a known value, else None."""
        cmp = vars_.get("cmp")
        if cmp is None or cmp[0] not in vars_:
            return None
        a, b = vars_[cmp[0]], cmp[1]
        return {0: a < b, 1: a == b, 2: a > b, 3: a <= b, 4: a >= b, 5: a != b}.get(cond)

    def _species_ok(self, species: int) -> bool:
        return 1 <= species <= self.max_species and species < VAR_START

    def _mart_items(self, ptr: int | None) -> list[int]:
        """Shop inventory: u16 item ids terminated by 0 (ITEM_NONE)."""
        if ptr is None:
            return []
        items = []
        for k in range(64):
            item = self.rom.u16(ptr + k * 2)
            if item == 0:
                return items
            if item > self.max_item:
                return []
            items.append(item)
        return []

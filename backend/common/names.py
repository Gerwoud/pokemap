"""Names as the games store them, made readable: "BUG CATCHER" -> "Bug Catcher"."""
from __future__ import annotations

import re


def nice_name(s: str) -> str:
    """"BUG CATCHER" -> "Bug Catcher"; "POTION" -> "Potion"; "HO-OH" -> "Ho-Oh"; "MR.MIME" -> "Mr. Mime"."""
    keep = {"TM", "HM", "PP", "HP", "S.S.", "PC", "GS"}
    words = []
    for w in s.replace("POKé", "Poké").split(" "):
        if w in keep or (w[:2] in ("TM", "HM") and w[2:].isdigit()):
            words.append(w)
            continue
        w = re.sub(r"\.(?=[A-Za-z])", ". ", w.capitalize())
        words.append(re.sub(r"(?<=[-.] )[a-z]|(?<=-)[a-z]", lambda c: c.group().upper(), w))
    return " ".join(words).replace("S. S. ", "S.S. ")


def title_name(name: str) -> str:
    """"FARFETCH'D" -> "Farfetch'd": title case that leaves the letter after an apostrophe small."""
    return name.title().replace("'D", "'d").replace("'S", "'s").replace("’D", "’d")


# The cartridges fit a move or ability into 12 letters by running words together ("POISONPOWDER",
# "COMPOUNDEYES"); these get back the space or hyphen they lost. Names that are one word stay.
JOINED = {
    "ancientpower": "Ancient Power", "bubblebeam": "Bubble Beam", "conversion2": "Conversion 2",
    "doubleslap": "Double Slap", "dragonbreath": "Dragon Breath", "dynamicpunch": "Dynamic Punch",
    "extremespeed": "Extreme Speed", "featherdance": "Feather Dance", "grasswhistle": "Grass Whistle",
    "poisonpowder": "Poison Powder", "selfdestruct": "Self-Destruct", "smellingsalt": "Smelling Salt",
    "softboiled": "Soft-Boiled", "solarbeam": "Solar Beam", "sonicboom": "Sonic Boom",
    "thunderpunch": "Thunder Punch", "thundershock": "Thunder Shock", "vicegrip": "Vice Grip",
    "compoundeyes": "Compound Eyes", "lightningrod": "Lightning Rod",
}


def unjoin(name: str) -> str:
    """A move or ability as it reads: "Poisonpowder" -> "Poison Powder", "Will-o-wisp" -> "Will-O-Wisp"."""
    name = JOINED.get(name.lower(), name)
    return re.sub(r"(?<=-)[a-z]", lambda m: m.group().upper(), name)

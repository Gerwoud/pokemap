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
    return name.title().replace("'D", "'d").replace("'S", "'s")

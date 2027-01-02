"""Where things are, and settings from the environment."""
from __future__ import annotations

import os
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
ROM_DIR = Path(os.environ.get("POKEMAP_ROM_DIR", ROOT / "roms"))
FRONTEND_DIR = ROOT / "frontend"
CACHE_DIR = Path(os.environ.get("POKEMAP_CACHE_DIR", ROOT / "cache"))
ANIMATE = os.environ.get("POKEMAP_ANIMATE", "1") != "0"

TILE = 256
MIN_ZOOM, MAX_ZOOM = -6, 3

GAMES = {"BPR": "FireRed", "BPG": "LeafGreen", "BPE": "Emerald", "AXV": "Ruby", "AXP": "Sapphire",
         "CPU": "Platinum", "IPK": "HeartGold", "IPG": "SoulSilver", "IRB": "Black", "IRA": "White",
         "IRE": "Black 2", "IRD": "White 2"}
# The region each game's Pokédex is named after (its regional dex), by game code
REGIONS = {"BPR": "Kanto", "BPG": "Kanto", "BPE": "Hoenn", "AXV": "Hoenn", "AXP": "Hoenn", "CPU": "Sinnoh",
           "IPK": "Johto", "IPG": "Johto", "IRB": "Unova", "IRA": "Unova", "IRE": "Unova", "IRD": "Unova"}
COUNTERPART = {"BPR": "BPG", "BPG": "BPR", "AXV": "AXP", "AXP": "AXV", "IPK": "IPG", "IPG": "IPK",
               "IRB": "IRA", "IRA": "IRB", "IRE": "IRD", "IRD": "IRE", "AAU": "AAX", "AAX": "AAU",
               "RED": "BLU", "BLU": "RED"}  # Red and Blue have no language letter

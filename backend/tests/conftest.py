"""Run from the repository root or backend/: `python3 -m pytest backend/tests`. The ROMs come from
roms/ (or POKEMAP_ROM_DIR); tests that need a game are skipped when there are none."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

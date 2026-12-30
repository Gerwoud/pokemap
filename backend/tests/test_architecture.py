"""ARCHITECTURE.md's rules that can be checked by reading the code: which package may import which,
how long a file may grow, and the frontend deciding by data rather than by game name.

These need no ROMs, so they run everywhere (CI included). When one fails, the message says which
rule and where; ARCHITECTURE.md says why."""
from __future__ import annotations

import ast
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BACKEND = ROOT / "backend"
FRONTEND = ROOT / "frontend" / "js"
GENERATIONS = {"gb1", "gbc", "gba", "ds"}
MAX_LINES = 650  # rule 7: "roughly 600"
LONG_FILES: set[str] = set()  # known drift (ARCHITECTURE.md): files that may stay long, but mustn't grow past this
LONG_FILES_MAX = 760
# Rule 6: tables keyed by game that are about the game itself, not a decision about what it has
GAME_NAME_OK = {"boot.js",  # the colour theme
                "player/save.js",  # save file layouts
                "player/poster.js", "sim/guide.js", "sim/story.js"}  # the game's name in text


def _imports(path: Path) -> list[tuple[int, str]]:
    """(line, top-level package) of every import in a file, including ones inside functions."""
    tree = ast.parse(path.read_text(), str(path))
    out = []
    for node in ast.walk(tree):
        if isinstance(node, ast.Import):
            out += [(node.lineno, a.name.split(".")[0]) for a in node.names]
        elif isinstance(node, ast.ImportFrom) and node.module and node.level == 0:
            out.append((node.lineno, node.module.split(".")[0]))
    return out


def _py(package: str):
    return sorted((BACKEND / package).rglob("*.py"))


def test_generations_stay_apart():
    """Rule 3: a generation imports only itself and common/, never another generation or web/."""
    bad = []
    for gen in GENERATIONS:
        for f in _py(gen):
            for line, pkg in _imports(f):
                if pkg in (GENERATIONS | {"web"}) - {gen}:
                    bad.append(f"{f.relative_to(BACKEND)}:{line} imports {pkg}")
    assert not bad, "rule 3 (generations stay apart):\n" + "\n".join(bad)


def test_common_knows_no_game():
    """common/ is shared by every generation, so it imports none of them (nor web/)."""
    bad = [f"{f.relative_to(BACKEND)}:{line} imports {pkg}"
           for f in _py("common") for line, pkg in _imports(f) if pkg in GENERATIONS | {"web"}]
    assert not bad, "common/ must not know any game:\n" + "\n".join(bad)


def test_routes_only_talk_to_game():
    """Rule 4: routes.py, game.py and the contract use the Game interface, not a generation's readers."""
    bad = []
    for name in ("routes.py", "game.py", "contract.py", "library.py", "http_server.py"):
        f = BACKEND / "web" / name
        for line, pkg in _imports(f):
            if pkg in GENERATIONS and not (name == "library.py" and pkg == "gb1"):  # library: telling Gen 1 .gb files apart
                bad.append(f"web/{name}:{line} imports {pkg}")
    assert not bad, "rule 4 (routes only talk to Game):\n" + "\n".join(bad)


def test_each_adapter_reads_its_own_generation():
    """Rule 4: web/<generation>_game.py builds only its own generation's readers."""
    own = {"gb1_game.py": "gb1", "gbc_game.py": "gbc", "gba_game.py": "gba", "ds_game.py": "ds",
           "gameboy_game.py": None}
    bad = []
    for name, gen in own.items():
        for line, pkg in _imports(BACKEND / "web" / name):
            if pkg in GENERATIONS and pkg != gen:
                bad.append(f"web/{name}:{line} imports {pkg}")
    assert not bad, "rule 4 (one adapter per generation):\n" + "\n".join(bad)


def test_files_stay_small():
    """Rule 7: one subject per file; past ~600 lines a file wants splitting."""
    bad = []
    for f in sorted(BACKEND.rglob("*.py")):
        rel = str(f.relative_to(BACKEND))
        if rel.startswith("tests/"):
            continue
        n = len(f.read_text().splitlines())
        limit = LONG_FILES_MAX if rel in LONG_FILES else MAX_LINES
        if n > limit:
            bad.append(f"{rel}: {n} lines (at most {limit})")
    assert not bad, "rule 7 (one subject per file):\n" + "\n".join(bad)


def test_frontend_decides_by_data():
    """Rule 6: the page checks a flag or a field, not which game it is."""
    pattern = re.compile(r"\.test\(\s*state\.rom\.game|state\.rom\.game\s*[!=]==|rom\.game\s*[!=]==")
    bad = []
    for f in sorted(FRONTEND.rglob("*.js")):
        rel = str(f.relative_to(FRONTEND))
        if rel in GAME_NAME_OK:
            continue
        for i, line in enumerate(f.read_text().splitlines(), 1):
            if pattern.search(line):
                bad.append(f"frontend/js/{rel}:{i}: {line.strip()[:100]}")
    assert not bad, "rule 6 (the frontend decides by data):\n" + "\n".join(bad)


def test_every_module_says_what_it_does():
    """Rule 8: a module starts with a docstring saying what it reads and from where."""
    bad = []
    for f in sorted(BACKEND.rglob("*.py")):
        rel = str(f.relative_to(BACKEND))
        if rel.startswith("tests/") or f.name == "__init__.py" and not f.read_text().strip():
            continue
        if ast.get_docstring(ast.parse(f.read_text())) is None:
            bad.append(rel)
    assert not bad, "rule 8 (module docstrings):\n" + "\n".join(bad)

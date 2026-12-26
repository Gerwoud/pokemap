# Testing

```
pip install -r requirements-dev.txt
python3 -m pytest backend/tests     # from the repository root
python3 -m pyflakes backend
```

## What the tests check

| File | Checks | Needs ROMs |
|---|---|---|
| `test_architecture.py` | ARCHITECTURE.md's rules that can be read from the code: no generation imports another (or `web/`), `common/` knows no game, routes only use `Game`, each adapter builds only its own generation, files stay under ~650 lines, every module has a docstring, the frontend doesn't decide by game name | no |
| `test_contract_checker.py` | The contract checker itself catches extra, missing and mistyped fields | no |
| `test_contract.py` | Every game in `roms/` answers every route (`roms`, `world` for every world, `encounters`, `trainers`, `npcs`, `events`, `items`, `dex`, sample `dex/{species}`) in the shape `web/contract.py` describes, and the main pictures are PNGs | yes |

Without ROMs (as on CI), `test_contract.py` skips itself. That's not a pass: run it locally with your
games before changing what a route answers. It takes about 20 seconds for eight games.

## Changing code without changing what it does

For a refactor, the tests aren't enough: they check shapes, not values. Take a **snapshot** of every
answer before and compare after:

1. For every loaded game, record a hash of every JSON route, every world, sample Pokédex entries and
   a broad set of pictures (tiles at a few zooms, icons, Pokémon and trainer pictures, sprites,
   walking sheets). Record errors as answers too, so a crash shows up as a difference.
2. Run it twice on the unchanged code: the hashes must match, or the check means nothing.
3. After each step of the refactor, compare. Every difference is either intended (say which) or a bug.

The `data-verifier` agent does this, and checks data against pret's disassemblies (see
[agents.md](agents.md)). The refactor that split the readers by subject was done this way: 5219
answers, unchanged apart from three intended fixes.

## CI

`.github/workflows/ci.yml` runs on every push and pull request:

- **Backend**, on Python 3.10 and 3.12: pyflakes, then the tests (the contract tests skip, there are no
  ROMs on CI).
- **Frontend**: every script under `frontend/js` must parse (`node --check`).
- **Battle engine**: `engine-rs` must compile (`cargo check`).

The badge at the top of the README shows the latest result.

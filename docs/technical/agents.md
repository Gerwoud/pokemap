# Working with agents

Better Town Map is built with [Claude Code](https://claude.com/claude-code). Besides the main session, four
**agents** (in `.claude/agents/`) each do one job in the workflow. They start with a fresh context,
do their job, and report back; the main session decides what to do with it. Ask for one by name
("have the architect review this", "use the rom-researcher to find…").

## The workflow

```
   idea / bug
       │
       ▼
 rom-researcher ──── where is it in the ROM, how is it stored, what does the game do with it?
       │                (pret disassemblies and symbol files; addresses only)
       ▼
 main session ────── writes the code
       │
       ▼
 data-verifier ───── is the data right (against pret's source), did nothing else change
       │                (snapshot), does the page work (browser)?
       ▼
 architect ───────── does the structure still hold (ARCHITECTURE.md, the contract, the tests)?
       │
       ▼
 docs-keeper ─────── are the README and docs/ still true?
       │
       ▼
    commit
```

Small changes skip steps: a wording fix needs none of them, a new table in a known game needs the
researcher and the verifier, a refactor needs the verifier's snapshot and the architect.

## The agents

| Agent | Job | Changes files? |
|---|---|---|
| [`rom-researcher`](../../.claude/agents/rom-researcher.md) | Finds where something lives in a ROM and how the game uses it, from pret's disassemblies and symbol files. Reports layout entries ready to paste, the format, the game's logic, and what it confirmed against your ROM. | no |
| [`data-verifier`](../../.claude/agents/data-verifier.md) | Checks the output: against pret's source data, against a snapshot of every API answer taken before a change, and in the running page with a headless browser. Reports mismatches with evidence. | no |
| [`architect`](../../.claude/agents/architect.md) | Reviews a change against [ARCHITECTURE.md](../../ARCHITECTURE.md): runs the tests and pyflakes, then checks what a machine can't (where code belongs, contract meanings). Verdict: holds, holds with notes, or breaks the structure. | no |
| [`docs-keeper`](../../.claude/agents/docs-keeper.md) | Updates the README and `docs/` after a change, checking each claim against the code. | Markdown only |

Only the docs-keeper edits anything, and only Markdown. The others report, so the main session stays
the one place where code changes.

## Why these and not more

Each one is a job that was done by hand, over and over, while building the Game Boy games: digging
addresses out of symbol files, comparing every trainer and wild slot with the disassembly, checking a
refactor changed nothing, and keeping the README up to date. A separate agent for writing code, or
for reviewing bugs, would only repeat the main session.

## What the agents can't see

- **Your ROMs** are on your computer: the agents read them there, and never copy game data into the
  repository (rule 1).
- **CI has no ROMs**, so the contract tests only run on your computer. The data-verifier and the
  architect say when they couldn't run them.

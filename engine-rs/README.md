# pokesim (engine-rs)

A Rust port of Better Town Map's Generation 3 battle engine, for long simulation runs. It covers the battle
itself (`frontend/js/sim/battle.js`) and the trainers' AI (`frontend/js/sim/ai.js`), including the
interpreter for the AI scripts read from the ROM. Single battles only: double battles
(`frontend/js/sim/double.js`) are JavaScript alone.

The JavaScript engine stays the reference and the fallback. This one is a port line by line, and it
draws every random number in the same order. So a seed gives the **same battle** in both: the same
winner, the same number of turns, and every Pokémon's HP at the end.

## Build

```sh
curl https://sh.rustup.rs -sSf | sh -s -- -y --no-modify-path --profile minimal   # once
cd engine-rs && cargo build --release && cp target/release/libpokesim.so pokesim.node
```

## Use

The research scripts switch to it with `ENGINE=rust`, for example
`ENGINE=rust node research/studies/budget.js`.
Only `BT.winRate` is replaced (`research/lib/engine.js`); training, move choice and everything else
stays in JavaScript.

Directly from Node:

```js
const sim = require("./engine-rs/pokesim.node");
const game = sim.load(JSON.stringify(battleData));          // research/data/<rom>/battle.json
JSON.parse(sim.winRate(game, JSON.stringify(team), JSON.stringify(trainer), n, seed, badges));
JSON.parse(sim.battle(game, JSON.stringify(team), JSON.stringify(trainer), seed, badges)); // one battle
```

## Check

```sh
node research/validation/rust.js 30000 7               # FireRed
GAME=emerald node research/validation/rust.js 20000 3  # Emerald
```

Random teams (species, levels, moves, IVs, natures, abilities, held items) play the games' real
trainers, with their parties, items and AI, in both engines. Results on 25 December 2026:
30,000 of 30,000 battles identical in FireRed and 20,000 of 20,000 in Emerald. The aggregate
statistics of `winRate` are identical too, including the floating-point sums. A whole study
(`budget.js Abra`) writes a byte-identical CSV with either engine.

## Speed

`winRate` for a team of two runs 3,000 battles 15–24× faster than in Node (measured against Misty,
Koga and Lance). A whole study runs about 12× faster, since training still happens in JavaScript.

## Keeping the two in sync

Any change to `battle.js` or `ai.js` has to be made here too, and then checked again with
`research/validation/rust.js`.

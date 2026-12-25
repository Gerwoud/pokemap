"use strict";
// Experience needed to reach a level, by growth rate (the byte at offset 19 of a species' base stats,
// in the order the third-generation games use).
const GROWTH = ["medium fast", "erratic", "fluctuating", "medium slow", "fast", "slow"];

function expAt(growth, n) {
  if (n <= 1) return 0;
  const c = n ** 3;
  switch (growth) {
    case 0: return c;
    case 1: return n < 50 ? Math.floor((c * (100 - n)) / 50) : n < 68 ? Math.floor((c * (150 - n)) / 100)
      : n < 98 ? Math.floor((c * Math.floor((1911 - 10 * n) / 3)) / 500) : Math.floor((c * (160 - n)) / 100);
    case 2: return n < 15 ? Math.floor((c * (Math.floor((n + 1) / 3) + 24)) / 50) : n < 36 ? Math.floor((c * (n + 14)) / 50)
      : Math.floor((c * (Math.floor(n / 2) + 32)) / 50);
    case 3: return Math.floor(1.2 * c - 15 * n * n + 100 * n - 140);
    case 4: return Math.floor((4 * c) / 5);
    case 5: return Math.floor((5 * c) / 4);
    default: return c;
  }
}

// The experience a Pokémon of this species gains going from level `from` to `to` (0 if not higher).
const expBetween = (growth, from, to) => (to > from ? expAt(growth, to) - expAt(growth, from) : 0);

module.exports = { GROWTH, expAt, expBetween };

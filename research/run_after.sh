#!/usr/bin/env bash
# The rest of the paper's simulations: FireRed with TMs, the check of the level search, and Emerald.
set -euo pipefail
cd "$(dirname "$0")/.."
echo "== FireRed with TMs $(date +%T)"
SEED=1 TMS=1 node research/studies/starters.js solo
SEED=1 TMS=1 node research/studies/tiers.js
echo "== level search check $(date +%T)"
node research/studies/monotone.js 240
echo "== Emerald $(date +%T)"
GAME=emerald node research/studies/battles.js
for seed in 1 100003; do
  GAME=emerald SEED=$seed node research/studies/starters.js solo
  GAME=emerald SEED=$seed node research/studies/tiers.js
done
echo "== done $(date +%T)"

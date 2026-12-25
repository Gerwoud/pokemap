#!/usr/bin/env bash
# Emerald again after the Safari Zone extension became post-game (86 families instead of 102).
# The starters alone don't depend on the families, so their csvs stay.
set -euo pipefail
cd "$(dirname "$0")/.."
export ENGINE=${ENGINE:-rust} GAME=emerald
for seed in 1 100003; do echo "== tiers seed $seed $(date +%T)"; SEED=$seed node research/studies/tiers.js; done
echo "== tiers with TMs $(date +%T)"; SEED=1 TMS=1 node research/studies/tiers.js
echo "== level search check $(date +%T)"; node research/studies/monotone.js 240
echo "== budget $(date +%T)"; SEED=1 node research/studies/budget.js
echo "== done $(date +%T)"

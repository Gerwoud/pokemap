#!/usr/bin/env bash
# Version 2: the experience budget (study 5) in both games, and the checks Emerald lacked (TMs, level search).
set -euo pipefail
cd "$(dirname "$0")/.."
export ENGINE=${ENGINE:-rust}   # the Rust engine (engine-rs), identical battles, ~15x faster; ENGINE=js for the original
echo "== FireRed budget $(date +%T)"
SEED=1 node research/studies/budget.js
echo "== Emerald with TMs $(date +%T)"
GAME=emerald SEED=1 TMS=1 node research/studies/starters.js solo
GAME=emerald SEED=1 TMS=1 node research/studies/tiers.js
echo "== Emerald level search check $(date +%T)"
GAME=emerald node research/studies/monotone.js 240
echo "== Emerald budget $(date +%T)"
GAME=emerald SEED=1 node research/studies/budget.js
echo "== done $(date +%T)"

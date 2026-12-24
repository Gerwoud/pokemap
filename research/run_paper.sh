#!/usr/bin/env bash
# Every simulation behind the tier-list paper, in order. Needs research/data (python research/export.py).
# About an hour on 8 cores. Then: python research/paper/analysis.py && (cd research/paper && latexmk -pdf tiers.tex)
set -euo pipefail
cd "$(dirname "$0")/.."
run() { echo "== SEED=$1 WINS=$2  $(date +%T)"; SEED=$1 WINS=$2 node research/studies/starters.js solo; SEED=$1 WINS=$2 node research/studies/tiers.js; }
for seed in 1 100003 200003 300003; do run "$seed" 0.7; done
run 1 0.5
run 1 0.9
echo "== done $(date +%T)"

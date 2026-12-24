#!/usr/bin/env bash
# Packs the paper for arXiv: the sources, text.tex and generated/ only, and checks that the package
# builds on its own with pdflatex. Output: research/paper/arxiv.tar.gz
set -euo pipefail
cd "$(dirname "$0")"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/generated/emerald"
cp tiers.tex text.tex "$tmp/"
cp generated/*.tex generated/*.pdf "$tmp/generated/"; cp generated/emerald/*.tex generated/emerald/*.pdf "$tmp/generated/emerald/"
( cd "$tmp" && for i in 1 2; do pdflatex -interaction=nonstopmode -halt-on-error tiers.tex > build.log || { tail -20 build.log; exit 1; }; done
  if grep -q "undefined" tiers.log; then grep "undefined" tiers.log; exit 1; fi )
tar -czf arxiv.tar.gz -C "$tmp" tiers.tex text.tex generated
echo "arxiv.tar.gz: $(tar -tzf arxiv.tar.gz | wc -l) files, builds on its own"

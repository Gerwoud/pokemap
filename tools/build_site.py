"""Build the static site, where visitors bring their own game: python3 tools/build_site.py [out]

Copies frontend/ to `out` (default dist/), switches the page to the static mode (js/mode.js), and
adds the Rust engine (pokemap-rs) built to WebAssembly, which reads the games in the browser. The result is
plain files: any static host serves it (Cloudflare Pages, GitHub Pages, `python3 -m http.server`). It holds
no game data: every visitor's own files are read in their browser.
"""
from __future__ import annotations

import hashlib
import re
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
# Cloudflare Pages reads this file; other hosts ignore it. The page asks for everything by its plain name, so
# the browser checks for a newer one each time.
HEADERS = """/*
  X-Content-Type-Options: nosniff
  Referrer-Policy: strict-origin-when-cross-origin
  X-Frame-Options: SAMEORIGIN
/sw.js
  Cache-Control: no-cache
"""
# Without it Cloudflare answers a missing file with the front page.
NOT_FOUND = """<!DOCTYPE html>
<html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width"><title>Not found · Better Town Map</title>
<body style="font:16px/1.5 system-ui;text-align:center;padding:20vh 20px"><h1>There's nothing here</h1><p>This page doesn't exist on Better Town Map.</p></body></html>
"""


def build(out: Path) -> None:
    wasm = _engine_wasm()
    if wasm is None:
        sys.exit("The site needs the Rust engine: install Rust (rustup.rs), then run: rustup target add wasm32-unknown-unknown")
    if out.exists():
        shutil.rmtree(out)
    shutil.copytree(ROOT / "frontend", out, ignore=shutil.ignore_patterns(".DS_Store"))
    (out / "wasm").mkdir()
    shutil.copy(wasm, out / "wasm" / "pokemap.wasm")
    _version(out)
    (out / "_headers").write_text(HEADERS)
    (out / "404.html").write_text(NOT_FOUND, encoding="utf-8")
    (out / ".nojekyll").write_text("")  # GitHub Pages: serve every file as it is
    size = sum(f.stat().st_size for f in out.rglob("*") if f.is_file())
    print(f"Built {out} ({size / 1e6:.1f} MB)")


def _version(out: Path) -> None:
    """Static mode, and a version (from what the files hold) behind the address of every script and style sheet:
    browsers and Cloudflare keep those for hours, and half an old site with half a new one breaks."""
    files = sorted(f for f in out.rglob("*") if f.is_file())
    version = "?v=" + hashlib.sha1(b"".join(f.read_bytes() for f in files)).hexdigest()[:10]
    (out / "js" / "mode.js").write_text(
        f'"use strict";\nwindow.POKEMAP_STATIC = true; // the visitor brings their own game\nwindow.POKEMAP_VERSION = "{version}";\n')
    page = out / "index.html"
    page.write_text(re.sub(r'((?:src|href)="(?:js|css|vendor)/[^"?]+)"', rf'\1{version}"', page.read_text(encoding="utf-8")), encoding="utf-8")


def _engine_wasm() -> Path | None:
    """pokemap-rs built for WebAssembly: built now if cargo is there, else whatever was built before."""
    crate = ROOT / "pokemap-rs"
    built = crate / "target" / "wasm32-unknown-unknown" / "release" / "pokemap.wasm"
    cargo = shutil.which("cargo") or str(Path.home() / ".cargo" / "bin" / "cargo")
    if Path(cargo).exists():
        subprocess.run([cargo, "build", "--release", "--target", "wasm32-unknown-unknown"], cwd=crate, check=False)
    return built if built.exists() else None


if __name__ == "__main__":
    build(Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "dist")

// The static site's Python: Pyodide (Python built for WebAssembly) runs Better Town Map's own ROM readers
// on the visitor's game files, in this worker so the page stays smooth. Python, numpy, Pillow and
// Better Town Map's code load as soon as the worker starts, while the visitor is still choosing a file;
// then the page sends "start" with the files, and each api request with a port to answer on.
"use strict";

importScripts("https://cdn.jsdelivr.net/pyodide/v0.26.4/full/pyodide.js");

const CODE = new URL("../../py/pokemap.zip", self.location.href).href; // packed by tools/build_site.py
const WASM = new URL("../../wasm/pokemap.wasm", self.location.href).href; // pokemap-rs: its PNG writer

// The Rust PNG writer, if the site has it (the build skips it without Rust): Python hands each
// picture's RGBA pixels here instead of to Pillow.
let tiles = null;
async function loadTiles() {
  try { tiles = (await WebAssembly.instantiateStreaming(fetch(WASM))).instance.exports; } catch { tiles = null; }
}
self.encodePng = (rgba, width, height) => {
  const n = rgba.length, at = tiles.tiles_alloc(n) >>> 0, lenAt = tiles.tiles_alloc(4) >>> 0;
  new Uint8Array(tiles.memory.buffer, at, n).set(rgba);
  const out = tiles.tiles_encode_png(at, width, height, lenAt) >>> 0;
  const len = new DataView(tiles.memory.buffer).getUint32(lenAt, true);
  const png = new Uint8Array(tiles.memory.buffer, out, len).slice();
  tiles.tiles_free(at, n); tiles.tiles_free(out, len); tiles.tiles_free(lenAt, 4);
  return png;
};
let python = null; // the loaded interpreter, with Better Town Map imported
let ready = null; // the games read
let started = null; // set to ready once "start" comes
const startedOnce = new Promise((ok) => { started = ok; });
let handle = null;

const say = (text) => self.postMessage({ type: "progress", text });

async function boot() {
  const wasm = loadTiles();
  const py = await loadPyodide();
  await py.loadPackage(["numpy", "pillow"]);
  py.unpackArchive(await (await fetch(CODE)).arrayBuffer(), "zip", { extractDir: "/app" });
  py.FS.mkdirTree("/roms");
  py.runPython(`
import os, sys
os.environ["POKEMAP_ROM_DIR"] = "/roms"
os.environ["POKEMAP_CACHE_DIR"] = "/tmp/cache"
sys.path.insert(0, "/app")
import web.browser  # Better Town Map and what it uses (numpy, Pillow): a few seconds, done before the files come
`);
  await wasm;
  if (tiles) py.runPython(`
from js import encodePng
from pyodide.ffi import to_js
import web.images
web.images.use_encoder(lambda rgba, w, h: encodePng(to_js(rgba), w, h).to_bytes())
`);
  return py;
}
const booting = boot();

self.onmessage = (e) => {
  const m = e.data;
  if (m.type === "start") {
    ready = start(m.files);
    started(ready);
    ready.catch((err) => self.postMessage({ type: "error", text: String(err && err.message || err) }));
  } else if (m.type === "api") queueUp(m, e.ports[0]);
  else if (m.type === "cancel") for (const j of queue) if (j.m.path === decodeURIComponent(m.path)) j.cancelled = true;
};

// Requests wait in a queue, and the newest goes first: after a zoom or a drag, the tiles now on
// screen come before the ones asked for on the way. One request per turn of the event loop, so a
// "cancel" (the page dropped the tile) arrives before its turn.
const queue = [];
let pumping = false;
function queueUp(m, port) {
  const job = { m, port, cancelled: false };
  port.onmessage = (e) => { if (e.data === "cancel") job.cancelled = true; };
  queue.push(job);
  pump();
}
function pump() {
  if (pumping) return;
  if (!queue.length) return idle();
  pumping = true;
  setTimeout(async () => {
    try { await (await startedOnce); } catch { /* answer() reports it */ }
    // JSON (what the page needs to work) before pictures; among pictures, the newest first
    const at = queue.findIndex((j) => !/\.png$/.test(j.m.path));
    const job = at >= 0 ? queue.splice(at, 1)[0] : queue.pop();
    if (job.cancelled) job.port.postMessage({ status: 499, ctype: "text/plain", body: "" });
    else await answer(job.m, job.port);
    pumping = false;
    pump();
  }, 0);
}

// With nothing waiting, one step of the slow work a game does once (finding its moving tiles,
// the roaming Pokémon's routes), so it's done before the visitor zooms in or opens a panel.
let warming = true;
function idle() {
  if (!warming || !handle) return;
  setTimeout(() => {
    if (queue.length || pumping) return pump();
    try { warming = python.pyimport("web.browser").warm_step(); } catch { warming = false; }
    pump();
  }, 50);
}

async function start(files) {
  let done = false;
  booting.then(() => { done = true; });
  await Promise.resolve();
  if (!done) say("Loading Python (about 10 MB, kept by your browser after the first time)…");
  python = await booting;
  for (const f of files) python.FS.writeFile(`/roms/${f.name}`, new Uint8Array(f.data));
  say(`Reading your game${files.length > 1 ? "s" : ""}…`);
  const browser = python.pyimport("web.browser");
  browser.start();
  handle = browser.handle;
  self.postMessage({ type: "ready" });
  idle();
}

async function answer(m, port) {
  try {
    await ready;
    const out = handle(m.path, m.query);
    const [status, ctype, body] = out.toJs();
    out.destroy();
    const bytes = body instanceof Uint8Array ? body : new Uint8Array(body);
    port.postMessage({ status, ctype, body: bytes.buffer }, [bytes.buffer]);
  } catch (err) {
    port.postMessage({ status: 500, ctype: "application/json", body: JSON.stringify({ error: String(err) }) });
  }
}

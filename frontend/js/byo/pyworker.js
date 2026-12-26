// The static site's Python: Pyodide (Python built for WebAssembly) runs PokéMap's own ROM readers
// on the visitor's game files, in this worker so the page stays smooth. Python, numpy, Pillow and
// PokéMap's code load as soon as the worker starts, while the visitor is still choosing a file;
// then the page sends "start" with the files, and each api request with a port to answer on.
"use strict";

importScripts("https://cdn.jsdelivr.net/pyodide/v0.26.4/full/pyodide.js");

const CODE = new URL("../../py/pokemap.zip", self.location.href).href; // packed by tools/build_site.py
let python = null; // the loaded interpreter, with PokéMap imported
let ready = null; // the games read
let handle = null;

const say = (text) => self.postMessage({ type: "progress", text });

async function boot() {
  const py = await loadPyodide();
  await py.loadPackage(["numpy", "pillow"]);
  py.unpackArchive(await (await fetch(CODE)).arrayBuffer(), "zip", { extractDir: "/app" });
  py.FS.mkdirTree("/roms");
  py.runPython(`
import os, sys
os.environ["POKEMAP_ROM_DIR"] = "/roms"
os.environ["POKEMAP_CACHE_DIR"] = "/tmp/cache"
sys.path.insert(0, "/app")
import web.browser  # PokéMap and what it uses (numpy, Pillow): a few seconds, done before the files come
`);
  return py;
}
const booting = boot();

self.onmessage = (e) => {
  const m = e.data;
  if (m.type === "start") {
    ready = start(m.files);
    ready.catch((err) => self.postMessage({ type: "error", text: String(err && err.message || err) }));
  } else if (m.type === "api") answer(m, e.ports[0]);
};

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

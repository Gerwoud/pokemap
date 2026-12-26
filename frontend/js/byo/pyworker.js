// The static site's Python: Pyodide (Python built for WebAssembly) runs PokéMap's own ROM readers
// on the visitor's game files, in this worker so the page stays smooth. The page sends "start"
// with the files, then each api request with a port to answer on.
"use strict";

importScripts("https://cdn.jsdelivr.net/pyodide/v0.26.4/full/pyodide.js");

let ready = null;
let handle = null;

self.onmessage = (e) => {
  const m = e.data;
  if (m.type === "start") {
    ready = start(m.files, m.code);
    ready.catch((err) => self.postMessage({ type: "error", text: String(err && err.message || err) }));
  }
  else if (m.type === "api") answer(m, e.ports[0]);
};

const say = (text) => self.postMessage({ type: "progress", text });

async function start(files, code) {
  say("Loading Python (about 10 MB, kept by your browser after the first time)…");
  const py = await loadPyodide();
  await py.loadPackage(["numpy", "pillow"]);
  say("Loading PokéMap…");
  py.unpackArchive(await (await fetch(code)).arrayBuffer(), "zip", { extractDir: "/app" });
  py.FS.mkdirTree("/roms");
  for (const f of files) py.FS.writeFile(`/roms/${f.name}`, new Uint8Array(f.data));
  say(`Reading your game${files.length > 1 ? "s" : ""}…`);
  py.runPython(`
import os, sys
os.environ["POKEMAP_ROM_DIR"] = "/roms"
os.environ["POKEMAP_CACHE_DIR"] = "/tmp/cache"
sys.path.insert(0, "/app")
`);
  const browser = py.pyimport("web.browser");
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

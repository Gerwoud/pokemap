// The static site's Rust engine (pokemap-rs, built to WebAssembly): it reads Red to Emerald
// itself, in a fraction of a second and with no Python to download, and answers what it can of
// the API. The page sends "add" with the visitor's files (it says which it took), then api
// requests with a port to answer on; a 501 means "ask Python".
"use strict";

const WASM = new URL("../../wasm/pokemap.wasm", self.location.href).href;
let rs = null; // the module's exports
let lib = 0; // its set of games
let code = null; // the compiled module, to start afresh from
const ready = WebAssembly.compileStreaming(fetch(WASM)).then((m) => { code = m; return begin(); }).catch(() => { rs = null; });
async function begin() {
  rs = (await WebAssembly.instantiate(code)).exports;
  lib = rs.pk_new();
}
const utf8 = new TextEncoder();

// Addresses come back as signed numbers: past 2 GB (several DS games) they'd be negative.
const room = (n) => rs.tiles_alloc(n) >>> 0;
function put(bytes) {
  const at = room(bytes.length);
  new Uint8Array(rs.memory.buffer, at, bytes.length).set(bytes);
  return at;
}

function request(path) {
  const p = utf8.encode(path), at = put(p), lenAt = room(4);
  const out = rs.pk_request(lib, at, p.length, lenAt) >>> 0;
  const len = new DataView(rs.memory.buffer).getUint32(lenAt, true);
  const raw = new Uint8Array(rs.memory.buffer, out, len).slice();
  rs.tiles_free(at, p.length); rs.tiles_free(out, len); rs.tiles_free(lenAt, 4);
  return { status: raw[0] | (raw[1] << 8), ctype: ["application/json", "image/png", "audio/wav"][raw[2]] || "application/json", body: raw.slice(3).buffer };
}

// Whether the engine reads this file. pk_take keeps the game's bytes where they are (a DS game is
// 128 to 256 MB).
function take(f) {
  const name = utf8.encode(f.name), data = new Uint8Array(f.data);
  const n = put(name), ok = rs.pk_take(lib, n, name.length, put(data), data.length);
  rs.tiles_free(n, name.length);
  return !!ok;
}

// A damaged game can stop the engine halfway, and nothing it holds can be trusted after that: start
// a new one with the games that were fine.
let good = []; // the files it has read
async function restart(files) {
  await begin();
  good = files;
  for (const f of files) take(f);
}

let busy = ready; // one message at a time: a restart takes a moment
self.onmessage = (e) => { busy = busy.then(() => handle(e)); };
async function handle(e) {
  const m = e.data;
  if (m.type === "add") {
    for (const f of rs ? m.files : []) {
      try { if (take(f)) good.push(f); } catch { await restart(good); }
    }
    const taken = good.map((f) => f.name);
    const read = (path) => JSON.parse(new TextDecoder().decode(request(path).body));
    self.postMessage({ type: "added", taken, roms: taken.length ? read("roms").roms : [], complete: taken.length ? read("engine").complete : [] });
  } else if (m.type === "api") {
    let r = { status: 501, ctype: "application/json", body: new ArrayBuffer(0) };
    try { if (rs) r = request(m.path + (m.query || "")); } catch {
      await restart(good);
      r = { status: 500, ctype: "application/json", body: utf8.encode('{"error":"this part of the game could not be read"}').buffer };
    }
    e.ports[0].postMessage(r, [r.body]);
  }
}

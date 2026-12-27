// The static site's Rust engine (pokemap-rs, built to WebAssembly): it reads Red to Emerald
// itself, in a fraction of a second and with no Python to download, and answers what it can of
// the API. The page sends "add" with the visitor's files (it says which it took), then api
// requests with a port to answer on; a 501 means "ask Python".
"use strict";

const WASM = new URL("../../wasm/pokemap.wasm", self.location.href).href;
let rs = null; // the module's exports
let lib = 0; // its set of games
const ready = WebAssembly.instantiateStreaming(fetch(WASM))
  .then((r) => { rs = r.instance.exports; lib = rs.pk_new(); })
  .catch(() => { rs = null; });
const utf8 = new TextEncoder();

function put(bytes) {
  const at = rs.tiles_alloc(bytes.length);
  new Uint8Array(rs.memory.buffer, at, bytes.length).set(bytes);
  return at;
}

function request(path) {
  const p = utf8.encode(path), at = put(p), lenAt = rs.tiles_alloc(4);
  const out = rs.pk_request(lib, at, p.length, lenAt);
  const len = new DataView(rs.memory.buffer).getUint32(lenAt, true);
  const raw = new Uint8Array(rs.memory.buffer, out, len).slice();
  rs.tiles_free(at, p.length); rs.tiles_free(out, len); rs.tiles_free(lenAt, 4);
  return { status: raw[0] | (raw[1] << 8), ctype: ["application/json", "image/png", "audio/wav"][raw[2]] || "application/json", body: raw.slice(3).buffer };
}

self.onmessage = async (e) => {
  await ready;
  const m = e.data;
  if (m.type === "add") {
    const taken = [];
    for (const f of rs ? m.files : []) {
      const name = utf8.encode(f.name), data = new Uint8Array(f.data);
      const n = put(name), d = put(data);
      // pk_take keeps the game's bytes where they are (a DS game is 128 to 256 MB); pk_add copies them
      if (rs.pk_take) { if (rs.pk_take(lib, n, name.length, d, data.length)) taken.push(f.name); }
      else { if (rs.pk_add(lib, n, name.length, d, data.length)) taken.push(f.name); rs.tiles_free(d, data.length); }
      rs.tiles_free(n, name.length);
    }
    const read = (path) => JSON.parse(new TextDecoder().decode(request(path).body));
    self.postMessage({ type: "added", taken, roms: taken.length ? read("roms").roms : [], complete: taken.length ? read("engine").complete : [] });
  } else if (m.type === "api") {
    const r = rs ? request(m.path + (m.query || "")) : { status: 501, ctype: "application/json", body: new ArrayBuffer(0) };
    e.ports[0].postMessage(r, [r.body]);
  }
};

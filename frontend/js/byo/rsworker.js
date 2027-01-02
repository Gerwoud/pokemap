// The static site's Rust engine (pokemap-rs, built to WebAssembly): it reads the visitor's games and
// answers the API. The page sends "add" with the files (it says which it took), then api requests
// with a port to answer on.
"use strict";

const WASM = new URL(`../../wasm/pokemap.wasm${self.location.search}`, self.location.href).href;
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
  try {
    await begin();
    good = files;
    for (const f of files) take(f);
  } catch { // even that fails, mostly for lack of memory: the page says so
    rs = null;
    self.postMessage({ stopped: true });
  }
}

// What's asked waits in a queue: first what the page can't do without (and quick tiles), then tiles,
// then the far zoomed-out ones, which can take seconds on a DS game. Those go in steps, so whatever is
// asked meanwhile (the visitor zooms in) needn't wait for them.
const queue = [];
let working = false;
self.onmessage = (e) => {
  const job = { m: e.data, port: e.ports[0], rank: rankOf(e.data), cancelled: false, steps: null };
  // the service worker says so when the page no longer wants it
  if (job.port) job.port.onmessage = (c) => { if (c.data === "cancel") job.cancelled = true; };
  queue.push(job);
  if (!working) work();
};
const tileOf = (m) => m.type === "api" && /^([^/]+\/a?tiles\/[^/]+)\/(-?\d+)\/(-?\d+)\/(-?\d+)\.png$/.exec(m.path);
function rankOf(m) {
  const tile = tileOf(m);
  return !tile || m.query === "?quick" ? 0 : +tile[2] >= -2 ? 1 : 2;
}
// A far tile is made of nearer ones, which the engine keeps: draw those first, one at a time.
function stepsOf(m) {
  const [, at, z, x, y] = tileOf(m), n = 2 ** (-2 - z), steps = [];
  for (let dy = 0; dy < n; dy++) for (let dx = 0; dx < n; dx++) steps.push(`${at}/-2/${x * n + dx}/${y * n + dy}.png`);
  return steps;
}
const breath = new MessageChannel(); // lets new messages in between two steps, without a timer's delay
const breathe = () => new Promise((ok) => { breath.port1.onmessage = ok; breath.port2.postMessage(0); });
async function work() {
  working = true;
  await ready;
  while (queue.length) {
    let at = 0;
    queue.forEach((j, i) => { if (j.rank < queue[at].rank) at = i; });
    const job = queue[at];
    if (job.cancelled) {
      queue.splice(at, 1);
      job.port.postMessage({ status: 499, ctype: "text/plain", body: new ArrayBuffer(0) });
    } else if (job.rank === 2 && (job.steps ||= stepsOf(job.m)).length) {
      try { if (rs) request(job.steps.shift()); } catch { job.steps = []; await restart(good); }
    } else {
      queue.splice(at, 1);
      await handle(job);
    }
    await breathe();
  }
  working = false;
}
async function handle({ m, port }) {
  if (m.type === "add") {
    const halted = []; // reading these stopped halfway
    for (const f of m.files) {
      if (!rs) break;
      try { if (take(f)) good.push(f); } catch { halted.push(f.name); await restart(good); }
    }
    self.postMessage({ started: !!rs, taken: good.map((f) => f.name), halted });
  } else if (m.type === "api") {
    let r = { status: 501, ctype: "application/json", body: new ArrayBuffer(0) };
    try { if (rs) r = request(m.path + (m.query || "")); } catch {
      await restart(good);
      r = { status: 500, ctype: "application/json", body: utf8.encode('{"error":"this part of the game could not be read"}').buffer };
    }
    port.postMessage(r, [r.body]);
  }
}

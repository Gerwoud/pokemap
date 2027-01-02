// The site's first address sends people on to the new one. A browser keeps pins, checklists, teams and saves per
// address, so they go along, packed behind the # of the link: that part never leaves the browser. The game file
// is too big for that: they choose it once more. Loaded before everything else.
"use strict";

const OLD_HOME = "https://gerwoud.github.io", NEW_HOME = "https://bettertownmap.com/";
const MOVED_MAX = 200000; // characters a link can safely hold, in every browser

const pipe = async (bytes, stream) => new Uint8Array(await new Response(new Blob([bytes]).stream().pipeThrough(stream)).arrayBuffer());
async function packMoved(data) {
  const bytes = await pipe(new TextEncoder().encode(JSON.stringify(data)), new CompressionStream("deflate-raw"));
  let text = "";
  for (let i = 0; i < bytes.length; i += 8192) text += String.fromCharCode(...bytes.subarray(i, i + 8192));
  return btoa(text).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}
async function unpackMoved(text) {
  const bytes = Uint8Array.from(atob(text.replace(/-/g, "+").replace(/_/g, "/")), (c) => c.charCodeAt(0));
  return JSON.parse(new TextDecoder().decode(await pipe(bytes, new DecompressionStream("deflate-raw"))));
}

// At the old address: everything of ours, and on to the new one.
async function moveOut() {
  const view = location.hash.slice(1);
  let packed = "";
  try {
    const mine = Object.entries(localStorage).filter(([k]) => /^pokemap[:-]/.test(k));
    packed = mine.length ? await packMoved(Object.fromEntries(mine)) : "";
    // Too much for a link: the saves are the biggest, and the easiest to load again
    if (packed.length > MOVED_MAX) packed = await packMoved(Object.fromEntries(mine.filter(([k]) => !k.startsWith("pokemap:save:"))));
    if (packed.length > MOVED_MAX) packed = "";
  } catch {} // an old browser, or one that keeps nothing: on to the new address all the same
  const hash = [packed && `moved=${packed}`, view].filter(Boolean).join("&");
  location.replace(NEW_HOME + (hash ? `#${hash}` : ""));
}

// At the new address: what came along, but only from the old address (anyone can make a link), and never over
// what's already here. Lists you tick or add to are joined.
async function moveIn() {
  const m = location.hash.match(/^#moved=([\w-]+)&?(.*)$/);
  if (!m) return false;
  history.replaceState(null, "", location.pathname + location.search + (m[2] ? `#${m[2]}` : ""));
  if (!document.referrer.startsWith(`${OLD_HOME}/`)) return false;
  try {
    for (const [k, v] of Object.entries(await unpackMoved(m[1]))) {
      if (!/^pokemap[:-]/.test(k) || typeof v !== "string") continue;
      const here = localStorage.getItem(k);
      if (here === null) localStorage.setItem(k, v);
      else if (/^pokemap:(pins|caught):/.test(k)) localStorage.setItem(k, JSON.stringify(joinMoved(JSON.parse(here), JSON.parse(v))));
    }
    return true;
  } catch { return false; }
}
function joinMoved(here, theirs) {
  const id = (x) => (x && typeof x === "object" ? x.id : x), have = new Set(here.map(id));
  return [...here, ...theirs.filter((x) => !have.has(id(x)))];
}

// "came": their things came along; "moved": sent on from the old address with nothing to bring; else ""
window.POKEMAP_MOVED = !window.POKEMAP_STATIC ? Promise.resolve("")
  : location.origin === OLD_HOME ? moveOut().then(() => new Promise(() => {}))
  : moveIn().then((came) => (came ? "came" : document.referrer.startsWith(`${OLD_HOME}/`) ? "moved" : ""));

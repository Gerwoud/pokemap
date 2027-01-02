// The static site's service worker: the page asks for api/... like it asks the server, and this
// hands each request to the page, whose worker (js/byo/rsworker.js) answers it from the
// visitor's own game files. Nothing goes over the network.
"use strict";

self.addEventListener("install", () => self.skipWaiting());
self.addEventListener("activate", (e) => e.waitUntil(Promise.all([self.clients.claim(), dropOldPictures()])));
// A page loaded past this worker (a hard reload) asks to be taken over.
self.addEventListener("message", (e) => { if (e.data === "claim") e.waitUntil(self.clients.claim()); });

const API = new URL("api/", self.registration.scope).pathname;

self.addEventListener("fetch", (e) => {
  const url = new URL(e.request.url);
  if (url.origin !== location.origin || !url.pathname.startsWith(API)) return;
  e.respondWith(ask(e.clientId, url, e.request.signal));
});

// Pictures (map tiles, sprites, icons) come out the same every time: keep them, so a tile is drawn
// once. The page empties this when the visitor changes their game files. The number goes up when
// the pictures are drawn differently: the old ones are dropped then.
const PICTURES = "pokemap-pictures-4";
const dropOldPictures = async () =>
  Promise.all((await caches.keys()).filter((k) => k.startsWith("pokemap-pictures") && k !== PICTURES).map((k) => caches.delete(k)));

async function ask(clientId, url, signal) {
  if (!url.pathname.endsWith(".png") || url.search === "?quick") return fromPage(clientId, url, signal);
  // Without room or a cache (a private window), the picture is simply drawn again next time.
  const cache = await caches.open(PICTURES).catch(() => null);
  const kept = cache && await cache.match(url.href).catch(() => null);
  if (kept) return kept;
  const fresh = await fromPage(clientId, url, signal);
  if (cache && fresh.ok && fresh.headers.get("Content-Type") === "image/png") await cache.put(url.href, fresh.clone()).catch(() => {});
  return fresh;
}

async function fromPage(clientId, url, signal) {
  // The page that asked (a worker's requests go to a page: only a page runs the engine's worker).
  let client = clientId && (await self.clients.get(clientId));
  if (!client || client.type !== "window") client = (await self.clients.matchAll({ type: "window" }))[0];
  if (!client) return new Response('{"error":"no page"}', { status: 503, headers: { "Content-Type": "application/json" } });
  const channel = new MessageChannel();
  const reply = new Promise((ok) => { channel.port1.onmessage = (m) => ok(m.data); });
  client.postMessage({ type: "api", path: url.pathname.slice(API.length), query: url.search }, [channel.port2]);
  // The page no longer wants it (a tile that left the screen): tell the worker to skip it.
  if (signal) signal.addEventListener("abort", () => channel.port1.postMessage("cancel"), { once: true });
  const r = await reply;
  return new Response(r.body, { status: r.status, headers: { "Content-Type": r.ctype, "Cache-Control": "no-store" } });
}

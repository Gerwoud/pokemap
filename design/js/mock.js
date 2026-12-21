// For the mockups only, nothing here goes into the real site: picks the theme from the address,
// and draws the map and sprites from your own running site, or plain stand-ins without it.
"use strict";

const LOCAL = window.POKEMAP_LOCAL || { site: "", roms: {} };
const query = new URLSearchParams(location.search);
const root = document.documentElement;
const GAMES = { firered: "FireRed", leafgreen: "LeafGreen", emerald: "Emerald", heartgold: "HeartGold", soulsilver: "SoulSilver", platinum: "Platinum", black: "Black", white: "White" };
// A nice spot per game: world, and the tile in the middle of the screen.
const SPOTS = {
  firered: ["3.0", 126.5, 76.5, "Kanto"], leafgreen: ["3.0", 126.5, 76.5, "Kanto"], emerald: ["0.9", 337, 12, "Hoenn"], heartgold: ["w0", 384, 160, "Johto & Kanto"],
  soulsilver: ["w0", 384, 160, "Johto & Kanto"], platinum: ["w0", 176, 640, "Sinnoh"], black: ["w0", 784, 592, "Unova"], white: ["w0", 784, 592, "Unova"],
};
for (const k of ["game", "time", "frame"]) if (query.get(k)) root.dataset[k] = query.get(k);
root.dataset.game ||= "firered";
root.dataset.time ||= "day";

const api = (path, game = root.dataset.game) => (LOCAL.site && LOCAL.roms[game] ? `${LOCAL.site}/api/${LOCAL.roms[game]}/${path}` : "");
const BLANK = "data:image/svg+xml," + encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" shape-rendering="crispEdges"><path fill="#8a8494" d="M5 2h6v1h2v2h1v6h-1v2h-2v1H5v-1H3v-2H2V5h1V3h2z"/><path fill="#c9c4d1" d="M5 3h6v2h2v6h-2v2H5v-2H3V5h2z"/><path fill="#8a8494" d="M7 5h2v4H7zm0 5h2v1H7z"/></svg>`);

// <img data-art="icon/16.png">: a picture from the running site.
function art(img) {
  img.onerror = () => { img.onerror = null; img.src = BLANK; };
  img.src = api(img.dataset.art, "firered") || BLANK;
}

// Without the site: grass, a path and trees, drawn here.
function plainMap(el, tile) {
  const c = Object.assign(document.createElement("canvas"), { width: 16 * 16, height: 16 * 16 }), g = c.getContext("2d");
  const box = (color, x, y, w, h) => { g.fillStyle = color; g.fillRect(x, y, w, h); };
  box("#86cfa0", 0, 0, 256, 256);
  for (let i = 0; i < 90; i++) box("#74bf90", (i * 53) % 256, (i * 97) % 256, 3, 1);
  box("#ddcb92", 0, 96, 256, 48); box("#cbb67a", 0, 142, 256, 2);
  for (let x = 0; x < 16; x++) for (const y of [0, 1, 14, 15]) { box("#2f7a4a", x * 16 + 1, y * 16 + 1, 14, 13); box("#58a866", x * 16 + 3, y * 16 + 2, 9, 7); }
  for (let x = 9; x < 15; x++) for (let y = 10; y < 13; y++) { box("#4c9c5c", x * 16, y * 16, 16, 16); for (let k = 0; k < 4; k++) box("#2f7a4a", x * 16 + k * 4 + 1, y * 16 + 6 + (k % 2) * 4, 2, 5); }
  el.style.background = `url(${c.toDataURL()}) 0 0 / ${tile * 16}px`;
  el.style.imageRendering = "pixelated";
}

// <div class="stage" data-zoom="1" data-spot="world,x,y">: a still map, the given tile in the middle.
function drawStage(stage) {
  const game = stage.dataset.game || root.dataset.game, spot = stage.dataset.spot && (game === "firered" || game === "leafgreen") ? stage.dataset.spot.split(",") : SPOTS[game];
  const [world, cx, cy] = [spot[0], +spot[1], +spot[2]], z = +(stage.dataset.zoom || 1), tile = 16 * 2 ** z;
  const W = stage.clientWidth, H = stage.clientHeight, left = cx - W / 2 / tile, top = cy - H / 2 / tile, span = 256 / tile;
  const old = stage.querySelector(".stage-tiles");
  if (old) old.remove();
  const tiles = Object.assign(document.createElement("div"), { className: "stage-tiles" });
  tiles.style.cssText = "position:absolute;inset:0;overflow:hidden";
  stage.prepend(tiles);
  if (!api("", game)) plainMap(tiles, tile);
  else {
    for (let tx = Math.max(0, Math.floor(left / span)); tx * span < left + W / tile; tx++) for (let ty = Math.max(0, Math.floor(top / span)); ty * span < top + H / tile; ty++) {
      const img = new Image(257, 257);
      img.alt = "";
      img.style.cssText = `position:absolute;left:${Math.round((tx * span - left) * tile)}px;top:${Math.round((ty * span - top) * tile)}px;image-rendering:pixelated`;
      img.onerror = () => { img.remove(); if (!tiles.querySelector("img")) plainMap(tiles, tile); };
      img.src = api(`tiles/${world}/${z}/${tx}/${ty}.png`, game);
      tiles.append(img);
    }
  }
  // Things on the map: data-at="x,y" in tiles, optional data-size="w,h" in tiles.
  for (const el of stage.querySelectorAll("[data-at]")) {
    const [x, y] = el.dataset.at.split(",").map(Number);
    el.style.position = "absolute";
    el.style.left = `${Math.round((x - left) * tile)}px`;
    el.style.top = `${Math.round((y - top) * tile)}px`;
    el.style.setProperty("--tile-scale", 2 ** z);
    el.style.setProperty("--spawn-scale", Math.max(1, 2 ** z / 1.6));
    if (el.dataset.size) { const [w, h] = el.dataset.size.split(",").map(Number); el.style.width = `${w * tile}px`; el.style.height = `${h * tile}px`; }
  }
  stage.classList.toggle("other-game", !(game === "firered" || game === "leafgreen"));
}

function startMock() {
  for (const img of document.querySelectorAll("img[data-art]")) art(img);
  for (const el of document.querySelectorAll("[data-sprite]")) {
    const url = api(el.dataset.sprite, "firered"), probe = new Image();
    probe.onload = () => { el.style.backgroundImage = `url(${url})`; };
    probe.onerror = () => { el.style.background = `url("${BLANK}") center / contain no-repeat`; };
    probe.src = url || "data:,";
  }
  const all = () => document.querySelectorAll(".stage").forEach((s) => { if (s.clientWidth) drawStage(s); });
  all();
  addEventListener("resize", all);
  window.redrawStages = all;
}
document.addEventListener("DOMContentLoaded", startMock);

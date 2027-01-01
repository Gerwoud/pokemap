// Drawing the map's tiles, with moving water and flowers.
"use strict";

// Tiles are drawn on canvases. At zoom 0 and closer the server sends animated tiles (water,
// waterfalls, ...) as a vertical strip of frames; one shared clock picks the frame for all of
// them, so neighbouring tiles stay in step.
const animTiles = new Set();
let animStep = 0;

function drawTileFrame(c) {
  const g = c.getContext("2d");
  g.imageSmoothingEnabled = false;
  g.clearRect(0, 0, 256, 256);
  g.drawImage(c._img, 0, (animStep % c._frames) * 256, 256, 256, 0, 0, 256, 256);
}

const PRELOAD = 384; // pixels around the view to load before they're dragged into it
const MapTileLayer = L.GridLayer.extend({
  // On the static site one worker draws every tile in turn: ask only once a zoom settles,
  // not for each step on the way.
  options: { updateWhenIdle: false, updateWhenZooming: !window.POKEMAP_STATIC, updateInterval: 60, className: "map-tiles" },
  initialize(options) {
    L.GridLayer.prototype.initialize.call(this, options);
    // A tile that left the screen before it came: cancel its request, so it isn't drawn for nothing.
    this.on("tileunload", (e) => {
      if (!e.tile._req || e.tile._img === e.tile._req) return;
      e.tile._gone = true;
      e.tile._req.src = "";
      if (e.tile._quick) e.tile._quick.src = "";
    });
  },
  _getTiledPixelBounds(center) {
    const b = L.GridLayer.prototype._getTiledPixelBounds.call(this, center);
    const pad = L.point(PRELOAD, PRELOAD);
    return L.bounds(b.min.subtract(pad), b.max.add(pad));
  },
  createTile(coords, done) {
    const c = document.createElement("canvas");
    c.width = c.height = 256;
    const animate = $("#opt-anim").checked && coords.z >= 0;
    const img = new Image();
    c._req = img;
    img.onload = () => {
      const again = !!c._img; // over its quick picture
      c._img = img;
      c._frames = Math.max(1, Math.round(img.naturalHeight / 256));
      drawTileFrame(c);
      if (c._frames > 1) animTiles.add(c);
      if (!again) done(null, c);
    };
    let tries = 0;
    img.onerror = () => {
      if (c._gone || tries >= ASK_AGAIN.length) return c._img || done(null, c);
      setTimeout(() => { if (!c._gone) img.src = `api/${path}`; }, ASK_AGAIN[tries++]);
    };
    const path = `${state.rom.id}/${animate ? "atiles" : "tiles"}/${encodeURIComponent(this.options.world)}/${coords.z}/${coords.x}/${coords.y}.png`;
    // A DS game's far tiles take seconds to draw: show a rough one until they're done.
    if (window.POKEMAP_STATIC && state.rom.ds && coords.z <= -3) {
      const quick = c._quick = new Image();
      quick.onload = () => {
        if (c._img || c._gone) return;
        c._img = quick;
        c._frames = 1;
        drawTileFrame(c);
        done(null, c);
      };
      quick.src = `api/${path}?quick`;
    }
    img.src = `api/${path}`;
    return c;
  },
});

let animTimer = null;
function startAnimClock(ms) {
  clearInterval(animTimer);
  animTimer = setInterval(() => {
    if (document.hidden || !animTiles.size) return;
    animStep++;
    for (const c of animTiles) drawTileFrame(c);
  }, ms);
}

// The loading chip while a world's tiles are still being drawn: a DS game's first look at a
// place, or the static site's engine catching up. Not for the moment a cached tile takes.
function watchTiles(layer) {
  let done = null, timer = null;
  layer.on("loading", () => {
    clearTimeout(timer);
    if (!done) timer = setTimeout(() => { done = busy("Drawing the map…"); }, 300);
  });
  const end = () => {
    clearTimeout(timer);
    if (done) done();
    done = null;
  };
  layer.on("load remove", end);
}

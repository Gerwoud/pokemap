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
  options: { updateWhenIdle: false, updateInterval: 60, className: "map-tiles" },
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
    img.onload = () => {
      c._img = img;
      c._frames = Math.max(1, Math.round(img.naturalHeight / 256));
      drawTileFrame(c);
      if (c._frames > 1) animTiles.add(c);
      done(null, c);
    };
    img.onerror = () => done(null, c);
    img.src = `/api/${state.rom.id}/${animate ? "atiles" : "tiles"}/${encodeURIComponent(this.options.world)}/${coords.z}/${coords.x}/${coords.y}.png`;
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
